//! فحص سرعة الهارد: نفس فحوصات CrystalDiskMark الأساسية، ومتى ما بيصير نبلّش.
use crate::{
    exam::{DiskRun, Progress},
    health::{Health, Warning},
    model::Disk,
    surface::Ended,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// كم لفّة لكل فحص. بناخد الأحسن، مثل CrystalDiskMark
pub const ROUNDS: u32 = 3;
pub const ROUND: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub block: u32,
    /// كم طلب مع بعض
    pub queue: u32,
    pub random: bool,
}

pub const SHAPES: [Shape; 4] = [
    Shape { block: 1 << 20, queue: 8, random: false },
    Shape { block: 1 << 20, queue: 1, random: false },
    Shape { block: 4 << 10, queue: 32, random: true },
    Shape { block: 4 << 10, queue: 1, random: true },
];

impl Shape {
    /// نفس الأسماء اللي بيعرفها الناس من CrystalDiskMark
    pub fn name(&self) -> String {
        let (kind, size) = if self.random { ("RND", format!("{}K", self.block >> 10)) } else { ("SEQ", format!("{}M", self.block >> 20)) };
        format!("{kind}{size} Q{}T1", self.queue)
    }
}

/// بايت بالثانية. فاضي: لسا ما انقاس
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub read: Option<f64>,
    pub write: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bench {
    /// حجم الملف المؤقت
    pub size: u64,
    /// ‏"C:"
    pub volume: String,
    /// بنفس ترتيب `SHAPES`
    pub rows: [Row; SHAPES.len()],
}

impl Bench {
    pub fn complete(&self) -> bool {
        self.rows.iter().all(|r| r.read.is_some() && r.write.is_some())
    }
}

/// ليش ما بلّشنا
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Refusal {
    /// الهارد بيحذّر من حاله: الكتابة ممكن تكون آخر إشي بيعمله
    Failing,
    NoRoom,
    /// صحته لسا ما انقرأت: ما منعرف إذا بيتحمّل
    HealthUnread,
    /// ما إله حرف، أو مقفول
    NoVolume,
}

/// بيكتب ملف مؤقت، فالشروط هون مش بالواجهة: مكان ضعف حجمه، وهارد منعرف إنه مش عم يموت.
/// `before` آخر فحص إله: للفلاشة هو الدليل الوحيد
pub fn allowed(d: &Disk, before: Option<&DiskRun>, free: Option<u64>, size: u64) -> Result<(), Refusal> {
    let unread = |r: &DiskRun| r.scan.as_ref().is_some_and(|s| s.errors > 0) || r.surface.as_ref().is_some_and(|s| s.errors > 0 || s.ended == Ended::Silent);
    if before.is_some_and(unread) {
        return Err(Refusal::Failing);
    }
    if matches!(d.health, Health::NeedsAdmin | Health::Unread | Health::Failed(_)) {
        return Err(Refusal::HealthUnread);
    }
    if let Health::Ready(h) = &d.health {
        let dying = h.warnings.iter().any(|w| !matches!(w, Warning::Reallocated(_) | Warning::Temperature | Warning::Backup));
        if dying || h.percent().is_some_and(|p| p < 50) {
            return Err(Refusal::Failing);
        }
    }
    if matches!(d.health_status.as_deref(), Some("Unhealthy")) {
        return Err(Refusal::Failing);
    }
    match free {
        None => Err(Refusal::NoVolume),
        Some(f) if f < size.saturating_mul(2) => Err(Refusal::NoRoom),
        Some(_) => Ok(()),
    }
}

/// `done` كم لفّة خلصت من القراءة والكتابة. تعبئة الملف قبلهم محسوبة لفّتين
pub fn progress(done: u32) -> Progress {
    let total = FILL + SHAPES.len() as u32 * 2 * ROUNDS;
    let left = total.saturating_sub(done);
    Progress { pct: (total - left) as f64 * 100.0 / total as f64, left_s: left * ROUND.as_secs() as u32 }
}

pub const FILL: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{exam::Scan, health::DiskHealth, surface::Surface};

    const GB: u64 = 1 << 30;

    fn disk(health: Health) -> Disk {
        Disk { health, ..Default::default() }
    }

    fn warned(w: Warning) -> Disk {
        disk(Health::Ready(DiskHealth { life_left_pct: Some(90), warnings: vec![w], ..Default::default() }))
    }

    #[test]
    fn names_people_know() {
        assert_eq!(SHAPES.map(|s| s.name()), ["SEQ1M Q8T1", "SEQ1M Q1T1", "RND4K Q32T1", "RND4K Q1T1"]);
    }

    #[test]
    fn a_dying_drive_is_never_written_to() {
        for w in [Warning::Predicted, Warning::ReadOnly, Warning::Reliability, Warning::Spare, Warning::Pending(1)] {
            assert_eq!(allowed(&warned(w.clone()), None, Some(100 * GB), GB), Err(Refusal::Failing), "{w:?}");
        }
        assert_eq!(allowed(&warned(Warning::Reallocated(3)), None, Some(100 * GB), GB), Ok(()));
        let worn = disk(Health::Ready(DiskHealth { life_left_pct: Some(12), ..Default::default() }));
        assert_eq!(allowed(&worn, None, Some(100 * GB), GB), Err(Refusal::Failing));
        let windows = Disk { health_status: Some("Unhealthy".into()), health: Health::Unsupported, ..Default::default() };
        assert_eq!(allowed(&windows, None, Some(100 * GB), GB), Err(Refusal::Failing));
    }

    #[test]
    fn unknown_health_is_not_good_health() {
        for h in [Health::NeedsAdmin, Health::Unread, Health::Failed("x".into())] {
            assert_eq!(allowed(&disk(h.clone()), None, Some(100 * GB), GB), Err(Refusal::HealthUnread), "{h:?}");
        }
        // فلاشة ما إلها سجل: آخر قراءة إلها هي الدليل
        let stick = disk(Health::Unsupported);
        let bad = DiskRun { scan: Some(Scan { errors: 1, ..Default::default() }), ..Default::default() };
        let silent = DiskRun { surface: Some(Surface { ended: Ended::Silent, ..Default::default() }), ..Default::default() };
        for r in [bad, silent] {
            assert_eq!(allowed(&stick, Some(&r), Some(100 * GB), GB), Err(Refusal::Failing));
        }
        assert_eq!(allowed(&stick, Some(&DiskRun::default()), Some(100 * GB), GB), Ok(()));
    }

    #[test]
    fn room_for_twice_the_file() {
        let d = disk(Health::Unsupported);
        assert_eq!(allowed(&d, None, Some(2 * GB), GB), Ok(()));
        assert_eq!(allowed(&d, None, Some(2 * GB - 1), GB), Err(Refusal::NoRoom));
        assert_eq!(allowed(&d, None, None, GB), Err(Refusal::NoVolume));
    }

    #[test]
    fn progress_covers_every_round() {
        assert_eq!((progress(0).pct, progress(26).pct, progress(26).left_s), (0.0, 100.0, 0));
        assert_eq!(progress(13).pct, 50.0);
        assert_eq!(progress(99).pct, 100.0);
    }
}
