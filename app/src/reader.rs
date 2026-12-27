//! بيقرأ كل قسم بخيط لحاله، وبيجمعهم بـ `Snapshot` اللي بتعرضه الواجهة.
use crate::{elevated, exam::Control, results::Report, watt::Watt};
use oncore_device::{
    bench::{self, Bench},
    exam::{same_drive, DiskKind, Outcome, PartId},
    health::{Attribute, DiskHealth, Health, Warning},
    model::*,
    record::About,
    surface::Surface,
    usage::Limit,
};
use oncore_windows::{disks, live::LiveReader, screens, specs, speed, usage::NetSpeed, Res};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread::{sleep, spawn, JoinHandle};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(10);
const SPEED_LIMIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct State {
    snapshot: Mutex<Snapshot>,
    rev: AtomicU32,
    live: Mutex<Option<LiveReader>>,
    asking: AtomicBool,
    measuring: AtomicBool,
    ticks: AtomicU32,
    pub exam: Control,
    pub surface: Mutex<Option<Surface>>,
    /// فحص السرعة لحد هلق، وكم لفّة خلصت
    pub bench: Mutex<Option<(Bench, u32)>>,
    /// كم نتيجة بالإيد انحفظت
    pub recorded: AtomicU32,
    /// نتائج انحفظت بملف
    pub kept: Mutex<Vec<(PartId, Outcome)>>,
    /// ملفات هالتشغيلة
    pub files: Mutex<Vec<(About, PathBuf)>>,
    pub report: Mutex<Option<Report>>,
    /// «كم واط»، إذا المستخدم فتح تبويبه
    pub watt: Mutex<Option<Arc<Watt>>>,
    pub floating: AtomicBool,
    /// سرعة النت للنافذة العايمة
    pub speed: Mutex<NetSpeed>,
    pub float_at: Mutex<Option<tauri::PhysicalPosition<i32>>>,
    /// بالعرض ما بينحفظ إشي بملف
    pub demo_limit: Mutex<Option<Limit>>,
    /// من متى سألناه قبل التسكير
    closing: Mutex<Option<Instant>>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// قارئ معلّق ما بيوقف غيره: بعد `limit` منكمّل بدونه
pub fn within<T: Send + 'static>(limit: Duration, read: impl FnOnce() -> Res<T> + Send + 'static) -> Section<T> {
    let (tx, rx) = mpsc::channel();
    spawn(move || tx.send(read()));
    match rx.recv_timeout(limit) {
        Ok(Ok(v)) => Section::Ready(v),
        Ok(Err(e)) => Section::Failed(e),
        Err(e) => Section::Failed(e.to_string()),
    }
}

