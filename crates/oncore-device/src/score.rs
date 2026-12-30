//! من القياس لعلامة الحالة وأسبابها وتصنيف القوة. كل الأرقام هون تقديرية لحد ما تنضبط على أجهزة معروفة.
use crate::exam::*;
use crate::hand::*;
use crate::health::{Health, Warning};
use crate::surface::Ended;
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
    /// الخلايا الاحتياطية هي اللي نزّلت الصحة
    SpareLeft(u8),
    LifeUnknown,
    HealthUnread(Health),
    DriveWarning(Warning),
    MediaErrors(u64),
    ScanClean(u64),
    ScanErrors(u64),
    ScanSlow(u64),
    ReadSpeed(f64),
    ReadSlow { mbps: f64, normal: f64 },
    /// الصحة معروفة، والسطح ما انقرأ (المدير انرفض)
    NotScanned,
    /// كل الهارد انقرأ
    SurfaceClean(u64),
    SurfacePartial(f64),
    SurfaceErrors(u64),
    /// أكبر سرعة بفحص السرعة، ميجا بالثانية
    BenchSpeed { read: f64, write: f64 },
    /// بطّل يرد وهو عم ينقرأ
    SurfaceSilent,
    /// الفلاشات ما إلها سجل صحة
    FlashHasNoHealth,
    /// صحة الهارد بالمية
    HealthPct(u8),
    /// سطر من سجله، كم مشكلة، وكم نزّلت الصحة
    HealthLoss { id: u8, count: u64, pct: f64 },
    /// ساعات تشغيل كثيرة لهارد بيلف
    Worked(u64),
    MemoryTested { tested: u64, total: u64, passes: u32 },
    MemoryErrors(u64),
    /// نسبة من السرعة الأساسية
    Sustained(f64),
    SustainedLow(f64),
    /// نسبة من أعلى سرعة وصلها
    Steady(f64),
    SteadyLow(f64),
    /// وقع لفترة تحت نص أعلى سرعة بكثير
    Collapsed(f64),
    WrongAnswers(u64),
    DriverLost,
    RepeatOnCharger,
    /// فحص بالإيد وكله تمام
    AllGood,
    KeysDead(Vec<String>),
    /// حركات التاتش اللي ما زبطت
    Missing(Vec<Gesture>),
    TouchDead { missed: u32, cells: u32 },
    Fingers(u32),
    SpeakerSilent { left: bool, right: bool },
    SpeakerRattle,
    SoundWeak,
    SoundSilent,
    PictureMarks,
    PictureBlack,
    NotConnected,
    RouterSilent,
    Lost { lost: u32, sent: u32 },
    RouterReply(f64),
    Signal(u8),
    BluetoothFound(u32),
    BluetoothAlone,
    PortsWork(u32),
    PortsFailed(u32),
    ScreenBroken,
    DeadPixels(u32),
    Uneven,
    Burn,
    BleedSlight,
    BleedClear,
    Ghosting,
    RefreshRate(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Gesture {
    Move,
    Left,
    Right,
    Drag,
    Scroll,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Score {
    /// فاضي: انقاس بس ما بيكفي لعلامة
    pub points: Option<u8>,
    pub class: Option<Class>,
    pub reasons: Vec<Reason>,
}

/// أقل علامة لإشي فيه مشكلة مؤكدة
const BROKEN: u8 = 10;
/// أعلى علامة لإشي ما بنقدر نقول عنه «سليم»
const UNSURE: u8 = 79;
/// من أعلى سرعة. لابتوب رفيع سليم بينزل لحوالي النص بعد أول نص دقيقة
const COLLAPSE: f64 = 0.45;

/// خط مستقيم بين نقطتين، وبيوقف عند 100 وعند 10
fn line(v: f64, (low, low_points): (f64, f64), full: f64) -> u8 {
    let slope = (100.0 - low_points) / (full - low);
    (low_points + (v - low) * slope).clamp(BROKEN as f64, 100.0).round() as u8
}

fn class(v: f64, medium: f64, strong: f64) -> Option<Class> {
    Some(if v >= strong {
        Class::Strong
    } else if v >= medium {
        Class::Medium
    } else {
        Class::Weak
    })
}

pub fn score(m: &Measured) -> Score {
    match m {
        Measured::Battery(b) => battery(b),
        Measured::Disk(d) => disk(d),
        Measured::Ram(r) => ram(r),
        Measured::Cpu(c) => cpu(c),
        Measured::Gpu(g) => gpu(g),
        Measured::Screen(s) => screen(s),
        Measured::Keyboard(k) => keyboard(k),
        Measured::Touchpad(t) => touchpad(t),
        Measured::Touch(t) => {
            let mut s = found(if t.missed == 0 { vec![] } else { vec![(40, Reason::TouchDead { missed: t.missed, cells: t.cells })] });
            s.reasons.extend((t.fingers > 1).then_some(Reason::Fingers(t.fingers)));
            s
        }
        Measured::Speakers(s) => speakers(s),
        Measured::Mic(s) => found(match s {
            Sound::Clear => vec![],
            Sound::Weak => vec![(60, Reason::SoundWeak)],
            Sound::Silent => vec![(BROKEN, Reason::SoundSilent)],
        }),
        Measured::Camera(p) => found(match p {
            Picture::Clear => vec![],
            Picture::Marks => vec![(40, Reason::PictureMarks)],
            Picture::Black => vec![(BROKEN, Reason::PictureBlack)],
        }),
        Measured::Wifi(w) => wifi(w),
        Measured::Bluetooth(b) if b.found == 0 => unscored(Reason::BluetoothAlone),
        Measured::Bluetooth(b) => found(vec![(100, Reason::BluetoothFound(b.found))]),
        Measured::Ports(p) => ports(p),
    }
}

fn battery(b: &BatteryRun) -> Score {
    let mut reasons = vec![b.health_pct.map_or(Reason::CapacityUnknown, Reason::Capacity)];
    let mut cap = 100.0;
    if b.secs > 0.0 {
        reasons.push(Reason::Discharged { secs: b.secs, used_pct: b.used_pct, avg_w: b.avg_w });
    } else {
        reasons.push(Reason::NotDischarged);
    }
    if b.biggest_drop >= 3.0 {
        cap = 40.0;
        reasons.push(Reason::SuddenDrop(b.biggest_drop));
    }
    Score { points: b.health_pct.map(|h| h.clamp(0.0, cap).round() as u8), class: None, reasons }
}

fn disk(d: &DiskRun) -> Score {
    let mut reasons = vec![];
    let mut cap = 100;
    let mut limit = |points: u8, r: Reason| {
        cap = cap.min(points);
        reasons.push(r);
    };
    let mut life = None;
    match &d.health {
        Health::Ready(h) => {
            // علبة USB ما بتقول شو جوّاها، والسجل بيقول
            let spins = match d.kind {
                DiskKind::Hdd => true,
                DiskKind::Nvme | DiskKind::Sata => false,
                DiskKind::Other => h.spins(),
            };
            let percent = h.percent();
            life = Some(percent.unwrap_or(100));
            if let Some(p) = percent.filter(|p| Some(*p) != h.life_left_pct) {
                limit(100, Reason::HealthPct(p));
            }
            for (id, count, pct) in h.losses() {
                limit(100, Reason::HealthLoss { id, count, pct });
            }
            if let Some(p) = h.low_spare() {
                limit(100, Reason::SpareLeft(p));
            }
            match (h.life_left_pct, h.power_on_hours) {
                (Some(p), _) => limit(100, Reason::LifeLeft(p)),
                // الهارد اللي بيلف ما إله عمر بالكتابة، بس بيتعب مع السنين
                (None, Some(hours)) if spins && hours >= 20_000 => {
                    limit(if hours >= 40_000 { UNSURE } else { 90 }, Reason::Worked(hours));
                }
                (None, _) if spins => {}
                (None, _) => limit(UNSURE, Reason::LifeUnknown),
            }
            for w in &h.warnings {
                // قطاعات تبدّلت: الهارد صلّح حاله، بس بلّش يتعب
                limit(if matches!(w, Warning::Reallocated(_)) { 60 } else { 30 }, Reason::DriveWarning(w.clone()));
            }
            if let Some(n) = h.media_errors.filter(|n| *n > 0) {
                limit(60, Reason::MediaErrors(n));
            }
        }
        _ if d.flash => {
            // قراءة نضيفة هي كل اللي بنقدر نعرفه: عيّنات بس ما بتعطي العلامة الكاملة
            let whole = d.surface.as_ref().is_some_and(|s| s.ended == Ended::Complete);
            life = (whole || d.scan.is_some()).then_some(100);
            limit(if whole { 100 } else { 90 }, Reason::FlashHasNoHealth);
        }
        other => limit(100, Reason::HealthUnread(other.clone())),
    }
    if let Some(s) = &d.scan {
        if s.errors > 0 {
            limit(30, Reason::ScanErrors(s.errors));
            // مكان ما انقرأ بيكفي للحكم حتى بدون سجل الصحة
            life = life.or(Some(100));
        } else {
            limit(100, Reason::ScanClean(s.read_bytes));
        }
        if s.slow > 0 {
            limit(100, Reason::ScanSlow(s.slow));
        }
    } else if life.is_some() && d.surface.is_none() {
        limit(100, Reason::NotScanned);
    }
    if let Some(s) = &d.surface {
        if s.errors > 0 {
            limit(30, Reason::SurfaceErrors(s.errors));
            life = life.or(Some(100));
        }
        match s.ended {
            Ended::Silent => {
                limit(30, Reason::SurfaceSilent);
                life = life.or(Some(100));
            }
            Ended::Complete if s.errors == 0 => limit(100, Reason::SurfaceClean(s.read)),
            Ended::Complete => {}
            _ => limit(100, Reason::SurfacePartial(s.pct())),
        }
    }
    let normal = match d.kind {
        DiskKind::Nvme => Some(1500.0),
        DiskKind::Sata => Some(400.0),
        DiskKind::Hdd => Some(80.0),
        DiskKind::Other => d.flash.then_some(20.0),
    };
    if let Some(mbps) = d.read_mbps {
        match normal.filter(|n| mbps < n / 2.0) {
            Some(normal) => limit(70, Reason::ReadSlow { mbps, normal }),
            None => limit(100, Reason::ReadSpeed(mbps)),
        }
    }
    if let Some((read, write)) = d.bench.as_ref().and_then(|b| b.rows[0].read.zip(b.rows[0].write)) {
        limit(100, Reason::BenchSpeed { read: read / 1e6, write: write / 1e6 });
    }
    let class = match (d.kind, d.read_mbps) {
        (DiskKind::Hdd, _) => Some(Class::Weak),
        (_, v) => v.and_then(|v| class(v, 200.0, 1500.0)),
    };
    Score { points: life.map(|l| l.min(cap)), class, reasons }
}

fn ram(r: &RamRun) -> Score {
    if r.tested == 0 {
        return Score::default();
    }
    let mut reasons = vec![Reason::MemoryTested { tested: r.tested, total: r.total, passes: r.passes }];
    if r.errors > 0 {
        reasons.push(Reason::MemoryErrors(r.errors));
    }
    let points = Some(if r.errors > 0 { BROKEN } else { 100 });
    Score { points, class: class(r.total as f64 / (1u64 << 30) as f64, 8.0, 16.0), reasons }
}

/// على البطارية أجهزة كثيرة بتخفّف لحالها، فالنتيجة الواطية مش حكم على القطعة
fn unless_on_battery(points: Option<u8>, on_battery: bool, reasons: &mut Vec<Reason>) -> Option<u8> {
    if on_battery && points.is_some_and(|p| p < 100) {
        reasons.push(Reason::RepeatOnCharger);
        return None;
    }
    points
}

fn cpu(c: &CpuRun) -> Score {
    // بيبلّش سريع وبيهدّي، وهاد طبيعي. المصنع بيوعد بالسرعة الأساسية بس
    let (points, reason) = match (c.vs_base, c.vs_peak) {
        (Some(v), _) if v >= 0.9 => (Some(100), Some(Reason::Sustained(v))),
        (Some(v), _) => (Some(line(v, (0.5, 40.0), 0.9)), Some(Reason::SustainedLow(v))),
        (None, Some(v)) if v >= 0.6 => (Some(100), Some(Reason::Steady(v))),
        (None, Some(v)) => (Some(line(v, (0.3, 40.0), 0.6)), Some(Reason::SteadyLow(v))),
        (None, None) => (None, None),
    };
    let mut reasons: Vec<Reason> = reason.into_iter().collect();
    let mut points = points;
    if let Some(v) = c.worst.filter(|v| *v <= COLLAPSE) {
        // «انتبه» مش «خربان»: في لابتوبات رفيعة سليمة بتنزل كثير
        let cap = (40.0 + (v - 0.2) / (COLLAPSE - 0.2) * (UNSURE as f64 - 40.0)).round().max(40.0) as u8;
        points = Some(points.map_or(cap, |p| p.min(cap)));
        reasons.push(Reason::Collapsed(v));
    }
    let points = if c.errors > 0 {
        reasons.push(Reason::WrongAnswers(c.errors));
        Some(BROKEN)
    } else {
        unless_on_battery(points, c.on_battery, &mut reasons)
    };
    Score { points, class: class(c.points as f64, 300.0, 700.0), reasons }
}

fn gpu(g: &GpuRun) -> Score {
    let mut reasons = vec![];
    let points = if g.lost || g.errors > 0 {
        reasons.push(if g.lost { Reason::DriverLost } else { Reason::WrongAnswers(g.errors) });
        Some(BROKEN)
    } else {
        let points = g.vs_peak.map(|v| line(v, (0.4, 40.0), 0.8));
        reasons.extend(g.vs_peak.map(|v| if v >= 0.8 { Reason::Steady(v) } else { Reason::SteadyLow(v) }));
        unless_on_battery(points, g.on_battery, &mut reasons)
    };
    Score { points, class: class(g.gflops, 1000.0, 2500.0).filter(|_| g.gflops > 0.0), reasons }
}

/// كل عيب ومعه أعلى علامة بيسمح فيها، والأوطى بيغلب. بدون عيوب: كله تمام
fn found(faults: Vec<(u8, Reason)>) -> Score {
    let points = faults.iter().map(|f| f.0).min().unwrap_or(100);
    let reasons = if faults.is_empty() { vec![Reason::AllGood] } else { faults.into_iter().map(|f| f.1).collect() };
    Score { points: Some(points), class: None, reasons }
}

fn unscored(why: Reason) -> Score {
    Score { reasons: vec![why], ..Default::default() }
}

fn keyboard(k: &KeyboardRun) -> Score {
    if k.pressed == 0 {
        return Score::default();
    }
    let points = 60u8.saturating_sub((k.dead.len() as u8).saturating_sub(1).saturating_mul(10)).max(BROKEN);
    found(if k.dead.is_empty() { vec![] } else { vec![(points, Reason::KeysDead(k.dead.clone()))] })
}

fn touchpad(t: &TouchpadRun) -> Score {
    use Gesture::*;
    let all = [(t.moved, Move, BROKEN), (t.left, Left, 40), (t.right, Right, 40), (t.drag, Drag, 70), (t.scroll, Scroll, 70)];
    let missing: Vec<_> = all.into_iter().filter(|(works, ..)| !works).collect();
    let points = missing.iter().map(|m| m.2).min();
    found(points.map(|p| (p, Reason::Missing(missing.into_iter().map(|m| m.1).collect()))).into_iter().collect())
}

fn speakers(s: &SpeakersRun) -> Score {
    let mut faults = vec![];
    if !(s.left && s.right) {
        let points = if s.left || s.right { 40 } else { BROKEN };
        faults.push((points, Reason::SpeakerSilent { left: !s.left, right: !s.right }));
    }
    if s.rattle {
        faults.push((60, Reason::SpeakerRattle));
    }
    found(faults)
}

fn wifi(w: &WifiRun) -> Score {
    if w.sent == 0 {
        return unscored(Reason::NotConnected);
    }
    // في راوترات ما بتجاوب على هالسؤال أبداً
    if w.lost == w.sent {
        return unscored(Reason::RouterSilent);
    }
    let points = match w.lost * 100 {
        0 => 100,
        l if l <= w.sent * 10 => 70,
        _ => 40,
    };
    let mut all = vec![(points, Reason::Lost { lost: w.lost, sent: w.sent })];
    all.extend(w.avg_ms.map(|ms| (100, Reason::RouterReply(ms))));
    all.extend(w.signal_bars.map(|b| (100, Reason::Signal(b))));
    found(all)
}

fn ports(p: &PortsRun) -> Score {
    if p.worked + p.failed == 0 {
        return Score::default();
    }
    let mut all = vec![(100, Reason::PortsWork(p.worked))];
    if p.failed > 0 {
        all.push((if p.failed == 1 { 50 } else { 30 }, Reason::PortsFailed(p.failed)));
    }
    found(all)
}

fn screen(s: &ScreenRun) -> Score {
    let dead = match s.dead_pixels {
        0 => 100,
        1..=2 => 70,
        3..=5 => 50,
        _ => 30,
    };
    let mut score = found(
        [
            (s.broken, 20, Reason::ScreenBroken),
            (s.dead_pixels > 0, dead, Reason::DeadPixels(s.dead_pixels)),
            (s.uneven, 60, Reason::Uneven),
            (s.burn, 50, Reason::Burn),
            (s.bleed == Bleed::Clear, 60, Reason::BleedClear),
            (s.bleed == Bleed::Slight, 90, Reason::BleedSlight),
            (s.ghosting, 100, Reason::Ghosting),
        ]
        .into_iter()
        .filter(|(has, ..)| *has)
        .map(|(_, points, why)| (points, why))
        .collect(),
    );
    score.reasons.extend(s.hz.map(Reason::RefreshRate));
    score
}

/// معدل عادي للي أخدوا علامة بس
pub fn average(all: &[Score]) -> Option<u8> {
    let points: Vec<f64> = all.iter().filter_map(|s| s.points).map(f64::from).collect();
    (!points.is_empty()).then(|| (points.iter().sum::<f64>() / points.len() as f64).round() as u8)
}

pub fn word(points: u8) -> Word {
    match points {
        80.. => Word::Good,
        60.. => Word::Watch,
        _ => Word::Bad,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::DiskHealth;
    use crate::surface::Surface;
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
            scan: Some(Scan { read_bytes: 9 << 30, errors: 0, slow: 0, mbps: Some(2100.0) }),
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
        assert_eq!(points(disk(None, |_, _| ())), Some(79), "‏SSD ما بيعطي عمره ما بينقال عنه سليم");
        assert_eq!(points(disk(None, |d, _| (d.kind, d.read_mbps) = (DiskKind::Hdd, Some(110.0)))), Some(100));
        assert_eq!(points(disk(Some(97), |_, h| h.warnings = vec![Warning::Reliability])), Some(30));
        assert_eq!(points(disk(Some(12), |_, h| h.warnings = vec![Warning::Spare])), Some(12));
        assert_eq!(points(disk(None, |_, h| h.warnings = vec![Warning::Reallocated(8)])), Some(60));
        assert_eq!(points(disk(None, |_, h| h.warnings = vec![Warning::Pending(1)])), Some(30));
        assert_eq!(points(disk(Some(97), |_, h| h.media_errors = Some(1))), Some(60));
        assert_eq!(points(disk(Some(97), |d, _| d.scan.as_mut().unwrap().errors = 1)), Some(30));
        assert_eq!(points(disk(Some(97), |d, _| d.read_mbps = Some(700.0))), Some(70));
        assert_eq!(points(disk(Some(97), |d, _| d.read_mbps = Some(800.0))), Some(97));
        assert_eq!(points(disk(Some(97), |d, _| d.scan = None)), Some(97));
        // المدير انرفض: الصحة معروفة بدونه، والسطح ما انقرأ
        assert!(score(&disk(Some(97), |d, _| d.scan = None)).reasons.contains(&Reason::NotScanned));
        assert!(!score(&disk(Some(97), |_, _| ())).reasons.contains(&Reason::NotScanned));
    }

    #[test]
    fn spare_cells_lower_the_score_and_say_so() {
        let of = |spare| disk(Some(99), |_, h| h.spare_pct = Some(spare));
        assert_eq!(points(of(87)), Some(87));
        assert_eq!(points(of(100)), Some(99));
        assert!(score(&of(87)).reasons.contains(&Reason::SpareLeft(87)));
        assert!(!score(&of(100)).reasons.iter().any(|r| matches!(r, Reason::SpareLeft(_))));
    }

    #[test]
    fn a_full_surface_read_speaks_for_itself() {
        let with = |s: Surface, health: Option<Health>| {
            disk(Some(97), |d, _| {
                (d.scan, d.surface) = (None, Some(s));
                d.health = health.unwrap_or_default();
            })
        };
        let of = |errors, ended| Surface { total: 1000, read: 500, errors, ended, ..Default::default() };
        let clean = score(&with(of(0, Ended::Complete), None));
        assert_eq!(clean.points, Some(97));
        assert!(clean.reasons.contains(&Reason::SurfaceClean(500)) && !clean.reasons.contains(&Reason::NotScanned));
        assert_eq!(points(with(of(1, Ended::Complete), None)), Some(30));
        assert_eq!(points(with(of(0, Ended::Silent), Some(Health::Unsupported))), Some(30));
        let part = score(&with(of(0, Ended::Stopped), None));
        assert_eq!((part.points, part.reasons.contains(&Reason::SurfacePartial(50.0))), (Some(97), true));
        assert_eq!(points(with(of(0, Ended::Complete), Some(Health::Unsupported))), None, "قراءة نضيفة مش صحة");
    }

    #[test]
    fn a_stick_is_judged_by_reading_only() {
        let stick = |mbps, errors, whole: Option<Ended>| {
            disk(None, |d, _| {
                (d.kind, d.flash, d.read_mbps, d.health) = (DiskKind::Other, true, Some(mbps), Health::Unsupported);
                d.scan.as_mut().unwrap().errors = errors;
                d.surface = whole.map(|ended| Surface { total: 9, read: 9, ended, ..Default::default() });
            })
        };
        for (m, want) in [
            (stick(90.0, 0, None), 90),
            (stick(90.0, 0, Some(Ended::Complete)), 100),
            (stick(90.0, 0, Some(Ended::Stopped)), 90),
            (stick(5.0, 0, None), 70),
            (stick(90.0, 2, None), 30),
        ] {
            assert_eq!(points(m.clone()), Some(want), "{m:?}");
        }
        assert!(score(&stick(90.0, 0, None)).reasons.contains(&Reason::FlashHasNoHealth));
        let untouched = disk(None, |d, _| (d.flash, d.scan, d.read_mbps, d.health) = (true, None, None, Health::Unsupported));
        assert_eq!(points(untouched), None);
    }

    #[test]
    fn an_old_spinning_disk_is_not_like_new() {
        let old = |hours| disk(None, |d, h| (d.kind, d.read_mbps, h.power_on_hours) = (DiskKind::Hdd, Some(110.0), Some(hours)));
        for (hours, want) in [(19_999, 100), (20_000, 90), (39_999, 90), (40_000, 79)] {
            assert_eq!(points(old(hours)), Some(want), "{hours}");
        }
        assert!(score(&old(40_000)).reasons.contains(&Reason::Worked(40_000)));
        assert!(!score(&old(100)).reasons.iter().any(|r| matches!(r, Reason::Worked(_) | Reason::LifeUnknown)));
        // ‏SSD عمره بالكتابة، مش بالساعات
        assert_eq!(points(disk(Some(97), |_, h| h.power_on_hours = Some(50_000))), Some(97));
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
            // النزول لنص أعلى سرعة طبيعي بلابتوب رفيع، وما بيأثر
            assert_eq!(points(Measured::Cpu(cpu(Some(base), Some(0.5), false))), Some(want), "{base}");
        }
        assert_eq!(points(Measured::Cpu(cpu(None, Some(0.6), false))), Some(100));
        assert_eq!(points(Measured::Cpu(cpu(None, Some(0.3), false))), Some(40));
        assert_eq!(points(Measured::Cpu(cpu(None, None, false))), None);
        assert_eq!(points(Measured::Cpu(CpuRun { errors: 1, ..cpu(Some(1.2), None, false) })), Some(10));
    }

    #[test]
    fn a_collapse_under_load_is_seen_even_at_base_speed() {
        // ‏HP Victus على الشاحن: العدّاد 89% من الأساسية، والشغل نزل لـ 29% من أعلى سرعة
        let run = |worst| CpuRun { worst: Some(worst), ..cpu(Some(0.95), Some(0.9), false) };
        for (worst, want) in [(0.5, 100), (0.45, 79), (0.29, 54), (0.2, 40), (0.05, 40)] {
            assert_eq!(points(Measured::Cpu(run(worst))), Some(want), "{worst}");
        }
        assert!(score(&Measured::Cpu(run(0.29))).reasons.contains(&Reason::Collapsed(0.29)));
        assert_eq!(points(Measured::Cpu(CpuRun { on_battery: true, ..run(0.29) })), None);
        // سرعة أساسية أوطى بتضل هي الحكم
        assert_eq!(points(Measured::Cpu(CpuRun { vs_base: Some(0.3), ..run(0.4) })), Some(10));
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

    #[test]
    fn a_card_that_did_not_run_has_no_class() {
        assert_eq!(score(&Measured::Gpu(GpuRun::default())), Score::default());
    }

    #[test]
    fn keyboard_touchpad_and_touch() {
        let keyboard = |n: usize| Measured::Keyboard(KeyboardRun { pressed: 70, dead: vec!["A".into(); n] });
        for (dead, want) in [(0, 100), (1, 60), (2, 50), (5, 20), (9, 10)] {
            assert_eq!(points(keyboard(dead)), Some(want), "{dead}");
        }
        assert_eq!(points(Measured::Keyboard(KeyboardRun::default())), None, "ما كبس إشي");

        let all = TouchpadRun { moved: true, left: true, right: true, drag: true, scroll: true };
        for (run, want) in [
            (all.clone(), 100),
            (TouchpadRun { scroll: false, ..all.clone() }, 70),
            (TouchpadRun { drag: false, ..all.clone() }, 70),
            (TouchpadRun { right: false, ..all.clone() }, 40),
            (TouchpadRun { left: false, scroll: false, ..all.clone() }, 40),
            (TouchpadRun { moved: false, ..all }, 10),
        ] {
            assert_eq!(points(Measured::Touchpad(run.clone())), Some(want), "{run:?}");
        }
        let touch = |missed| Measured::Touch(TouchRun { cells: 96, missed, fingers: 2 });
        assert_eq!((points(touch(0)), points(touch(1))), (Some(100), Some(40)));
    }

    #[test]
    fn sound_and_camera() {
        let speakers = |left, right, rattle| points(Measured::Speakers(SpeakersRun { left, right, rattle }));
        assert_eq!(speakers(true, true, false), Some(100));
        assert_eq!(speakers(true, true, true), Some(60));
        assert_eq!(speakers(false, true, true), Some(40));
        assert_eq!(speakers(false, false, false), Some(10));
        assert_eq!([Sound::Clear, Sound::Weak, Sound::Silent].map(|s| points(Measured::Mic(s))), [Some(100), Some(60), Some(10)]);
        assert_eq!(
            [Picture::Clear, Picture::Marks, Picture::Black].map(|p| points(Measured::Camera(p))),
            [Some(100), Some(40), Some(10)]
        );
    }

    #[test]
    fn radios_and_ports() {
        let wifi = |sent, lost| score(&Measured::Wifi(WifiRun { sent, lost, avg_ms: Some(3.0), signal_bars: Some(4) }));
        for (lost, want) in [(0, 100), (1, 70), (4, 70), (5, 40), (39, 40)] {
            assert_eq!(wifi(40, lost).points, Some(want), "{lost}");
        }
        assert_eq!((wifi(0, 0).points, wifi(0, 0).reasons), (None, vec![Reason::NotConnected]));
        // راوتر ما بيجاوب على هالسؤال: مش عيب بالكرت
        assert_eq!((wifi(40, 40).points, wifi(40, 40).reasons), (None, vec![Reason::RouterSilent]));
        let bluetooth = |found| points(Measured::Bluetooth(BluetoothRun { found }));
        assert_eq!((bluetooth(1), bluetooth(0)), (Some(100), None));
        let ports = |worked, failed| points(Measured::Ports(PortsRun { worked, failed }));
        assert_eq!([ports(3, 0), ports(2, 1), ports(1, 2), ports(0, 0)], [Some(100), Some(50), Some(30), None]);
    }

    #[test]
    fn the_worst_screen_fault_wins() {
        let clean = ScreenRun::default;
        for (run, want) in [
            (clean(), 100),
            (ScreenRun { dead_pixels: 1, ..clean() }, 70),
            (ScreenRun { dead_pixels: 3, ..clean() }, 50),
            (ScreenRun { dead_pixels: 6, ..clean() }, 30),
            (ScreenRun { broken: true, ..clean() }, 20),
            (ScreenRun { uneven: true, ..clean() }, 60),
            (ScreenRun { burn: true, ..clean() }, 50),
            (ScreenRun { bleed: Bleed::Slight, ..clean() }, 90),
            (ScreenRun { bleed: Bleed::Clear, ..clean() }, 60),
            (ScreenRun { ghosting: true, ..clean() }, 100),
            (ScreenRun { dead_pixels: 1, broken: true, ..clean() }, 20),
        ] {
            assert_eq!(points(Measured::Screen(run.clone())), Some(want), "{run:?}");
        }
    }
}
