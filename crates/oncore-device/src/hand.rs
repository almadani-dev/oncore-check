//! الفحص بإيد المستخدم وعينه: شو بينقاس، وترتيب الخطوات.
use crate::{
    exam::{Exam, Measured, PartId},
    model::{Monitor, Net, Snapshot},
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
    pub signal_pct: Option<u8>,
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
        todo!()
    }
}

impl Measured {
    /// القياس من نفس نوع القطعة؟ الواجهة بتبعتهم مع بعض
    pub fn fits(&self, part: &PartId) -> bool {
        todo!()
    }
}

impl Exam {
    /// علامات الجهاز نفسه: الشاشة الخارجية إلها علامة لحالها
    pub fn own(&self) -> Vec<Score> {
        todo!()
    }

    /// شاشة خارجية انفصلت: الجاية ممكن تكون غيرها ونفس الموديل، فنتيجتها بتروح معها
    pub fn keep_monitors(&mut self, now: &[Monitor]) {
        todo!()
    }
}

/// شو بينفحص بالإيد بهالجهاز، بالترتيب. `touch`: الشاشة لمس
pub fn steps(s: &Snapshot, touch: bool) -> Vec<PartId> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exam::Outcome;
    use crate::model::{Device, Section::Ready};
    use crate::exam::PartId::{Monitor, *};

    fn victus() -> Snapshot {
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
}
