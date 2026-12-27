//! الفحص على الجهاز نفسه: كل قطعة وحملها، والوقت، والشاحن، والإيقاف. الترتيب بـ `oncore_device::sequence`.
use crate::elevated;
use crate::reader::{lock, within, State};
use oncore_device::bench::{allowed, Bench as Speeds, Refusal, FILL, ROUNDS};
use oncore_device::{exam::*, health::*, model::*, score::score, sequence::*, surface::*};
use oncore_windows::stress::{battery, cpu, disk, gpu, ram, Ctl};
use oncore_windows::{bench::bench, live, speed};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use windows::Win32::System::Power::*;

const SPEED_LIMIT: Duration = Duration::from_secs(10);
/// وضع العرض: 10 دقايق بربع دقيقة
const DEMO_SPEEDUP: u32 = 40;

#[derive(Default)]
pub struct Control {
    on: AtomicBool,
    stop: AtomicBool,
    skip: AtomicBool,
    clock: Mutex<Clock>,
}

#[derive(Default)]
struct Clock {
    total: Duration,
    done: Duration,
    step: Duration,
    since: Option<Instant>,
}

impl Control {
    pub fn on(&self) -> bool {
        self.on.load(SeqCst)
    }

    pub fn stop(&self) {
        self.stop.store(true, SeqCst);
    }

    pub fn skip(&self) {
        self.skip.store(true, SeqCst);
    }

    /// بطارية شبه فاضية وقطعة عم تنفحص. قبلها دور السؤال عن الشاحن، مش الإيقاف
    fn in_danger(&self, (online, pct): (Option<bool>, Option<f64>)) -> bool {
        too_low(online, pct) && lock(&self.clock).since.is_some() && !self.stop.load(SeqCst)
    }

    fn idle(&self) -> bool {
        lock(&self.clock).since.is_none()
    }

    fn begin(&self, step: Duration) {
        let mut c = lock(&self.clock);
        c.step = step;
        c.since = Some(Instant::now());
    }

    pub fn progress(&self) -> Option<Progress> {
        let c = lock(&self.clock);
        let now = c.since.map_or(Duration::ZERO, |s| s.elapsed());
        self.on().then(|| Progress::new(c.total, c.done, now, c.step))
    }
}

/// `part` فاضي يعني كل الجهاز
pub fn start(state: &Arc<State>, owner: isize, minutes: u32, part: Option<PartId>) {
    let snapshot = state.snapshot();
    let mut steps = plan(minutes.clamp(1, 60), &part.map_or_else(|| parts(&snapshot), |p| vec![p]));
    let c = &state.exam;
    if steps.is_empty() || c.on.swap(true, SeqCst) {
        return;
    }
    if snapshot.demo {
        steps.iter_mut().for_each(|s| s.1 /= DEMO_SPEEDUP);
    }
    c.stop.store(false, SeqCst);
    *lock(&c.clock) = Clock { total: steps.iter().map(|s| s.1).sum(), ..Default::default() };
    // بيبيّن فوراً، حتى لو لسا بنستنّى قياس السرعة
    state.change(|s| s.exam.running = Some(Running { parts: steps[0].0.clone(), prompt: None, job: None }));
    alone(state, owner, move |run| sequence(&steps, run));
}

/// شغلة وحدة كل مرة، والجهاز ما بينام لحد ما تخلص. قبلها `Control::on` صار شغال
fn alone(state: &Arc<State>, owner: isize, work: impl FnOnce(&Run) + Send + 'static) {
    let state = state.clone();
    spawn(move || {
        let run = Run { state: &state, owner };
        std::thread::scope(|s| {
            s.spawn(|| run.guard());
            let _finish = Finish(&state);
            while state.busy() && !run.stopped() {
                run.pause();
            }
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
            work(&run);
        });
    });
}

/// بيبلّش شغلة على هارد واحد، إذا ما في غيرها
fn job(state: &Arc<State>, owner: isize, index: u32, job: Job, work: impl FnOnce(&Run) + Send + 'static) {
    let c = &state.exam;
    if c.on.swap(true, SeqCst) {
        return;
    }
    c.stop.store(false, SeqCst);
    *lock(&c.clock) = Clock::default();
    state.change(|s| {
        s.exam.notice = None;
        let disk = s.disks.ready().and_then(|d| d.disks.iter().find(|d| d.index == Some(index)));
        s.exam.running = Some(Running { parts: disk.and_then(Disk::part).into_iter().collect(), prompt: None, job: Some(job) });
    });
    alone(state, owner, work);
}

