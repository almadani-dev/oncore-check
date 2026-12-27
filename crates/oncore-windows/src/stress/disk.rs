//! قراءة عيّنات من كل الهارد، بصلاحية مدير. قراءة بس، والمحتوى بينرمى مكانه.
use super::Ctl;
use crate::{text, Res};
use oncore_device::{
    exam::Scan,
    health::Health,
    surface::{Ended, Surface, PATIENCE},
};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::{
    fs::{FileExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;
use windows::Win32::System::{Ioctl::IOCTL_DISK_GET_LENGTH_INFO, IO::DeviceIoControl};

const BLOCK: usize = 1 << 20;
const SLOW: Duration = Duration::from_millis(500);
/// هارد عم يموت: ما في داعي نتعّبه أكثر
const ENOUGH_ERRORS: u64 = 20;

#[repr(C, align(4096))]
struct Block([u8; BLOCK]);

impl Block {
    /// على الذاكرة مباشرة: 1 ميجا كبيرة على مكدّس الخيط
    fn new() -> Box<Self> {
        unsafe { Box::<Self>::new_zeroed().assume_init() }
    }
}

/// هارد واقف عن الرد: ويندوز بيضل يستنّاه دقايق، ونحنا لأ
const GRACE: Duration = Duration::from_secs(15);

/// نتيجة هارد واحد لحد هلق. أرقام بس، بدون أي محتوى
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scanned {
    pub index: u32,
    pub health: Health,
    pub scan: Option<Scan>,
    pub done: bool,
}

/// كل الهاردات مع بعض، كل واحد بخيط لحاله. `each` بتاخد النتايج كل ربع ثانية وبترجّع إذا نكمّل
pub fn scan_all(indexes: &[u32], time: Duration, mut each: impl FnMut(&[Scanned]) -> bool) {
    let list = indexes.iter().map(|i| Scanned { index: *i, ..Default::default() }).collect::<Vec<_>>();
    let (all, stop) = (Arc::new(Mutex::new(list)), Arc::new(AtomicBool::new(false)));
    for (n, index) in indexes.iter().copied().enumerate() {
        let (all, stop) = (all.clone(), stop.clone());
        // خيط مستقل: لو الهارد علّق ما بيعلّقنا معه
        std::thread::spawn(move || {
            let set = |f: &dyn Fn(&mut Scanned)| f(&mut all.lock().unwrap_or_else(|e| e.into_inner())[n]);
            let health = crate::disks::health(index);
            set(&|s| s.health = health.clone());
            let _ = scan(index, &Ctl::new(&stop, time), |now| set(&|s| s.scan = Some(now.clone())));
            set(&|s| s.done = true);
        });
    }
    let end = Instant::now() + time + GRACE;
    loop {
        let mut now = all.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let late = Instant::now() > end;
        if late {
            now.iter_mut().filter(|s| !s.done).for_each(|s| s.scan.get_or_insert_default().errors += 1);
        }
        if !each(&now) || late || now.iter().all(|s| s.done) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    stop.store(true, Relaxed);
}

/// أخطاء بتكفي للحكم. هارد عم يموت كل خطأ فيه بياخد ثواني
const ENOUGH_BAD: u64 = 100;

/// كل الهارد من أوله لآخره. `each` بتاخد الخريطة كل ربع ثانية وبترجّع إذا نكمّل
pub fn surface(index: u32, mut each: impl FnMut(&Surface) -> bool) -> Res<()> {
    let (file, size) = open(index)?;
    let map = Arc::new(Mutex::new(Surface::new(size)));
    let stop = Arc::new(AtomicBool::new(false));
    let lock = |m: &Mutex<Surface>| m.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // خيط لحاله: لو الهارد علّق ما بيعلّقنا معه
    std::thread::spawn({
        let (map, stop) = (map.clone(), stop.clone());
        move || {
            let mut block = Block::new();
            let start = Instant::now();
            let (mut at, mut ended) = (0, Ended::Complete);
            while at < size {
                if stop.load(Relaxed) {
                    return;
                }
                let part = &mut block.0[..(size - at).min(BLOCK as u64) as usize];
                let began = Instant::now();
                let got = file.seek_read(part, at);
                let took = began.elapsed();
                if got.as_ref().is_err_and(gone) {
                    ended = Ended::Gone;
                    break;
                }
                let mut m = map.lock().unwrap_or_else(|e| e.into_inner());
                m.note(at, part.len() as u64, got.is_ok().then_some(took));
                m.secs = start.elapsed().as_secs_f64();
                at += part.len() as u64;
                if m.errors >= ENOUGH_BAD {
                    ended = Ended::Stopped;
                    break;
                }
            }
            map.lock().unwrap_or_else(|e| e.into_inner()).ended = ended;
        }
    });
    let (mut last, mut moved) = (0, Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let mut now = lock(&map);
        if now.read != last {
            (last, moved) = (now.read, Instant::now());
        }
        if now.ended == Ended::Running && moved.elapsed() > PATIENCE {
            now.ended = Ended::Silent;
        }
        if !each(&now) || now.ended != Ended::Running {
            break;
        }
    }
    stop.store(true, Relaxed);
    Ok(())
}

/// الهارد انفصل، مش قطاع خربان
fn gone(e: &std::io::Error) -> bool {
    // ‏NOT_READY، ‏DEV_NOT_EXIST، ‏NO_SUCH_DEVICE، ‏DEVICE_NOT_CONNECTED، ‏DEVICE_REMOVED، ‏INVALID_HANDLE، ‏FILE_INVALID
    matches!(e.raw_os_error(), Some(21 | 55 | 433 | 1167 | 1617 | 6 | 1006))
}

fn open(index: u32) -> Res<(File, u64)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_NO_BUFFERING.0)
        .open(format!(r"\\.\PhysicalDrive{index}"))
        .map_err(text)?;
    let mut size = 0i64;
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            IOCTL_DISK_GET_LENGTH_INFO,
            None,
            0,
            Some((&raw mut size).cast()),
            8,
            None,
            None,
        )
        .map_err(text)?;
    }
    if size < BLOCK as i64 { Err("empty".into()) } else { Ok((file, size as u64)) }
}

