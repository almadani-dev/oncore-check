//! أرقام محسوبة من القراءات.
use crate::model::{Battery, Disk, Disks, Monitor, Ram, System};

/// بيشيل الفراغات، والكلام اللي بتحطه المصانع بدل الاسم الحقيقي
pub fn clean(s: &str) -> Option<String> {
    const JUNK: [&str; 12] = [
        "to be filled by o.e.m.",
        "to be filled by oem",
        "default string",
        "system product name",
        "system manufacturer",
        "system serial number",
        "not applicable",
        "not specified",
        "unknown",
        "none",
        "n/a",
        "0",
    ];
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty() && !JUNK.contains(&s.to_ascii_lowercase().as_str())).then(|| s.into())
}

impl Battery {
    /// السعة الحالية من الأصلية. البطارية الجديدة ممكن تكون فوق الأصلية، فأعلى إشي 100
    pub fn health_pct(&self) -> Option<f64> {
        let (full, design) = (self.full_mwh?, self.design_mwh.filter(|d| *d > 0)?);
        Some((full as f64 / design as f64 * 100.0).min(100.0))
    }
}

impl Ram {
    pub fn total_bytes(&self) -> u64 {
        self.modules.iter().filter_map(|m| m.capacity).sum()
    }

    pub fn empty_slots(&self) -> Option<u32> {
        Some(self.slots?.saturating_sub(self.modules.len() as u32))
    }

    /// جدول SMBIOS 7.18.2
    pub fn kind(&self) -> Option<&'static str> {
        Some(match self.modules.first()?.smbios_memory_type? {
            24 => "DDR3",
            26 => "DDR4",
            27 => "LPDDR",
            28 => "LPDDR2",
            29 => "LPDDR3",
            30 => "LPDDR4",
            34 => "DDR5",
            35 => "LPDDR5",
            _ => return None,
        })
    }
}

impl Disks {
    /// الهارد اللي عليه ويندوز
    pub fn system(&self) -> Option<&Disk> {
        let index = self.volumes.iter().find(|v| v.device_id.as_deref() == Some("C:"))?.disk;
        self.disks.iter().find(|x| x.index == index)
    }
}

impl Monitor {
    pub fn inches(&self) -> Option<f64> {
        let (w, h) = (self.width_cm.filter(|w| *w > 0)?, self.height_cm.filter(|h| *h > 0)?);
        Some((w as f64).hypot(h as f64) / 2.54)
    }

    /// شاشة اللابتوب نفسه: LVDS، ‏DisplayPort داخلي، UDI داخلي، أو INTERNAL
    pub fn internal(&self) -> bool {
        matches!(self.connection, Some(6 | 11 | 13 | 0x8000_0000))
    }

    /// شغالة على دقة أو تردد أقل من قدرتها
    pub fn below_best(&self) -> bool {
        let (Some(now), Some(best)) = (self.current, self.best) else { return false };
        // الشاشة الملفوفة بالطول نفس الدقة
        now.width.max(now.height) < best.width.max(best.height)
            || now.width.min(now.height) < best.width.min(best.height)
            || now.hz + 1.0 < best.hz
    }
}

/// ‏"12th Gen Intel(R) Core(TM) i7-12700H" ← ‏"Core i7-12700H"
pub fn short_cpu(name: &str) -> String {
    let name = name.replace("(R)", "").replace("(TM)", "");
    let start = ["Core", "Ryzen", "Xeon", "Celeron", "Pentium", "Athlon"]
        .iter()
        // ‏"80-Core" مش اسم عيلة
        .filter_map(|k| name.match_indices(k).map(|(i, _)| i).find(|i| *i == 0 || name[..*i].ends_with(' ')))
        .min()
        .unwrap_or(0);
    let words: Vec<&str> = name[start..].split_whitespace().take_while(|w| !["CPU", "with", "@"].contains(w)).collect();
    // ‏"6-Core Processor" بالآخر
    let end = words.iter().position(|w| w.ends_with("-Core")).unwrap_or(words.len());
    words[..end].join(" ")
}

