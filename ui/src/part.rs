//! صفحة القطعة: أرقامها ورسمها وكل تفاصيلها.
use crate::cards::*;
use crate::exam::Verdict;
use crate::icons::{self, Icon};
use crate::results::SaveCard;
use crate::plot::Chart;
use crate::text::{count, fill, ltr, thousands, T};
use crate::{call, call_for, App, Unit};
use leptos::prelude::*;
use oncore_device::exam::PartId;
use oncore_device::record::About;
use oncore_device::facts::clean;
use oncore_device::health::{Health, Warning};
use oncore_device::model::*;

/// صف بجدول التفاصيل. القيمة الناقصة بتنكتب «مش معروف»، ما بتنشال
type Row = (String, String);

fn row(label: impl Into<String>, value: Option<String>) -> Row {
    (label.into(), value.unwrap_or_else(|| T.unknown.into()))
}

fn latin(s: &Option<String>) -> Option<String> {
    s.as_deref().map(ltr)
}

fn onoff(v: Option<bool>) -> Option<String> {
    v.map(|v| (if v { T.on } else { T.off }).into())
}

fn mode(m: Option<Mode>) -> Option<String> {
    m.map(|m| ltr(format!("{}×{}  {:.0} Hz", m.width, m.height, m.hz)))
}

