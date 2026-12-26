//! جدول إكسل من اليمين للشمال. الكلام والعناوين بيجوا من الواجهة.
use crate::Res;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cell {
    Text(String),
    Number(f64),
    Empty,
}

/// أول سطر عناوين
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
}

pub fn write(path: &Path, sheets: &[Sheet]) -> Res<()> {
    todo!("{path:?} {sheets:?}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn workbook_reads_right_to_left_and_never_runs_text() {
        let path = std::env::temp_dir().join(format!("oncore-excel-{}.xlsx", std::process::id()));
        let text = |s: &str| Cell::Text(s.into());
        let rows = vec![vec![text("الجهاز"), text("المعدل")], vec![text("=1+1"), Cell::Number(97.0)], vec![text("00123"), Cell::Empty]];
        write(&path, &[Sheet { name: "الأجهزة".into(), rows }, Sheet { name: "الشاشات".into(), rows: vec![] }]).unwrap();

        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut part = |name: &str| {
            let mut s = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
            s
        };
        let (sheet, strings, book) = (part("xl/worksheets/sheet1.xml"), part("xl/sharedStrings.xml"), part("xl/workbook.xml"));
        assert!(sheet.contains("rightToLeft=\"1\"") && sheet.contains("<v>97</v>"), "{sheet}");
        assert!(!sheet.contains("<f>") && strings.contains("=1+1") && strings.contains("00123"), "{sheet} {strings}");
        assert!(book.contains("الأجهزة") && book.contains("الشاشات"), "{book}");
        std::fs::remove_file(path).unwrap();
    }
}
