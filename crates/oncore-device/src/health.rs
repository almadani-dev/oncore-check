//! صحة الهارد من السجل اللي بيحفظه الهارد نفسه (NVMe أو ATA SMART).
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Warning {
    /// الخلايا الاحتياطية قربت تخلص
    Spare,
    Temperature,
    Reliability,
    ReadOnly,
    Backup,
    /// الهارد نفسه بيتوقع يخرب
    Predicted,
    Reallocated(u64),
    Pending(u64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskHealth {
    pub life_left_pct: Option<u8>,
    pub power_on_hours: Option<u64>,
    pub written_bytes: Option<u64>,
    pub temp_c: Option<i32>,
    pub media_errors: Option<u64>,
    pub read_bytes: Option<u64>,
    pub power_cycles: Option<u64>,
    /// انقطعت عنه الكهربا فجأة
    pub unsafe_shutdowns: Option<u64>,
    pub spare_pct: Option<u8>,
    pub spare_limit_pct: Option<u8>,
    pub warnings: Vec<Warning>,
    /// بيلف ولا SSD، من الهارد نفسه أو من ويندوز. فاضي: مش معروف
    pub spinning: Option<bool>,
    /// سجل SMART زي ما هو. ‏NVMe ما إله
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Attribute {
    pub id: u8,
    pub value: u8,
    pub worst: u8,
    pub limit: u8,
    pub raw: u64,
}

/// رقم السطر، كم كل مشكلة بتنزّل، ولحد كم. من شرح Hard Disk Sentinel للطريقة الافتراضية:
/// ‏hdsentinel.com/help/en/52_cond.html. بدون 7 (Seek Error): ‏Seagate بتكتب فيه رقم مركّب
const WEIGHTS: [(u8, f64, f64); 5] = [(5, 1.0, 70.0), (196, 0.6, 30.0), (197, 0.6, 48.0), (198, 1.0, 70.0), (10, 3.0, 60.0)];

impl DiskHealth {
    /// (السطر، كم مشكلة، كم نزّلت الصحة بالمية)
    pub fn losses(&self) -> Vec<(u8, u64, f64)> {
        let one = |(id, weight, limit): &(u8, f64, f64)| {
            let n = self.attributes.iter().find(|a| a.id == *id)?.raw & 0xFFFF;
            (n > 0).then(|| (*id, n, (n as f64 * weight).min(*limit)))
        };
        WEIGHTS.iter().filter_map(one).collect()
    }

    /// إذا ما حدا قال: سطور بتطلع غالباً بهارد بيلف. مش أول دليل، لأن في SSD بتكتبها كمان
    pub fn spins(&self) -> bool {
        self.spinning.unwrap_or_else(|| self.attributes.iter().any(|a| matches!(a.id, 3 | 7 | 8 | 10)))
    }

    /// الخلايا الاحتياطية، إذا هي اللي نزّلت الصحة أكثر من العمر
    pub fn low_spare(&self) -> Option<u8> {
        self.spare_pct.filter(|s| *s < self.life_left_pct.unwrap_or(100))
    }

    /// صحة الهارد بالمية. فاضي: ‏SSD ما بيقول عمره، فما بنقول عنه 100
    pub fn percent(&self) -> Option<u8> {
        let losses = self.losses();
        let left = losses.iter().fold(100.0, |h, l| h * (1.0 - l.2 / 100.0)).round() as u8;
        let life = match self.life_left_pct {
            Some(l) => l,
            None if self.spins() || !losses.is_empty() => 100,
            None => return None,
        };
        // هون الهارد نفسه بيقول «انتبه مني». القطاعات محسوبة فوق
        let alarm = self.warnings.iter().any(|w| !matches!(w, Warning::Reallocated(_) | Warning::Pending(_)));
        Some(life.min(left).min(self.low_spare().unwrap_or(100)).min(if alarm { 30 } else { 100 }))
    }

    /// عمر SSD على SATA. `card` جواب IDENTIFY، و`page` صفحة 7 من Device Statistics (الاثنين معيار ATA).
    /// إذا الهارد ما بيعطي الصفحة: سطر الشركة
    pub fn with_life(mut self, model: &str, card: &[u8], page: &[u8]) -> Self {
        self.spinning = rotates(card).or(self.spinning);
        // ‏SSD بس: نفس الأرقام بهارد بيلف إلها معنى ثاني
        if !self.spins() {
            self.life_left_pct = standard_life(page).or_else(|| self.brand_life(model)).or(self.life_left_pct);
        }
        self
    }

    /// shortcut: بس الشركات اللي معنى رقمها موثّق ومعروف. غيرها «مش معروف»
    fn brand_life(&self, model: &str) -> Option<u8> {
        let model = model.trim().to_ascii_uppercase();
        let id = match &model {
            m if m.starts_with("SAMSUNG") => 177,
            m if m.starts_with("INTEL") || m.starts_with("SOLIDIGM") => 233,
            m if m.starts_with("CRUCIAL") || m.starts_with("MICRON") || (m.starts_with("CT") && m.contains("SSD")) => 202,
            m if m.starts_with("KINGSTON") => 231,
            _ => return None,
        };
        self.attributes.iter().find(|a| a.id == id).map(|a| a.value).filter(|v| *v <= 100)
    }
}

/// كلمة 217: ‏1 يعني ما بيلف، ومن 0401h وفوق كم لفّة بالدقيقة
fn rotates(card: &[u8]) -> Option<bool> {
    let c = card.get(..512)?;
    match u16::from_le_bytes([c[434], c[435]]) {
        1 => Some(false),
        0x0401..=0xFFFE => Some(true),
        _ => None,
    }
}

fn standard_life(page: &[u8]) -> Option<u8> {
    let p = page.get(..512).filter(|p| p[2] == 7)?;
    // موجود، والرقم صالح
    (p[15] & 0b1100_0000 == 0b1100_0000).then(|| 100u8.saturating_sub(p[8]))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Health {
    /// ما انسأل عنها
    #[default]
    Unread,
    Ready(DiskHealth),
    NeedsAdmin,
    Unsupported,
    Failed(String),
}

/// صفحة السجل 02h: ‏512 بايت
pub fn from_nvme(log: &[u8]) -> Option<DiskHealth> {
    let b = log.get(..512).filter(|b| b.iter().any(|x| *x != 0))?;
    // العدادات 128 بت، وأي رقم حقيقي بيوسع بـ 64
    let count = |at: usize| u64::try_from(u128::from_le_bytes(b[at..at + 16].try_into().unwrap())).ok();
    let kelvin = u16::from_le_bytes([b[1], b[2]]) as i32;
    use Warning::*;
    Some(DiskHealth {
        life_left_pct: Some(100u8.saturating_sub(b[5])),
        power_on_hours: count(128),
        // الوحدة ألف قطاع
        written_bytes: count(48).and_then(|n| n.checked_mul(512_000)),
        temp_c: (kelvin > 0).then_some(kelvin - 273),
        media_errors: count(160),
        read_bytes: count(32).and_then(|n| n.checked_mul(512_000)),
        power_cycles: count(112),
        unsafe_shutdowns: count(144),
        spare_pct: Some(b[3]),
        spare_limit_pct: Some(b[4]),
        spinning: Some(false),
        attributes: vec![],
        warnings: [Spare, Temperature, Reliability, ReadOnly, Backup]
            .into_iter()
            .enumerate()
            .filter(|(bit, _)| b[0] >> bit & 1 == 1)
            .map(|(_, w)| w)
            .collect(),
    })
}

/// قطاع قيم SMART وقطاع الحدود: كل واحد 512 بايت
/// العمر الباقي من `with_life`: كل شركة بتكتبه بسطر مختلف
pub fn from_ata(data: &[u8], thresholds: &[u8]) -> Option<DiskHealth> {
    let list = |b: &'_ [u8]| -> Option<Vec<[u8; 12]>> {
        Some(b.get(2..362)?.as_chunks().0.iter().copied().filter(|c: &[u8; 12]| c[0] != 0).collect())
    };
    let (values, limits) = (list(data)?, list(thresholds).unwrap_or_default());
    if values.is_empty() {
        return None;
    }
    let raw = |id: u8, bytes: usize| {
        let a = values.iter().find(|a| a[0] == id)?;
        let mut n = [0u8; 8];
        n[..bytes].copy_from_slice(&a[5..5 + bytes]);
        Some(u64::from_le_bytes(n))
    };
    let failing = values.iter().any(|a| {
        let limit = limits.iter().find(|l| l[0] == a[0]).map_or(0, |l| l[1]);
        a[1] & 1 == 1 && limit > 0 && a[3] <= limit
    });
    let mut warnings = vec![];
    if failing {
        warnings.push(Warning::Predicted);
    }
    warnings.extend(raw(5, 4).filter(|n| *n > 0).map(Warning::Reallocated));
    warnings.extend(raw(197, 4).filter(|n| *n > 0).map(Warning::Pending));
    Some(DiskHealth {
        power_on_hours: raw(9, 4),
        temp_c: raw(194, 1).or_else(|| raw(190, 1)).filter(|t| *t > 0).map(|t| t as i32),
        power_cycles: raw(12, 4),
        attributes: values
            .iter()
            .map(|a| {
                let mut n = [0u8; 8];
                n[..6].copy_from_slice(&a[5..11]);
                let limit = limits.iter().find(|l| l[0] == a[0]).map_or(0, |l| l[1]);
                Attribute { id: a[0], value: a[3], worst: a[4], limit, raw: u64::from_le_bytes(n) }
            })
            .collect(),
        warnings,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvme() -> [u8; 512] {
        let mut b = [0u8; 512];
        b[1..3].copy_from_slice(&310u16.to_le_bytes());
        b[3] = 100;
        b[5] = 3;
        b[48..64].copy_from_slice(&20_000_000u128.to_le_bytes());
        b[128..144].copy_from_slice(&5321u128.to_le_bytes());
        b[160..176].copy_from_slice(&2u128.to_le_bytes());
        b
    }

    #[test]
    fn healthy_nvme() {
        assert_eq!(
            from_nvme(&nvme()).unwrap(),
            DiskHealth {
                life_left_pct: Some(97),
                power_on_hours: Some(5321),
                written_bytes: Some(10_240_000_000_000),
                temp_c: Some(37),
                media_errors: Some(2),
                read_bytes: Some(0),
                power_cycles: Some(0),
                unsafe_shutdowns: Some(0),
                spare_pct: Some(100),
                spare_limit_pct: Some(0),
                spinning: Some(false),
                ..Default::default()
            }
        );
    }

    /// ‏Hard Disk Sentinel بياخد الأقل بين العمر الباقي والخلايا الاحتياطية
    #[test]
    fn nvme_health_is_the_lower_of_life_and_spare() {
        for (used, spare, want) in [(1, 87, 87), (0, 100, 100), (13, 100, 87), (30, 90, 70), (255, 100, 0)] {
            let mut b = nvme();
            (b[5], b[3]) = (used, spare);
            assert_eq!(from_nvme(&b).unwrap().percent(), Some(want), "{used} {spare}");
        }
    }

    #[test]
    fn worn_out_nvme_is_zero_not_negative() {
        let mut b = nvme();
        b[5] = 130;
        assert_eq!(from_nvme(&b).unwrap().life_left_pct, Some(0));
    }

    #[test]
    fn nvme_warning_bits() {
        let mut b = nvme();
        b[0] = 0b1_1111;
        use Warning::*;
        assert_eq!(from_nvme(&b).unwrap().warnings, [Spare, Temperature, Reliability, ReadOnly, Backup]);
    }

    #[test]
    fn empty_or_short_log_is_refused() {
        assert_eq!(from_nvme(&[0; 512]), None);
        assert_eq!(from_nvme(&nvme()[..100]), None);
        assert_eq!(from_ata(&[0; 512], &[0; 512]), None);
        assert_eq!(from_ata(&[0; 10], &[0; 512]), None);
    }

    /// (الرقم، يعني عطل قريب، القيمة، الخام، الحد)
    fn ata(list: &[(u8, bool, u8, u64, u8)]) -> ([u8; 512], [u8; 512]) {
        let (mut d, mut t) = ([0u8; 512], [0u8; 512]);
        for (i, &(id, prefail, value, raw, limit)) in list.iter().enumerate() {
            let at = 2 + i * 12;
            d[at] = id;
            d[at + 1] = prefail as u8;
            d[at + 3] = value;
            d[at + 5..at + 11].copy_from_slice(&raw.to_le_bytes()[..6]);
            t[at] = id;
            t[at + 1] = limit;
        }
        (d, t)
    }

    #[test]
    fn ata_values() {
        let (d, t) = ata(&[
            (5, true, 100, 8, 10),
            (9, false, 90, 12_345, 0),
            (194, false, 60, 0x0014_0000_0028, 0),
            (197, false, 100, 2, 0),
        ]);
        let h = from_ata(&d, &t).unwrap();
        assert_eq!((h.power_on_hours, h.temp_c, h.life_left_pct), (Some(12_345), Some(40), None));
        assert_eq!(h.warnings, [Warning::Reallocated(8), Warning::Pending(2)]);
    }

    fn drive(list: &[(u8, u64)]) -> DiskHealth {
        let all: Vec<_> = list.iter().map(|(id, raw)| (*id, false, 100, *raw, 0)).collect();
        let (d, t) = ata(&all);
        from_ata(&d, &t).unwrap()
    }

    /// أمثلة صفحة Hard Disk Sentinel (الطريقة الافتراضية)
    #[test]
    fn health_is_counted_like_sentinel() {
        for (list, want) in [
            (vec![(3, 0), (5, 2)], 98),
            (vec![(3, 0), (5, 2), (197, 5)], 95),
            (vec![(3, 0), (198, 512)], 30),
            (vec![(3, 0), (5, 9999), (197, 9999)], 16),
            (vec![(3, 0), (9, 50_000)], 100),
            // ‏Seagate بتكتب بـ 7 رقم مركّب، و16 بت بس من كل رقم
            (vec![(7, 0x1234_5678), (5, 0x0001_0000)], 100),
        ] {
            assert_eq!(drive(&list).percent(), Some(want), "{list:?}");
        }
        assert_eq!(drive(&[(3, 0), (5, 2), (197, 5)]).losses(), [(5, 2, 2.0), (197, 5, 3.0)]);
        let predicted = DiskHealth { warnings: vec![Warning::Predicted], ..drive(&[(3, 0)]) };
        assert_eq!(predicted.percent(), Some(30));
    }

    #[test]
    fn a_solid_state_drive_that_hides_its_life_has_no_percent() {
        assert_eq!(drive(&[(9, 100), (12, 5)]).percent(), None);
        assert_eq!(drive(&[(9, 100), (5, 3)]).percent(), Some(97));
        assert_eq!(from_nvme(&nvme()).unwrap().percent(), Some(97));
    }

    #[test]
    fn solid_state_life_is_read_only_where_its_meaning_is_known() {
        let life = |model: &str, id, value| {
            let (d, t) = ata(&[(9, false, 100, 5, 0), (id, false, value, 0, 0)]);
            from_ata(&d, &t).unwrap().with_life(model, &[], &[]).life_left_pct
        };
        for (model, id) in [
            ("Samsung SSD 860 EVO 500GB", 177),
            ("INTEL SSDSC2BW240A4", 233),
            ("CT500MX500SSD1", 202),
            ("Micron_1100_MTFDDAK256TBN", 202),
            ("KINGSTON SA400S37240G", 231),
        ] {
            assert_eq!(life(model, id, 88), Some(88), "{model}");
        }
        assert_eq!(life("KINGSTON SA400S37240G", 177, 88), None);
        assert_eq!(life("WDC WDS500G2B0A", 231, 88), None, "مش أكيد");
        assert_eq!(life("Samsung SSD 860 EVO 500GB", 177, 200), None);
        // هارد بيلف: 231 حرارة
        let (d, t) = ata(&[(3, false, 100, 5, 0), (231, false, 60, 0, 0)]);
        assert_eq!(from_ata(&d, &t).unwrap().with_life("KINGSTON", &[], &[]).life_left_pct, None);
    }

    /// ‏Device Statistics، صفحة 7: معيار ATA لكل الشركات
    #[test]
    fn the_standard_wear_page_wins() {
        let mut page = [0u8; 512];
        (page[0], page[2], page[8], page[15]) = (1, 7, 12, 0b1100_0000);
        let ssd = || drive(&[(9, 100)]);
        assert_eq!(ssd().with_life("WDC WDS500G2B0A", &[], &page).life_left_pct, Some(88));
        page[8] = 130;
        assert_eq!(ssd().with_life("", &[], &page).life_left_pct, Some(0));
        for (at, value) in [(15, 0b1000_0000), (15, 0), (2, 1)] {
            let mut p = page;
            p[at] = value;
            assert_eq!(ssd().with_life("", &[], &p).life_left_pct, None, "{at}");
        }
    }

    #[test]
    fn a_solid_state_drive_with_spinning_lines_is_still_solid_state() {
        let odd = || drive(&[(3, 0), (10, 0), (9, 100)]);
        assert_eq!(odd().percent(), Some(100), "بدون أي دليل ثاني منحسبه بيلف");
        let mut card = [0u8; 512];
        card[434] = 1;
        assert_eq!(odd().with_life("NEW BRAND SSD", &card, &[]).percent(), None);
        assert_eq!(DiskHealth { spinning: Some(false), ..odd() }.percent(), None);
        (card[434], card[435]) = (0x20, 0x1C); // 7200
        assert_eq!(odd().with_life("X", &card, &[]).spinning, Some(true));
        (card[434], card[435]) = (0, 0);
        assert_eq!(odd().with_life("X", &card, &[]).spinning, None);
    }

    #[test]
    fn every_line_of_the_drive_log_is_kept() {
        let (d, t) = ata(&[(5, true, 100, 8, 10), (190, false, 60, 0x1400_0000_0028, 45)]);
        let h = from_ata(&d, &t).unwrap();
        assert_eq!(h.attributes.len(), 2);
        assert_eq!(h.attributes[1], Attribute { id: 190, value: 60, worst: 0, limit: 45, raw: 0x1400_0000_0028 });
        let mut b = nvme();
        (b[4], b[32], b[112], b[144]) = (10, 1, 9, 4);
        let h = from_nvme(&b).unwrap();
        assert_eq!((h.spare_pct, h.spare_limit_pct, h.read_bytes), (Some(100), Some(10), Some(512_000)));
        assert_eq!((h.power_cycles, h.unsafe_shutdowns), (Some(9), Some(4)));
    }

    #[test]
    fn ata_failure_is_the_drives_own_prediction() {
        let (d, t) = ata(&[(5, true, 10, 0, 10)]);
        assert_eq!(from_ata(&d, &t).unwrap().warnings, [Warning::Predicted]);
        // قيمة عمر واصلة حدها مش توقع عطل
        let (d, t) = ata(&[(9, false, 1, 90_000, 1)]);
        assert_eq!(from_ata(&d, &t).unwrap().warnings, []);
    }
}
