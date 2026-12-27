//! نفس النتائج كجدول إكسل: سطر لكل جهاز، وورقة لحالها للشاشات الخارجية.
use super::{title, tip, troubles};
use crate::cards::{disk_kind, screen_name, Card};
use crate::finding;
use crate::hand::face;
use crate::text::{fill, T};
use oncore_device::advice::advice;
use oncore_device::exam::PartId;
use oncore_device::facts::short_cpu;
use oncore_device::health::Health;
use oncore_device::locks::verdict;
use oncore_device::record::{About, Record, Saved};
use serde::Serialize;

#[derive(Serialize)]
enum Cell {
    Text(String),
    Number(f64),
    Empty,
}

#[derive(Serialize)]
pub struct Sheet {
    name: String,
    rows: Vec<Vec<Cell>>,
}

/// علامات الاتجاه للشاشة بس: بالإكسل بتخرّب البحث والنسخ
fn text(s: impl AsRef<str>) -> Cell {
    let s: String = s.as_ref().chars().filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}')).collect();
    if s.is_empty() { Cell::Empty } else { Cell::Text(s) }
}

fn number(n: Option<f64>) -> Cell {
    n.map_or(Cell::Empty, Cell::Number)
}

fn maybe(s: Option<impl AsRef<str>>) -> Cell {
    s.map_or(Cell::Empty, text)
}

/// قطع العلامات، كل وحدة بعمود
const MARKS: [fn(&PartId) -> bool; 15] = [
    |p| *p == PartId::Cpu,
    |p| *p == PartId::Ram,
    |p| matches!(p, PartId::Disk(_)),
    |p| matches!(p, PartId::Gpu(_)),
    |p| *p == PartId::Battery,
    |p| *p == PartId::Panel,
    |p| *p == PartId::Keyboard,
    |p| *p == PartId::Touchpad,
    |p| *p == PartId::Touch,
    |p| *p == PartId::Speakers,
    |p| *p == PartId::Mic,
    |p| *p == PartId::Camera,
    |p| *p == PartId::Wifi,
    |p| *p == PartId::Bluetooth,
    |p| *p == PartId::Ports,
];

fn mark_names() -> [&'static str; 15] {
    use PartId::*;
    let f = |p: PartId| face(&p).0;
    [T.cpu, T.ram, T.disk, T.gpu, T.battery, f(Panel), f(Keyboard), f(Touchpad), f(Touch), f(Speakers), f(Mic), f(Camera), f(Wifi), f(Bluetooth), f(Ports)]
}

/// أوطى علامة من هالنوع: هارد تعبان ما بيتخبّى ورا الثاني
fn worst(r: &Record, of: fn(&PartId) -> bool) -> Cell {
    let all = r.snapshot.exam.results.iter().filter(|(p, _)| of(p)).filter_map(|(_, o)| o.score.points);
    all.min().map_or_else(|| text(T.untested), |p| Cell::Number(p.into()))
}

fn machine(r: &Record) -> Vec<Cell> {
    let s = &r.snapshot;
    let windows = s.machine.ready().map(|m| {
        let parts = [m.windows.caption.as_deref().map(|c| c.replace("Microsoft ", "")), m.windows.display_version.clone()];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    });
    let locks = s.locks.ready().map(|l| {
        let all: Vec<String> = verdict(l).iter().map(|f| finding(f).1).collect();
        if all.is_empty() { T.no.to_string() } else { all.join(" ") }
    });
    let disks = s.disks.ready().map(|d| {
        let one = |d: &oncore_device::model::Disk| {
            let size = d.size.map(crate::cards::decimal);
            [d.friendly_name.clone(), size, disk_kind(d)].into_iter().flatten().collect::<Vec<_>>().join(" ")
        };
        d.disks.iter().map(one).collect::<Vec<_>>().join("، ")
    });
    let mut row = vec![
        text(&r.saved),
        text(&r.note),
        text(title(r)),
        maybe(r.serial()),
        maybe(windows),
        maybe(locks),
        maybe(s.cpu.ready().and_then(|c| c.first()?.name.as_deref().map(short_cpu))),
        number(s.ram.ready().map(|r| (r.total_bytes() >> 30) as f64).filter(|g| *g > 0.0)),
        maybe(disks),
        maybe(s.gpus.ready().map(|g| g.iter().filter_map(|g| g.name.clone()).collect::<Vec<_>>().join("، "))),
        number(s.battery.ready().and_then(|b| b.as_ref()?.health_pct()).map(f64::round)),
        r.average().map_or_else(|| text(T.untested), |p| Cell::Number(p.into())),
    ];
    row.extend(MARKS.iter().map(|of| worst(r, *of)));
    row.push(text(troubles(s).join("، ")));
    row.push(text(advice(s).iter().map(|a| tip(a, s).1).collect::<Vec<_>>().join(" ")));
    row.push(if s.demo { text(T.demo_short) } else { Cell::Empty });
    row
}

