//! صفحة الهارد: خريطة السطح، وسجل الهارد كامل.
use crate::cards::{decimal, gib, Card, Tone};
use crate::exam::{clock, mbps};
use crate::icons::Icon;
use crate::text::{attribute, count, fill, ltr, thousands, T};
use crate::{ask, call_with, App, Nothing};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::bench::{Bench, SHAPES};
use oncore_device::exam::{Job, Measured};
use oncore_device::health::{DiskHealth, Health};
use oncore_device::model::{Disk, Snapshot};
use oncore_device::score::{word, Word};
use oncore_device::surface::{Cell, Ended, Surface};
use serde::{de::DeserializeOwned, Serialize};

pub fn of(card: Card, s: &Snapshot) -> Option<&Disk> {
    let Card::Disk(i) = card else { return None };
    s.disks.ready()?.disks.get(i)
}

/// هالشغلة شغالة على هالهارد؟
fn doing(card: Card, s: &Snapshot, job: Job) -> bool {
    let part = card.part(s);
    s.exam.running.as_ref().is_some_and(|r| r.job == Some(job) && part.is_some_and(|p| r.parts.contains(&p)))
}

/// كلمة لصحة الهارد، وشو تعمل
pub fn meaning(h: &DiskHealth) -> (Tone, &'static str) {
    match h.percent().map(word) {
        // 91% ومعها قطاعات خربانة مش «ما في داعي تعمل إشي»
        Some(Word::Good) if !h.losses().is_empty() => (Tone::Warn, T.health_watch),
        Some(Word::Good) => (Tone::Good, T.health_fine),
        Some(Word::Watch) => (Tone::Warn, T.health_watch),
        Some(Word::Bad) => (Tone::Bad, T.health_bad),
        None => (Tone::Quiet, T.health_hidden),
    }
}

/// كل مربع مدى من الهارد. الشكل مع اللون: نقطة للبطيء كثير، و× للي ما انقرأ
const KINDS: [(Cell, &str, &str); 6] = [
    (Cell::Good, "g", T.cell_good),
    (Cell::Fair, "f", T.cell_fair),
    (Cell::Slow, "s", T.cell_slow),
    (Cell::VerySlow, "v", T.cell_very_slow),
    (Cell::Bad, "b", T.cell_bad),
    (Cell::Unread, "u", T.cell_unread),
];

fn squares(map: &Surface) -> String {
    let class = |c: &Cell| KINDS.iter().find(|k| k.0 == *c).map_or("u", |k| k.1);
    map.cells.iter().map(|c| format!("<i class=\"{}\"></i>", class(c))).collect()
}

#[component]
pub fn Map(map: Surface) -> impl IntoView {
    let read = fill(T.surface_read, &[&decimal(map.read), &decimal(map.total)]);
    let speed = map.mbps().map(|v| fill(T.surface_speed, &[&mbps(v)])).unwrap_or_default();
    let state = match map.ended {
        Ended::Running => fill(T.exam_left, &[&clock(map.left_s().into())]),
        Ended::Complete => T.surface_done.into(),
        Ended::Silent => T.why_surface_silent.into(),
        _ => T.surface_stopped.into(),
    };
    let counted = KINDS.map(|(kind, class, name)| (class, name, map.cells.iter().filter(|c| **c == kind).count()));
    view! {
        <div class="surface" role="img" aria-label=read.clone() inner_html=squares(&map)></div>
        <ul class="legend">
            {counted.into_iter().filter(|c| c.2 > 0).map(|(class, name, n)| view! {
                <li><span class="surface"><i class=class></i></span>{name}" "<b class="n">{thousands(n as u64)}</b></li>
            }).collect_view()}
        </ul>
        <p class="soft small n" role="status">{[read, speed, state].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("، ")}</p>
    }
}

/// بيسأل البرنامج عن شغلة طويلة وهي شغالة، كل نص ثانية
fn follow<R: DeserializeOwned + Clone + Send + Sync + 'static>(here: Memo<bool>, cmd: &'static str) -> RwSignal<Option<R>> {
    let live = RwSignal::new(None::<R>);
    Effect::new(move |_| {
        if !here.get() {
            live.set(None);
            return;
        }
        spawn_local(async move {
            while here.try_get_untracked() == Some(true) {
                if let Ok(Some(now)) = ask::<Option<R>>(cmd, Nothing {}).await {
                    live.try_set(Some(now));
                }
                TimeoutFuture::new(500).await;
            }
        });
    });
    live
}

