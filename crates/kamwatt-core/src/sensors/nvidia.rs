//! قراءة كرت NVIDIA من مكتبة NVML اللي بتيجي مع تعريف الكرت.
use super::{gpu::Reading, Lib};
use std::ffi::c_void;
use std::sync::OnceLock;

type Device = *mut c_void;

struct Nvml {
    _lib: Lib,
    init: unsafe extern "C" fn() -> i32,
    shutdown: unsafe extern "C" fn() -> i32,
    by_index: unsafe extern "C" fn(u32, *mut Device) -> i32,
    power: unsafe extern "C" fn(Device, *mut u32) -> i32,
    util: unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
}

unsafe impl Send for Nvml {}
unsafe impl Sync for Nvml {}

fn nvml() -> Option<&'static Nvml> {
    static N: OnceLock<Option<Nvml>> = OnceLock::new();
    N.get_or_init(|| unsafe {
        let lib = Lib::system("nvml.dll")?;
        Some(Nvml {
            init: lib.get(c"nvmlInit_v2")?,
            shutdown: lib.get(c"nvmlShutdown")?,
            by_index: lib.get(c"nvmlDeviceGetHandleByIndex_v2")?,
            power: lib.get(c"nvmlDeviceGetPowerUsage")?,
            util: lib.get(c"nvmlDeviceGetUtilizationRates")?,
            temp: lib.get(c"nvmlDeviceGetTemperature")?,
            _lib: lib,
        })
    })
    .as_ref()
}

pub fn available() -> bool {
    nvml().is_some()
}

/// بنفتح NVML وبنسكّرها كل قراءة، عشان ما نمسك الكرت ونمنعه ينام.
pub fn read() -> Option<Reading> {
    let n = nvml()?;
    unsafe {
        if (n.init)() != 0 {
            return None;
        }
        let r = (|| {
            let mut d = std::ptr::null_mut();
            if (n.by_index)(0, &mut d) != 0 {
                return None;
            }
            let (mut mw, mut u, mut t) = (0u32, [0u32; 2], 0u32);
            if (n.power)(d, &mut mw) != 0 {
                return None;
            }
            let util = if (n.util)(d, &mut u) == 0 { u[0] as f64 } else { 0.0 };
            let temp = ((n.temp)(d, 0, &mut t) == 0).then_some(t as f64);
            Some(Reading { watts: mw as f64 / 1000.0, util, temp })
        })();
        (n.shutdown)();
        r
    }
}