impl System {
    /// الاسم اللي بيعرفه الناس، ومعه الشركة
    pub fn title(&self) -> Option<String> {
        let maker = self.manufacturer.as_deref().and_then(clean).map(|m| match m.to_ascii_lowercase() {
            l if l.contains("lenovo") => "Lenovo".into(),
            l if l.contains("asus") => "ASUS".into(),
            l if l.starts_with("hp") || l.contains("hewlett") => "HP".into(),
            _ => m.trim_end_matches(" Inc.").trim_end_matches(" Corporation").to_string(),
        });
        let model = self.model.as_deref().and_then(clean);
        // لينوفو بتحط رقم المصنع مكان الاسم، والاسم بالعيلة
        let name = match (maker.as_deref(), self.system_family.as_deref().and_then(clean), &model) {
            (Some("Lenovo"), Some(family), Some(model)) => Some(format!("{family} ({model})")),
            _ => model,
        };
        match (maker, name) {
            (Some(m), Some(n)) if n.to_ascii_lowercase().contains(&m.to_ascii_lowercase()) => Some(n),
            (Some(m), Some(n)) => Some(format!("{m} {n}")),
            (m, n) => n.or(m),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, Module};

    #[test]
    fn processor_names_are_short() {
        for (long, short) in [
            ("12th Gen Intel(R) Core(TM) i7-12700H", "Core i7-12700H"),
            ("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz", "Core i5-8250U"),
            ("AMD Ryzen 7 5800H with Radeon Graphics", "Ryzen 7 5800H"),
            ("Intel(R) Core(TM) Ultra 7 155H", "Core Ultra 7 155H"),
            ("AMD Ryzen 5 3600 6-Core Processor", "Ryzen 5 3600"),
            ("Snapdragon X Elite", "Snapdragon X Elite"),
            ("AMD EPYC 9V74 80-Core Processor", "AMD EPYC 9V74"),
        ] {
            assert_eq!(short_cpu(long), short);
        }
    }

    #[test]
    fn computer_title() {
        let t = |maker: &str, model: &str, family: &str| {
            let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
            System { manufacturer: some(maker), model: some(model), system_family: some(family), ..Default::default() }.title()
        };
        assert_eq!(t("HP", "Victus by HP Gaming Laptop 15-fa0xxx", "103C_5335M7 HP Victus").as_deref(), Some("Victus by HP Gaming Laptop 15-fa0xxx"));
        assert_eq!(t("Dell Inc.", "Latitude 5420", "Latitude").as_deref(), Some("Dell Latitude 5420"));
        // لينوفو بتحط رقم المصنع مكان الاسم
        assert_eq!(t("LENOVO", "82JU", "Legion 5 15ACH6H").as_deref(), Some("Lenovo Legion 5 15ACH6H (82JU)"));
        assert_eq!(t("LENOVO", "82JU", "").as_deref(), Some("Lenovo 82JU"));
        assert_eq!(t("", "", ""), None);
        assert_eq!(t("ASUSTeK COMPUTER INC.", "", "").as_deref(), Some("ASUS"));
    }

    fn battery(full: u64, design: u64) -> Battery {
        Battery { full_mwh: Some(full), design_mwh: Some(design), ..Default::default() }
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean("99U5700-034.A00G    ").as_deref(), Some("99U5700-034.A00G"));
        for junk in ["", "   ", "To Be Filled By O.E.M.", "Default string", "System Product Name", "None", "0"] {
            assert_eq!(clean(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn battery_health() {
        assert_eq!(battery(44987, 52552).health_pct().map(f64::round), Some(86.0));
        assert_eq!(battery(53000, 52552).health_pct(), Some(100.0));
        assert_eq!(battery(44987, 0).health_pct(), None);
        assert_eq!(Battery::default().health_pct(), None);
    }

    #[test]
    fn ram_summary() {
        let stick = |gb: u64, kind| Module { capacity: Some(gb << 30), smbios_memory_type: Some(kind), ..Default::default() };
        let ram = |kind| Ram { slots: Some(2), max_kb: None, modules: vec![stick(8, kind), stick(16, kind)] };
        assert_eq!(ram(26).total_bytes(), 24 << 30);
        assert_eq!(ram(26).empty_slots(), Some(0));
        assert_eq!((ram(26).kind(), ram(34).kind(), ram(35).kind()), (Some("DDR4"), Some("DDR5"), Some("LPDDR5")));
        assert_eq!(Ram { slots: Some(1), modules: ram(26).modules, max_kb: None }.empty_slots(), Some(0));
    }

    #[test]
    fn screen_size_and_mode() {
        let mode = |w, h, hz| Some(Mode { width: w, height: h, hz });
        let mut m = Monitor { width_cm: Some(34), height_cm: Some(19), connection: Some(0x8000_0000), ..Default::default() };
        assert_eq!(m.inches().map(|i| (i * 10.0).round() / 10.0), Some(15.3));
        assert!(m.internal());
        m.connection = Some(5);
        assert!(!m.internal());
        assert_eq!(Monitor { width_cm: Some(0), height_cm: Some(0), ..Default::default() }.inches(), None);
        m.best = mode(1920, 1080, 144.0);
        m.current = mode(1920, 1080, 143.98);
        assert!(!m.below_best());
        m.current = mode(1920, 1080, 60.0);
        assert!(m.below_best());
        m.current = mode(1280, 720, 144.0);
        assert!(m.below_best());
        // شاشة ملفوفة بالطول
        m.current = mode(1080, 1920, 144.0);
        assert!(!m.below_best());
        m.best = None;
        assert!(!m.below_best());
    }
}
