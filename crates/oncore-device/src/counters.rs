//! أسماء عدادات ويندوز (PDH): من وين جاي كل رقم.
use std::collections::BTreeMap;

/// ‏"0 C: D:" يعني الهارد رقم 0
pub fn disk_index(instance: &str) -> Option<u32> {
    instance.split(' ').next()?.parse().ok()
}

/// ‏"pid_1234_luid_0x00000000_0x0000D3A1_phys_0_eng_0_engtype_3D": الكرت (LUID)، والمحرّك جوّاه
pub fn gpu_engine(instance: &str) -> Option<(u64, u32)> {
    let mut parts = instance.split('_').skip_while(|p| *p != "luid").skip(1);
    let mut half = || u64::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    let luid = half()? << 32 | half()?;
    let engine = instance.split("_eng_").nth(1)?.split('_').next()?.parse().ok()?;
    Some((luid, engine))
}

/// استخدام كل كرت: كل محرّك مجموع البرامج اللي عليه، والكرت أكثر محرّك مشغول (مثل Task Manager)
pub fn gpu_usage<'a>(readings: impl IntoIterator<Item = (&'a str, f64)>) -> BTreeMap<u64, f64> {
    let mut engines = BTreeMap::<(u64, u32), f64>::new();
    for (name, pct) in readings {
        if let Some(key) = gpu_engine(name) {
            *engines.entry(key).or_default() += pct;
        }
    }
    let mut cards = BTreeMap::<u64, f64>::new();
    for ((luid, _), pct) in engines {
        let top = cards.entry(luid).or_default();
        *top = top.max(pct.min(100.0));
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_names() {
        assert_eq!(disk_index("0 C: D:"), Some(0));
        assert_eq!(disk_index("12"), Some(12));
        assert_eq!(disk_index("_Total"), None);
    }

    #[test]
    fn gpu_names() {
        assert_eq!(gpu_engine("pid_1234_luid_0x00000000_0x0000D3A1_phys_0_eng_3_engtype_VideoDecode"), Some((0xD3A1, 3)));
        assert_eq!(gpu_engine("pid_4_luid_0x00000001_0x00000002_phys_0_eng_0_engtype_3D"), Some((0x1_0000_0002, 0)));
        assert_eq!(gpu_engine("pid_4_luid_broken"), None);
    }

    #[test]
    fn busiest_engine_wins() {
        let name = |pid: u32, luid: &str, eng: u32| format!("pid_{pid}_luid_0x00000000_{luid}_phys_0_eng_{eng}_engtype_X");
        let rows = [
            (name(1, "0x0000000A", 0), 30.0),
            (name(2, "0x0000000A", 0), 25.0),
            (name(1, "0x0000000A", 1), 40.0),
            (name(1, "0x0000000B", 0), 70.0),
            (name(2, "0x0000000B", 0), 70.0),
        ];
        let use_ = gpu_usage(rows.iter().map(|(n, v)| (n.as_str(), *v)));
        assert_eq!(use_, BTreeMap::from([(10, 55.0), (11, 100.0)]));
    }
}
