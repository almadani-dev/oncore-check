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
        let before = self.before.get_or_insert_with(|| now.to_vec());
        let known = |list: &[Usb], path: &str| list.iter().any(|u| u.path == path);
        // انفصل: إذا رجع انشبك بينحسب
        before.retain(|b| known(now, &b.path));
        for u in now.iter().filter(|u| !known(before, &u.path)) {
            // أول موزّع جديد على الطريق هو اللي بالمنفذ
            let on_the_way = |h: &&Usb| h.hub && !known(before, &h.path) && u.path.strip_prefix(&h.path).is_some_and(|r| r.starts_with('#'));
            let port = now.iter().filter(on_the_way).map(|h| &h.path).min_by_key(|p| p.len()).unwrap_or(&u.path);
            match self.found.iter_mut().find(|(p, _)| p == port) {
                Some(f) => f.1 |= u.fast,
                None => self.found.push((port.clone(), u.fast)),
            }
        }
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

    fn found(steps: &[Vec<Usb>]) -> Vec<(String, bool)> {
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
        let with = |more: Vec<Usb>| [vec![camera.clone()], more].concat();
        let steps = [with(vec![]), with(vec![usb("#USB(1)")]), with(vec![]), with(vec![usb("#USB(2)")]), with(vec![usb("#USB(1)")])];
        assert_eq!(found(&steps), [port("#USB(1)"), port("#USB(2)")]);
    }

    #[test]
    fn already_plugged_counts_after_it_is_moved() {
        let mouse = usb("#USB(1)");
        assert_eq!(found(&[vec![mouse.clone()], vec![mouse.clone()]]), []);
        assert_eq!(found(&[vec![mouse.clone()], vec![], vec![mouse]]), [port("#USB(1)")]);
    }

    #[test]
    fn a_new_hub_is_one_port_and_an_old_one_is_part_of_the_machine() {
        // موزّع خارجي وعليه جهازين
        let all = vec![hub("#USB(1)"), usb("#USB(1)#USB(1)"), usb("#USB(1)#USB(2)")];
        assert_eq!(found(&[vec![], all.clone()]), [port("#USB(1)")]);
        assert_eq!(found(&[vec![], vec![all[0].clone()], all]), [port("#USB(1)")], "الموزّع ظهر قبل اللي عليه");
        // لابتوبات قديمة: كل المنافذ ورا موزّع داخلي
        let inside = hub("#USB(1)");
        let with = |more: Vec<Usb>| [vec![inside.clone()], more].concat();
        assert_eq!(found(&[with(vec![]), with(vec![usb("#USB(1)#USB(2)")]), with(vec![usb("#USB(1)#USB(3)")])]), [port("#USB(1)#USB(2)"), port("#USB(1)#USB(3)")]);
    }

    #[test]
    fn a_fast_device_marks_the_port_as_fast() {
        let slow = usb("#USB(1)");
        let fast = Usb { fast: true, ..slow.clone() };
        assert_eq!(found(&[vec![], vec![slow], vec![], vec![fast]]), [("ROOT#USB(1)".to_string(), true)]);
    }
}