/// جداول التفاصيل: عنوان (فاضي للأول) وصفوف
fn tables(card: Card, s: &Snapshot) -> Vec<(String, Vec<Row>)> {
    let i = card.index();
    let speed = s.speed.ready().cloned().unwrap_or_default();
    let points = |p: Option<u32>| p.map(|p| fill(T.points, &[&thousands(p.into())]));
    match card {
        Card::Cpu => s
            .cpu
            .ready()
            .into_iter()
            .flatten()
            .map(|c| {
                let cache = |kb: Option<u32>| kb.filter(|k| *k > 0).map(|k| ltr(format!("{:.1} MB", k as f64 / 1024.0)));
                let mut rows = vec![
                    row(T.model, latin(&c.name)),
                    row(T.cores_label, c.number_of_cores.map(|n| count(n.into(), &T.cores))),
                    row(T.threads_label, c.number_of_logical_processors.map(|n| count(n.into(), &T.threads))),
                    row(T.base_clock, c.max_clock_speed.map(|m| ltr(format!("{:.1} GHz", m as f64 / 1000.0)))),
                    row(fill(T.cache, &["L2"]), cache(c.l2_cache_size)),
                    row(fill(T.cache, &["L3"]), cache(c.l3_cache_size)),
                    row(T.virtualization, onoff(c.virtualization_firmware_enabled)),
                ];
                if s.speed.ready().is_some() {
                    rows.push(row(T.speed_one, points(speed.cpu_single)));
                    rows.push(row(T.speed_all, points(speed.cpu_multi)));
                }
                (String::new(), rows)
            })
            .collect(),
        Card::Ram => {
            let Some(r) = s.ram.ready() else { return vec![] };
            let mut all = vec![(
                String::new(),
                vec![
                    row(T.size, Some(gib(r.total_bytes()))),
                    row(T.kind, r.kind().map(ltr)),
                    row(T.empty_slots, r.empty_slots().map(|n| if n == 0 { T.missing.into() } else { count(n.into(), &T.slots) })),
                    row(T.max_ram, r.max_kb.map(|k| gib(k << 10))),
                ],
            )];
            if s.speed.ready().is_some() {
                all[0].1.push(row(T.speed_ram, speed.ram_gbps.map(|g| ltr(format!("{g:.1} GB/s")))));
            }
            all.extend(r.modules.iter().enumerate().map(|(n, m)| {
                (
                    fill(T.slot, &[&(n + 1).to_string()]),
                    vec![
                        row(T.size, m.capacity.map(gib)),
                        row(T.maker, latin(&m.manufacturer)),
                        row(T.model, latin(&m.part_number.as_deref().and_then(clean))),
                        row(T.speed, m.configured_clock_speed.or(m.speed).map(|v| ltr(format!("{v} MT/s")))),
                    ],
                )
            }));
            all
        }
        Card::Disk(_) => {
            let Some((all, d)) = s.disks.ready().and_then(|all| Some((all, all.disks.get(i)?))) else { return vec![] };
            let volumes: Vec<&Volume> = all.volumes.iter().filter(|v| (v.disk.is_none() && !d.external) || v.disk == d.index).collect();
            let mut first = vec![
                row(T.model, latin(&d.friendly_name)),
                row(T.size, d.size.map(decimal)),
                row(T.kind, disk_kind(d).map(ltr)),
                row(T.firmware, latin(&d.firmware_version)),
            ];
            if s.speed.ready().is_some() && has_windows(all, d) {
                first.push(row(T.speed_disk, speed.disk_mbps.map(|m| ltr(format!("{m:.0} MB/s")))));
            }
            let mut out = vec![(String::new(), first)];
            if let Health::Ready(h) = &d.health {
                out.push((
                    T.health.into(),
                    vec![
                        (fill(T.life_left, &[""]).trim_end().into(), h.life_left_pct.map_or_else(|| T.life_unknown.into(), |p| ltr(format!("{p}%")))),
                        row(T.hours_on, h.power_on_hours.map(|n| count(n, &T.hours))),
                        row(T.written, h.written_bytes.map(decimal)),
                        row(T.temp, h.temp_c.map(|t| ltr(format!("{t} °C")))),
                        row(T.media_errors, h.media_errors.map(|n| if n == 0 { T.missing.into() } else { count(n, &T.errors) })),
                    ]
                    .into_iter()
                    .chain(crate::disk::extra_rows(h))
                    .collect(),
                ));
            }
            out.extend(volumes.iter().map(|v| {
                let free = v.size.zip(v.free_space).map(|(size, free)| {
                    let g = |b: u64| format!("{:.0}", b as f64 / (1u64 << 30) as f64);
                    fill(T.free_of, &[&g(free), &g(size)])
                });
                (
                    fill(T.partition, &[v.device_id.as_deref().unwrap_or_default()]),
                    vec![(T.size.into(), free.unwrap_or_else(|| T.locked_partition.into())), row(T.kind, latin(&v.file_system))],
                )
            }));
            out
        }
        Card::Battery => {
            let Some(Some(b)) = s.battery.ready() else { return vec![] };
            let mwh = |v: Option<u64>| v.map(|v| ltr(format!("{} mWh", thousands(v))));
            vec![(
                String::new(),
                vec![
                    row(T.health, b.health_pct().map(|h| fill(T.capacity_of, &[&format!("{h:.0}%")]))),
                    row(T.full, mwh(b.full_mwh)),
                    row(T.design, mwh(b.design_mwh)),
                    (T.charges.into(), b.cycles.map_or_else(|| T.not_counted.into(), |c| count(c.into(), &T.cycles))),
                    row(T.maker, latin(&b.manufacturer)),
                    row(T.chemistry, latin(&b.chemistry)),
                ],
            )]
        }
        Card::Gpu(_) => {
            let Some(g) = s.gpus.ready().and_then(|g| g.get(i)) else { return vec![] };
            vec![(
                String::new(),
                vec![
                    row(T.model, latin(&g.name)),
                    row(T.memory, g.adapter_ram.map(gib)),
                    row(T.driver, latin(&g.driver_version)),
                ],
            )]
        }
        Card::Net => s
            .network
            .ready()
            .into_iter()
            .flatten()
            .map(|n| {
                (
                    (if n.is_wifi() { T.wifi } else { T.lan }).into(),
                    vec![
                        row(T.model, latin(&n.interface_description)),
                        row(T.speed, latin(&n.link_speed).filter(|_| n.status.as_deref() == Some("Up"))),
                    ],
                )
            })
            .collect(),
        Card::Screen(_) => {
            let Some(m) = s.monitors.ready().and_then(|m| m.get(i)) else { return vec![] };
            vec![(
                String::new(),
                vec![
                    row(T.model, Some(screen_name(m))),
                    row(T.maker, latin(&m.manufacturer)),
                    row(T.size, inches(m)),
                    row(T.resolution, mode(m.current)),
                    row(T.best_mode, mode(m.best)),
                    row(T.made_in, m.year.map(ltr)),
                    row(T.connection, connection(m)),
                ],
            )]
        }
        Card::Others => {
            let Some(o) = s.others.ready() else { return vec![] };
            let name = |p: &Part| p.name.as_deref().map_or_else(|| T.unnamed.into(), ltr);
            let problem = |p: &Part| match p.problem.as_deref() {
                Some("28") => T.problem_driver.into(),
                Some("22") => T.problem_disabled.into(),
                Some("10" | "31" | "43") => T.problem_start.into(),
                code => fill(T.problem_code, &[code.unwrap_or("?")]),
            };
            let mut out = vec![];
            if !o.problem_devices.is_empty() {
                out.push((T.with_problem.into(), o.problem_devices.iter().map(|p| (name(p), problem(p))).collect()));
            }
            for (class, title) in [
                ("Keyboard", T.keyboards),
                ("Mouse", T.mice),
                ("Camera", T.cameras),
                ("AudioEndpoint", T.audio),
                ("Bluetooth", T.bluetooth),
                ("Biometric", T.biometric),
            ] {
                let list = o.devices.get(class).map(Vec::as_slice).unwrap_or_default();
                let rows = if list.is_empty() {
                    vec![(T.missing.into(), String::new())]
                } else {
                    list.iter().map(|p| (name(p), String::new())).collect()
                };
                out.push((title.into(), rows));
            }
            out
        }
        Card::Machine => {
            let Some(m) = s.machine.ready() else { return vec![] };
            let secure = s.locks.ready().and_then(|l| l.secure_boot).map(|v| v == 1);
            let version = m.windows.build.as_ref().map(|b| match m.windows.ubr {
                Some(u) => ltr(format!("{b}.{u}")),
                None => ltr(b),
            });
            let board = [&m.board.manufacturer, &m.board.product].into_iter().flatten().cloned().collect::<Vec<_>>().join(" ");
            vec![
                (
                    String::new(),
                    vec![
                        row(T.maker, latin(&m.system.manufacturer)),
                        row(T.model, latin(&m.system.model)),
                        row(T.serial, latin(&m.bios.serial)),
                        row(T.board, clean(&board).map(ltr)),
                        row(T.bios, latin(&m.bios.version).map(|v| format!("{v} {}", m.bios.date.as_deref().map(ltr).unwrap_or_default()))),
                    ],
                ),
                (
                    T.windows.into(),
                    vec![
                        row(T.name, latin(&m.windows.caption)),
                        row(T.build, version.map(|v| format!("{} {v}", m.windows.display_version.as_deref().map(ltr).unwrap_or_default()))),
                        row(T.installed, latin(&m.windows.installed)),
                        row(T.secure_boot, onoff(secure)),
                    ],
                ),
            ]
        }
    }
}

