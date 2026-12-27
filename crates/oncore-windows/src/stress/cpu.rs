//! كل الأنوية بحساب جوابه معروف، ومعه سرعة المعالج الفعلية من ويندوز.
use super::{step_aside, Ctl};
use crate::speed;
use oncore_device::{exam::{last_third, steady, worst, CpuRun}, kernels::cpu_block};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Performance::*;

/// أجوبة محسوبة مرة وحدة، وكل الأنوية لازم تطلع نفسها
const SEEDS: u64 = 64;

/// بيشغّل `threads` خيط لحد ما يخلص الوقت. `tick` كل ثانية ومعها كم شغلة خلصت من آخر مرة
pub(super) fn load(ctl: &Ctl, threads: usize, mut tick: impl FnMut(f64)) -> u64 {
    let expected: Vec<u64> = (0..SEEDS).map(cpu_block).collect();
    let (done, errors) = (AtomicU64::new(0), AtomicU64::new(0));
    std::thread::scope(|s| {
        for t in 0..threads as u64 {
            let (expected, done, errors) = (&expected, &done, &errors);
            s.spawn(move || {
                step_aside();
                let mut seed = t % SEEDS;
                while !ctl.over() {
                    if cpu_block(std::hint::black_box(seed)) != expected[seed as usize] {
                        errors.fetch_add(1, Relaxed);
                    }
                    done.fetch_add(1, Relaxed);
                    seed = (seed + 1) % SEEDS;
                }
            });
        }
        let (mut at, mut before) = (Instant::now(), 0);
        while ctl.second() {
            let (now, count) = (Instant::now(), done.load(Relaxed));
            tick((count - before) as f64 / (now - at).as_secs_f64());
            (at, before) = (now, count);
        }
    });
    errors.into_inner()
}

/// ‏PDH_FMT_NOCAP100: بدونها التيربو بينقص لـ 100
const NOCAP: u32 = 0x8000;

/// الشغل الفعلي من السرعة الأساسية: فوق 100 يعني تيربو. مش `% Processor Performance`:
/// لما الجهاز يحبس المعالج بيوقّفه لحظات، فالسرعة بتضل عالية والشغل بينزل للتلت
struct Performance(PDH_HQUERY, PDH_HCOUNTER);

impl Performance {
    fn new() -> Self {
        let (mut q, mut c) = Default::default();
        unsafe {
            PdhOpenQueryW(PCWSTR::null(), 0, &mut q);
            PdhAddEnglishCounterW(q, w!(r"\Processor Information(_Total)\% Processor Utility"), 0, &mut c);
            PdhCollectQueryData(q);
        }
        Self(q, c)
    }

    fn read(&self) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let ok = unsafe {
            PdhCollectQueryData(self.0) == 0 && PdhGetFormattedCounterValue(self.1, PDH_FMT(PDH_FMT_DOUBLE.0 | NOCAP), None, &mut v) == 0
        };
        // جهاز وهمي بيعطي صفر
        ok.then_some(unsafe { v.Anonymous.doubleValue } / 100.0).filter(|v| *v > 0.05)
    }
}

impl Drop for Performance {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.0) };
    }
}

pub fn run(ctl: &Ctl, on_battery: bool) -> CpuRun {
    let start = Instant::now();
    let points = speed::cpu_points();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (counter, mut rates, mut speeds) = (Performance::new(), vec![], vec![]);
    let errors = load(ctl, threads, |rate| {
        rates.push(rate);
        speeds.extend(counter.read());
    });
    CpuRun {
        secs: start.elapsed().as_secs_f64(),
        errors,
        vs_base: last_third(&speeds),
        vs_peak: steady(&rates),
        worst: worst(&rates),
        points,
        on_battery,
    }
}
