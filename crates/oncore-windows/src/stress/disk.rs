//! قراءة عيّنات من كل الهارد، بصلاحية مدير. قراءة بس، والمحتوى بينرمى مكانه.
use super::Ctl;
use crate::{text, Res};
use oncore_device::exam::Scan;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::os::windows::{
    fs::{FileExt, OpenOptionsExt},
    io::AsRawHandle,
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

pub fn scan(index: u32, ctl: &Ctl) -> Res<Scan> {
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
    let mut out = Scan::default();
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
    }
    Ok(out)
}
