//! النتيجة المحفوظة: نفس اللي على الشاشة، ومعه متى ولمين. وكيف بنقارن اثنتين.
use crate::{
    exam::{same_drive, Exam, PartId},
    facts::clean,
    model::{Disks, Monitor, Section, Snapshot},
    score,
};
use serde::{Deserialize, Serialize};
use std::mem::discriminant;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum About {
    #[default]
    Machine,
    /// شاشة خارجية لحالها، بموديلها
    Monitor(String),
    /// هارد خارجي أو فلاشة، برقمها وقت الحفظ
    Drive(u32),
}

impl About {
    /// مين صاحب هالعلامة
    pub fn of(part: &PartId) -> Self {
        match part {
            PartId::Monitor(m) => Self::Monitor(m.clone()),
            PartId::Drive(i) => Self::Drive(*i),
            _ => Self::Machine,
        }
    }

    /// لسا قدامنا؟ شاشة انفصلت ممكن اللي بعدها من نفس الموديل، بس هي شاشة ثانية
    pub fn plugged(&self, monitors: &[Monitor]) -> bool {
        match self {
            About::Machine | About::Drive(_) => true,
            About::Monitor(model) => monitors.iter().any(|m| matches!(m.part(), PartId::Monitor(n) if n == *model)),
        }
    }

    /// نفس الجهاز بين قراءتين؟ إذا لأ، اسمه عند المستخدم ما بيعود على اللي بعده
    pub fn still(&self, old: &Snapshot, now: &Snapshot) -> bool {
        let monitors = now.monitors.ready().is_none_or(|m| self.plugged(m));
        let About::Drive(i) = self else { return monitors };
        match (old.disks.ready(), now.disks.ready()) {
            (Some(old), Some(now)) => same_drive(&PartId::Drive(*i), &old.disks, &now.disks),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// نسخة البرنامج اللي حفظها
    pub version: String,
    /// ‏"2026-12-26 21:40"
    pub saved: String,
    /// رقم أو اسم الجهاز عند المستخدم
    pub note: String,
    pub about: About,
    pub snapshot: Snapshot,
}

/// نتيجة محفوظة، واسم ملفها
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub record: Record,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    /// الأحدث أول
    pub all: Vec<Saved>,
    /// ملفات ما انقرأت
    pub broken: u32,
}

/// علامة نفس القطعة بنتيجتين
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub part: PartId,
    pub a: Option<u8>,
    pub b: Option<u8>,
}

impl Record {
    /// فاضي إذا الشاشة أو الهارد المطلوب مش مشبوك
    pub fn of(s: &Snapshot, about: About, note: &str, saved: String, version: &str) -> Option<Self> {
        let only = |part: &PartId| Exam {
            results: s.exam.results.iter().filter(|(p, _)| p == part).cloned().collect(),
            ..Default::default()
        };
        let mut snapshot = match &about {
            About::Machine => {
                let mut s = s.clone();
                s.exam.results.retain(|(p, _)| !p.outside());
                if let Section::Ready(d) = &mut s.disks {
                    d.volumes.retain(|v| !d.disks.iter().any(|d| d.external && d.index == v.disk));
                    d.disks.retain(|d| !d.external);
                }
                if let Section::Ready(m) = &mut s.monitors {
                    m.retain(|m| m.internal());
                }
                s
            }
            About::Drive(i) => {
                let (part, all) = (PartId::Drive(*i), s.disks.ready()?);
                let disk = all.disks.iter().find(|d| d.part().as_ref() == Some(&part))?.clone();
                let volumes = all.volumes.iter().filter(|v| v.disk == Some(*i)).cloned().collect();
                let disks = Section::Ready(Disks { disks: vec![disk], volumes });
                Snapshot { demo: s.demo, disks, exam: only(&part), ..Default::default() }
            }
            About::Monitor(model) => {
                let part = PartId::Monitor(model.clone());
                let monitor = s.monitors.ready()?.iter().find(|m| m.part() == part)?.clone();
                Snapshot { demo: s.demo, monitors: Section::Ready(vec![monitor]), exam: only(&part), ..Default::default() }
            }
        };
        (snapshot.exam.running, snapshot.exam.notice) = (None, None);
        if let Section::Ready(d) = &mut snapshot.disks {
            d.disks.iter_mut().for_each(|d| d.key.clear());
        }
        Some(Self { version: version.into(), saved, note: note.trim().into(), about, snapshot })
    }

