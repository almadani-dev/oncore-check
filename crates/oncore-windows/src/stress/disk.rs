//! قراءة عيّنات من كل الهارد، بصلاحية مدير. قراءة بس، والمحتوى بينرمى مكانه.
use super::Ctl;
use crate::{text, Res};
use oncore_device::{exam::Scan, health::Health};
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

/// `seen` بتاخد النتيجة بعد كل قراءة
pub fn scan(index: u32, ctl: &Ctl, mut seen: impl FnMut(&Scan)) -> Res<()> {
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
    let blocks = size as u64 / BLOCK as u64;
    if blocks == 0 {
        return Err("empty".into());
    }
    // على الذاكرة مباشرة: 1 ميجا كبيرة على مكدّس الخيط
    let mut block = unsafe { Box::<Block>::new_zeroed().assume_init() };
    let mut out = Scan { mbps: straight(&file, blocks, &mut block, ctl), ..Default::default() };
    let mut i = 0u64;
    while i < blocks && !ctl.over() && out.errors < ENOUGH_ERRORS {
        // النسبة الذهبية: بأي لحظة وقفنا، العيّنات موزّعة على كل الهارد
        let at = ((i as f64 * 0.618_033_988_749_895).fract() * blocks as f64) as u64 * BLOCK as u64;
        let start = Instant::now();
        match file.seek_read(&mut block.0, at) {
            Ok(n) => out.read_bytes += n as u64,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return Err(text(e)),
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
