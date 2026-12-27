//! شو بينكتب على كل بطاقة، من نفس القراءات. بدون أي رسم.
use crate::icons;
use crate::plot::Unit;
use crate::text::{count, fill, ltr, T};
use oncore_device::exam::PartId;
use oncore_device::facts::{clean, short_cpu};
use oncore_device::health::{DiskHealth, Health, Warning};
use oncore_device::model::*;

/// الرقم ترتيب القطعة بقائمتها
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Card {
    Cpu,
    Ram,
    Disk(usize),
    Battery,
    Gpu(usize),
    Net,
    Screen(usize),
    Others,
    Machine,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Quiet,
}

impl Tone {
    pub fn class(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Warn => "warn",
            Self::Bad => "bad",
            Self::Quiet => "quiet",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Good => icons::OK,
            Self::Warn | Self::Bad => icons::WARN,
            Self::Quiet => icons::INFO,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Face {
    pub icon: &'static str,
    pub title: String,
    pub value: String,
    pub lines: Vec<String>,
    pub status: Option<(Tone, String)>,
}

/// رسم حي: اسمه، وحدته، ومن وين بينقرأ
#[derive(Clone, Copy)]
pub struct Track {
    pub label: &'static str,
    pub unit: Unit,
    pub get: fn(&Live, &Snapshot, usize) -> Option<f64>,
}

pub fn list(s: &Snapshot) -> Vec<Card> {
    // قسم لسا عم ينقرأ أو فشل إله بطاقة وحدة، عشان مكانه يبيّن
    fn many<T>(section: &Section<Vec<T>>, card: fn(usize) -> Card) -> Vec<Card> {
        match section {
            Section::Ready(v) => (0..v.len()).map(card).collect(),
            _ => vec![card(0)],
        }
    }
    let drives = |external: bool| match &s.disks {
        Section::Ready(d) => (0..d.disks.len()).filter(|i| d.disks[*i].external == external).map(Card::Disk).collect(),
        _ if external => vec![],
        _ => vec![Card::Disk(0)],
    };
    [
        vec![Card::Cpu, Card::Ram],
        drives(false),
        vec![Card::Battery],
        many(&s.gpus, Card::Gpu),
        vec![Card::Net],
        many(&s.monitors, Card::Screen),
        drives(true),
        vec![Card::Others, Card::Machine],
    ]
    .concat()
}

impl Card {
    pub fn index(self) -> usize {
        match self {
            Self::Disk(i) | Self::Gpu(i) | Self::Screen(i) => i,
            _ => 0,
        }
    }

    /// القطعة اللي إلها علامة على هالبطاقة
    pub fn part(self, s: &Snapshot) -> Option<PartId> {
        match self {
            Self::Cpu => s.cpu.ready()?.first().map(|_| PartId::Cpu),
            Self::Ram => s.ram.ready().map(|_| PartId::Ram),
            Self::Disk(i) => s.disks.ready()?.disks.get(i)?.part(),
            Self::Battery => s.battery.ready()?.as_ref().map(|_| PartId::Battery),
            Self::Gpu(i) => s.gpus.ready()?.get(i)?.name.clone().map(PartId::Gpu),
            Self::Screen(i) => s.monitors.ready()?.get(i).map(Monitor::part),
            _ => None,
        }
    }

    pub fn id(self) -> String {
        format!("card-{self:?}").replace(['(', ')'], "-")
    }

    /// نفس القطعة نفس اللون بكل الشاشات (`style.css`)
    pub fn color(self) -> &'static str {
        match self {
            Self::Cpu => "c-cpu",
            Self::Ram => "c-ram",
            Self::Disk(_) => "c-disk",
            Self::Battery => "c-battery",
            _ => "c-other",
        }
    }

    /// أول واحد هو اللي بيطلع على البطاقة
    pub fn tracks(self) -> &'static [Track] {
        const CPU: &[Track] = &[
            Track { label: T.use_, unit: Unit::Percent, get: |l, _, _| l.cpu_pct },
            Track { label: T.power, unit: Unit::Watts, get: |l, _, _| l.cpu_w },
        ];
        const RAM: &[Track] = &[Track { label: T.use_, unit: Unit::Percent, get: |l, _, _| ram_pct(l) }];
        const DISK: &[Track] = &[
            Track { label: T.busy, unit: Unit::Percent, get: |l, s, i| disk_live(l, s, i)?.busy_pct },
            Track { label: T.read, unit: Unit::Rate, get: |l, s, i| disk_live(l, s, i)?.read_bps },
            Track { label: T.write, unit: Unit::Rate, get: |l, s, i| disk_live(l, s, i)?.write_bps },
        ];
        const BATTERY: &[Track] = &[
            Track { label: T.charge, unit: Unit::Percent, get: |l, _, _| l.battery_pct },
            Track { label: T.battery_power, unit: Unit::Watts, get: |l, _, _| l.discharge_w.or(l.charge_w) },
        ];
        const GPU: &[Track] = &[
            Track { label: T.use_, unit: Unit::Percent, get: |l, s, i| gpu_live(l, s, i)?.pct },
            Track { label: T.power, unit: Unit::Watts, get: |l, s, i| gpu_live(l, s, i)?.watts },
        ];
        const NET: &[Track] = &[
            Track { label: T.down, unit: Unit::Rate, get: |l, s, _| net_live(l, s)?.down_bps },
            Track { label: T.up, unit: Unit::Rate, get: |l, s, _| net_live(l, s)?.up_bps },
        ];
        match self {
            Self::Cpu => CPU,
            Self::Ram => RAM,
            Self::Disk(_) => DISK,
            Self::Battery => BATTERY,
            Self::Gpu(_) => GPU,
            Self::Net => NET,
            _ => &[],
        }
    }