impl State {
    pub fn demo(file: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let device: Device = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut snapshot = Snapshot::from(device);
        snapshot.demo = true;
        if let Section::Ready(d) = &mut snapshot.disks {
            let good = DiskHealth { life_left_pct: Some(97), media_errors: Some(0), power_on_hours: Some(81), temp_c: Some(41), ..Default::default() };
            d.disks.iter_mut().for_each(|d| d.set_health(Health::Ready(good.clone())));
            demo_drives(d);
        }
        snapshot.speed = Section::Ready(Speed {
            cpu_single: Some(1000),
            cpu_multi: Some(1000),
            ram_gbps: Some(18.4),
            disk_mbps: Some(3120.0),
            ..Default::default()
        });
        Ok(Self { snapshot: Mutex::new(snapshot), ..Default::default() })
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.snapshot).clone()
    }

    pub fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        f(&mut lock(&self.snapshot));
        self.rev.fetch_add(1, SeqCst);
    }

    pub fn closing(&self, asked: bool) {
        let mut c = lock(&self.closing);
        *c = asked.then(|| c.unwrap_or_else(Instant::now));
    }

    /// السؤال قدامه من زمان ورجع كبس تسكير. ممكن الواجهة علّقت، وما بنحبسه
    pub fn insists(&self) -> bool {
        lock(&self.closing).is_some_and(|t| t.elapsed() > Duration::from_secs(5))
    }

    /// قياس السرعة أو سؤال المدير لسا شغال
    pub fn busy(&self) -> bool {
        self.measuring.load(SeqCst) || self.asking.load(SeqCst)
    }

    pub fn live(self: &Arc<Self>) -> Live {
        let snapshot = self.snapshot();
        let mut live =
            if snapshot.demo { demo_live(self.ticks.fetch_add(1, SeqCst), &snapshot) } else { self.read_live() };
        live.rev = self.rev.load(SeqCst);
        live.exam = self.exam.progress().map(|p| {
            let bench = lock(&self.bench).as_ref().map(|b| bench::progress(b.1));
            bench.or_else(|| lock(&self.surface).as_ref().map(Surface::progress)).unwrap_or(p)
        });
        live.closing = lock(&self.closing).is_some();
        live.floating = self.floating.load(SeqCst);
        live
    }

    /// ويندوز بياخد نص ثانية ليجاوب، فبخيط لحاله. صحة اللي ضل مشبوك بتضل: قراءتها بدها مدير
    fn follow_drives(self: &Arc<Self>) {
        let me = self.clone();
        spawn(move || {
            // القطعة بتبيّن قبل أقسامها بشوي
            sleep(Duration::from_secs(1));
            let Section::Ready(mut now) = within(LIMIT, disks::read) else { return };
            let old = me.snapshot().disks.ready().cloned().unwrap_or_default().disks;
            for d in now.disks.iter_mut().filter(|d| !matches!(d.health, Health::Ready(_))) {
                if let Some(o) = old.iter().find(|o| o.index == d.index && o.key == d.key) {
                    d.health = o.health.clone();
                }
            }
            lock(&me.files).retain(|(a, _)| !matches!(a, About::Drive(i) if !same_drive(&PartId::Drive(*i), &old, &now.disks)));
            me.change(|s| {
                s.exam.keep_drives(&old, &now.disks);
                s.disks = Section::Ready(now);
            });
        });
    }

    fn read_live(self: &Arc<Self>) -> Live {
        let mut reader = lock(&self.live);
        let reader = reader.get_or_insert_with(LiveReader::new);
        let live = reader.read();
        // أول قراءة لسا ما خلصت: هي بتشوفه
        if reader.drives_changed() && self.snapshot().disks != Section::Reading {
            self.follow_drives();
        }
        if reader.screens_changed() {
            if let Ok(list) = screens::read() {
                // الشاشة الجاية ملف لحالها، حتى لو نفس الموديل
                lock(&self.files).retain(|(a, _)| a.plugged(&list));
                self.change(|s| {
                    s.exam.keep_monitors(&list);
                    s.monitors = Section::Ready(list);
                });
            }
        }
        live
    }

    fn fill<T: Send + 'static>(self: &Arc<Self>, read: fn() -> Res<T>, put: fn(&mut Snapshot, Section<T>)) -> JoinHandle<()> {
        let me = self.clone();
        spawn(move || {
            let value = within(LIMIT, read);
            me.change(|s| put(s, value));
        })
    }

    /// أول ما تفتح النافذة. `owner` النافذة اللي بيطلع فوقها طلب الصلاحية
    pub fn start(self: &Arc<Self>, owner: isize) {
        if self.snapshot().demo {
            return;
        }
        let admin = unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool();
        self.change(|s| s.admin = admin);
        let sections = [
            self.fill(specs::machine, |s, v| s.machine = v),
            self.fill(specs::cpu, |s, v| s.cpu = v),
            self.fill(specs::ram, |s, v| s.ram = v),
            self.fill(disks::read, |s, v| s.disks = v),
            self.fill(specs::gpus, |s, v| s.gpus = v),
            self.fill(screens::read, |s, v| s.monitors = v),
            self.fill(specs::battery, |s, v| s.battery = v),
            self.fill(specs::network, |s, v| s.network = v),
            self.fill(specs::others, |s, v| s.others = v),
            self.fill(specs::locks, |s, v| s.locks = v),
        ];
        let me = self.clone();
        spawn(move || {
            for s in sections {
                let _ = s.join();
            }
            let asker = me.clone();
            spawn(move || asker.read_health(owner));
            me.measure_speed();
        });
    }

    /// صحة الهاردات اللي بدها مدير. الرفض بيرجّعها متل ما كانت، والزر بيضل موجود
    pub fn read_health(&self, owner: isize) {
        let waiting: Vec<u32> = self
            .snapshot()
            .disks
            .ready()
            .map(|d| d.disks.iter().filter(|d| d.health == Health::NeedsAdmin).filter_map(|d| d.index).collect())
            .unwrap_or_default();
        if waiting.is_empty() || self.asking.swap(true, SeqCst) {
            return;
        }
        let all = |h: Health| waiting.iter().map(|i| (*i, h.clone())).collect::<Vec<_>>();
        self.put_health(all(Health::Unread));
        self.put_health(elevated::ask(owner, &waiting).unwrap_or_else(|_| all(Health::NeedsAdmin)));
        self.asking.store(false, SeqCst);
    }

    pub fn put_health(&self, list: Vec<(u32, Health)>) {
        self.change(|s| {
            let Section::Ready(d) = &mut s.disks else { return };
            for (index, health) in list {
                if let Some(disk) = d.disks.iter_mut().find(|d| d.index == Some(index)) {
                    disk.set_health(health);
                }
            }
        })
    }

    pub fn measure_speed(self: &Arc<Self>) {
        if self.snapshot().demo || self.exam.on() || self.measuring.swap(true, SeqCst) {
            return;
        }
        self.change(|s| s.speed = Section::Reading);
        // قراءتين عشان نعرف إذا الجهاز مشغول قبل ما نبلّش
        self.live();
        sleep(Duration::from_secs(1));
        let now = self.live();
        let snapshot = self.snapshot();
        let rotating = snapshot.disks.ready().and_then(Disks::system).is_some_and(|d| DiskKind::of(d) == DiskKind::Hdd);
        let (on_battery, busy) = (now.online == Some(false), now.cpu_pct.is_some_and(|p| p > 30.0));
        let value = within(SPEED_LIMIT, move || Ok(speed::measure(rotating, on_battery, busy)));
        self.change(|s| s.speed = value);
        self.measuring.store(false, SeqCst);
    }

    /// بيحفظ القراءات بدون أرقام تسلسلية، وبيرجّع وين
    pub fn save(&self, folders: &[PathBuf]) -> Result<PathBuf, String> {
        let now = chrono::Local::now();
        let device = self.snapshot().device(now.format("%Y-%m-%d").to_string()).for_capture();
        let text = serde_json::to_string_pretty(&device).map_err(|e| e.to_string())?;
        write_first(folders, &now.format("oncore-check-%Y-%m-%d-%H%M%S.json").to_string(), &text)
    }
}

