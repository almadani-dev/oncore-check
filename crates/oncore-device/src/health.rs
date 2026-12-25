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
    pub warnings: Vec<Warning>,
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
        warnings: [Spare, Temperature, Reliability, ReadOnly, Backup]
            .into_iter()
            .enumerate()
            .filter(|(bit, _)| b[0] >> bit & 1 == 1)
            .map(|(_, w)| w)
            .collect(),
    })
}

/// قطاع قيم SMART وقطاع الحدود: كل واحد 512 بايت
/// العمر الباقي ما بينحسب: كل شركة بتكتبه برقم مختلف
pub fn from_ata(data: &[u8], thresholds: &[u8]) -> Option<DiskHealth> {
    let list = |b: &'_ [u8]| -> Option<Vec<[u8; 12]>> {
        Some(b.get(2..362)?.chunks_exact(12).map(|c| c.try_into().unwrap()).filter(|c: &[u8; 12]| c[0] != 0).collect())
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
        life_left_pct: None,
        power_on_hours: raw(9, 4),
        written_bytes: None,
        temp_c: raw(194, 1).or_else(|| raw(190, 1)).filter(|t| *t > 0).map(|t| t as i32),
        media_errors: None,
        warnings,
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
                warnings: vec![],
            }
        );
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

    #[test]
    fn ata_failure_is_the_drives_own_prediction() {
        let (d, t) = ata(&[(5, true, 10, 0, 10)]);
        assert_eq!(from_ata(&d, &t).unwrap().warnings, [Warning::Predicted]);
        // قيمة عمر واصلة حدها مش توقع عطل
        let (d, t) = ata(&[(9, false, 1, 90_000, 1)]);
        assert_eq!(from_ata(&d, &t).unwrap().warnings, []);
    }
}
