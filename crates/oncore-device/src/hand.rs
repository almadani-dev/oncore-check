//! الفحص بإيد المستخدم وعينه: شو بينقاس، وترتيب الخطوات.
use crate::{
    exam::{Exam, Measured, PartId},
    model::{Monitor, Net, Section, Snapshot},
    score::Score,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Bleed {
    #[default]
    None,
    Slight,
    Clear,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenRun {
    pub dead_pixels: u32,
    /// خطوط، رجفة، أو جزء ما بيشتغل
    pub broken: bool,
    /// بقع أو اختلاف واضح بالإضاءة
    pub uneven: bool,
    pub bleed: Bleed,
    /// ظلال بالحركة
    pub ghosting: bool,
    /// ظل صورة قديمة محفور
    pub burn: bool,
    /// التردد المقاس
    pub hz: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardRun {
    pub pressed: u32,
    /// اسم كل زر ما رد
    pub dead: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchpadRun {
    pub moved: bool,
    pub left: bool,
    pub right: bool,
    pub drag: bool,
    pub scroll: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchRun {
    pub cells: u32,
    pub missed: u32,
    /// أكثر عدد أصابع مع بعض
    pub fingers: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeakersRun {
    pub left: bool,
    pub right: bool,
    pub rattle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sound {
    Clear,
    Weak,
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Picture {
    Clear,
    Marks,
    Black,
}

/// أسئلة للراوتر بس
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WifiRun {
    /// صفر يعني مش مشبوك
    pub sent: u32,
    pub lost: u32,
    pub avg_ms: Option<f64>,
    /// من 5
    pub signal_bars: Option<u8>,
}

/// العدد بس، بدون أسماء
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BluetoothRun {
    pub found: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PortsRun {
    pub worked: u32,
    pub failed: u32,
}

impl Monitor {
    /// شاشة اللابتوب قطعة منه، والخارجية بتنعرف بموديلها
    pub fn part(&self) -> PartId {
        if self.internal() {
            return PartId::Panel;
        }
        let model: Vec<&str> = [&self.manufacturer, &self.product].into_iter().flatten().map(String::as_str).collect();
        PartId::Monitor(if model.is_empty() { self.name.clone().unwrap_or_default() } else { model.join(" ") })
    }
}

impl Measured {
    /// قياس يدوي ولنفس القطعة؟ الواجهة بتبعتهم مع بعض
    pub fn fits(&self, part: &PartId) -> bool {
        matches!(
            (self, part),
            (Self::Screen(_), PartId::Panel | PartId::Monitor(_))
                | (Self::Keyboard(_), PartId::Keyboard)
                | (Self::Touchpad(_), PartId::Touchpad)
                | (Self::Touch(_), PartId::Touch)
                | (Self::Speakers(_), PartId::Speakers)
                | (Self::Mic(_), PartId::Mic)
                | (Self::Camera(_), PartId::Camera)
                | (Self::Wifi(_), PartId::Wifi)
                | (Self::Bluetooth(_), PartId::Bluetooth)
                | (Self::Ports(_), PartId::Ports)
        )
    }
}

impl Exam {
    /// علامات الجهاز نفسه: الشاشة الخارجية إلها علامة لحالها
    pub fn own(&self) -> Vec<Score> {
        self.results.iter().filter(|(p, _)| !p.outside()).map(|(_, o)| o.score.clone()).collect()
    }

    /// شاشة خارجية انفصلت: الجاية ممكن تكون غيرها ونفس الموديل، فنتيجتها بتروح معها
    pub fn keep_monitors(&mut self, now: &[Monitor]) {
        self.results.retain(|(p, _)| !matches!(p, PartId::Monitor(_)) || now.iter().any(|m| m.part() == *p));
    }
}

/// شو بينفحص بالإيد بهالجهاز، بالترتيب. `touch`: الشاشة لمس
pub fn steps(s: &Snapshot, touch: bool) -> Vec<PartId> {
    use PartId::*;
    // قسم ما انقرأ: بنعرض الفحص، والمستخدم بيتخطّاه
    fn maybe<T>(section: &Section<T>, has: impl FnOnce(&T) -> bool) -> bool {
        section.ready().is_none_or(has)
    }
    let device = |class: &str| maybe(&s.others, |o| o.devices.get(class).is_some_and(|v| !v.is_empty()));
    let panel = s.monitors.ready().is_some_and(|m| m.iter().any(crate::model::Monitor::internal));
    let laptop = panel || s.battery.ready().is_some_and(Option::is_some);
    [
        (Keyboard, true),
        (Touchpad, laptop),
        (Touch, touch),
        (Panel, panel),
        (Speakers, true),
        (Mic, true),
        (Camera, device("Camera")),
        (Wifi, maybe(&s.network, |n| n.iter().any(Net::is_wifi))),
        (Bluetooth, device("Bluetooth")),
        (Ports, true),
    ]
    .into_iter()
    .filter(|(_, has)| *has)
    .map(|(p, _)| p)
    .collect()
}

/// تردد الشاشة من أوقات رسم الصور ورا بعض (ميلي ثانية)
pub fn refresh_rate(frames: &[f64]) -> Option<f64> {
    let steps: Vec<f64> = frames.windows(2).map(|w| w[1] - w[0]).collect();
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let usual = *sorted.get(steps.len() / 2)?;
    // إطار متأخر معناه المعالج انشغل، مش إنه الشاشة أبطأ
    let kept: Vec<f64> = steps.into_iter().filter(|s| *s <= usual * 1.5).collect();
    let mean = kept.iter().sum::<f64>() / kept.len() as f64;
    (kept.len() >= 20 && mean > 0.0).then_some(1000.0 / mean)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::exam::Outcome;
    use crate::model::{Device, Section::Ready};
    use crate::exam::PartId::{Monitor, *};

    pub fn victus() -> Snapshot {
        serde_json::from_str::<Device>(include_str!("../../../fixtures/hp-victus.json")).unwrap().into()
    }

    fn external() -> crate::model::Monitor {
        crate::model::Monitor { manufacturer: Some("DEL".into()), product: Some("A0B1".into()), connection: Some(5), ..Default::default() }
    }

    #[test]
    fn steps_follow_the_machine() {
        let mut s = victus();
        assert_eq!(steps(&s, true), [Keyboard, Touchpad, Touch, Panel, Speakers, Mic, Camera, Wifi, Bluetooth, Ports]);
        assert!(!steps(&s, false).contains(&Touch));

        let Ready(m) = &mut s.monitors else { panic!() };
        m.push(external());
        assert!(!steps(&s, false).iter().any(|p| matches!(p, Monitor(_))), "الخارجية من بطاقتها");

        // كمبيوتر مكتب: بدون بطارية ولا شاشة ولا كاميرا ولا بلوتوث ولا واي فاي
        (s.battery, s.monitors, s.network) = (Ready(None), Ready(vec![external()]), Ready(vec![]));
        let Ready(o) = &mut s.others else { panic!() };
        o.devices.insert("Camera".into(), vec![]);
        o.devices.remove("Bluetooth");
        assert_eq!(steps(&s, false), [Keyboard, Speakers, Mic, Ports]);
    }

    #[test]
    fn unread_devices_are_still_offered() {
        let mut s = victus();
        s.others = crate::model::Section::Failed("x".into());
        assert!(steps(&s, false).contains(&Camera) && steps(&s, false).contains(&Bluetooth));
    }

    fn outcome(points: u8) -> Outcome {
        Outcome { at: String::new(), measured: Measured::Ports(PortsRun::default()), score: Score { points: Some(points), ..Default::default() } }
    }

    #[test]
    fn external_monitor_is_not_part_of_the_laptop() {
        assert_eq!(victus().monitors.ready().unwrap()[0].part(), Panel);
        assert_eq!(external().part(), Monitor("DEL A0B1".into()));

        let mut e = Exam::default();
        e.record(Panel, outcome(90));
        e.record(external().part(), outcome(20));
        assert_eq!(e.own().iter().map(|s| s.points).collect::<Vec<_>>(), [Some(90)]);

        e.keep_monitors(&[external()]);
        assert_eq!(e.results.len(), 2);
        e.keep_monitors(&[]);
        assert_eq!(e.results.iter().map(|r| &r.0).collect::<Vec<_>>(), [&Panel]);
    }

    #[test]
    fn a_measurement_only_fits_its_own_part() {
        let screen = Measured::Screen(ScreenRun::default());
        assert!(screen.fits(&Panel) && screen.fits(&Monitor("x".into())) && !screen.fits(&Keyboard));
        assert!(Measured::Mic(Sound::Clear).fits(&Mic) && !Measured::Mic(Sound::Clear).fits(&Speakers));
        assert!(Measured::Ports(PortsRun::default()).fits(&Ports));
        // قياسات الفحص التلقائي ما بتيجي من الواجهة
        assert!(!Measured::Cpu(Default::default()).fits(&Cpu));
    }

    #[test]
    fn refresh_rate_ignores_late_frames() {
        let at = |hz: f64, late: &[usize]| {
            let mut t = 0.0;
            // المتصفح بيقرّب الوقت لأقرب 0.1
            (0..200).map(|i| { t += 1000.0 / hz * if late.contains(&i) { 4.0 } else { 1.0 }; (t * 10.0_f64).round() / 10.0 }).collect::<Vec<_>>()
        };
        for hz in [60.0, 144.0, 165.0] {
            for late in [&[][..], &[20, 90, 91]] {
                let got = refresh_rate(&at(hz, late)).unwrap();
                assert!((got - hz).abs() < 0.5, "{hz} {late:?} {got}");
            }
        }
        assert_eq!(refresh_rate(&[1.0, 2.0]), None);
        assert_eq!(refresh_rate(&[5.0; 50]), None);
    }
}