/// هارد قديم وفلاشة، عشان العرض يبيّن الهاردات الخارجية وسجل SMART
fn demo_drives(d: &mut Disks) {
    let line = |id, value, limit, raw| Attribute { id, value, worst: value, limit, raw };
    let health = DiskHealth {
        power_on_hours: Some(23_410),
        power_cycles: Some(5_120),
        temp_c: Some(38),
        warnings: vec![Warning::Reallocated(8), Warning::Pending(2)],
        attributes: vec![
            line(1, 100, 51, 0), line(3, 189, 21, 1541), line(5, 200, 140, 8), line(9, 68, 0, 23_410), line(10, 100, 0, 0),
            line(12, 95, 0, 5_120), line(192, 200, 0, 310), line(193, 150, 0, 151_022), line(194, 109, 0, 38), line(197, 200, 0, 2),
            line(198, 100, 0, 0), line(199, 200, 0, 0),
        ],
        ..Default::default()
    };
    let drive = |index, name: &str, size, flash, health| Disk {
        friendly_name: Some(name.into()),
        bus_type: Some("USB".into()),
        size: Some(size),
        index: Some(index),
        external: true,
        flash,
        health,
        ..Default::default()
    };
    d.disks.push(drive(1, "WD My Passport", 1_000_170_586_112, false, Health::Ready(health)));
    d.disks.push(drive(2, "SanDisk Ultra", 61_530_439_680, true, Health::Unsupported));
    for (letter, disk, size, free) in [("E:", 1, 1_000_169_537_536, 412_000_000_000), ("F:", 2, 61_529_391_104, 50_100_000_000)] {
        d.volumes.push(Volume {
            device_id: Some(letter.into()),
            file_system: Some("exFAT".into()),
            size: Some(size),
            free_space: Some(free),
            disk: Some(disk),
        });
    }
}

