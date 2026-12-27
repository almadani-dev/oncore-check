//! سرعة الهارد بملف مؤقت: الكتابة الوحيدة بكل البرنامج، وبعد موافقة المستخدم.
//! بدون كاش ويندوز، مثل DiskSpd تبع CrystalDiskMark (`-W0 -S`).
use crate::{stress::Ctl, text, Res};
use oncore_device::bench::{Bench, Shape, FILL, ROUND, ROUNDS, SHAPES};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use windows::core::{Owned, HSTRING};
use windows::Win32::Foundation::{ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, STATUS_PENDING};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForMultipleObjects, INFINITE};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};

const CHUNK: usize = 1 << 20;

/// وين الملف: أول مكان بيسمح. جذر `C:` بدّه مدير، فهناك مجلد ويندوز المؤقت
fn places(volume: &str) -> Vec<PathBuf> {
    let temp = std::env::temp_dir();
    let same = temp.to_string_lossy().to_uppercase().starts_with(&volume.to_uppercase());
    same.then_some(temp).into_iter().chain([PathBuf::from(format!("{volume}\\"))]).collect()
}

struct File(Owned<HANDLE>, u64);

impl File {
    /// ويندوز بيمسحه لحاله أول ما يتسكّر، حتى لو البرنامج وقع
    fn create(folder: &Path, size: u64) -> Res<Self> {
        let path = folder.join(format!("oncore-check-speed-{}.tmp", unsafe { GetCurrentProcessId() }));
        let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED | FILE_FLAG_DELETE_ON_CLOSE;
        let h = unsafe {
            CreateFileW(
                &HSTRING::from(path.as_path()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_MODE(0),
                None,
                // ملف موجود ما بينلمس
                CREATE_NEW,
                flags,
                None,
            )
        }
        .map_err(text)?;
        let file = Self(unsafe { Owned::new(h) }, size);
        let end = FILE_END_OF_FILE_INFO { EndOfFile: size as i64 };
        unsafe { SetFileInformationByHandle(*file.0, FileEndOfFileInfo, (&raw const end).cast(), size_of_val(&end) as u32) }.map_err(text)?;
        Ok(file)
    }
}

/// ذاكرة على حدود 4096، شرط القراءة بدون كاش. كل طلب إله قطعته
struct Memory(*mut u8, std::alloc::Layout);

impl Memory {
    fn new(bytes: usize) -> Res<Self> {
        let layout = std::alloc::Layout::from_size_align(bytes, 4096).map_err(text)?;
        let p = unsafe { std::alloc::alloc(layout) };
        if p.is_null() {
            return Err("memory".into());
        }
        // أرقام عشوائية: في هاردات بتضغط، والأصفار بتطلّع سرعة وهمية
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        for w in unsafe { std::slice::from_raw_parts_mut(p.cast::<u64>(), bytes / 8) } {
            *w = dice.next();
        }
        Ok(Self(p, layout))
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.0, self.1) };
    }
}

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

struct Slot {
    io: Box<OVERLAPPED>,
    done: Owned<HANDLE>,
    memory: *mut u8,
}