#[derive(Serialize)]
pub struct Which {
    pub index: u32,
}

#[component]
pub fn SurfaceCard(card: Card, app: App) -> impl IntoView {
    let index = Memo::new(move |_| app.snap.with(|s| of(card, s).and_then(|d| d.index)));
    let here = Memo::new(move |_| app.snap.with(|s| doing(card, s, Job::Surface)));
    let ready = Memo::new(move |_| app.snap.with(|s| s.settled() && s.exam.running.is_none()) && !app.asked.get());
    let saved = Memo::new(move |_| {
        app.snap.with(|s| match &s.exam.result(&card.part(s)?)?.measured {
            Measured::Disk(d) => d.surface.clone(),
            _ => None,
        })
    });
    let time = Memo::new(move |_| app.snap.with(|s| {
        let run = card.part(s).and_then(|p| s.exam.result(&p)).and_then(|o| if let Measured::Disk(d) = &o.measured { Some(d) } else { None });
        of(card, s)?.reading_secs(run)
    }));
    let live = follow::<Surface>(here, "surface");
    let go = move |_| {
        let Some(index) = index.get_untracked() else { return };
        app.asked.set(true);
        call_with(app, "start_surface", Which { index });
    };
    view! {
        <Show when=move || index.get().is_some()>
            <section class="card scan-card" aria-label=T.surface>
                <div class="exam">
                    <div class="say">
                        <b>{T.surface}</b>
                        <p class="soft">{T.surface_why}</p>
                    </div>
                    <div class="acts">
                        <button class="ghost" id="surface" disabled=move || !ready.get() on:click=go>
                            {move || if saved.with(Option::is_some) { T.again } else { T.surface_go }}
                        </button>
                        <span class="soft small n">{move || time.get().map(|t| fill(T.about_time, &[&clock(t)]))}</span>
                    </div>
                </div>
                {move || live.get().or(saved.get()).map(|map| view! { <Map map/> })}
            </section>
        </Show>
    }
}

const SIZES: [u64; 2] = [256 << 20, 1 << 30];

fn size_name(b: u64) -> String {
    if b < 1 << 30 { fill(T.bench_mb, &[&(b >> 20).to_string()]) } else { gib(b) }
}

/// جدول النتيجة: نفس الأسماء اللي بيعرفها الناس من CrystalDiskMark، ومعها شو يعني كل واحد
#[component]
pub fn Rows(bench: Bench) -> impl IntoView {
    let why = [T.bench_seq_deep, T.bench_seq, T.bench_rnd_deep, T.bench_rnd];
    let top = bench.rows.iter().flat_map(|r| [r.read, r.write]).flatten().fold(1.0, f64::max);
    let cell = move |v: Option<f64>| {
        // الأعمدة لوغاريتمية: الصغيرة أبطأ بمية مرة وبتختفي بغير هيك
        let wide = v.map_or(0.0, |v| (v / 1e6 + 1.0).ln() / (top / 1e6 + 1.0).ln() * 100.0);
        view! { <td><b class="n">{v.map_or_else(|| "…".into(), |v| mbps(v / 1e6))}</b><i class="speed" style:width=format!("{wide:.0}%")></i></td> }
    };
    view! {
        <div class="versus">
            <table class="bench">
                <thead><tr><td></td><th scope="col">{T.read}</th><th scope="col">{T.write}</th></tr></thead>
                <tbody>
                    {SHAPES.iter().zip(why).zip(bench.rows).map(|((shape, why), row)| view! {
                        <tr><th scope="row"><span class="n">{ltr(shape.name())}</span><span class="soft small">{why}</span></th>{cell(row.read)}{cell(row.write)}</tr>
                    }).collect_view()}
                </tbody>
            </table>
        </div>
        {bench.complete().then(|| view! { <p class="soft small n">{fill(T.bench_done, &[&ltr(&bench.volume), &size_name(bench.size)])}</p> })}
    }
}

#[derive(Serialize)]
struct Go {
    index: u32,
    volume: String,
    size: u64,
    agreed: bool,
}

