//! الفحص التلقائي: شو بينقاس لكل قطعة، وكم حصتها من الوقت.
use crate::{
    bench::{Bench, Refusal},
    hand::*,
    health::{Health, Warning},
    model::{Disk, Snapshot},
    score::Score,
    surface::Surface,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PartId {
    Cpu,
    Ram,
    /// رقم الهارد عند ويندوز
    Disk(u32),
    /// هارد خارجي أو فلاشة، بنفس الترقيم. إله علامة لحاله
    Drive(u32),
    Battery,
    Gpu(String),
    /// شاشة اللابتوب نفسه
    Panel,
    /// شاشة خارجية، بموديلها
    Monitor(String),
    Keyboard,
    Touchpad,
    /// اللمس على الشاشة
    Touch,
    Speakers,
    Mic,
    Camera,
    Wifi,
    Bluetooth,
    Ports,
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
    /// أوطى 10 ثواني، من أعلى سرعة وصلها. عدّاد ويندوز فوق ما بيشوف كل هبوط
    pub worst: Option<f64>,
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
    /// سرعة القراءة ورا بعض
    pub mbps: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskRun {
    pub health: Health,
    pub kind: DiskKind,
    pub read_mbps: Option<f64>,
    pub scan: Option<Scan>,
    /// فحص السطح كله، إذا انطلب
    pub surface: Option<Surface>,
    /// فحص السرعة، إذا انطلب. ما بيأثر على العلامة
    pub bench: Option<Bench>,
    /// ما إلها سجل صحة، فعلامتها من القراءة
    pub flash: bool,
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

// كم نتيجة بس لكل جهاز، فالحجم مش مهم
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    Cpu(CpuRun),
    Ram(RamRun),
    Disk(DiskRun),
    Gpu(GpuRun),
    Battery(BatteryRun),
    Screen(ScreenRun),
    Keyboard(KeyboardRun),
    Touchpad(TouchpadRun),
    Touch(TouchRun),
    Speakers(SpeakersRun),
    Mic(Sound),
    Camera(Picture),
    Wifi(WifiRun),
    Bluetooth(BluetoothRun),
    Ports(PortsRun),
}

impl PartId {
    /// رقم الهارد عند ويندوز، داخلي أو خارجي
    pub fn disk(&self) -> Option<u32> {
        match self {
            Self::Disk(i) | Self::Drive(i) => Some(*i),
            _ => None,
        }
    }

    /// إله علامة وتقرير لحاله، وما بيدخل بمعدل الجهاز
    pub fn outside(&self) -> bool {
        matches!(self, Self::Monitor(_) | Self::Drive(_))
    }
}

impl Disk {
    /// صحة جديدة، ومعها شو ويندوز بيعرف عن نوعه إذا الهارد ما قال
    pub fn set_health(&mut self, mut health: Health) {
        if let Health::Ready(h) = &mut health {
            h.spinning = h.spinning.or(match DiskKind::of(self) {
                DiskKind::Hdd => Some(true),
                DiskKind::Nvme | DiskKind::Sata => Some(false),
                DiskKind::Other => None,
            });
        }
        self.health = health;
    }

    /// كم ثانية بتاخد قراءته كله: من سرعته المقاسة، وبدونها من الطبيعي لنوعه
    pub fn reading_secs(&self, run: Option<&DiskRun>) -> Option<u64> {
        let measured = run.and_then(|r| r.surface.as_ref().and_then(Surface::mbps).or(r.read_mbps)).filter(|v| *v > 0.0);
        let mbps = measured.unwrap_or(match DiskKind::of(self) {
            DiskKind::Nvme => 1800.0,
            DiskKind::Sata => 450.0,
            _ if self.flash => 40.0,
            _ => 110.0,
        });
        Some((self.size? as f64 / mbps / 1e6) as u64)
    }

    pub fn part(&self) -> Option<PartId> {
        self.index.map(if self.external { PartId::Drive } else { PartId::Disk })
    }
}

impl DiskRun {
    /// `measured` سرعة هارد ويندوز المقاسة من قبل. لغيره بناخد سرعة القراءة ورا بعض
    pub fn of(d: &Disk, mut health: Health, measured: Option<f64>, scan: Option<Scan>) -> Self {
        if let Health::Ready(h) = &mut health {
            // ويندوز بيحذّر منه، والسجل ما بيقول ليش
            if h.warnings.is_empty() && matches!(d.health_status.as_deref(), Some("Warning" | "Unhealthy")) {
                h.warnings.push(Warning::Predicted);
            }
        }
        Self { health, kind: DiskKind::of(d), read_mbps: measured.or(scan.as_ref().and_then(|s| s.mbps)), scan, surface: None, bench: None, flash: d.flash }
    }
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

/// أعلى 3 ثواني ورا بعض. ثانية وحدة ممكن تكون صدفة
fn best(rates: &[f64]) -> Option<f64> {
    let best = rates.windows(3).map(mean).fold(0.0, f64::max);
    (rates.len() >= 6 && best > 0.0).then_some(best)
}

/// آخر ثلث من أعلى سرعة
pub fn steady(rates: &[f64]) -> Option<f64> {
    Some(last_third(rates)? / best(rates)?)
}

/// أوطى 10 ثواني ورا بعض من أعلى سرعة، وين ما كانوا: في لابتوبات بتوقع وبترجع
pub fn worst(rates: &[f64]) -> Option<f64> {
    let best = best(rates)?;
    let low = rates.windows((rates.len() / 3).clamp(3, 10)).map(mean).fold(f64::INFINITY, f64::min);
    Some(low / best)
}

/// أكبر نزول خلال `window` قراءة ورا بعض
pub fn biggest_drop(levels: &[f64], window: usize) -> f64 {
    let after = |i: usize| levels[i..].iter().take(window).copied().fold(f64::INFINITY, f64::min);
    levels.iter().enumerate().map(|(i, v)| v - after(i)).fold(0.0, f64::max)
}

/// شو لازم المستخدم يعمل قبل ما نكمّل
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Prompt {
    PlugIn,
    Unplug,
}

/// ليش الفحص وقف لحاله
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    LowBattery,
    /// ويندوز سأل عن المدير والجواب كان لأ
    NeedsAdmin,
    /// الهارد انفصل وهو عم ينفحص
    DiskGone,
    /// فحص السرعة ما بلّش
    BenchRefused(Refusal),
    BenchFailed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Running {
    /// الهاردات بتنفحص مع بعض، والباقي وحدة وحدة
    pub parts: Vec<PartId>,
    pub prompt: Option<Prompt>,
    /// شغلة على هارد واحد انطلبت لحالها، مش الفحص التلقائي
    #[serde(default)]
    pub job: Option<Job>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Job {
    Surface,
    Bench,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    /// ‏"2026-12-25 21:40"
    pub at: String,
    pub measured: Measured,
    pub score: Score,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exam {
    pub running: Option<Running>,
    pub notice: Option<Notice>,
    pub results: Vec<(PartId, Outcome)>,
}

impl DiskRun {
    /// فحص جديد ما بيمسح اللي انطلب لحاله من قبل
    pub fn keep(&mut self, old: &Measured) {
        if let Measured::Disk(old) = old {
            self.surface = self.surface.take().or(old.surface.clone());
            self.bench = self.bench.take().or(old.bench.clone());
        }
    }
}

impl Exam {
    pub fn result(&self, part: &PartId) -> Option<&Outcome> {
        self.results.iter().find(|(p, _)| p == part).map(|(_, o)| o)
    }

    /// الهارد اللي انفصل بتروح نتيجته: ويندوز بيعطي رقمه للي بعده
    pub fn keep_drives(&mut self, old: &[Disk], now: &[Disk]) {
        self.results.retain(|(p, _)| !matches!(p, PartId::Drive(_)) || same_drive(p, old, now));
    }

    /// نتيجة جديدة بدل القديمة لنفس القطعة
    pub fn record(&mut self, part: PartId, outcome: Outcome) {
        self.results.retain(|(p, _)| *p != part);
        self.results.push((part, outcome));
    }
}

/// نفس القطعة لسا مشبوكة بنفس الرقم؟
pub fn same_drive(part: &PartId, old: &[Disk], now: &[Disk]) -> bool {
    let key = |all: &[Disk]| all.iter().find(|d| d.part().as_ref() == Some(part)).map(|d| d.key.clone());
    key(now).is_some_and(|k| key(old) == Some(k))
}

/// التقدّم بكل الفحص
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub pct: f64,
    pub left_s: u32,
}

impl Progress {
    /// `done` الخطوات اللي خلصت، و`now` كم مضى من الخطوة الحالية
    pub fn new(total: Duration, done: Duration, now: Duration, step: Duration) -> Self {
        let gone = (done + now.min(step)).min(total);
        let pct = if total.is_zero() { 100.0 } else { gone.as_secs_f64() * 100.0 / total.as_secs_f64() };
        Self { pct, left_s: (total - gone).as_secs() as u32 }
    }
}

/// شو بينفحص بهالجهاز
pub fn parts(s: &Snapshot) -> Vec<PartId> {
    let cpu = s.cpu.ready().filter(|c| !c.is_empty()).map(|_| PartId::Cpu);
    let ram = s.ram.ready().map(|_| PartId::Ram);
    let disks = s.disks.ready().into_iter().flat_map(|d| &d.disks);
    let gpus = s.gpus.ready().into_iter().flatten().filter_map(|g| g.name.clone());
    let battery = s.battery.ready().and_then(|b| b.as_ref()).map(|_| PartId::Battery);
    cpu.into_iter()
        .chain(ram)
        .chain(disks.filter(|d| !d.external).filter_map(Disk::part))
        .chain(gpus.map(PartId::Gpu))
        .chain(battery)
        .collect()
}

pub fn prompt(step: &[PartId], first: bool, online: Option<bool>) -> Option<Prompt> {
    match online? {
        true => step.contains(&PartId::Battery).then_some(Prompt::Unplug),
        false => (first && !step.contains(&PartId::Battery)).then_some(Prompt::PlugIn),
    }
}

/// بطارية قربت تخلص بدون شاحن: الفحص ممكن يطفي الجهاز
pub fn too_low(online: Option<bool>, pct: Option<f64>) -> bool {
    online == Some(false) && pct.is_some_and(|p| p < 15.0)
}

/// خطوات الفحص بالترتيب ومدة كل وحدة. البطارية آخر إشي لأنها بدها فصل الشاحن
pub fn plan(minutes: u32, parts: &[PartId]) -> Vec<(Vec<PartId>, Duration)> {
    let some = |f: fn(&PartId) -> bool| parts.iter().filter(|p| f(p)).cloned().collect::<Vec<_>>();
    let gpus = some(|p| matches!(p, PartId::Gpu(_)));
    let each_gpu = 20.0 / gpus.len().max(1) as f64;
    [
        (some(|p| p.disk().is_some()), 15.0),
        (some(|p| *p == PartId::Ram), 30.0),
        (some(|p| *p == PartId::Cpu), 25.0),
    ]
    .into_iter()
    .chain(gpus.into_iter().map(|g| (vec![g], each_gpu)))
    .chain([(some(|p| *p == PartId::Battery), 10.0)])
    .filter(|(step, _)| !step.is_empty())
    .map(|(step, share)| (step, Duration::from_secs_f64(minutes as f64 * 60.0 * share / 100.0)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Disk as Row;
    use PartId::*;

    #[test]
    fn the_worst_stretch_counts_wherever_it_is() {
        let run = |a: f64, n, b: f64, m, c: f64, k| [vec![a; n], vec![b; m], vec![c; k]].concat();
        // نفس اللابتوب مرتين: مرة وقع بالآخر، ومرة بالأول ورجع
        for v in [run(59.0, 15, 17.0, 45, 17.0, 0), run(17.0, 15, 59.0, 40, 59.0, 5)] {
            assert_eq!(worst(&v).map(|w| (w * 100.0).round()), Some(29.0));
        }
        // ثانية وحدة مشغولة مش هبوط
        assert!(worst(&run(50.0, 20, 5.0, 1, 50.0, 39)).unwrap() > 0.9);
        assert_eq!(worst(&[50.0; 60]), Some(1.0));
        assert_eq!((worst(&[50.0; 5]), worst(&[0.0; 30])), (None, None));
    }

    fn secs(minutes: u32, parts: &[PartId]) -> Vec<(Vec<PartId>, u64)> {
        plan(minutes, parts).into_iter().map(|(p, d)| (p, d.as_secs())).collect()
    }

    #[test]
    fn ten_minutes_are_split_in_order() {
        let gpu = |n: &str| Gpu(n.into());
        assert_eq!(
            secs(10, &[Cpu, Ram, Disk(0), Battery, gpu("a"), Disk(1), gpu("b")]),
            [
                (vec![Disk(0), Disk(1)], 90),
                (vec![Ram], 180),
                (vec![Cpu], 150),
                (vec![gpu("a")], 60),
                (vec![gpu("b")], 60),
                (vec![Battery], 60)
            ]
        );
    }

    #[test]
    fn one_part_keeps_its_share() {
        assert_eq!(secs(5, &[Cpu]), [(vec![Cpu], 75)]);
        assert_eq!(secs(5, &[Cpu, Ram]), [(vec![Ram], 90), (vec![Cpu], 75)]);
        assert_eq!(secs(5, &[]), []);
    }

    #[test]
    fn charger_questions() {
        use Prompt::*;
        let (on, off) = (Some(true), Some(false));
        assert_eq!(prompt(&[Disk(0)], true, off), Some(PlugIn));
        assert_eq!(prompt(&[Disk(0)], true, on), None);
        assert_eq!(prompt(&[Cpu], false, off), None, "جاوب مرة إنه بدّه يكمّل بدونه");
        assert_eq!(prompt(&[Battery], false, on), Some(Unplug));
        assert_eq!(prompt(&[Battery], true, on), Some(Unplug));
        assert_eq!(prompt(&[Battery], true, off), None);
        assert_eq!(prompt(&[Cpu], true, None), None, "كمبيوتر بدون بطارية");
    }

    #[test]
    fn nearly_empty_battery_stops_the_exam() {
        assert!(too_low(Some(false), Some(14.0)));
        assert!(!too_low(Some(false), Some(15.0)));
        assert!(!too_low(Some(true), Some(3.0)));
        assert!(!too_low(None, None));
        assert!(!too_low(Some(false), None));
    }

    #[test]
    fn new_result_replaces_the_old_one() {
        let outcome = |at: &str| Outcome { at: at.into(), measured: Measured::Ram(RamRun::default()), score: Score::default() };
        let mut e = Exam::default();
        e.record(Ram, outcome("1"));
        e.record(Cpu, outcome("2"));
        e.record(Ram, outcome("3"));
        assert_eq!(e.results.len(), 2);
        assert_eq!(e.result(&Ram).unwrap().at, "3");
        assert_eq!(e.result(&Battery), None);
    }

    #[test]
    fn parts_come_from_the_machine() {
        let text = include_str!("../../../fixtures/hp-victus.json");
        let mut s = Snapshot::from(serde_json::from_str::<crate::model::Device>(text).unwrap());
        let gpus: Vec<_> = s.gpus.ready().unwrap().iter().map(|g| Gpu(g.name.clone().unwrap())).collect();
        assert_eq!(gpus.len(), 2);
        assert_eq!(parts(&s), [vec![Cpu, Ram, Disk(0)], gpus.clone(), vec![Battery]].concat());

        s.battery = crate::model::Section::Ready(None);
        assert_eq!(parts(&s), [vec![Cpu, Ram, Disk(0)], gpus].concat());
        assert_eq!(parts(&Snapshot::default()), []);
    }

    #[test]
    fn windows_warning_counts_even_when_the_drive_is_silent() {
        use crate::health::DiskHealth;
        let run = |windows: &str, warnings: Vec<Warning>| {
            let d = Row { bus_type: Some("NVMe".into()), health_status: Some(windows.into()), ..Default::default() };
            let scan = Scan { mbps: Some(2000.0), ..Default::default() };
            DiskRun::of(&d, Health::Ready(DiskHealth { warnings, ..Default::default() }), None, Some(scan))
        };
        let warnings = |r: &DiskRun| if let Health::Ready(h) = &r.health { h.warnings.clone() } else { vec![] };
        let ok = run("Healthy", vec![]);
        assert_eq!((warnings(&ok), ok.kind, ok.read_mbps), (vec![], DiskKind::Nvme, Some(2000.0)));
        assert_eq!(warnings(&run("Unhealthy", vec![])), [Warning::Predicted]);
        assert_eq!(warnings(&run("Warning", vec![Warning::Spare])), [Warning::Spare]);
    }

    fn stick(index: u32, key: &str) -> Row {
        Row { index: Some(index), key: key.into(), external: true, flash: true, ..Default::default() }
    }

    #[test]
    fn outside_drives_are_not_part_of_the_laptop() {
        let mut s = crate::hand::tests::victus();
        let before = parts(&s);
        let crate::model::Section::Ready(d) = &mut s.disks else { panic!() };
        d.disks.push(stick(1, "a"));
        assert_eq!(parts(&s), before);
        assert_eq!(secs(10, &[Drive(1)]), [(vec![Drive(1)], 90)]);
        s.exam.record(Drive(1), Outcome { at: String::new(), measured: Measured::Disk(DiskRun::default()), score: Score { points: Some(20), ..Default::default() } });
        assert_eq!(s.exam.own(), [], "وما بتدخل بالمعدل");
        assert_eq!((Drive(1).disk(), Disk(0).disk(), Cpu.disk()), (Some(1), Some(0), None));
    }

    /// فلاشة 125.8 جيجا بتقرأ 19 ميجا بالثانية: كانت مكتوبة 19 دقيقة، وهي قريب ساعتين
    #[test]
    fn reading_time_follows_the_measured_speed() {
        let d = Row { size: Some(125_800_000_000), bus_type: Some("USB".into()), external: true, flash: true, ..Default::default() };
        let run = |read_mbps, surface| DiskRun { read_mbps, surface, ..Default::default() };
        assert_eq!(d.reading_secs(Some(&run(Some(19.0), None))), Some(6621));
        // آخر قراءة للسطح أصدق من عيّنة من أوله
        let map = Surface { total: 9, read: 3_000_000_000, secs: 100.0, ..Default::default() };
        assert_eq!(d.reading_secs(Some(&run(Some(19.0), Some(map)))), Some(4193));
        assert_eq!(d.reading_secs(Some(&run(Some(0.0), None))), d.reading_secs(None));
        assert_eq!(d.reading_secs(None), Some(3145));
        assert_eq!(Row::default().reading_secs(None), None);
    }

    #[test]
    fn windows_knows_the_kind_when_the_drive_does_not_say() {
        use crate::health::{Attribute, DiskHealth};
        let line = |id| Attribute { id, value: 100, ..Default::default() };
        let health = DiskHealth { attributes: vec![line(3), line(10)], ..Default::default() };
        let percent = |media: &str| {
            let mut d = Row { bus_type: Some("SATA".into()), media_type: Some(media.into()), ..Default::default() };
            d.set_health(Health::Ready(health.clone()));
            let Health::Ready(h) = d.health else { panic!() };
            h.percent()
        };
        assert_eq!((percent("SSD"), percent("HDD")), (None, Some(100)));
    }

    #[test]
    fn the_next_stick_does_not_inherit_a_result() {
        let mut e = Exam::default();
        for p in [Disk(0), Drive(1), Drive(2)] {
            e.record(p, Outcome { at: String::new(), measured: Measured::Disk(DiskRun::default()), score: Score::default() });
        }
        let old = [stick(1, "a"), stick(2, "b")];
        e.keep_drives(&old, &[stick(1, "a"), stick(2, "c")]);
        assert_eq!(e.results.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), [Disk(0), Drive(1)]);
        e.keep_drives(&old, &[]);
        assert_eq!(e.results.len(), 1);
    }

    #[test]
    fn a_new_exam_keeps_the_surface_map() {
        let old = Measured::Disk(DiskRun { surface: Some(Surface::new(5)), ..Default::default() });
        let mut run = DiskRun::default();
        run.keep(&old);
        assert_eq!(run.surface, Some(Surface::new(5)));
        run.surface = Some(Surface::new(9));
        run.keep(&old);
        assert_eq!(run.surface, Some(Surface::new(9)));
    }

    #[test]
    fn progress_never_runs_past_the_step() {
        let s = Duration::from_secs;
        assert_eq!(Progress::new(s(600), s(90), s(60), s(180)), Progress { pct: 25.0, left_s: 450 });
        assert_eq!(Progress::new(s(600), s(90), s(999), s(180)), Progress { pct: 45.0, left_s: 330 });
        assert_eq!(Progress::new(s(0), s(0), s(0), s(0)), Progress { pct: 100.0, left_s: 0 });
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