/// `seen` بتاخد النتيجة بعد كل قراءة
pub fn scan(index: u32, ctl: &Ctl, mut seen: impl FnMut(&Scan)) -> Res<()> {
    let (file, size) = open(index)?;
    let blocks = size / BLOCK as u64;
    let mut block = Block::new();
    let mut out = Scan { mbps: straight(&file, blocks, &mut block, ctl), ..Default::default() };
    let mut i = 0u64;
    while i < blocks && !ctl.over() && out.errors < ENOUGH_ERRORS {
        // النسبة الذهبية: بأي لحظة وقفنا، العيّنات موزّعة على كل الهارد
        let at = ((i as f64 * 0.618_033_988_749_895).fract() * blocks as f64) as u64 * BLOCK as u64;
        let start = Instant::now();
        match file.seek_read(&mut block.0, at) {
            Ok(n) => out.read_bytes += n as u64,
            Err(e) if e.kind() == ErrorKind::PermissionDenied || gone(&e) => return Err(text(e)),
            Err(_) => out.errors += 1,
        }
        out.slow += (start.elapsed() > SLOW) as u64;
        i += 1;
        seen(&out);
    }
    Ok(())
}

/// ثانية قراءة ورا بعض من أول الهارد، محل ما ويندوز وملفاته
fn straight(file: &File, blocks: u64, block: &mut Block, ctl: &Ctl) -> Option<f64> {
    let (start, mut n) = (Instant::now(), 0u64);
    while start.elapsed() < Duration::from_secs(1) && !ctl.over() && n < blocks {
        file.seek_read(&mut block.0, n * BLOCK as u64).ok()?;
        n += 1;
    }
    (n >= 16).then(|| (n * BLOCK as u64) as f64 / start.elapsed().as_secs_f64() / 1e6)
}