    pub fn face(self, s: &Snapshot, live: Option<&Live>) -> Face {
        let empty = Live::default();
        let live = live.unwrap_or(&empty);
        let i = self.index();
        let percent = |v: Option<f64>| v.map_or_else(|| "…".to_string(), |v| Unit::Percent.show(v));
        let speed = |f: &dyn Fn(&Speed) -> Option<String>| match &s.speed {
            Section::Reading => Some(T.measuring.to_string()),
            Section::Ready(v) => f(v),
            Section::Failed(_) => None,
        };
        let (icon, title) = match self {
            Self::Cpu => (icons::CPU, T.cpu.into()),
            Self::Ram => (icons::RAM, T.ram.into()),
            Self::Disk(_) => disk_title(s, i),
            Self::Battery => (icons::BATTERY, T.battery.into()),
            Self::Gpu(_) => (icons::GPU, gpu_title(s, i)),
            Self::Net if net(s).is_some_and(|n| !n.is_wifi()) => (icons::LAN, T.lan.into()),
            Self::Net => (icons::WIFI, T.wifi.into()),
            Self::Screen(_) => (icons::SCREEN, screen_title(s, i).into()),
            Self::Others => (icons::OTHERS, T.others.into()),
            Self::Machine => (icons::LAPTOP, T.machine.into()),
        };
        let face = |value: String, lines: Vec<Option<String>>, status| Face {
            icon,
            title: title.clone(),
            value,
            lines: lines.into_iter().flatten().collect(),
            status,
        };
        let waiting = |failed: bool| face((if failed { T.failed } else { T.reading }).into(), vec![], None);
        let none = || face(T.missing.into(), vec![], None);
        /// القسم الجاهز، وإلا البطاقة بتقول ليش مش جاهز
        macro_rules! ready {
            ($section:expr) => {
                match &$section {
                    Section::Ready(v) => v,
                    Section::Reading => return waiting(false),
                    Section::Failed(_) => return waiting(true),
                }
            };
        }
        match self {
            Self::Cpu => {
                let Some(c) = ready!(s.cpu).first() else { return none() };
                face(
                    percent(live.cpu_pct),
                    vec![
                        c.name.as_deref().map(|n| ltr(short_cpu(n))),
                        c.number_of_cores.map(|n| count(n.into(), &T.cores)),
                        speed(&|v| v.cpu_multi.map(|p| fill(T.points, &[&crate::text::thousands(p.into())]))),
                    ],
                    None,
                )
            }
            Self::Ram => {
                let r = ready!(s.ram);
                face(
                    percent(ram_pct(live)),
                    vec![
                        Some(format!("{} {}", gib(r.total_bytes()), r.kind().map(ltr).unwrap_or_default())),
                        r.empty_slots().filter(|n| *n > 0).map(|n| format!("{}: {}", T.empty_slots, ltr(n))),
                        speed(&|v| v.ram_gbps.map(|g| ltr(format!("{g:.1} GB/s")))),
                    ],
                    None,
                )
            }
            Self::Disk(_) => {
                let all = ready!(s.disks);
                let Some(d) = all.disks.get(i) else { return none() };
                face(
                    percent(disk_live(live, s, i).and_then(|d| d.busy_pct)),
                    vec![
                        d.friendly_name.as_deref().map(ltr),
                        Some(format!("{} {}", d.size.map(decimal).unwrap_or_default(), disk_kind(d).map(ltr).unwrap_or_default())),
                        has_windows(all, d).then(|| speed(&|v| v.disk_mbps.map(|m| ltr(format!("{m:.0} MB/s"))))).flatten(),
                    ],
                    Some(disk_status(d)),
                )
            }
            Self::Battery => {
                let Some(b) = ready!(s.battery) else { return none() };
                let watts = |label: &str, v: Option<f64>| v.map(|v| format!("{label} {}", Unit::Watts.show(v)));
                face(
                    percent(live.battery_pct),
                    vec![
                        watts(T.drawing, live.discharge_w)
                            .or_else(|| watts(T.charging, live.charge_w))
                            .or_else(|| (live.online == Some(true)).then(|| format!("{}: {}", T.charger, T.plugged))),
                        b.cycles.map(|c| count(c.into(), &T.cycles)),
                    ],
                    // بدون حكم منيح أو سيّئ: العلامات بالفحص
                    b.health_pct().map(|h| (Tone::Quiet, fill(T.capacity_of, &[&format!("{h:.0}%")]))),
                )
            }
            Self::Gpu(_) => {
                let Some(g) = ready!(s.gpus).get(i) else { return none() };
                let now = gpu_live(live, s, i);
                face(
                    if now.is_some_and(|n| n.asleep) { T.asleep.into() } else { percent(now.and_then(|n| n.pct)) },
                    vec![g.name.as_deref().map(ltr), g.adapter_ram.map(|b| format!("{}: {}", T.memory, gib(b)))],
                    None,
                )
            }
            Self::Net => {
                ready!(s.network);
                let Some(n) = net(s) else { return none() };
                let now = net_live(live, s);
                let up = now.map_or(n.status.as_deref() == Some("Up"), |n| n.connected);
                face(
                    (if up { T.connected } else { T.disconnected }).into(),
                    vec![n.interface_description.as_deref().map(ltr), now.and_then(|n| n.link_bps).map(mbps)],
                    None,
                )
            }
            Self::Screen(_) => {
                let Some(m) = ready!(s.monitors).get(i) else { return none() };
                face(
                    m.current.map_or_else(|| T.unknown.into(), |c| ltr(format!("{:.0} Hz", c.hz))),
                    vec![Some(screen_name(m)), inches(m), m.current.map(|c| ltr(format!("{}×{}", c.width, c.height)))],
                    m.below_best().then(|| (Tone::Warn, T.below_best.into())),
                )
            }
            Self::Others => {
                let o = ready!(s.others);
                let total: usize = o.devices.values().map(Vec::len).sum();
                let bad = o.problem_devices.len();
                face(
                    count(total as u64, &T.pieces),
                    vec![Some([T.keyboards, T.cameras, T.audio, T.bluetooth].join("، "))],
                    Some(if bad == 0 {
                        (Tone::Good, T.no_problems.into())
                    } else {
                        (Tone::Warn, count(bad as u64, &T.problems))
                    }),
                )
            }
            Self::Machine => {
                let m = ready!(s.machine);
                let w = &m.windows;
                let caption = w.caption.as_deref().map(|c| c.replace("Microsoft ", ""));
                face(
                    caption.map_or_else(|| T.unknown.into(), ltr),
                    vec![
                        w.display_version.as_deref().map(ltr),
                        m.bios.date.as_deref().map(|d| format!("{}: {}", T.bios_date, ltr(d))),
                    ],
                    None,
                )
            }
        }
    }
}

