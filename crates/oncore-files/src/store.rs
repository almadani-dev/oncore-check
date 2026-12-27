//! مجلد النتائج: جنب البرنامج، وإذا ما بيسمح بالمستندات. القراءة من الاثنين.
use crate::Res;
use oncore_device::record::{About, Listing, Record, Saved};
use std::fs;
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
        let json = serde_json::to_string_pretty(r).map_err(text)?;
        let path = match over {
            Some(p) => p.to_path_buf(),
            None => {
                let (folder, name) = (self.folder()?, name(r));
                let mut path = folder.join(format!("{name}.json"));
                for n in 2.. {
                    if !path.exists() {
                        break;
                    }
                    path = folder.join(format!("{name}-{n}.json"));
                }
                path
            }
        };
        // ملف جنبه وبعدها تبديل: إذا انقطعت الكهربا بالنص، القديم بيضل سليم
        let half = path.with_extension("part");
        fs::write(&half, &json).and_then(|()| fs::rename(&half, &path)).map_err(text)?;
        Ok(path)
    }

    /// أول مجلد بيسمح بالكتابة، وبينعمل إذا مش موجود
    pub fn folder(&self) -> Res<PathBuf> {
        let mut last = "no folder".to_string();
        for f in &self.0 {
            // المجلد ممكن يكون موجود على فلاشة مقفولة، فالتجربة بالكتابة نفسها
            let probe = f.join(".probe");
            match fs::create_dir_all(f).and_then(|()| fs::write(&probe, "")) {
                Ok(()) => {
                    let _ = fs::remove_file(probe);
                    return Ok(f.clone());
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    }

    pub fn list(&self) -> Listing {
        let mut l = Listing::default();
        for path in self.files().filter(|p| p.extension().is_some_and(|e| e == "json")) {
            match (read(&path), path.file_name().and_then(|n| n.to_str())) {
                (Some(record), Some(name)) => l.all.push(Saved { name: name.into(), record }),
                _ => l.broken += 1,
            }
        }
        l.all.sort_by(|a, b| (&b.record.saved, &b.name).cmp(&(&a.record.saved, &a.name)));
        l
    }

    /// ملف من المجلد نفسه بس
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        self.files().find(|p| p.file_name().is_some_and(|n| n == name))
    }

    fn files(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.0.iter().filter_map(|f| fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path()).filter(|p| p.is_file())
    }
}

pub fn read(path: &Path) -> Option<Record> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// الوقت والموديل، بحروف مسموحة على ويندوز. العربي مسموح
fn name(r: &Record) -> String {
    let monitor = r.snapshot.monitors.ready().and_then(|m| m.first()).and_then(|m| m.name.clone());
    let title = match &r.about {
        About::Machine => r.snapshot.machine.ready().and_then(|m| m.system.title()),
        About::Monitor(model) => monitor.or(Some(model.clone())),
        About::Drive(_) => r.snapshot.disks.ready().and_then(|d| d.disks.first()?.friendly_name.clone()),
    };
    let time = r.saved.replace(':', "");
    let all = format!("{time} {}", title.unwrap_or_default());
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.join("-").chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oncore_device::model::{Machine, Section, System};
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
