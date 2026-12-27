//! شو بيستاهل يتبدّل: اللي تعبان، واللي تبديله بيفرق.
use crate::{
    exam::{DiskKind, PartId},
    model::{Disks, Snapshot},
    score::{word, Word},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Advice {
    /// علامتها بتقول فيه مشكلة
    Fix(PartId),
    /// ويندوز على هارد بيلف
    Ssd,
    Ram { gb: u32, empty: Option<u32> },
    /// لسا بتمشي، وقرّبت
    BatterySoon(u8),
}

/// أقل من هيك ويندوز 11 بيضل يستعمل الهارد مكان الرام
const ENOUGH_RAM_GB: u64 = 8;

pub fn advice(s: &Snapshot) -> Vec<Advice> {
    let mut marks: Vec<(PartId, u8)> =
        s.exam.results.iter().filter_map(|(p, o)| Some((p.clone(), o.score.points?))).collect();
    // بدون فحص: سعة البطارية لحالها بتكفي
    if !marks.iter().any(|(p, _)| *p == PartId::Battery) {
        let capacity = s.battery.ready().and_then(|b| b.as_ref()?.health_pct());
        marks.extend(capacity.map(|c| (PartId::Battery, c.round() as u8)));
    }
    let mut all = vec![];
    for (part, points) in marks {
        match (word(points), part) {
            // إلها تقرير لحالها
            (_, part) if part.outside() => {}
            (Word::Bad, part) => all.push(Advice::Fix(part)),
            (Word::Watch, PartId::Battery) => all.push(Advice::BatterySoon(points)),
            _ => {}
        }
    }
    if s.disks.ready().and_then(Disks::system).is_some_and(|d| DiskKind::of(d) == DiskKind::Hdd) {
        all.push(Advice::Ssd);
    }
    if let Some(r) = s.ram.ready() {
        let gb = r.total_bytes() >> 30;
        if (1..ENOUGH_RAM_GB).contains(&gb) {
            all.push(Advice::Ram { gb: gb as u32, empty: r.empty_slots() });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exam::{Measured, Outcome, PartId::*};
    use crate::hand::{tests::victus, PortsRun};
    use crate::model::{Module, Section::*, Volume};
    use crate::score::Score;

    fn with(parts: &[(PartId, u8)]) -> Snapshot {
        let mut s = victus();
        for (p, n) in parts {
            let score = Score { points: Some(*n), ..Default::default() };
            s.exam.record(p.clone(), Outcome { at: String::new(), measured: Measured::Ports(PortsRun::default()), score });
        }
        s
    }

    #[test]
    fn a_healthy_laptop_needs_nothing() {
        assert_eq!(advice(&victus()), []);
        assert_eq!(advice(&Snapshot::default()), [], "ما انقرأ إشي: ما في نصيحة");
    }

    #[test]
    fn a_bad_score_is_worth_fixing() {
        assert_eq!(advice(&with(&[(Keyboard, 59), (Speakers, 60), (Monitor("x".into()), 20)])), [Advice::Fix(Keyboard)]);
    }

    #[test]
    fn battery_goes_from_soon_to_now() {
        assert_eq!(advice(&with(&[(Battery, 80)])), []);
        assert_eq!(advice(&with(&[(Battery, 79)])), [Advice::BatterySoon(79)]);
        assert_eq!(advice(&with(&[(Battery, 59)])), [Advice::Fix(Battery)]);
        // بدون فحص: السعة لحالها بتكفي
        let mut s = victus();
        let Ready(Some(b)) = &mut s.battery else { panic!() };
        (b.full_mwh, b.design_mwh) = (Some(50), Some(100));
        assert_eq!(advice(&s), [Advice::Fix(Battery)]);
    }

    #[test]
    fn only_the_windows_disk_is_worth_an_ssd() {
        let mut s = victus();
        let Ready(d) = &mut s.disks else { panic!() };
        d.disks[0].index = Some(0);
        let mut old = d.disks[0].clone();
        (old.index, old.media_type, old.bus_type) = (Some(1), Some("HDD".into()), Some("SATA".into()));
        d.disks.push(old);
        let on = |disk| vec![Volume { device_id: Some("C:".into()), disk: Some(disk), ..Default::default() }];
        d.volumes = on(0);
        assert_eq!(advice(&s), []);
        let Ready(d) = &mut s.disks else { panic!() };
        d.volumes = on(1);
        assert_eq!(advice(&s), [Advice::Ssd]);
    }

    #[test]
    fn little_memory() {
        let ram = |gb: &[u64]| {
            let mut s = victus();
            let Ready(r) = &mut s.ram else { panic!() };
            (r.slots, r.modules) = (Some(2), gb.iter().map(|g| Module { capacity: Some(g << 30), ..Default::default() }).collect());
            advice(&s)
        };
        assert_eq!(ram(&[4]), [Advice::Ram { gb: 4, empty: Some(1) }]);
        assert_eq!([ram(&[4, 4]), ram(&[])], [vec![], vec![]]);
    }
}