/// فحص السرعة. بيكتب على الهارد، فبيسأل كل مرة
#[component]
pub fn BenchCard(card: Card, app: App) -> impl IntoView {
    let index = Memo::new(move |_| app.snap.with(|s| of(card, s).and_then(|d| d.index)));
    let volumes = Memo::new(move |_| {
        app.snap.with(|s| {
            let index = of(card, s).and_then(|d| d.index);
            let all = s.disks.ready().map(|d| d.volumes.as_slice()).unwrap_or_default();
            all.iter().filter(|v| v.disk == index && v.free_space.is_some()).filter_map(|v| v.device_id.clone()).collect::<Vec<_>>()
        })
    });
    let here = Memo::new(move |_| app.snap.with(|s| doing(card, s, Job::Bench)));
    let ready = Memo::new(move |_| app.snap.with(|s| s.settled() && s.exam.running.is_none()) && !app.asked.get());
    let saved = Memo::new(move |_| {
        app.snap.with(|s| match &s.exam.result(&card.part(s)?)?.measured {
            Measured::Disk(d) => d.bench.clone(),
            _ => None,
        })
    });
    // فلاشة بطيئة بتاخد دقايق لتكتب جيجا
    let size = RwSignal::new(if app.snap.with_untracked(|s| of(card, s).is_some_and(|d| d.flash)) { SIZES[0] } else { SIZES[1] });
    let picked = RwSignal::new(None::<String>);
    let volume = Memo::new(move |_| picked.get().filter(|p| volumes.with(|v| v.contains(p))).or_else(|| volumes.with(|v| v.first().cloned())));
    let live = follow::<Bench>(here, "bench");
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let ask_first = move |_| {
        if let Some(d) = dialog.get_untracked() {
            let _ = d.show_modal();
        }
    };
    let shut = move || {
        if let Some(d) = dialog.get_untracked() {
            d.close();
        }
    };
    let go = move |_| {
        shut();
        let Some((index, volume)) = index.get_untracked().zip(volume.get_untracked()) else { return };
        app.asked.set(true);
        call_with(app, "start_bench", Go { index, volume, size: size.get_untracked(), agreed: true });
    };
    view! {
        <Show when=move || index.get().is_some()>
            <section class="card scan-card" aria-label=T.bench>
                <div class="exam">
                    <div class="say"><b>{T.bench}</b><p class="soft">{T.bench_why}</p></div>
                    <fieldset class="times">
                        <legend>{T.bench_size}</legend>
                        {SIZES.map(|b| view! {
                            <label><input type="radio" name="bench-size" prop:checked=move || size.get() == b on:change=move |_| size.set(b)/><span class="n">{size_name(b)}</span></label>
                        }).into_iter().collect_view()}
                    </fieldset>
                    <Show when=move || volumes.with(|v| v.len() > 1)>
                        <fieldset class="times">
                            <legend>{T.bench_volume}</legend>
                            {move || volumes.get().into_iter().map(|v| {
                                let (a, b) = (v.clone(), v.clone());
                                view! { <label><input type="radio" name="bench-volume" prop:checked=move || volume.get().as_ref() == Some(&a) on:change=move |_| picked.set(Some(b.clone()))/><span class="n">{ltr(v)}</span></label> }
                            }).collect_view()}
                        </fieldset>
                    </Show>
                    <div class="acts">
                        <button class="ghost" id="bench" disabled=move || !ready.get() || volume.get().is_none() on:click=ask_first>
                            {move || if saved.with(Option::is_some) { T.again } else { T.bench_go }}
                        </button>
                    </div>
                </div>
                {move || live.get().or(saved.get()).map(|bench| view! { <Rows bench/> })}
                <Show when=move || volume.get().is_none()><p class="soft small">{T.bench_no_volume}</p></Show>
            </section>
            <dialog class="card asks" node_ref=dialog aria-label=T.bench_ask>
                <h2>{T.bench_ask}</h2>
                <p>{move || fill(T.bench_ask_why, &[&ltr(volume.get().unwrap_or_default())])}</p>
                <p class="note warn"><Icon path=Tone::Warn.icon()/><span>{T.bench_ask_lost}</span></p>
                <div class="acts">
                    <button class="main" id="bench-yes" on:click=go>{T.bench_yes}</button>
                    <button class="ghost" autofocus on:click=move |_| shut()>{T.stay}</button>
                </div>
            </dialog>
        </Show>
    }
}