fn connection(m: &Monitor) -> Option<String> {
    if m.internal() {
        return Some(T.internal.into());
    }
    Some(ltr(match m.connection? {
        0 => "VGA",
        4 => "DVI",
        5 => "HDMI",
        10 | 18 => "DisplayPort",
        15 => "Miracast",
        17 => "USB",
        _ => return None,
    }))
}

/// إله رقم سرعة: المعالج والرام وهارد ويندوز
fn has_speed(card: Card, s: &Snapshot) -> bool {
    match card {
        Card::Cpu | Card::Ram => true,
        Card::Disk(i) => s.disks.ready().and_then(|all| Some(has_windows(all, all.disks.get(i)?))).unwrap_or_default(),
        _ => false,
    }
}

/// ملاحظات تحت الجداول
fn notes(card: Card, s: &Snapshot) -> Vec<(Tone, String)> {
    let mut out = vec![];
    let i = card.index();
    match card {
        Card::Disk(_) => {
            if let Some(Health::Ready(h)) = s.disks.ready().and_then(|d| d.disks.get(i)).map(|d| &d.health) {
                // القطاعات مكتوبة تحت مع الصحة، وكم نزّلتها
                let sectors = |w: &&Warning| matches!(w, Warning::Reallocated(_) | Warning::Pending(_));
                out.extend(h.warnings.iter().filter(|w| !sectors(w)).map(|w| (Tone::Bad, warning(w))));
            }
            if s.disks.ready().and_then(|d| d.disks.get(i)).is_some_and(|d| !d.external) && !has_speed(card, s) {
                out.push((Tone::Quiet, T.speed_other_disk.into()));
            }
        }
        Card::Screen(_) if s.monitors.ready().and_then(|m| m.get(i)).is_some_and(Monitor::below_best) => {
            out.push((Tone::Warn, T.below_best_why.into()));
        }
        Card::Machine => out.push((Tone::Quiet, T.locks_limit.into())),
        _ => {}
    }
    if has_speed(card, s) {
        if let Some(v) = s.speed.ready() {
            if v.on_battery {
                out.push((Tone::Quiet, T.speed_on_battery.into()));
            }
            if v.busy {
                out.push((Tone::Quiet, T.speed_busy.into()));
            }
        }
        if card == Card::Cpu {
            out.push((Tone::Quiet, T.speed_note.into()));
        }
    }
    out
}