pub fn ram_pct(l: &Live) -> Option<f64> {
    Some(l.ram_used? as f64 / l.ram_total.filter(|t| *t > 0)? as f64 * 100.0)
}

pub fn disk_live<'a>(l: &'a Live, s: &Snapshot, i: usize) -> Option<&'a DiskLive> {
    let index = s.disks.ready()?.disks.get(i)?.index?;
    l.disks.iter().find(|d| d.index == index)
}

/// السرعة بتنقاس على هارد ويندوز بس
pub fn has_windows(all: &Disks, d: &Disk) -> bool {
    all.volumes.iter().any(|v| v.disk == d.index && v.device_id.as_deref() == Some("C:"))
}

pub fn gpu_live<'a>(l: &'a Live, s: &Snapshot, i: usize) -> Option<&'a GpuLive> {
    let name = s.gpus.ready()?.get(i)?.name.as_deref()?;
    l.gpus.iter().find(|g| clean(&g.name).as_deref() == Some(name))
}

/// الواي فاي أول، وعلى جهاز بدونه الكيبل
pub fn net(s: &Snapshot) -> Option<&Net> {
    let all = s.network.ready()?;
    all.iter().find(|n| n.is_wifi()).or_else(|| all.first())
}

pub fn net_live<'a>(l: &'a Live, s: &Snapshot) -> Option<&'a NetLive> {
    let name = net(s)?.interface_description.as_deref()?;
    l.net.iter().find(|n| clean(&n.name).as_deref() == Some(name))
}