/// كل سطح الهارد، قراءة بس. ساعات على هارد كبير بيلف، والمستخدم بيوقّف وقت ما بدّه
pub fn start_surface(state: &Arc<State>, owner: isize, index: u32) {
    job(state, owner, index, Job::Surface, move |run| {
        let s = run.state;
        let each = |now: &Surface| {
            if s.exam.idle() {
                s.exam.begin(Duration::ZERO);
            }
            *lock(&s.surface) = Some(now.clone());
            !run.stopped()
        };
        let done = if s.snapshot().demo {
            demo_surface(each);
            Ok(())
        } else if s.snapshot().admin {
            disk::surface(index, each)
        } else {
            elevated::surface(owner, index, each)
        };
        let Some(mut map) = lock(&s.surface).take() else {
            // ولا سطر وصل: المدير انرفض، أو الهارد ما انفتح
            if done.is_err() {
                s.change(|s| s.exam.notice = Some(Notice::NeedsAdmin));
            }
            return;
        };
        match map.ended {
            Ended::Gone => return s.change(|s| s.exam.notice = Some(Notice::DiskGone)),
            Ended::Running => map.ended = Ended::Stopped,
            _ => {}
        }
        s.update_disk(index, |d| d.surface = Some(map));
    });
}

/// أحجام الملف المؤقت اللي منقبلها
const SIZES: [u64; 2] = [256 << 20, 1 << 30];

/// بيكتب ملف مؤقت. الواجهة بتسأل المستخدم، والشروط بتنفحص هون: القسم على نفس الهارد، والهارد بيتحمّل
pub fn start_bench(state: &Arc<State>, owner: isize, index: u32, volume: String, size: u64, agreed: bool) {
    if !agreed || !SIZES.contains(&size) {
        return;
    }
    let s = state.snapshot();
    let refusal = s.disks.ready().and_then(|all| {
        let disk = all.disks.iter().find(|d| d.index == Some(index))?;
        let free = all.volumes.iter().find(|v| v.disk == Some(index) && v.device_id.as_deref() == Some(&volume)).and_then(|v| v.free_space);
        Some(allowed(disk, free, size).err())
    });
    match refusal {
        Some(None) => {}
        why => {
            let why = why.flatten().unwrap_or(Refusal::NoVolume);
            return state.change(|s| s.exam.notice = Some(Notice::BenchRefused(why)));
        }
    }
    job(state, owner, index, Job::Bench, move |run| {
        let s = run.state;
        s.exam.begin(Duration::ZERO);
        let each = |now: &Speeds, done: u32| {
            *lock(&s.bench) = Some((now.clone(), done));
            !run.stopped()
        };
        let done = if s.snapshot().demo { Ok(demo_bench(size, &volume, each)) } else { bench(&volume, size, &s.exam.stop, each) };
        match done {
            // وقّفه بالنص: أرقام ناقصة ما بتنحفظ
            Ok(b) if b.complete() => s.update_disk(index, |d| d.bench = Some(b)),
            Ok(_) => {}
            Err(_) => s.change(|s| s.exam.notice = Some(Notice::BenchFailed)),
        }
    });
}

fn demo_bench(size: u64, volume: &str, mut each: impl FnMut(&Speeds, u32) -> bool) -> Speeds {
    let mut out = Speeds { size, volume: volume.into(), ..Default::default() };
    let speeds = [(3480e6, 3010e6), (2240e6, 2190e6), (512e6, 431e6), (58e6, 187e6)];
    for step in 0..=26u32 {
        if step > FILL {
            let (row, write) = ((step - FILL - 1) / ROUNDS % 4, (step - FILL - 1) / ROUNDS >= 4);
            let r = &mut out.rows[row as usize];
            *(if write { &mut r.write } else { &mut r.read }) = Some(if write { speeds[row as usize].1 } else { speeds[row as usize].0 });
        }
        if !each(&out, step) {
            break;
        }
        sleep(Duration::from_millis(350));
    }
    out
}

/// خريطة تمثيلية بعشر ثواني
fn demo_surface(mut each: impl FnMut(&Surface) -> bool) {
    const MB: u64 = 166 << 20;
    let mut map = Surface::new(6000 * MB);
    for i in 0..6000u64 {
        let ms = if i % 977 == 0 { 210 } else if i % 311 < 9 { 80 } else { 4 };
        map.note(i * MB, MB, Some(Duration::from_millis(ms)));
        map.secs = (i + 1) as f64 * 0.09;
        if i % 120 == 119 {
            map.ended = if i == 5999 { Ended::Complete } else { Ended::Running };
            if !each(&map) {
                return;
            }
            sleep(Duration::from_millis(200));
        }
    }
}

