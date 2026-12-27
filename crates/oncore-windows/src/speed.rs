//! قياس سرعة خفيف: حوالي 6 ثواني، وبدون ما ينكتب إشي على الهارد.
use oncore_device::model::Speed;
use std::hint::black_box;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{GetCompressedFileSizeW, FILE_FLAG_NO_BUFFERING, FILE_FLAG_SEQUENTIAL_SCAN};

/// لفات بالثانية تعادل 1000 نقطة: أحسن قياس لـ Core i7-12700H على الشاحن (HP Victus، ‏2026-12-27)
const REF_SINGLE: f64 = 3.5e8;
const REF_MULTI: f64 = 6.5e9;
const BLOCK: usize = 1 << 20;

/// نقاط كل الأنوية لحالها، ثانية وحدة
pub fn cpu_points() -> u32 {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    (cpu(threads) / REF_MULTI * 1000.0).round() as u32
}

/// سرعة هارد ويندوز لحالها
pub fn disk_mbps(rotating: bool) -> Option<f64> {
    disk(if rotating { 1 } else { 4 })
}

/// `rotating`: هارد بقرص، فالقراءة من أكثر من مكان بتبطّئه
pub fn measure(rotating: bool, on_battery: bool, busy: bool) -> Speed {
    Speed {
        cpu_single: Some((cpu(1) / REF_SINGLE * 1000.0).round() as u32),
        cpu_multi: Some(cpu_points()),
        ram_gbps: Some(ram()),
        disk_mbps: disk_mbps(rotating),
        on_battery,
        busy,
    }
}

/// حساب أعداد صحيحة ما بيقدر المترجم يختصره
fn cpu(threads: usize) -> f64 {
    let (total, start) = (AtomicU64::new(0), Instant::now());
    std::thread::scope(|s| {
        for seed in 0..threads as u64 {
            let total = &total;
            s.spawn(move || {
                let (mut x, mut n) = (seed + 0x9E37_79B9_7F4A_7C15, 0u64);
                while start.elapsed() < Duration::from_secs(1) {
                    for _ in 0..100_000 {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        x = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
                    }
                    n += 100_000;
                    black_box(x);
                }
                total.fetch_add(n, Relaxed);
            });
        }
    });
    total.load(Relaxed) as f64 / start.elapsed().as_secs_f64()
}

/// نسخ بين مكانين أكبر من كاش أي معالج
fn ram() -> f64 {
    let (from, mut to) = (vec![1u8; 128 << 20], vec![0u8; 128 << 20]);
    let (start, mut bytes) = (Instant::now(), 0u64);
    while start.elapsed() < Duration::from_secs(1) {
        to.copy_from_slice(black_box(&from));
        black_box(&mut to);
        bytes += from.len() as u64;
    }
    bytes as f64 / start.elapsed().as_secs_f64() / 1e9
}

#[repr(C, align(4096))]
struct Block([u8; BLOCK]);

/// ملفات ويندوز نفسه، مش ملفات صاحب الجهاز. والقراءة من الهارد مش من الكاش
fn disk(threads: usize) -> Option<f64> {
    let files = windows_files();
    let (next, bytes, start) = (AtomicUsize::new(0), AtomicU64::new(0), Instant::now());
    let over = || start.elapsed() > Duration::from_secs(2);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let layout = std::alloc::Layout::new::<Block>();
                // على الذاكرة مباشرة: 1 ميجا كبيرة على مكدّس الخيط
                let mut block = unsafe {
                    let p = std::alloc::alloc_zeroed(layout).cast::<Block>();
                    if p.is_null() {
                        return;
                    }
                    Box::from_raw(p)
                };
                while let Some(path) = files.get(next.fetch_add(1, Relaxed)).filter(|_| !over()) {
                    let file = std::fs::OpenOptions::new()
                        .read(true)
                        .custom_flags((FILE_FLAG_NO_BUFFERING | FILE_FLAG_SEQUENTIAL_SCAN).0)
                        .open(path);
                    let Ok(mut file) = file else { continue };
                    while let Ok(n) = file.read(&mut block.0) {
                        bytes.fetch_add(n as u64, Relaxed);
                        if n < BLOCK || over() {
                            break;
                        }
                    }
                }
            });
        }
    });
    let read = bytes.load(Relaxed);
    // أقل من هيك الرقم مش ثابت
    (read > 64 << 20).then(|| read as f64 / start.elapsed().as_secs_f64() / 1e6)
}

/// الكبيرة من System32، بدون المضغوطة لأن سرعتها سرعة فك الضغط
fn windows_files() -> Vec<PathBuf> {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut list: Vec<(u64, PathBuf)> = ["System32", "SysWOW64"]
        .iter()
        .filter_map(|d| std::fs::read_dir(root.join(d)).ok())
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_file())?.len(), e.path())))
        .filter(|(len, path)| *len >= 4 << 20 && on_disk(path).is_some_and(|d| d >= *len))
        .collect();
    list.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
    list.into_iter().map(|(_, p)| p).collect()
}

fn on_disk(path: &std::path::Path) -> Option<u64> {
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(&HSTRING::from(path), Some(&mut high)) };
    (low != u32::MAX).then_some((high as u64) << 32 | low as u64)
}
