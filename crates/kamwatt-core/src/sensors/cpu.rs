//! عدّاد طاقة المعالج (Windows Energy Meter / RAPL) ونسبة استخدامه.
use super::wide;
use crate::accounting::Sample;
use std::time::Instant;
use windows_sys::Win32::System::Performance::*;

pub struct Cpu {
    query: PDH_HQUERY,
    energy: Option<PDH_HCOUNTER>,
    util: Option<PDH_HCOUNTER>,
    last: Option<(f64, Instant)>,
    /// آخر متوسط واط محسوب من العدّاد: احتياط لو العدّاد انصفّر
    mw: Option<f64>,
}

// المؤشرات بتنستعمل من خيط القياس بس
unsafe impl Send for Cpu {}

impl Cpu {
    pub fn new() -> Self {
        let mut query = std::ptr::null_mut();
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
            query = std::ptr::null_mut();
        }
        // أسماء إنجليزية: بتشتغل على أي لغة ويندوز
        let add = |path: &str| unsafe {
            let mut c = std::ptr::null_mut();
            (!query.is_null() && PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut c) == 0).then_some(c)
        };
        let me = Self {
            energy: add(r"\Energy Meter(*)\Energy"),
            last: None,
            mw: None,
            util: add(r"\Processor Information(_Total)\% Processor Utility"),
            query,
        };
        if !me.query.is_null() {
            unsafe { PdhCollectQueryData(me.query) };
        }
        me
    }

    pub fn has_meter(&self) -> bool {
        self.energy.and_then(package_sum).is_some()
    }

    pub fn read(&mut self, s: &mut Sample) {
        if self.query.is_null() {
            return;
        }
        unsafe { PdhCollectQueryData(self.query) };
        s.cpu_pwh = self.energy.and_then(package_sum);
        let now = Instant::now();
        if let Some(e) = s.cpu_pwh {
            if let Some((e0, t0)) = self.last {
                let dt = (now - t0).as_secs_f64();
                if e >= e0 && dt > 0.05 {
                    self.mw = Some((e - e0) / 1e9 * 3600.0 / dt);
                }
            }
            self.last = Some((e, now));
            s.cpu_mw = self.mw;
        }
        if let Some(c) = self.util {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            let r = unsafe { PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut v) };
            if r == 0 {
                s.cpu_util = Some(unsafe { v.Anonymous.doubleValue }.clamp(0.0, 100.0));
            }
        }
    }
}

impl Drop for Cpu {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

/// مجموع القيمة الخام لكل معالجات الجهاز (RAPL_Package0_PKG، RAPL_Package1_PKG…)
fn package_sum(c: PDH_HCOUNTER) -> Option<f64> {
    let (mut size, mut count) = (0u32, 0u32);
    unsafe { PdhGetRawCounterArrayW(c, &mut size, &mut count, std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    // u64 عشان المحاذاة، والأسماء بتنكتب بنفس الذاكرة بعد العناصر
    let mut buf = vec![0u64; size as usize / 8 + 1];
    if unsafe { PdhGetRawCounterArrayW(c, &mut size, &mut count, buf.as_mut_ptr().cast()) } != 0 {
        return None;
    }
    let items = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<PDH_RAW_COUNTER_ITEM_W>(), count as usize) };
    let mut sum = 0.0;
    for it in items {
        let name = unsafe {
            let mut n = 0;
            while *it.szName.add(n) != 0 {
                n += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n)).to_ascii_uppercase()
        };
        if name.contains("PACKAGE") && name.ends_with("_PKG") && it.RawValue.CStatus <= 1 {
            sum += it.RawValue.FirstValue as f64;
        }
    }
    (sum > 0.0).then_some(sum)
}
