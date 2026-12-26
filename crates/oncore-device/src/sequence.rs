//! ترتيب الفحص: الأسئلة، والخطوات، والإيقاف. الجهاز نفسه من ورا `Bench`، فالترتيب بينفحص بدون جهاز.
use crate::exam::*;
use std::time::Duration;

/// سؤال فصل الشاحن بينتخطى لحاله بعد دقيقة، عشان الفحص يكمّل إذا ما في حدا
const PATIENCE: u32 = 240;

pub trait Bench {
    /// الشاحن شابك؟ وكم نسبة البطارية
    fn power(&self) -> (Option<bool>, Option<f64>);
    /// كبس «وقّف»، أو لازم نوقف لحالنا
    fn stopped(&self) -> bool;
    /// كبس زر التخطّي بالسؤال. كل كبسة بتنقرأ مرة وحدة
    fn skipped(&self) -> bool;
    /// بيستنّى ربع ثانية
    fn pause(&self);
    fn change(&self, f: impl FnOnce(&mut Exam));
    fn measure(&self, step: &[PartId], time: Duration) -> Vec<(PartId, Outcome)>;
}

pub fn sequence(_steps: &[(Vec<PartId>, Duration)], _bench: &impl Bench) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::Score;
    use std::cell::{Cell, RefCell};
    use PartId::*;

    /// جهاز وهمي: الشاحن والبطارية والكبسات بتتغيّر حسب عدد الاستراحات
    #[derive(Default)]
    struct Fake {
        exam: RefCell<Exam>,
        pauses: Cell<u32>,
        online: Option<bool>,
        pct: f64,
        /// بعد كم استراحة الشاحن بينقلب
        flips: Option<u32>,
        skips: Option<u32>,
        stops: Option<u32>,
        /// بيوقف وهو عم يفحص هالقطعة
        stops_in: Option<PartId>,
        log: RefCell<Vec<String>>,
    }

    impl Bench for Fake {
        fn power(&self) -> (Option<bool>, Option<f64>) {
            let flipped = self.flips.is_some_and(|n| self.pauses.get() >= n);
            (self.online.map(|on| on != flipped), self.online.map(|_| self.pct))
        }
        fn stopped(&self) -> bool {
            self.stops.is_some_and(|n| self.pauses.get() >= n)
                || self.stops_in.as_ref().is_some_and(|p| self.log.borrow().contains(&format!("{p:?}")))
        }
        fn skipped(&self) -> bool {
            self.skips == Some(self.pauses.get())
        }
        fn pause(&self) {
            self.pauses.set(self.pauses.get() + 1);
            assert!(self.pauses.get() < 1000, "علق على السؤال");
        }
        fn change(&self, f: impl FnOnce(&mut Exam)) {
            let before = self.exam.borrow().running.as_ref().and_then(|r| r.prompt);
            f(&mut self.exam.borrow_mut());
            let now = self.exam.borrow().running.as_ref().and_then(|r| r.prompt);
            if let Some(p) = now.filter(|_| now != before) {
                self.log.borrow_mut().push(format!("{p:?}?"));
            }
        }
        fn measure(&self, step: &[PartId], _: Duration) -> Vec<(PartId, Outcome)> {
            assert_eq!(self.exam.borrow().running, Some(Running { parts: step.to_vec(), prompt: None }));
            let unplugged = self.power().0 == Some(false);
            self.log.borrow_mut().extend(step.iter().map(|p| format!("{p:?}")));
            let measured = Measured::Battery(BatteryRun { secs: unplugged as u8 as f64, ..Default::default() });
            let outcome = Outcome { at: String::new(), measured, score: Score::default() };
            step.iter().map(|p| (p.clone(), outcome.clone())).collect()
        }
    }

    fn run(fake: Fake, parts: &[PartId]) -> (String, Exam) {
        sequence(&plan(10, parts), &fake);
        let log = fake.log.take().join(" ");
        (log, fake.exam.take())
    }

    fn done(e: &Exam) -> Vec<PartId> {
        e.results.iter().map(|(p, _)| p.clone()).collect()
    }

    fn discharged(e: &Exam) -> bool {
        matches!(&e.result(&Battery).unwrap().measured, Measured::Battery(b) if b.secs > 0.0)
    }

    #[test]
    fn plugged_in_until_the_battery_test() {
        let fake = Fake { online: Some(true), pct: 80.0, flips: Some(5), ..Default::default() };
        let (log, e) = run(fake, &[Cpu, Battery, Ram, Disk(0), Disk(1)]);
        assert_eq!(log, "Disk(0) Disk(1) Ram Cpu Unplug? Battery");
        assert_eq!(done(&e), [Disk(0), Disk(1), Ram, Cpu, Battery]);
        assert!(discharged(&e));
        assert_eq!((e.running, e.notice), (None, None));
    }

    #[test]
    fn nobody_unplugs_the_charger() {
        for skips in [None, Some(3)] {
            let (log, e) = run(Fake { online: Some(true), pct: 80.0, skips, ..Default::default() }, &[Battery]);
            assert_eq!(log, "Unplug? Battery");
            assert!(!discharged(&e));
        }
    }

    #[test]
    fn starts_on_battery() {
        // شبك الشاحن بعد السؤال
        let fake = Fake { online: Some(false), pct: 80.0, flips: Some(400), ..Default::default() };
        assert_eq!(run(fake, &[Ram, Cpu]).0, "PlugIn? Ram Cpu");
        // قال «كمّل بدونه»: ما بنسأله مرة ثانية
        let fake = Fake { online: Some(false), pct: 80.0, skips: Some(2), ..Default::default() };
        assert_eq!(run(fake, &[Ram, Cpu, Battery]).0, "PlugIn? Ram Cpu Battery");
    }

    #[test]
    fn low_battery_does_not_start() {
        let fake = Fake { online: Some(false), pct: 14.0, skips: Some(2), ..Default::default() };
        let (log, e) = run(fake, &[Ram, Cpu]);
        assert_eq!((log.as_str(), e.notice), ("PlugIn?", Some(Notice::LowBattery)));
        assert_eq!((e.running, e.results.len()), (None, 0));
        // على الشاحن بينفحص، بس ما بنطلب فصله
        let (log, e) = run(Fake { online: Some(true), pct: 14.0, ..Default::default() }, &[Cpu, Battery]);
        assert_eq!((log.as_str(), e.notice), ("Cpu Battery", None));
        assert!(!discharged(&e));
    }

    #[test]
    fn stop_keeps_finished_parts_only() {
        let (log, e) = run(Fake { stops_in: Some(Ram), ..Default::default() }, &[Disk(0), Ram, Cpu]);
        assert_eq!(log, "Disk(0) Ram");
        assert_eq!((done(&e), e.running), (vec![Disk(0)], None));
        // وقف وهو على السؤال
        let fake = Fake { online: Some(false), pct: 80.0, stops: Some(3), ..Default::default() };
        let (log, e) = run(fake, &[Cpu]);
        assert_eq!((log.as_str(), e.running), ("PlugIn?", None));
    }

    #[test]
    fn a_new_run_clears_the_old_notice() {
        let fake = Fake::default();
        fake.exam.borrow_mut().notice = Some(Notice::LowBattery);
        assert_eq!(run(fake, &[Cpu]).1.notice, None);
    }
}
