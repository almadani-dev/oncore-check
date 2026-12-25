//! من القياس لعلامة الحالة وأسبابها وتصنيف القوة. كل الأرقام هون تقديرية لحد ما تنضبط على أجهزة معروفة.
use crate::exam::*;
use crate::health::{Health, Warning};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Class {
    Weak,
    Medium,
    Strong,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Word {
    Good,
    Watch,
    Bad,
}

/// ليش هالعلامة. الواجهة بتحوّلها لكلام
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reason {
    Capacity(f64),
    CapacityUnknown,
    NotDischarged,
    Discharged { secs: f64, used_pct: f64, avg_w: Option<f64> },
    SuddenDrop(f64),
    LifeLeft(u8),
    LifeUnknown,
    HealthUnread(Health),
    DriveWarning(Warning),
    MediaErrors(u64),
    ScanClean(u64),
    ScanErrors(u64),
    ScanSlow(u64),
    ReadSpeed(f64),
    ReadSlow { mbps: f64, normal: f64 },
    MemoryTested { tested: u64, total: u64, passes: u32 },
    MemoryErrors(u64),
    /// نسبة من السرعة الأساسية
    Sustained(f64),
    SustainedLow(f64),
    /// نسبة من أعلى سرعة وصلها
    Steady(f64),
    SteadyLow(f64),
    WrongAnswers(u64),
    DriverLost,
    RepeatOnCharger,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Score {
    /// فاضي: انقاس بس ما بيكفي لعلامة
    pub points: Option<u8>,
    pub class: Option<Class>,
    pub reasons: Vec<Reason>,
}

pub fn score(_m: &Measured) -> Score {
    Score::default()
}

/// معدل عادي للي أخدوا علامة بس
pub fn average(_all: &[Score]) -> Option<u8> {
    None
}

pub fn word(_points: u8) -> Word {
    Word::Good
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::DiskHealth;
    use Class::*;

    fn points(m: Measured) -> Option<u8> {
        score(&m).points
    }

    fn battery(health: Option<f64>, secs: f64, drop: f64) -> Measured {
        Measured::Battery(BatteryRun { health_pct: health, secs, used_pct: 1.0, biggest_drop: drop, avg_w: Some(20.0) })
    }

    #[test]
    fn battery_score_is_its_capacity() {
        assert_eq!(points(battery(Some(85.6), 60.0, 1.0)), Some(86));
        assert_eq!(points(battery(Some(104.0), 60.0, 1.0)), Some(100));
        assert_eq!(points(battery(None, 60.0, 1.0)), None);
        assert_eq!(points(battery(Some(86.0), 60.0, 3.0)), Some(40));
        assert_eq!(points(battery(Some(20.0), 60.0, 3.0)), Some(20));
        let s = score(&battery(Some(86.0), 0.0, 0.0));
        assert_eq!(s.points, Some(86));
        assert!(s.reasons.contains(&Reason::NotDischarged));
        assert_eq!(s.class, None);
    }

    fn disk(life: Option<u8>, f: impl FnOnce(&mut DiskRun, &mut DiskHealth)) -> Measured {
        let mut h = DiskHealth { life_left_pct: life, media_errors: Some(0), ..Default::default() };
        let mut d = DiskRun {
            kind: DiskKind::Nvme,
            read_mbps: Some(3000.0),
            scan: Some(Scan { read_bytes: 9 << 30, errors: 0, slow: 0 }),
            ..Default::default()
        };
        f(&mut d, &mut h);
        if d.health == Health::Unread {
            d.health = Health::Ready(h);
        }
        Measured::Disk(d)
    }

    #[test]
    fn disk_score_is_life_left_with_caps() {
        assert_eq!(points(disk(Some(97), |_, _| ())), Some(97));
        assert_eq!(points(disk(None, |_, _| ())), Some(100));
        assert_eq!(points(disk(Some(97), |_, h| h.warnings = vec![Warning::Reliability])), Some(30));
        assert_eq!(points(disk(Some(12), |_, h| h.warnings = vec![Warning::Spare])), Some(12));
        assert_eq!(points(disk(None, |_, h| h.warnings = vec![Warning::Reallocated(8)])), Some(60));
        assert_eq!(points(disk(None, |_, h| h.warnings = vec![Warning::Pending(1)])), Some(30));
        assert_eq!(points(disk(Some(97), |_, h| h.media_errors = Some(1))), Some(60));
        assert_eq!(points(disk(Some(97), |d, _| d.scan.as_mut().unwrap().errors = 1)), Some(30));
        assert_eq!(points(disk(Some(97), |d, _| d.read_mbps = Some(700.0))), Some(70));
        assert_eq!(points(disk(Some(97), |d, _| d.read_mbps = Some(800.0))), Some(97));
        assert_eq!(points(disk(Some(97), |d, _| d.scan = None)), Some(97));
    }

    #[test]
    fn disk_without_health_has_no_score() {
        for h in [Health::NeedsAdmin, Health::Unsupported, Health::Failed("x".into())] {
            let s = score(&disk(None, |d, _| d.health = h.clone()));
            assert_eq!(s.points, None);
            assert_eq!(s.class, Some(Strong));
            assert!(s.reasons.contains(&Reason::HealthUnread(h)));
        }
        // قطاع ما انقرأ بيكفي للحكم حتى بدون صحة
        let bad = disk(None, |d, _| {
            d.health = Health::Unsupported;
            d.scan.as_mut().unwrap().errors = 2;
        });
        assert_eq!(points(bad), Some(30));
    }

    #[test]
    fn any_memory_error_is_a_very_low_score() {
        let ram = |errors| Measured::Ram(RamRun { secs: 60.0, tested: 12 << 30, total: 16 << 30, passes: 4, errors });
        assert_eq!((points(ram(0)), points(ram(1))), (Some(100), Some(10)));
        assert_eq!(points(Measured::Ram(RamRun::default())), None, "ما انفحص إشي");
    }

    fn cpu(vs_base: Option<f64>, vs_peak: Option<f64>, on_battery: bool) -> CpuRun {
        CpuRun { secs: 60.0, vs_base, vs_peak, points: 700, on_battery, ..Default::default() }
    }

    #[test]
    fn cpu_is_judged_by_its_base_speed() {
        for (base, want) in [(1.4, 100), (0.9, 100), (0.7, 70), (0.5, 40), (0.3, 10), (0.1, 10)] {
            // النزول عن أعلى سرعة طبيعي وما بيأثر
            assert_eq!(points(Measured::Cpu(cpu(Some(base), Some(0.5), false))), Some(want), "{base}");
        }
        assert_eq!(points(Measured::Cpu(cpu(None, Some(0.6), false))), Some(100));
        assert_eq!(points(Measured::Cpu(cpu(None, Some(0.3), false))), Some(40));
        assert_eq!(points(Measured::Cpu(cpu(None, None, false))), None);
        assert_eq!(points(Measured::Cpu(CpuRun { errors: 1, ..cpu(Some(1.2), None, false) })), Some(10));
    }

    #[test]
    fn low_result_on_battery_is_not_a_verdict() {
        let s = score(&Measured::Cpu(cpu(Some(0.7), None, true)));
        assert_eq!(s.points, None);
        assert!(s.reasons.contains(&Reason::RepeatOnCharger));
        assert_eq!(points(Measured::Cpu(cpu(Some(0.95), None, true))), Some(100));
        assert_eq!(points(Measured::Cpu(CpuRun { errors: 1, ..cpu(Some(0.7), None, true) })), Some(10));
        let gpu = |vs_peak, on_battery| GpuRun { secs: 60.0, vs_peak: Some(vs_peak), on_battery, ..Default::default() };
        assert_eq!(points(Measured::Gpu(gpu(0.6, true))), None);
        assert_eq!(points(Measured::Gpu(gpu(0.6, false))), Some(70));
    }

    #[test]
    fn gpu_is_judged_by_holding_its_speed() {
        let gpu = |vs_peak: f64| GpuRun { secs: 60.0, vs_peak: Some(vs_peak), gflops: 1500.0, ..Default::default() };
        for (r, want) in [(1.0, 100), (0.8, 100), (0.6, 70), (0.4, 40), (0.1, 10)] {
            assert_eq!(points(Measured::Gpu(gpu(r))), Some(want), "{r}");
        }
        assert_eq!(points(Measured::Gpu(GpuRun { lost: true, vs_peak: None, ..gpu(1.0) })), Some(10));
        assert_eq!(points(Measured::Gpu(GpuRun { errors: 3, ..gpu(1.0) })), Some(10));
    }

    #[test]
    fn power_classes() {
        let class = |m| score(&m).class.unwrap();
        for (p, c) in [(299, Weak), (300, Medium), (699, Medium), (700, Strong)] {
            assert_eq!(class(Measured::Cpu(CpuRun { points: p, ..cpu(Some(1.0), None, false) })), c, "{p}");
        }
        for (gb, c) in [(7, Weak), (8, Medium), (15, Medium), (16, Strong)] {
            assert_eq!(class(Measured::Ram(RamRun { secs: 1.0, tested: 1, total: gb << 30, passes: 1, errors: 0 })), c, "{gb}");
        }
        for (g, c) in [(999.0, Weak), (1000.0, Medium), (2499.0, Medium), (2500.0, Strong)] {
            assert_eq!(class(Measured::Gpu(GpuRun { gflops: g, vs_peak: Some(1.0), ..Default::default() })), c, "{g}");
        }
        for (v, c) in [(199.0, Weak), (200.0, Medium), (1499.0, Medium), (1500.0, Strong)] {
            assert_eq!(class(disk(None, |d, _| d.read_mbps = Some(v))), c, "{v}");
        }
        assert_eq!(class(disk(None, |d, _| (d.kind, d.read_mbps) = (DiskKind::Hdd, Some(210.0)))), Weak);
        assert_eq!(score(&disk(None, |d, _| d.read_mbps = None)).class, None);
    }

    #[test]
    fn average_and_words() {
        let s = |points| Score { points, ..Default::default() };
        assert_eq!(average(&[s(Some(100)), s(Some(86)), s(None), s(Some(40))]), Some(75));
        assert_eq!(average(&[s(None)]), None);
        assert_eq!([59, 60, 79, 80].map(word), [Word::Bad, Word::Watch, Word::Watch, Word::Good]);
    }
}