impl State {
    /// بيزيد على نتيجة الهارد، وبيحكم من جديد. بدون فحص قبله بيبلّش من صحته
    pub fn update_disk(&self, index: u32, f: impl FnOnce(&mut DiskRun)) {
        self.change(|s| {
            let Some(d) = s.disks.ready().and_then(|d| d.disks.iter().find(|d| d.index == Some(index))) else { return };
            let Some(part) = d.part() else { return };
            let mut run = match s.exam.result(&part).map(|o| &o.measured) {
                Some(Measured::Disk(d)) => d.clone(),
                _ => DiskRun::of(d, d.health.clone(), None, None),
            };
            f(&mut run);
            s.exam.record(part, judge(Measured::Disk(run)));
        });
    }
}

pub fn judge(measured: Measured) -> Outcome {
    let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    Outcome { at, score: score(&measured), measured }
}

/// بيرجّع كل إشي زي ما كان، حتى لو حمل وقع
struct Finish<'a>(&'a State);

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        *lock(&self.0.surface) = None;
        *lock(&self.0.bench) = None;
        self.0.change(|s| s.exam.running = None);
        self.0.exam.on.store(false, SeqCst);
    }
}

struct Run<'a> {
    state: &'a State,
    owner: isize,
}

impl Bench for Run<'_> {
    fn power(&self) -> (Option<bool>, Option<f64>) {
        // العرض ما إله شاحن يسأل عنه
        if self.state.snapshot().demo { (None, None) } else { live::power() }
    }

    fn stopped(&self) -> bool {
        self.state.exam.stop.load(SeqCst)
    }

    fn skipped(&self) -> bool {
        self.state.exam.skip.swap(false, SeqCst)
    }

    fn pause(&self) {
        sleep(Duration::from_millis(250));
    }

    fn change(&self, f: impl FnOnce(&mut Exam)) {
        self.state.change(|s| f(&mut s.exam));
    }

    fn measure(&self, step: &[PartId], time: Duration) -> Vec<(PartId, Outcome)> {
        let list = if self.state.snapshot().demo {
            self.demo(step, time)
        } else if step.iter().any(|p| p.disk().is_some()) {
            self.disks(step, time)
        } else {
            step.iter().filter_map(|p| Some((p.clone(), self.one(p, time)?))).collect()
        };
        {
            let mut c = lock(&self.state.exam.clock);
            c.done += time;
            c.since = None;
        }
        list.into_iter().map(|(p, m)| (p, judge(m))).collect()
    }
}

