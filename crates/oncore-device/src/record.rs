//! النتيجة المحفوظة: نفس اللي على الشاشة، ومعه متى ولمين. وكيف بنقارن اثنتين.
use crate::{
    exam::{Exam, PartId},
    facts::clean,
    model::{Section, Snapshot},
    score,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum About {
    #[default]
    Machine,
    /// شاشة خارجية لحالها، بموديلها
    Monitor(String),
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
    /// فاضي إذا الشاشة المطلوبة مش مشبوكة
    pub fn of(s: &Snapshot, about: About, note: &str, saved: String, version: &str) -> Option<Self> {
        todo!("{s:?} {about:?} {note} {saved} {version}")
    }

    /// رقم الجهاز، إذا المصنع حطّه عن جد
    pub fn serial(&self) -> Option<String> {
        todo!()
    }

    pub fn average(&self) -> Option<u8> {
        todo!()
    }

    /// قبل وبعد لنفس الجهاز، ولا جهازين؟
    pub fn same_device(&self, other: &Self) -> bool {
        todo!("{other:?}")
    }
}

/// جهازين مختلفين: الكرت الأول مقابل الأول، حتى لو الاسم غير
pub fn compare(a: &Record, b: &Record) -> Vec<Pair> {
    todo!("{a:?} {b:?}")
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
        s.exam.running = Some(crate::exam::Running { parts: vec![], prompt: None });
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
