//! منافذ USB: أي منفذ بالجهاز انشبك فيه إشي من لحظة ما بلّش الفحص.
use serde::{Deserialize, Serialize};

/// إشي مشبوك هلق
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usb {
    /// مكانه: ‏"PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(3)"، وورا موزّع بيزيد عليه ‏"#USB(2)"
    pub path: String,
    pub hub: bool,
    /// ‏USB 3 وفوق
    pub fast: bool,
}

/// كل منفذ مرة وحدة، حتى لو انشبك فيه أكثر من إشي ورا بعض أو موزّع
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ports {
    /// كان مشبوك من قبل، أو جزء من الجهاز (كاميرا، بلوتوث)
    before: Option<Vec<Usb>>,
    /// المنفذ، وإذا اشتغل على USB 3
    pub found: Vec<(String, bool)>,
}

impl Ports {
    pub fn see(&mut self, now: &[Usb]) {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(path: &str) -> Usb {
        Usb { path: format!("ROOT{path}"), ..Default::default() }
    }

    fn hub(path: &str) -> Usb {
        Usb { hub: true, ..usb(path) }
    }

    fn found(steps: &[&[Usb]]) -> Vec<(String, bool)> {
        let mut p = Ports::default();
        steps.iter().for_each(|now| p.see(now));
        p.found
    }

    fn port(path: &str) -> (String, bool) {
        (format!("ROOT{path}"), false)
    }

    #[test]
    fn a_port_counts_once() {
        let camera = usb("#USB(9)");
        let steps: &[&[Usb]] = &[
            &[camera.clone()],
            &[camera.clone(), usb("#USB(1)")],
            &[camera.clone()],
            &[camera.clone(), usb("#USB(2)")],
            &[camera.clone(), usb("#USB(1)")],
        ];
        assert_eq!(found(steps), [port("#USB(1)"), port("#USB(2)")]);
    }

    #[test]
    fn already_plugged_counts_after_it_is_moved() {
        let mouse = usb("#USB(1)");
        assert_eq!(found(&[&[mouse.clone()], &[mouse.clone()]]), []);
        assert_eq!(found(&[&[mouse.clone()], &[], &[mouse]]), [port("#USB(1)")]);
    }

    #[test]
    fn a_new_hub_is_one_port_and_an_old_one_is_part_of_the_machine() {
        // موزّع خارجي وعليه جهازين
        let all = [hub("#USB(1)"), usb("#USB(1)#USB(1)"), usb("#USB(1)#USB(2)")];
        assert_eq!(found(&[&[], &all]), [port("#USB(1)")]);
        assert_eq!(found(&[&[], &all[..1], &all]), [port("#USB(1)")], "الموزّع ظهر قبل اللي عليه");
        // لابتوبات قديمة: كل المنافذ ورا موزّع داخلي
        let inside = hub("#USB(1)");
        let steps: &[&[Usb]] = &[&[inside.clone()], &[inside.clone(), usb("#USB(1)#USB(2)")], &[inside, usb("#USB(1)#USB(3)")]];
        assert_eq!(found(steps), [port("#USB(1)#USB(2)"), port("#USB(1)#USB(3)")]);
    }

    #[test]
    fn a_fast_device_marks_the_port_as_fast() {
        let slow = usb("#USB(1)");
        let fast = Usb { fast: true, ..slow.clone() };
        assert_eq!(found(&[&[], &[slow], &[], &[fast]]), [("ROOT#USB(1)".to_string(), true)]);
    }
}