impl Run<'_> {
    /// البطارية وصلت لحد خطر والفحص شغال: بنوقف قبل ما ينطفي الجهاز
    fn guard(&self) {
        while self.state.exam.on() {
            if self.state.exam.in_danger(self.power()) {
                self.change(|e| e.notice = Some(Notice::LowBattery));
                self.state.exam.stop();
            }
            self.pause();
        }
    }

    fn on_battery(&self) -> bool {
        self.power().0 == Some(false)
    }

    fn one(&self, part: &PartId, time: Duration) -> Option<Measured> {
        self.state.exam.begin(time);
        let (s, ctl, on_battery) = (self.state.snapshot(), Ctl::new(&self.state.exam.stop, time), self.on_battery());
        Some(match part {
            PartId::Cpu => {
                let mut r = cpu::run(&ctl, on_battery);
                r.on_battery |= self.on_battery();
                Measured::Cpu(r)
            }
            PartId::Ram => {
                let total = s.ram.ready().map(Ram::total_bytes).unwrap_or_default();
                Measured::Ram(ram::run(&ctl, total).unwrap_or(RamRun { total, ..Default::default() }))
            }
            PartId::Gpu(name) => {
                // كرت ما بيدعم الحساب: «ما قدرنا نفحصه»، مش كرت خربان
                let mut r = gpu::run(&ctl, name, on_battery).unwrap_or_default();
                r.on_battery |= self.on_battery();
                Measured::Gpu(r)
            }
            PartId::Battery => {
                let health_pct = s.battery.ready()?.as_ref()?.health_pct();
                Measured::Battery(if on_battery {
                    battery::run(&ctl, health_pct)
                } else {
                    BatteryRun { health_pct, ..Default::default() }
                })
            }
            _ => return None,
        })
    }

    /// كل الهاردات مع بعض، عشان ويندوز يسأل عن صلاحية المدير مرة وحدة
    fn disks(&self, step: &[PartId], time: Duration) -> Vec<(PartId, Measured)> {
        let s = self.state.snapshot();
        let Some(found) = s.disks.ready() else { return vec![] };
        let indexes: Vec<u32> = step.iter().filter_map(PartId::disk).collect();
        let system = found.system().filter(|d| d.index.is_some_and(|i| indexes.contains(&i)));
        let system_mbps = system.and_then(|d| {
            let rotating = DiskKind::of(d) == DiskKind::Hdd;
            within(SPEED_LIMIT, move || Ok(speed::disk_mbps(rotating))).ready().copied().flatten()
        });
        // المستخدم رفض: بتضل هيك. هارد صحته انقرأت بدون مدير بياخد علامته منها
        let known = |i: u32| found.disks.iter().find(|d| d.index == Some(i)).map(|d| d.health.clone()).filter(|h| matches!(h, Health::Ready(_)));
        let mut last: Vec<disk::Scanned> = indexes
            .iter()
            .map(|i| disk::Scanned { index: *i, health: known(*i).unwrap_or(Health::NeedsAdmin), ..Default::default() })
            .collect();
        if !self.stopped() {
            let mut started = false;
            let each = |now: &[disk::Scanned]| {
                // وقت سؤال المدير ما بينحسب
                if !std::mem::replace(&mut started, true) {
                    self.state.exam.begin(time);
                }
                last = now.to_vec();
                for d in last.iter_mut().filter(|d| !matches!(d.health, Health::Ready(_))) {
                    d.health = known(d.index).unwrap_or(d.health.clone());
                }
                !self.stopped()
            };
            if s.admin {
                disk::scan_all(&indexes, time, each);
            } else {
                let _ = elevated::scan(self.owner, &indexes, time, each);
            }
        }
        let fresh = last.iter().filter(|d| matches!(d.health, Health::Ready(_))).map(|d| (d.index, d.health.clone()));
        self.state.put_health(fresh.collect());
        last.into_iter()
            .filter_map(|d| {
                let disk = found.disks.iter().find(|x| x.index == Some(d.index))?;
                let measured = system_mbps.filter(|_| system == Some(disk));
                let part = disk.part()?;
                let mut run = DiskRun::of(disk, d.health, measured, d.scan);
                if let Some(old) = s.exam.result(&part) {
                    run.keep(&old.measured);
                }
                Some((part, Measured::Disk(run)))
            })
            .collect()
    }

    /// أرقام تمثيلية، وفوقها دايماً شريط «بيانات تجريبية»
    fn demo(&self, step: &[PartId], time: Duration) -> Vec<(PartId, Measured)> {
        self.state.exam.begin(time);
        Ctl::new(&self.state.exam.stop, time).rest();
        let s = self.state.snapshot();
        let secs = (time * DEMO_SPEEDUP).as_secs_f64();
        let one = |p: &PartId| Some(match p {
            PartId::Cpu => {
                Measured::Cpu(CpuRun { secs, vs_base: Some(1.24), vs_peak: Some(0.81), points: 960, ..Default::default() })
            }
            PartId::Ram => {
                let total = s.ram.ready().map(Ram::total_bytes).unwrap_or_default();
                Measured::Ram(RamRun { secs, tested: total / 10 * 7, total, passes: 14, errors: 0 })
            }
            PartId::Disk(i) | PartId::Drive(i) => {
                let disk = s.disks.ready()?.disks.iter().find(|x| x.index == Some(*i))?;
                let good = DiskHealth { life_left_pct: Some(97), media_errors: Some(0), ..Default::default() };
                let (health, read_bytes, mbps) = match &disk.health {
                    h if disk.external => (h.clone(), 5 << 30, 108.0),
                    _ => (Health::Ready(good), 148 << 30, 3120.0),
                };
                Measured::Disk(DiskRun::of(disk, health, None, Some(Scan { read_bytes, mbps: Some(mbps), ..Default::default() })))
            }
            PartId::Gpu(name) => {
                let gflops = if name.contains("NVIDIA") { 2900.0 } else { 1650.0 };
                Measured::Gpu(GpuRun { secs, vs_peak: Some(0.93), gflops, ..Default::default() })
            }
            PartId::Battery => Measured::Battery(BatteryRun {
                health_pct: s.battery.ready().and_then(|b| b.as_ref()?.health_pct()),
                secs,
                used_pct: 2.0,
                biggest_drop: 1.0,
                avg_w: Some(31.5),
            }),
            _ => return None,
        });
        step.iter().filter_map(|p| Some((p.clone(), one(p)?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_battery_stops_only_a_running_measurement() {
        let (c, low) = (Control::default(), (Some(false), Some(10.0)));
        assert!(!c.in_danger(low), "لسا ما سألنا عن الشاحن");
        c.begin(Duration::from_secs(60));
        assert!(c.in_danger(low));
        assert!(!c.in_danger((Some(true), Some(10.0))) && !c.in_danger((Some(false), Some(50.0))));
        c.stop();
        assert!(!c.in_danger(low), "وقف من قبل");
    }
}
