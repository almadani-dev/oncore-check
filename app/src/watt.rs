//! «كم واط» جوّا البرنامج: نفس محرّك القياس. بيبلّش أول ما المستخدم يفتح تبويبه، وبيوقف مع البرنامج.
//! قبلها ما بنكتب إشي، عشان ما نترك ملفات من كل جهاز انفحص.
use crate::{
    reader::{lock, State},
    results::places,
    Shared,
};
use kamwatt_core::{
    accounting::{Meter, Sample},
    config::{load_json, parse_number, save_json, Config},
    sensors::{unix_now, Sampler},
    store::{Point, Store},
};
use oncore_device::model::Section;
use oncore_files::{store::Store as Results, Res};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const EVERY: Duration = Duration::from_secs(2);
const SAVE_EVERY: Duration = Duration::from_secs(15);
const FOLDER: &str = "kam-watt";

pub struct Watt {
    meter: Mutex<Meter>,
    store: Mutex<Store>,
    /// فاضي بالعرض: ما بينحفظ إشي
    files: Option<Files>,
    /// ليش آخر حفظ ما زبط
    trouble: Mutex<Option<String>>,
}

/// السعر والعملة لكل الأجهزة، والقياس لكل جهاز لحاله
struct Files {
    config: PathBuf,
    machine: PathBuf,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// اسم ثابت للجهاز بين تشغيلة وتشغيلة (FNV-1a)، بدون رقمه التسلسلي
pub fn machine_folder(s: &State) -> String {
    // التبويب ممكن ينفتح قبل ما نعرف أي جهاز هاد، ووقتها كل الأجهزة بتصير بمجلد واحد
    let start = Instant::now();
    while s.snapshot().machine == Section::Reading && start.elapsed() < Duration::from_secs(12) {
        sleep(Duration::from_millis(100));
    }
    let snapshot = s.snapshot();
    let machine = snapshot.machine.ready();
    let id = machine.map(|m| format!("{:?} {:?} {:?}", m.bios.serial, m.system.model, m.board.product));
    let id = format!("{id:?} {:?}", std::env::var("COMPUTERNAME"));
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

impl Watt {
    fn open(folder: &Path, machine: &str) -> Res<Self> {
        let root = folder.join(FOLDER);
        let files = Files { config: root.join("config.json"), machine: root.join(machine) };
        std::fs::create_dir_all(&files.machine).map_err(text)?;
        let db = files.machine.join("meter.db");
        let store = Store::open(&db).or_else(|_| {
            // قاعدة تالفة: بنخلّيها على جنب. المجاميع بملف ثاني
            let _ = std::fs::rename(&db, files.machine.join("meter.db.bad"));
            Store::open(&db)
        });
        let config: Config = load_json(&files.config);
        let (hours, calib) = (load_json(&files.machine.join("hourly.json")), load_json(&files.machine.join("state.json")));
        Ok(Self {
            meter: Mutex::new(Meter::new(config.sanitized(), hours, calib, unix_now())),
            store: Mutex::new(store.map_err(text)?),
            files: Some(files),
            trouble: Mutex::default(),
        })
    }

    /// ساعتين تمثيليات، وبعدهم بيكمّل لحاله
    fn demo() -> Res<Self> {
        let mut meter = Meter::new(Config::default(), Default::default(), Default::default(), unix_now());
        let mut store = Store::open(Path::new(":memory:")).map_err(text)?;
        let now = unix_now();
        for i in 0..3600 {
            let t = now - (3600 - i) as f64 * 2.0;
            if let Some(i) = meter.process(&demo_sample(t), t) {
                store.record(&i);
            }
        }
        Ok(Self { meter: Mutex::new(meter), store: Mutex::new(store), files: None, trouble: Mutex::default() })
    }

    pub fn save(&self) -> Res<()> {
        lock(&self.store).flush().map_err(text)?;
        let Some(f) = &self.files else { return Ok(()) };
        let (hours, calib) = {
            let m = lock(&self.meter);
            (m.hours.clone(), m.calib.clone())
        };
        save_json(&f.machine.join("hourly.json"), &hours).map_err(text)?;
        save_json(&f.machine.join("state.json"), &calib).map_err(text)
    }

    /// بيغيّر، وبيحفظ على طول
    fn change<T>(&self, f: impl FnOnce(&mut Meter) -> Res<T>) -> Res<T> {
        let out = f(&mut lock(&self.meter))?;
        self.save()?;
        Ok(out)
    }
}

fn demo_sample(t: f64) -> Sample {
    let wave = (t / 40.0).sin() + 0.5 * (t / 13.0).sin();
    let busy = if (t / 900.0) as u64 % 3 == 0 { 18.0 } else { 0.0 };
    Sample {
        ts: Some(t * 1000.0),
        cpu_mw: Some((14.0 + busy + 4.0 * wave) * 1000.0),
        cpu_util: Some(20.0 + busy + 6.0 * wave),
        online: Some(true),
        battery_pct: Some(100.0),
        gpu_w: Some(busy * 0.8),
        gpu_util: Some(busy * 2.0),
        gpu_sleep: Some(busy == 0.0),
        gpu_vendor: Some("NVIDIA".into()),
        brightness: Some(60.0),
        ..Default::default()
    }
}

#[tauri::command(async)]
pub fn watt_open(app: AppHandle, s: Shared) -> Res<()> {
    let mut slot = lock(&s.watt);
    if slot.is_some() {
        return Ok(());
    }
    let demo = s.snapshot().demo;
    let watt = std::sync::Arc::new(if demo { Watt::demo()? } else { Watt::open(&Results::new(places(&app)).folder()?, &machine_folder(&s))? });
    *slot = Some(watt.clone());
    // خيط لحاله: القياس بيكمّل والنافذة مخفية أو على تبويب ثاني
    spawn(move || {
        let (mut sampler, mut saved) = (Sampler::new(), Instant::now());
        loop {
            let start = Instant::now();
            let now = unix_now();
            let sample = if demo { demo_sample(now) } else { sampler.read() };
            let interval = lock(&watt.meter).process(&sample, now);
            if let Some(i) = interval {
                lock(&watt.store).record(&i);
            }
            if saved.elapsed() > SAVE_EVERY {
                *lock(&watt.trouble) = watt.save().err();
                let _ = lock(&watt.store).prune(now);
                saved = Instant::now();
            }
            sleep(EVERY.saturating_sub(start.elapsed()));
        }
    });
    Ok(())
}

/// قبل ما البرنامج يتسكّر
pub fn close(s: &State) {
    if let Some(w) = lock(&s.watt).as_ref() {
        let _ = w.save();
    }
}

fn with<T>(s: &State, f: impl FnOnce(&Watt) -> Res<T>) -> Res<T> {
    let watt = lock(&s.watt).clone().ok_or("closed")?;
    f(&watt)
}

#[tauri::command(async)]
pub fn watt_state(s: Shared) -> Res<Value> {
    with(&s, |w| {
        let mut v = lock(&w.meter).snapshot(unix_now());
        v["trouble"] = lock(&w.trouble).clone().into();
        Ok(v)
    })
}

#[tauri::command(async)]
pub fn watt_series(s: Shared, seconds: f64) -> Res<Vec<Point>> {
    if !(60.0..=31.0 * 86400.0).contains(&seconds) {
        return Err("range".into());
    }
    with(&s, |w| lock(&w.store).series(seconds, unix_now()).map_err(text))
}

/// الخطأ: «الحقل|الرسالة»، عشان تطلع تحت حقلها
#[tauri::command(async)]
pub fn watt_settings(s: Shared, changes: Map<String, Value>) -> Res<()> {
    with(&s, |w| {
        let config = {
            let mut m = lock(&w.meter);
            m.cfg.apply(&changes).map_err(|e| format!("{}|{}", e.field, e.msg))?;
            m.cfg.clone()
        };
        w.files.as_ref().map_or(Ok(()), |f| save_json(&f.config, &config).map_err(|e| format!("|{e}")))
    })
}

/// فاضي: بيلغي المعايرة
#[tauri::command(async)]
pub fn watt_calibrate(s: Shared, watts: Option<String>) -> Res<String> {
    with(&s, |w| {
        w.change(|m| match watts {
            Some(text) => m.calibrate(parse_number(&text).ok_or("اكتب رقم، مثل 45")?, unix_now()),
            None => {
                m.reset_calibration();
                Ok(String::new())
            }
        })
    })
}

/// `reset`: من الصفر. غير هيك: شفت التنبيه
#[tauri::command(async)]
pub fn watt_kilo(s: Shared, reset: bool) -> Res<()> {
    with(&s, |w| {
        w.change(|m| {
            if reset { m.reset_cycle() } else { m.ack_cycle() }
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_are_shared_and_energy_is_per_machine() {
        let root = std::env::temp_dir().join(format!("oncore-watt-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let a = Watt::open(&root, "a").unwrap();
        a.change(|m| {
            m.cfg.price_per_kwh = 0.75;
            let t = unix_now() - 60.0;
            for i in 0..5 {
                m.process(&demo_sample(t + i as f64 * 2.0), t);
            }
            Ok(())
        })
        .unwrap();
        save_json(&a.files.as_ref().unwrap().config, &lock(&a.meter).cfg).unwrap();
        let used = lock(&a.meter).total_wh;
        assert!(used > 0.0);
        drop(a);
        let (again, other) = (Watt::open(&root, "a").unwrap(), Watt::open(&root, "b").unwrap());
        assert!((lock(&again.meter).total_wh - used).abs() < 1e-9);
        assert_eq!(lock(&other.meter).total_wh, 0.0);
        assert_eq!(lock(&other.meter).cfg.price_per_kwh, 0.75);
        // ملفاته ما بتنقرأ كنتيجة فحص محفوظة
        let results = Results::new([root.clone()]);
        let folder = results.folder().unwrap();
        drop((Watt::open(&folder, "a").unwrap(), again, other));
        assert_eq!((results.list().all.len(), results.list().broken), (0, 0));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_demo_has_something_to_show() {
        let w = Watt::demo().unwrap();
        assert!(lock(&w.meter).total_wh > 10.0);
        assert!(lock(&w.store).series(3600.0, unix_now()).unwrap().len() > 100);
        assert!(w.save().is_ok());
    }
}
