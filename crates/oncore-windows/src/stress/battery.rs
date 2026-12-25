//! تفريغ البطارية مع شغل متوسط، ومراقبة نزولها.
use super::{cpu, Ctl};
use kamwatt_core::sensors::Sampler;
use oncore_device::exam::{biggest_drop, BatteryRun};
use std::time::Instant;

pub fn run(ctl: &Ctl, health_pct: Option<f64>) -> BatteryRun {
    let (start, mut sampler) = (Instant::now(), Sampler::new());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).div_ceil(2);
    let (mut levels, mut watts) = (vec![], vec![]);
    cpu::load(ctl, threads, |_| {
        let s = sampler.read();
        // انشبك الشاحن بالنص: هالثانية مش تفريغ
        if s.online != Some(true) {
            levels.extend(s.battery_pct);
            watts.extend(s.discharge_mw.filter(|mw| *mw > 0.0).map(|mw| mw / 1000.0));
        }
    });
    BatteryRun {
        health_pct,
        secs: if levels.len() > 1 { start.elapsed().as_secs_f64() } else { 0.0 },
        used_pct: levels.first().zip(levels.last()).map_or(0.0, |(a, b)| (a - b).max(0.0)),
        biggest_drop: biggest_drop(&levels, 10),
        avg_w: (!watts.is_empty()).then(|| watts.iter().sum::<f64>() / watts.len() as f64),
    }
}