/// أول مجلد بيسمح بالكتابة
fn write_first(folders: &[PathBuf], name: &str, text: &str) -> Result<PathBuf, String> {
    let mut last = "no folder".to_string();
    for f in folders {
        let path = f.join(name);
        match std::fs::write(&path, text) {
            Ok(()) => return Ok(path),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// حركة تمثيلية ثابتة لوضع العرض، وفوقها دايماً شريط «بيانات تجريبية»
fn demo_live(tick: u32, s: &Snapshot) -> Live {
    let t = tick as f64;
    let wave = |base: f64, swing: f64, speed: f64| {
        (base + swing * (t * speed).sin() + swing * 0.5 * (t * speed * 2.7 + 1.0).sin()).clamp(0.0, 100.0)
    };
    let total = s.ram.ready().map(Ram::total_bytes).unwrap_or_default();
    let list = |p: Option<&str>| p.unwrap_or_default().to_string();
    Live {
        closing: false,
        floating: false,
        rev: 0,
        exam: None,
        cpu_pct: Some(wave(22.0, 12.0, 0.45)),
        cpu_w: Some(wave(12.0, 5.0, 0.45)),
        online: Some(false),
        battery_pct: Some(53.0),
        charge_w: None,
        discharge_w: Some(wave(14.0, 4.0, 0.3)),
        ram_used: Some((total as f64 * wave(46.0, 2.0, 0.15) / 100.0) as u64),
        ram_total: Some(total),
        disks: s
            .disks
            .ready()
            .map(|d| {
                (0..d.disks.len() as u32)
                    .map(|index| DiskLive {
                        index: d.disks[index as usize].index.unwrap_or(index),
                        busy_pct: Some(wave(9.0, 9.0, 0.8)),
                        read_bps: Some(wave(9.0, 9.0, 0.8) * 4e6),
                        write_bps: Some(wave(6.0, 6.0, 0.5) * 1e6),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        gpus: s
            .gpus
            .ready()
            .map(|g| {
                g.iter()
                    .map(|g| {
                        let asleep = g.name.as_deref().is_some_and(|n| n.contains("NVIDIA"));
                        GpuLive {
                            name: list(g.name.as_deref()),
                            pct: Some(if asleep { 0.0 } else { wave(12.0, 6.0, 0.6) }),
                            watts: asleep.then_some(0.0),
                            temp_c: None,
                            asleep,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        net: s
            .network
            .ready()
            .map(|n| {
                n.iter()
                    .map(|n| {
                        let connected = n.status.as_deref() == Some("Up");
                        NetLive {
                            name: list(n.interface_description.as_deref()),
                            connected,
                            link_bps: connected.then_some(144.4e6),
                            down_bps: connected.then(|| wave(20.0, 18.0, 0.7) * 1e5),
                            up_bps: connected.then(|| wave(5.0, 4.0, 0.9) * 1e5),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_reader_times_out() {
        let slow = within(Duration::from_millis(50), || {
            sleep(Duration::from_secs(5));
            Ok(1)
        });
        assert!(matches!(slow, Section::Failed(_)));
        assert_eq!(within(LIMIT, || Ok(2)), Section::Ready(2));
        assert_eq!(within(LIMIT, || Err::<u8, _>("x".into())), Section::Failed("x".into()));
        assert!(matches!(within(LIMIT, || -> Res<u8> { panic!("قارئ خربان") }), Section::Failed(_)));
    }

    #[test]
    fn capture_falls_back() {
        let good = std::env::temp_dir().join(format!("oncore-test-{}", std::process::id()));
        std::fs::create_dir_all(&good).unwrap();
        let missing = good.join("not-there");
        let path = write_first(&[missing.clone(), good.clone()], "a.json", "{}").unwrap();
        assert_eq!((path.parent(), std::fs::read_to_string(&path).unwrap().as_str()), (Some(good.as_path()), "{}"));
        assert!(write_first(&[missing], "a.json", "{}").is_err());
        std::fs::remove_dir_all(good).unwrap();
    }
}
