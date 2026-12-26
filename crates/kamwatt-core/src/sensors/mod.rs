//! قراءة الحساسات من ويندوز مباشرة: المعالج، الكرت، البطارية، الشاحن، والسطوع.
mod amd;
mod cpu;
mod gpu;
mod nvidia;
mod power;

use crate::accounting::Sample;
use crate::battery::BatteryTracker;
use std::time::{SystemTime, UNIX_EPOCH};

pub use amd::read_with as amd_read_with;
pub use power::{ac_line, battery_details, BatteryDetails};

pub fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// مكتبة من مجلد System32 بس (عشان ما ينحمّل ملف مزروع بمجلد ثاني).
pub(crate) struct Lib(windows_sys::Win32::Foundation::HMODULE);

impl Lib {
    pub(crate) fn system(name: &str) -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let h = unsafe { LoadLibraryExW(wide(name).as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        (!h.is_null()).then_some(Self(h))
    }

    pub(crate) fn path(full: &std::path::Path) -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryExW;
        let h = unsafe { LoadLibraryExW(wide(&full.to_string_lossy()).as_ptr(), std::ptr::null_mut(), 0) };
        (!h.is_null()).then_some(Self(h))
    }

    /// # Safety
    /// `T` لازم يكون نوع مؤشر دالة مطابق لتعريف الدالة بالمكتبة.
    pub(crate) unsafe fn get<T: Copy>(&self, name: &std::ffi::CStr) -> Option<T> {
        const { assert!(std::mem::size_of::<T>() == std::mem::size_of::<usize>()) };
        let f = windows_sys::Win32::System::LibraryLoader::GetProcAddress(self.0, name.as_ptr().cast())?;
        Some(std::mem::transmute_copy(&f))
    }
}

pub struct Sampler {
    cpu: cpu::Cpu,
    gpu: gpu::Gpu,
    battery: BatteryTracker,
    brightness: Option<f64>,
    n: u64,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            cpu: cpu::Cpu::new(),
            gpu: gpu::Gpu::new(),
            battery: BatteryTracker::default(),
            brightness: None,
            n: 0,
        }
    }

    pub fn read(&mut self) -> Sample {
        let mut s = Sample::default();
        self.cpu.read(&mut s);
        let now = unix_now();
        s.ts = Some(now * 1000.0);
        self.read_battery(&mut s, now);
        self.gpu.read(&mut s);
        if self.n % 5 == 0 {
            self.brightness = power::brightness(s.online.unwrap_or(true));
        }
        s.brightness = self.brightness;
        self.n += 1;
        s
    }

    fn read_battery(&mut self, s: &mut Sample, now: f64) {
        let ac = power::ac_line();
        s.battery_pct = ac.battery_pct;
        let Some(b) = power::battery() else {
            // بدون بطارية = على الكهربا
            s.online = Some(ac.online.unwrap_or(true));
            return;
        };
        let online = ac.online.unwrap_or(!b.discharging);
        s.online = Some(online);
        self.battery.fill(s, now, online, &b);
    }

    /// وصف سريع لشو مدعوم على هالجهاز (لصفحة «حول» وللتشخيص)
    pub fn describe(&self) -> String {
        format!("cpu_meter={} gpu={}", self.cpu.has_meter(), self.gpu.vendor().unwrap_or("none"))
    }
}
