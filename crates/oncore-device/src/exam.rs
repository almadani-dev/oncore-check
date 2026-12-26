//! الفحص التلقائي: شو بينقاس لكل قطعة، وكم حصتها من الوقت.
use crate::{health::Health, model::Disk};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PartId {
    Cpu,
    Ram,
    /// رقم الهارد عند ويندوز
    Disk(u32),
    Battery,
    Gpu(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CpuRun {
    pub secs: f64,
    /// أجوبة حساب غلط
    pub errors: u64,
    /// سرعته بآخر ثلث، من سرعته الأساسية (1.0 = نفسها)
    pub vs_base: Option<f64>,
    /// ومن أعلى سرعة وصلها
    pub vs_peak: Option<f64>,
    pub points: u32,
    pub on_battery: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RamRun {
    pub secs: f64,
    pub tested: u64,
    pub total: u64,
    pub passes: u32,
    pub errors: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiskKind {
    Nvme,
    Sata,
    Hdd,
    #[default]
    Other,
}

/// قراءة عيّنات من كل الهارد
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scan {
    pub read_bytes: u64,
    /// أماكن ما انقرأت
    pub errors: u64,
    /// أماكن أخدت أكثر من نص ثانية
    pub slow: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskRun {
    pub health: Health,
    pub kind: DiskKind,
    pub read_mbps: Option<f64>,
    pub scan: Option<Scan>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuRun {
    pub secs: f64,
    pub errors: u64,
    /// التعريف وقع أو الكرت اختفى
    pub lost: bool,
    pub vs_peak: Option<f64>,
    /// مليار عملية FP32 بالثانية
    pub gflops: f64,
    pub on_battery: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatteryRun {
    pub health_pct: Option<f64>,
    /// صفر يعني ما انجرّب التفريغ
    pub secs: f64,
    pub used_pct: f64,
    /// أكبر نزول بالنسبة خلال 10 ثواني
    pub biggest_drop: f64,
    pub avg_w: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    Cpu(CpuRun),
    Ram(RamRun),
    Disk(DiskRun),
    Gpu(GpuRun),
    Battery(BatteryRun),
}

impl DiskKind {
    /// ‏RAID وeMMC: ما بنعرف شو الطبيعي إلهم، فما بنحكم على سرعتهم
    pub fn of(d: &Disk) -> Self {
        match (d.bus_type.as_deref(), d.media_type.as_deref()) {
            (_, Some("HDD")) => Self::Hdd,
            (Some("NVMe"), _) => Self::Nvme,
            (Some("SATA" | "ATA"), Some("SSD")) => Self::Sata,
            _ => Self::Other,
        }
    }
}

/// متوسط آخر ثلث: بعد ما القطعة تسخن وتستقر
pub fn last_third(v: &[f64]) -> Option<f64> {
    let end = &v[v.len() - v.len().div_ceil(3)..];
    (!end.is_empty()).then(|| mean(end))
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// آخر ثلث من أعلى 3 ثواني ورا بعض. ثانية وحدة ممكن تكون صدفة
pub fn steady(rates: &[f64]) -> Option<f64> {
    let best = rates.windows(3).map(mean).fold(0.0, f64::max);
    last_third(rates).filter(|_| rates.len() >= 6 && best > 0.0).map(|end| end / best)
}

/// أكبر نزول خلال `window` قراءة ورا بعض
pub fn biggest_drop(levels: &[f64], window: usize) -> f64 {
    let after = |i: usize| levels[i..].iter().take(window).copied().fold(f64::INFINITY, f64::min);
    levels.iter().enumerate().map(|(i, v)| v - after(i)).fold(0.0, f64::max)
}

/// القطع بترتيب الفحص ومدة كل وحدة. البطارية آخر إشي لأنها بدها فصل الشاحن
pub fn plan(minutes: u32, parts: &[PartId]) -> Vec<(PartId, Duration)> {
    let gpus = parts.iter().filter(|p| matches!(p, PartId::Gpu(_))).count().max(1) as u32;
    let disks = parts.iter().filter(|p| matches!(p, PartId::Disk(_))).count().max(1) as u32;
    // الترتيب والحصة من 100، والكروت والهاردات بتتقاسم حصتها
    let share = |p: &PartId| match p {
        PartId::Disk(_) => (0, 15, disks),
        PartId::Ram => (1, 30, 1),
        PartId::Cpu => (2, 25, 1),
        PartId::Gpu(_) => (3, 20, gpus),
        PartId::Battery => (4, 10, 1),
    };
    let mut parts = parts.to_vec();
    parts.sort_by_key(|p| share(p).0);
    parts
        .into_iter()
        .map(|p| {
            let (_, percent, among) = share(&p);
            (p, Duration::from_secs((minutes * 60 * percent / 100 / among) as u64))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Disk as Row;
    use PartId::*;

    fn secs(minutes: u32, parts: &[PartId]) -> Vec<(PartId, u64)> {
        plan(minutes, parts).into_iter().map(|(p, d)| (p, d.as_secs())).collect()
    }

    #[test]
    fn ten_minutes_are_split_in_order() {
        let gpu = |n: &str| Gpu(n.into());
        assert_eq!(
            secs(10, &[Cpu, Ram, Disk(0), Battery, gpu("a"), gpu("b")]),
            [(Disk(0), 90), (Ram, 180), (Cpu, 150), (gpu("a"), 60), (gpu("b"), 60), (Battery, 60)]
        );
        assert_eq!(secs(20, &[Disk(0), Disk(1)]), [(Disk(0), 90), (Disk(1), 90)]);
    }

    #[test]
    fn one_part_keeps_its_share() {
        assert_eq!(secs(5, &[Cpu]), [(Cpu, 75)]);
        assert_eq!(secs(5, &[Cpu, Ram]), [(Ram, 90), (Cpu, 75)]);
        assert_eq!(secs(5, &[]), []);
    }

    #[test]
    fn end_of_the_run_against_its_best() {
        assert_eq!(last_third(&[9.0, 9.0, 9.0, 9.0, 3.0, 5.0]), Some(4.0));
        assert_eq!(last_third(&[]), None);
        // نزل للنص بعد ما سخن
        assert_eq!(steady(&[10.0, 10.0, 10.0, 8.0, 6.0, 6.0, 5.0, 5.0, 5.0]), Some(0.5));
        // قفزة ثانية وحدة ما بتنحسب أعلى سرعة
        let v = steady(&[10.0, 40.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0]).unwrap();
        assert!((0.49..0.51).contains(&v), "{v}");
        assert_eq!(steady(&[10.0; 5]), None, "أقصر من إنه ينحكم عليه");
        assert_eq!(steady(&[0.0; 9]), None);
    }

    #[test]
    fn battery_drop_inside_a_window() {
        assert_eq!(biggest_drop(&[80.0, 80.0, 79.0, 79.0, 78.0], 2), 1.0);
        assert_eq!(biggest_drop(&[80.0, 79.0, 78.0, 77.0], 10), 3.0);
        assert_eq!(biggest_drop(&[50.0, 41.0, 41.0, 60.0], 2), 9.0);
        assert_eq!(biggest_drop(&[50.0, 51.0], 10), 0.0);
        assert_eq!(biggest_drop(&[], 10), 0.0);
    }

    #[test]
    fn disk_kinds() {
        let kind = |bus: &str, media: &str| {
            DiskKind::of(&Row { bus_type: Some(bus.into()), media_type: Some(media.into()), ..Default::default() })
        };
        assert_eq!(kind("NVMe", "SSD"), DiskKind::Nvme);
        assert_eq!(kind("SATA", "SSD"), DiskKind::Sata);
        assert_eq!(kind("SATA", "HDD"), DiskKind::Hdd);
        assert_eq!(kind("RAID", "SSD"), DiskKind::Other, "ممكن يكون NVMe ورا RAID");
        assert_eq!(kind("MMC", "SSD"), DiskKind::Other);
        assert_eq!(DiskKind::of(&Row::default()), DiskKind::Other);
    }
}
