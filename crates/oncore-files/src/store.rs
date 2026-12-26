//! مجلد النتائج: جنب البرنامج، وإذا ما بيسمح بالمستندات. القراءة من الاثنين.
use crate::Res;
use oncore_device::record::{Listing, Record};
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "oncore-check-results";

pub struct Store(Vec<PathBuf>);

impl Store {
    /// `places`: وين ممكن يكون المجلد، بالترتيب
    pub fn new(places: impl IntoIterator<Item = PathBuf>) -> Self {
        Self(places.into_iter().map(|p| p.join(FOLDER)).collect())
    }

    /// `over`: ملف نفس التشغيلة، وبينكتب مكانه
    pub fn save(&self, r: &Record, over: Option<&Path>) -> Res<PathBuf> {
        todo!("{r:?} {over:?}")
    }

    /// أول مجلد بيسمح بالكتابة، وبينعمل إذا مش موجود
    pub fn folder(&self) -> Res<PathBuf> {
        todo!()
    }

    pub fn list(&self) -> Listing {
        todo!()
    }

    /// ملف من المجلد نفسه بس
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        todo!("{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oncore_device::model::{Machine, Section, System};
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("oncore-files-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn record(model: &str, saved: &str) -> Record {
        let mut r = Record { saved: saved.into(), ..Default::default() };
        let system = System { model: Some(model.into()), ..Default::default() };
        r.snapshot.machine = Section::Ready(Machine { system, ..Default::default() });
        r
    }

    fn name(p: &Path) -> String {
        p.file_name().unwrap().to_str().unwrap().into()
    }

    #[test]
    fn saved_results_come_back_newest_first() {
        let t = Temp::new();
        let store = Store::new([t.0.clone()]);
        assert_eq!(store.list(), Listing::default());
        let (old, new) = (record("A", "2026-12-25 09:00"), record("B", "2026-12-26 08:00"));
        let paths = [store.save(&old, None).unwrap(), store.save(&new, None).unwrap()];
        let all = store.list().all;
        assert_eq!(all.iter().map(|s| (&s.name, &s.record)).collect::<Vec<_>>(), [(&name(&paths[1]), &new), (&name(&paths[0]), &old)]);
        assert_eq!(store.find(&all[0].name), Some(paths[1].clone()));
    }

    #[test]
    fn a_broken_file_hides_nothing() {
        let t = Temp::new();
        let store = Store::new([t.0.clone()]);
        let good = store.save(&record("A", "2026-12-25 09:00"), None).unwrap();
        for (file, text) in [("bad.json", "{"), ("list.json", "[1]"), ("notes.txt", "{")] {
            fs::write(good.with_file_name(file), text).unwrap();
        }
        let l = store.list();
        assert_eq!((l.all.len(), l.broken), (1, 2));
    }

    #[test]
    fn a_read_only_place_is_passed_over() {
        let t = Temp::new();
        // ملف مكان المجلد: ما بينعمل جوّاه إشي، على أي نظام
        let blocked = t.0.join("file");
        fs::write(&blocked, "").unwrap();
        let store = Store::new([blocked, t.0.clone()]);
        let saved = store.save(&record("A", "2026-12-25 09:00"), None).unwrap();
        assert_eq!(saved.parent().unwrap(), t.0.join(FOLDER));
        assert_eq!(store.list().all.len(), 1);
        assert!(Store::new([t.0.join("file")]).save(&record("A", ""), None).is_err());
    }

    #[test]
    fn names_are_safe_and_different() {
        let t = Temp::new();
        let store = Store::new([t.0.clone()]);
        let r = record("HP / Victus: 15*? \"لابتوب\" <x>|\\", "2026-12-26 21:40");
        let (a, b) = (store.save(&r, None).unwrap(), store.save(&r, None).unwrap());
        assert_ne!(a, b);
        for n in [name(&a), name(&b)] {
            assert!(!n.contains(|c| "<>:\"/\\|?* ".contains(c)), "{n}");
            assert!(n.starts_with("2026-12-26-2140-HP-Victus-15-لابتوب-x") && n.ends_with(".json"), "{n}");
        }
        let long = store.save(&record(&"س".repeat(500), "2026-12-26 21:40"), None).unwrap();
        assert!(name(&long).chars().count() < 100);
    }

    #[test]
    fn saving_again_updates_the_same_file() {
        let t = Temp::new();
        let store = Store::new([t.0.clone()]);
        let first = store.save(&record("A", "2026-12-26 21:40"), None).unwrap();
        let later = record("A", "2026-12-26 22:10");
        assert_eq!(store.save(&later, Some(&first)).unwrap(), first);
        let l = store.list();
        assert_eq!((l.all.len(), &l.all[0].record, l.broken), (1, &later, 0));
    }

    #[test]
    fn only_files_of_the_folder_can_be_asked_for() {
        let t = Temp::new();
        let store = Store::new([t.0.clone()]);
        store.save(&record("A", "2026-12-26 21:40"), None).unwrap();
        fs::write(t.0.join("x.json"), "{}").unwrap();
        for bad in ["../x.json", "x.json", "", ".", ".."] {
            assert_eq!(store.find(bad), None, "{bad}");
        }
    }
}