fn disk_title(s: &Snapshot, i: usize) -> (&'static str, String) {
    match s.disks.ready().and_then(|d| d.disks.get(i)) {
        Some(d) if d.flash => (icons::STICK, T.flash.into()),
        Some(d) if d.external => (icons::DISK_OUT, T.disk_out.into()),
        _ => (icons::DISK, T.disk.into()),
    }
}

fn gpu_title(s: &Snapshot, i: usize) -> String {
    let name = s.gpus.ready().and_then(|g| g.get(i)?.name.clone()).unwrap_or_default().to_ascii_uppercase();
    ["NVIDIA", "AMD", "Intel"]
        .iter()
        .find(|v| name.contains(&v.to_ascii_uppercase()))
        .map_or_else(|| T.gpu.into(), |v| fill(T.gpu_of, &[v]))
}

pub fn screen_title(s: &Snapshot, i: usize) -> &'static str {
    match s.monitors.ready().and_then(|m| m.get(i)) {
        Some(m) if !m.internal() => T.screen_out,
        _ => T.screen,
    }
}

pub fn screen_name(m: &Monitor) -> String {
    let code = || Some(format!("{} {}", m.manufacturer.as_deref()?, m.product.as_deref()?));
    m.name.as_deref().and_then(clean).or_else(code).map_or_else(|| T.unknown.into(), ltr)
}

pub fn inches(m: &Monitor) -> Option<String> {
    m.inches().map(|v| fill(T.inches, &[&format!("{v:.1}")]))
}

/// الرام والأقسام: 1024، مثل ما ويندوز بيعرضها
pub fn gib(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    fill(T.gb, &[&if (g - g.round()).abs() < 0.05 { format!("{g:.0}") } else { format!("{g:.1}") }])
}

/// حجم الهارد مثل ما مكتوب عليه: 1000
pub fn decimal(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g < 950.0 {
        return fill(T.gb, &[&format!("{g:.0}")]);
    }
    let t = g / 1000.0;
    fill(T.tb, &[&if (t - t.round()).abs() < 0.05 { format!("{t:.0}") } else { format!("{t:.1}") }])
}

pub fn mbps(bps: f64) -> String {
    ltr(format!("{:.0} Mbps", bps / 1e6))
}

pub fn disk_kind(d: &Disk) -> Option<String> {
    match (d.bus_type.as_deref(), d.media_type.as_deref()) {
        (Some("NVMe"), _) => Some("SSD NVMe".into()),
        (Some(bus), _) if d.external => Some(bus.into()),
        (Some(bus), Some(media)) => Some(format!("{media} {bus}")),
        (bus, media) => bus.or(media).map(Into::into),
    }
}

pub fn warning(w: &Warning) -> String {
    match w {
        Warning::Spare => T.warn_spare.into(),
        Warning::Temperature => T.warn_temp.into(),
        Warning::Reliability => T.warn_reliability.into(),
        Warning::ReadOnly => T.warn_read_only.into(),
        Warning::Backup => T.warn_backup.into(),
        Warning::Predicted => T.warn_predicted.into(),
        Warning::Reallocated(n) => fill(T.warn_reallocated, &[&n.to_string()]),
        Warning::Pending(n) => fill(T.warn_pending, &[&n.to_string()]),
    }
}

pub fn disk_status(d: &Disk) -> (Tone, String) {
    match (&d.health, d.health_status.as_deref()) {
        (Health::Ready(DiskHealth { warnings, .. }), _) if !warnings.is_empty() => (Tone::Bad, T.disk_warns.into()),
        (_, Some("Warning" | "Unhealthy")) => (Tone::Bad, T.disk_bad_windows.into()),
        (Health::Ready(h), _) => match h.percent() {
            Some(p) => (crate::disk::meaning(h).0, fill(T.health_pct, &[&format!("{p}%")])),
            None => (Tone::Quiet, T.disk_ok.into()),
        },
        _ if d.flash => (Tone::Quiet, T.flash_no_health.into()),
        (Health::NeedsAdmin, _) => (Tone::Quiet, T.health_needs_admin.into()),
        (_, Some("Healthy")) => (Tone::Quiet, T.disk_ok_windows.into()),
        _ => (Tone::Quiet, T.health_unsupported.into()),
    }
}