fn monitor(r: &Record) -> Option<Vec<Cell>> {
    let m = r.snapshot.monitors.ready()?.first()?;
    let mode = |m: Option<oncore_device::model::Mode>| maybe(m.map(|m| format!("{}×{} {:.0} Hz", m.width, m.height, m.hz)));
    let why = r.snapshot.exam.results.first().map(|(_, o)| super::reasons(o));
    Some(vec![
        text(&r.saved),
        text(&r.note),
        text(screen_name(m)),
        number(m.inches().map(|i| (i * 10.0).round() / 10.0)),
        number(m.year.map(f64::from)),
        mode(m.current),
        mode(m.best),
        r.average().map_or_else(|| text(T.untested), |p| Cell::Number(p.into())),
        maybe(why),
        if r.snapshot.demo { text(T.demo_short) } else { Cell::Empty },
    ])
}

fn drive(r: &Record) -> Option<Vec<Cell>> {
    let s = &r.snapshot;
    let d = s.disks.ready()?.disks.first()?;
    let health = if let Health::Ready(h) = &d.health { Some(h) } else { None };
    Some(vec![
        text(&r.saved),
        text(&r.note),
        text(title(r)),
        text(Card::Disk(0).face(s, None).title),
        number(d.size.map(|b| (b as f64 / 1e9).round())),
        number(health.and_then(|h| h.percent()).map(f64::from)),
        number(health.and_then(|h| h.power_on_hours).map(|h| h as f64)),
        r.average().map_or_else(|| text(T.untested), |p| Cell::Number(p.into())),
        maybe(s.exam.results.first().map(|(_, o)| super::reasons(o))),
        if s.demo { text(T.demo_short) } else { Cell::Empty },
    ])
}

pub fn sheets(all: &[Saved]) -> Vec<Sheet> {
    let head = |names: &[&str]| names.iter().map(text).collect::<Vec<_>>();
    let mut machines = vec![head(&[
        T.col_date, T.col_note, T.col_device, T.col_serial, T.col_windows, T.col_locked, T.cpu, T.col_ram, T.disk, T.col_gpus, T.col_battery, T.average,
    ])];
    machines[0].extend(mark_names().iter().map(|n| text(fill(T.col_mark, &[n]))));
    machines[0].extend(head(&[T.col_troubles, T.advice, T.col_demo]));
    let mut monitors = vec![head(&[T.col_date, T.col_note, T.screen_out, T.col_inches, T.col_year, T.col_now, T.col_best, T.score, T.col_why, T.col_demo])];
    let mut drives = vec![head(&[T.col_date, T.col_note, T.name, T.kind, T.col_gb, T.col_health, T.hours_on, T.score, T.col_why, T.col_demo])];
    for s in all {
        match s.record.about {
            About::Drive(_) => drives.extend(drive(&s.record)),
            About::Machine => machines.push(machine(&s.record)),
            About::Monitor(_) => monitors.extend(monitor(&s.record)),
        }
    }
    let sheet = |name: &str, rows| Sheet { name: name.into(), rows };
    let mut out = vec![sheet(T.sheet_devices, machines)];
    if monitors.len() > 1 {
        out.push(sheet(T.sheet_screens, monitors));
    }
    if drives.len() > 1 {
        out.push(sheet(T.sheet_drives, drives));
    }
    out
}