#[component]
pub fn PartPage(card: Card, app: App) -> impl IntoView {
    let face = Memo::new(move |_| app.snap.with(|s| app.now.with(|l| card.face(s, l.as_ref()))));
    let details = Memo::new(move |_| app.snap.with(|s| tables(card, s)));
    let remarks = Memo::new(move |_| app.snap.with(|s| notes(card, s)));
    // التحذيرات فوق، والشرح تحت
    let notes_view = move |alarms: bool| {
        move || {
            let list = remarks.get().into_iter().filter(|(tone, _)| (*tone != Tone::Quiet) == alarms);
            list.map(|(tone, text)| view! { <p class=format!("note {}", tone.class())><Icon path=tone.icon()/>{text}</p> }).collect_view()
        }
    };
    let measuring = Memo::new(move |_| app.snap.with(|s| s.speed == Section::Reading));
    let examining = Memo::new(move |_| app.snap.with(|s| s.exam.running.is_some()));
    let speed = Memo::new(move |_| app.snap.with(|s| has_speed(card, s)));
    let asleep = Memo::new(move |_| {
        let Card::Gpu(i) = card else { return false };
        app.snap.with(|s| app.now.with(|l| l.as_ref().and_then(|l| gpu_live(l, s, i)).is_some_and(|g| g.asleep)))
    });
    let needs_admin = Memo::new(move |_| {
        app.snap.with(|s| s.disks.ready().and_then(|d| d.disks.get(card.index())).is_some_and(|d| d.health == Health::NeedsAdmin))
    });
    let charts = card
        .tracks()
        .iter()
        .map(|t| {
            let t = *t;
            let points = app.points(card, t);
            // قراءة ما بيعطيها الجهاز ما إلها رسم فاضي
            let any = Memo::new(move |_| points.with(|p| p.iter().any(Option::is_some)));
            let first = t.label == card.tracks()[0].label;
            view! { <Show when=move || first || any.get()><Chart label=t.label points unit=t.unit/></Show> }
        })
        .collect_view();
    let saved = RwSignal::new(None::<Result<String, String>>);
    let save = move |_| leptos::task::spawn_local(async move { saved.set(Some(call_for("save_capture").await)) });
    view! {
        <section class=format!("part {}", card.color())>
            <header class="head">
                <div>
                    <h1>{move || face.get().title}</h1>
                    <p class="soft n">{move || face.get().lines.first().cloned()}</p>
                </div>
                <button class="ghost" id="back" on:click=move |_| app.close()>
                    <Icon path=icons::BACK/>
                    {T.back}
                </button>
            </header>
            <div class="now">
                <strong class="n">{move || face.get().value}<Unit card face/></strong>
                {move || face.get().status.map(|(tone, text)| view! { <Status tone text/> })}
                {extra(card, app)}
            </div>
            {notes_view(true)}
            <Verdict card app/>
            {crate::disk::page(card, app)}
            {
                // قطعة من برّا الجهاز بتنحفظ لحالها
                let part = Memo::new(move |_| app.snap.with(|s| card.part(s)));
                move || part.get().filter(PartId::outside).map(|p| view! { <SaveCard app about=About::of(&p)/> })
            }
            <Show when=move || needs_admin.get() && !examining.get()>
                <div class="card ask">
                    <p>{T.read_health_why}</p>
                    <button class="main" on:click=move |_| call("read_health")>{T.read_health}</button>
                </div>
            </Show>
            <div class="charts">{charts}</div>
            <div class="tables">
                {move || details.get().into_iter().map(|(title, rows)| view! {
                    <div class="card">
                        {(!title.is_empty()).then(|| view! { <h2 class="n">{title}</h2> })}
                        <dl>
                            {rows.into_iter().map(|(k, v)| view! { <div><dt class="n">{k}</dt><dd class="n">{v}</dd></div> }).collect_view()}
                        </dl>
                    </div>
                }).collect_view()}
            </div>
            {matches!(card, Card::Disk(_)).then(|| view! { <crate::disk::DriveLog card app/> })}
            <Show when=move || asleep.get()>
                <p class="note quiet"><Icon path=icons::INFO/>{T.asleep_why}</p>
            </Show>
            {notes_view(false)}
            <Show when=move || speed.get()>
                <button class="ghost" disabled=move || measuring.get() || examining.get() on:click=move |_| call("measure_speed")>
                    {move || if measuring.get() { T.measuring } else { T.measure_again }}
                </button>
            </Show>
            <Show when=move || card == Card::Machine>
                <div class="card ask">
                    <p>{T.save_why}</p>
                    <button class="main" on:click=save>{T.save}</button>
                    <p class="n" role="status">
                        {move || saved.get().map(|r| match r {
                            Ok(path) => fill(T.saved, &[&path]),
                            Err(e) => fill(T.save_failed, &[&e]),
                        })}
                    </p>
                </div>
            </Show>
        </section>
    }
}

/// رقم حي زيادة: حرارة الكرت (NVIDIA وAMD بس)، والمستعمل من الرام
fn extra(card: Card, app: App) -> impl IntoView {
    let text = Memo::new(move |_| {
        app.snap.with(|s| {
            app.now.with(|l| {
                let l = l.as_ref()?;
                match card {
                    Card::Gpu(i) => Some(format!("{} {}", T.temp, ltr(format!("{:.0} °C", gpu_live(l, s, i)?.temp_c?)))),
                    Card::Ram => {
                        let gb = |b: u64| format!("{:.1}", b as f64 / (1u64 << 30) as f64);
                        Some(fill(T.used_of, &[&gb(l.ram_used?), &gb(l.ram_total?)]))
                    }
                    _ => None,
                }
            })
        })
    });
    move || text.get().map(|t| view! { <span class="n soft">{t}</span> })
}

#[component]
pub fn Status(tone: Tone, text: String) -> impl IntoView {
    view! { <span class=format!("status n {}", tone.class())><Icon path=tone.icon()/>{text}</span> }
}