/// سجل الهارد زي ما هو: SMART سطر سطر، أو سجل NVMe
#[component]
pub fn DriveLog(card: Card, app: App) -> impl IntoView {
    let health = Memo::new(move |_| {
        app.snap.with(|s| match &of(card, s)?.health {
            Health::Ready(h) => Some(h.clone()),
            _ => None,
        })
    });
    move || {
        let h = health.get()?;
        if h.attributes.is_empty() {
            return None;
        }
        let losses = h.losses();
        let rows = h.attributes.iter().map(|a| {
            let hurt = losses.iter().any(|l| l.0 == a.id);
            view! {
                <tr class:hurt=hurt>
                    <td class="n">{a.id}</td><th scope="row">{attribute(a.id)}</th>
                    <td class="n">{a.value}</td><td class="n">{a.worst}</td><td class="n">{a.limit}</td><td class="n">{ltr(thousands(a.raw))}</td>
                </tr>
            }
        });
        Some(view! {
            <details class="card log">
                <summary>{T.drive_log}</summary>
                <p class="soft small">{T.drive_log_why}</p>
                <div class="versus">
                    <table>
                        <thead><tr>{[T.log_id, T.name, T.log_now, T.log_worst, T.log_limit, T.log_raw].map(|t| view! { <th scope="col">{t}</th> }).into_iter().collect_view()}</tr></thead>
                        <tbody>{rows.collect_view()}</tbody>
                    </table>
                </div>
            </details>
        })
    }
}

/// كل مشكلة وكم نزّلت الصحة، وشو تعمل
#[component]
pub fn HealthNote(card: Card, app: App) -> impl IntoView {
    let shown = Memo::new(move |_| {
        app.snap.with(|s| match &of(card, s)?.health {
            Health::Ready(h) => {
                let spare = h.low_spare().map(|p| (Tone::Quiet, spare(p)));
                Some((meaning(h), h.percent(), h.losses().into_iter().map(|l| (Tone::Warn, loss(l))).chain(spare).collect::<Vec<_>>()))
            }
            _ => None,
        })
    });
    move || shown.get().map(|((tone, text), percent, losses)| view! {
        <section class=format!("card exam {}", tone.class()) aria-label=T.health>
            <div class="say">
                <p class=format!("mark n {}", tone.class())><Icon path=tone.icon()/>{percent.map_or_else(|| T.unknown.to_string(), |p| fill(T.health_pct, &[&format!("{p}%")]))}</p>
                <p>{text}</p>
                <ul class="why">{losses.into_iter().map(|(tone, l)| view! { <li class=tone.class()><Icon path=tone.icon()/><span>{l}</span></li> }).collect_view()}</ul>
            </div>
        </section>
    })
}

/// الصحة بكم كلمة، للورقة
pub fn summary(card: Card, s: &Snapshot) -> Vec<String> {
    let Some(Health::Ready(h)) = of(card, s).map(|d| &d.health) else { return vec![] };
    let percent = h.percent().map(|p| fill(T.health_pct, &[&format!("{p}%")]));
    let hours = h.power_on_hours.map(|n| format!("{}: {}", T.hours_on, count(n, &T.hours)));
    percent.into_iter().chain(hours).chain(h.low_spare().map(spare)).chain(h.losses().into_iter().map(|l| loss(l).trim_end_matches('.').to_string())).collect()
}

pub fn spare(p: u8) -> String {
    format!("{}: {}", T.spare, ltr(format!("{p}%")))
}

pub fn loss((id, n, pct): (u8, u64, f64)) -> String {
    fill(T.health_loss, &[attribute(id), &thousands(n), &ltr(format!("{pct:.0}%"))])
}

/// فاضي إذا مش هارد
pub fn page(card: Card, app: App) -> Option<impl IntoView> {
    matches!(card, Card::Disk(_)).then(|| view! { <HealthNote card app/><SurfaceCard card app/><BenchCard card app/> })
}

/// سطور NVMe: ما إله جدول SMART
pub fn extra_rows(h: &DiskHealth) -> Vec<(String, String)> {
    [
        (T.cycles_on, h.power_cycles.map(thousands)),
        (T.cut_off, h.unsafe_shutdowns.map(thousands)),
        (T.read_total, h.read_bytes.map(decimal)),
        (T.spare, h.spare_pct.map(|p| ltr(format!("{p}%")))),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k.to_string(), v?)))
    .collect()
}