    /// رقم الجهاز، إذا المصنع حطّه عن جد
    pub fn serial(&self) -> Option<String> {
        clean(self.snapshot.machine.ready()?.bios.serial.as_deref()?)
    }

    pub fn average(&self) -> Option<u8> {
        let all: Vec<_> = self.snapshot.exam.results.iter().map(|(_, o)| o.score.clone()).collect();
        score::average(&all)
    }

    /// قبل وبعد لنفس الجهاز، ولا جهازين؟
    pub fn same_device(&self, other: &Self) -> bool {
        self.serial().is_some_and(|s| other.serial() == Some(s))
    }
}

/// جهازين مختلفين: الكرت الأول مقابل الأول، حتى لو الاسم غير
pub fn compare(a: &Record, b: &Record) -> Vec<Pair> {
    let same = a.same_device(b);
    let marks = |r: &Record| -> Vec<(PartId, u8)> {
        r.snapshot.exam.results.iter().filter_map(|(p, o)| Some((p.clone(), o.score.points?))).collect()
    };
    let mut rest = marks(b);
    let mut all: Vec<Pair> = marks(a)
        .into_iter()
        .map(|(part, points)| {
            let twin = |p: &PartId| if same { *p == part } else { discriminant(p) == discriminant(&part) };
            let at = rest.iter().position(|(p, _)| twin(p));
            Pair { b: at.map(|i| rest.remove(i).1), a: Some(points), part }
        })
        .collect();
    all.extend(rest.into_iter().map(|(part, points)| Pair { part, a: None, b: Some(points) }));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exam::{Measured, Outcome, PartId::*};
    use crate::hand::{tests::victus, PortsRun};
    use crate::model::{Monitor as Screen, Section::Ready};
    use crate::score::Score;

    fn outcome(points: Option<u8>) -> Outcome {
        Outcome { at: String::new(), measured: Measured::Ports(PortsRun::default()), score: Score { points, ..Default::default() } }
    }

    fn external() -> Screen {
        Screen { manufacturer: Some("DEL".into()), product: Some("A0B1".into()), connection: Some(10), ..Default::default() }
    }

    fn tested() -> Snapshot {
        let mut s = victus();
        let Ready(m) = &mut s.machine else { panic!() };
        m.bios.serial = Some("5CD1234XYZ".into());
        let Ready(m) = &mut s.monitors else { panic!() };
        m.push(external());
        s.exam.running = Some(crate::exam::Running { parts: vec![], prompt: None, job: None });
        for (p, n) in [(Cpu, Some(90)), (Battery, None), (Monitor("DEL A0B1".into()), Some(20))] {
            s.exam.record(p, outcome(n));
        }
        s
    }

    fn record(s: &Snapshot, about: About) -> Record {
        Record::of(s, about, " رقم 7 ", "2026-12-26 21:40".into(), "0.1.0").unwrap()
    }

    #[test]
    fn machine_record_is_the_machine_only() {
        let r = record(&tested(), About::Machine);
        assert_eq!((r.note.as_str(), r.serial().as_deref(), r.average()), ("رقم 7", Some("5CD1234XYZ"), Some(90)));
        assert_eq!(r.snapshot.exam.running, None);
        assert_eq!(r.snapshot.exam.results.iter().map(|x| &x.0).collect::<Vec<_>>(), [&Cpu, &Battery]);
        assert!(r.snapshot.monitors.ready().unwrap().iter().all(Screen::internal));
        let text = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), r);
    }

    #[test]
    fn monitor_record_says_nothing_about_the_laptop() {
        let r = record(&tested(), About::Monitor("DEL A0B1".into()));
        assert_eq!(r.snapshot.monitors.ready().unwrap(), &[external()]);
        assert_eq!((r.average(), r.serial(), r.snapshot.exam.results.len()), (Some(20), None, 1));
        assert!(r.snapshot.machine.ready().is_none() && r.snapshot.cpu.ready().is_none());
        assert!(Record::of(&tested(), About::Monitor("x".into()), "", String::new(), "").is_none());
    }

    #[test]
    fn an_outside_drive_has_its_own_record() {
        let mut s = tested();
        let Ready(d) = &mut s.disks else { panic!() };
        d.disks.push(crate::model::Disk { index: Some(3), external: true, key: "SERIAL-9".into(), ..Default::default() });
        d.volumes.push(crate::model::Volume { device_id: Some("E:".into()), disk: Some(3), ..Default::default() });
        s.exam.record(Drive(3), outcome(Some(20)));
        let laptop = record(&s, About::Machine);
        assert_eq!((laptop.average(), laptop.snapshot.disks.ready().unwrap().disks.len()), (Some(90), 1));
        assert!(laptop.snapshot.disks.ready().unwrap().volumes.iter().all(|v| v.disk != Some(3)));
        let drive = record(&s, About::of(&Drive(3)));
        let kept = drive.snapshot.disks.ready().unwrap();
        assert_eq!((drive.average(), kept.disks.len(), kept.volumes.len()), (Some(20), 1, 1));
        assert!(drive.snapshot.machine.ready().is_none());
        assert!(!serde_json::to_string(&drive).unwrap().contains("SERIAL-9"), "الرقم التسلسلي للمقارنة بس");
        assert!(Record::of(&s, About::Drive(4), "", String::new(), "").is_none());
    }

    #[test]
    fn a_name_stays_with_its_own_stick() {
        let with = |key: &str| {
            let mut s = tested();
            let Ready(d) = &mut s.disks else { panic!() };
            d.disks.push(crate::model::Disk { index: Some(3), external: true, key: key.into(), ..Default::default() });
            s
        };
        let (a, b, none) = (with("a"), with("b"), tested());
        assert!(About::Drive(3).still(&a, &a) && !About::Drive(3).still(&a, &b) && !About::Drive(3).still(&a, &none));
        assert!(About::Machine.still(&a, &b) && About::Monitor("DEL A0B1".into()).still(&a, &b));
    }

    #[test]
    fn an_unplugged_monitor_is_gone() {
        let it = About::Monitor("DEL A0B1".into());
        assert!(it.plugged(&[Screen::default(), external()]));
        assert!(!it.plugged(&[Screen::default()]));
        assert!(About::Machine.plugged(&[]));
    }

    #[test]
    fn placeholder_serials_do_not_make_one_device() {
        let with = |serial: Option<&str>| {
            let mut r = record(&tested(), About::Machine);
            let Ready(m) = &mut r.snapshot.machine else { panic!() };
            m.bios.serial = serial.map(Into::into);
            r
        };
        assert!(with(Some("5CD1")).same_device(&with(Some("5CD1 "))));
        assert!(!with(Some("5CD1")).same_device(&with(Some("5CD2"))));
        for junk in [None, Some("Default string"), Some("To be filled by O.E.M."), Some("System Serial Number"), Some("0"), Some("")] {
            assert!(!with(junk).same_device(&with(junk)), "{junk:?}");
        }
        // نفس الشاشة: الموديل بيكفي، ما إلها رقم
        let screen = || record(&tested(), About::Monitor("DEL A0B1".into()));
        assert!(!screen().same_device(&with(Some("5CD1"))));
    }

    #[test]
    fn comparison_pairs_the_same_kind_of_part() {
        let with = |serial: &str, parts: &[(PartId, Option<u8>)]| {
            let mut s = victus();
            let Ready(m) = &mut s.machine else { panic!() };
            m.bios.serial = Some(serial.into());
            for (p, n) in parts {
                s.exam.record(p.clone(), outcome(*n));
            }
            record(&s, About::Machine)
        };
        let gpu = |n: &str| Gpu(n.into());
        let pair = |part, a, b| Pair { part, a, b };
        let a = with("1", &[(Cpu, Some(90)), (gpu("Intel"), Some(80)), (gpu("NVIDIA"), Some(70)), (Battery, None)]);
        let b = with("2", &[(gpu("AMD"), Some(60)), (Ram, Some(100)), (Battery, None)]);
        assert_eq!(
            compare(&a, &b),
            [
                pair(Cpu, Some(90), None),
                pair(gpu("Intel"), Some(80), Some(60)),
                pair(gpu("NVIDIA"), Some(70), None),
                pair(Ram, None, Some(100)),
            ]
        );
        // نفس الجهاز: الهارد الثاني ما بينتقارن مع الأول
        let before = with("1", &[(Disk(1), Some(40))]);
        let after = with("1", &[(Disk(0), Some(95)), (Disk(1), Some(100))]);
        assert_eq!(compare(&before, &after), [pair(Disk(1), Some(40), Some(100)), pair(Disk(0), None, Some(95))]);
    }
}