/// كم بايت بالثانية لحد ما يخلص الوقت أو `limit` بايت. الطلبات كلها بتخلص قبل ما ترجع
fn run(file: &File, shape: Shape, write: bool, ctl: &Ctl, limit: Option<u64>) -> Res<f64> {
    let block = shape.block as usize;
    let blocks = file.1 / block as u64;
    let memory = Memory::new(block * shape.queue as usize)?;
    let mut slots = (0..shape.queue as usize)
        .map(|i| {
            let done = unsafe { Owned::new(CreateEventW(None, true, false, None).map_err(text)?) };
            Ok(Slot { io: Default::default(), done, memory: unsafe { memory.0.add(i * block) } })
        })
        .collect::<Res<Vec<_>>>()?;
    let events: Vec<HANDLE> = slots.iter().map(|s| *s.done).collect();
    let (mut dice, mut next) = (Dice(0x2545_F491_4F6C_DD1D), 0u64);
    let mut ask = |s: &mut Slot| -> Res<()> {
        let at = if shape.random { dice.next() % blocks } else { next % blocks } * block as u64;
        next += 1;
        *s.io = OVERLAPPED { hEvent: *s.done, ..Default::default() };
        (s.io.Anonymous.Anonymous.Offset, s.io.Anonymous.Anonymous.OffsetHigh) = (at as u32, (at >> 32) as u32);
        let io: *mut OVERLAPPED = &mut *s.io;
        let asked = unsafe {
            if write {
                WriteFile(*file.0, Some(std::slice::from_raw_parts(s.memory, block)), None, Some(io))
            } else {
                ReadFile(*file.0, Some(std::slice::from_raw_parts_mut(s.memory, block)), None, Some(io))
            }
        };
        match asked {
            Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(text(e)),
            _ => Ok(()),
        }
    };
    let finish = |s: &Slot| -> Res<u64> {
        let mut n = 0;
        unsafe { GetOverlappedResult(*file.0, &*s.io, &mut n, true) }.map_err(text)?;
        Ok(n as u64)
    };
    let start = Instant::now();
    let (mut bytes, mut busy, mut failed) = (0u64, vec![false; slots.len()], None);
    for (s, busy) in slots.iter_mut().zip(&mut busy) {
        match ask(s) {
            Ok(()) => *busy = true,
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    let mut waiting: Vec<HANDLE> = Vec::with_capacity(slots.len());
    let secs = loop {
        waiting.clear();
        waiting.extend(events.iter().zip(&busy).filter(|(_, b)| **b).map(|(e, _)| *e));
        if waiting.is_empty() || failed.is_some() {
            break start.elapsed().as_secs_f64();
        }
        unsafe { WaitForMultipleObjects(&waiting, false, INFINITE) };
        // كل اللي خلصوا مع بعض: مع 32 طلب، الانتظار لكل واحد لحاله بيبطّئ القياس نفسه
        for i in 0..slots.len() {
            if !busy[i] || unsafe { std::ptr::read_volatile(&slots[i].io.Internal) } == STATUS_PENDING.0 as usize {
                continue;
            }
            busy[i] = false;
            match finish(&slots[i]) {
                Ok(n) => bytes += n,
                Err(e) => failed = Some(e),
            }
            let coming = busy.iter().filter(|b| **b).count() as u64 * block as u64;
            if failed.is_some() || ctl.over() || limit.is_some_and(|l| bytes + coming >= l) {
                continue;
            }
            match ask(&mut slots[i]) {
                Ok(()) => busy[i] = true,
                Err(e) => failed = Some(e),
            }
        }
    };
    // ويندوز لسا ممكن يكتب بالذاكرة: ما بنرجّعها قبل ما كل طلب يخلص
    if failed.is_some() {
        unsafe {
            let _ = CancelIo(*file.0);
        }
        for (s, _) in slots.iter().zip(&busy).filter(|(_, b)| **b) {
            let _ = finish(s);
        }
    }
    failed.map_or(Ok(bytes as f64 / secs.max(1e-6)), Err)
}

/// `each` بتاخد النتيجة لحد هلق وكم لفّة خلصت، وبترجّع إذا نكمّل. الموافقة والشروط قبلها
pub fn bench(volume: &str, size: u64, stop: &AtomicBool, mut each: impl FnMut(&Bench, u32) -> bool) -> Res<Bench> {
    let mut last = "no folder".to_string();
    let file = places(volume).iter().find_map(|p| File::create(p, size).map_err(|e| last = e).ok()).ok_or(last)?;
    let mut out = Bench { size, volume: volume.into(), ..Default::default() };
    if !each(&out, 0) {
        return Ok(out);
    }
    // كل الملف لازم ينكتب أول: مكان ما انكتب فيه إشي بينقرأ بسرعة وهمية
    let fill = Shape { block: CHUNK as u32, queue: 8, random: false };
    let long = Ctl::new(stop, std::time::Duration::from_secs(600));
    run(&file, fill, true, &long, Some(size))?;
    let mut done = FILL;
    for write in [false, true] {
        for (i, shape) in SHAPES.into_iter().enumerate() {
            let mut best = None::<f64>;
            for _ in 0..ROUNDS {
                if !each(&out, done) || long.over() {
                    return Ok(out);
                }
                let v = run(&file, shape, write, &Ctl::new(stop, ROUND), None)?;
                best = Some(best.map_or(v, |b| b.max(v)));
                done += 1;
                let row = &mut out.rows[i];
                *(if write { &mut row.write } else { &mut row.read }) = best;
            }
        }
    }
    each(&out, done);
    Ok(out)
}
