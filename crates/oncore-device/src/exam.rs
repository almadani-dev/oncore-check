//! الفحص التلقائي: شو بينقاس لكل قطعة، وكم حصتها من الوقت.
use crate::health::Health;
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
}
