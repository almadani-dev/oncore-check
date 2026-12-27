//! صفحة الهارد: خريطة السطح، وسجل الهارد كامل.
use crate::cards::{decimal, Card, Tone};
use crate::exam::{clock, mbps};
use crate::icons::Icon;
use crate::text::{attribute, fill, ltr, thousands, T};
use crate::{ask, call_with, App, Nothing};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::{DiskKind, Job, Measured};
use oncore_device::health::{DiskHealth, Health};
use oncore_device::model::{Disk, Snapshot};
use oncore_device::score::{word, Word};
use oncore_device::surface::{Cell, Ended, Surface};
use serde::Serialize;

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

/// تقدير قبل ما يبلّش، بسرعة نوعه الطبيعية
fn guess(d: &Disk) -> Option<u64> {
    let speed = match DiskKind::of(d) {
        DiskKind::Nvme => 1800e6,
        DiskKind::Sata => 450e6,
        _ => 110e6,
    };
    Some((d.size? as f64 / speed) as u64)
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
    let time = Memo::new(move |_| app.snap.with(|s| of(card, s).and_then(guess)));
    let live = RwSignal::new(None::<Surface>);
    Effect::new(move |_| {
        if !here.get() {
            live.set(None);
            return;
        }
        spawn_local(async move {
            while here.try_get_untracked() == Some(true) {
                if let Ok(Some(map)) = ask::<Option<Surface>>("surface", Nothing {}).await {
                    live.try_set(Some(map));
                }
                TimeoutFuture::new(500).await;
            }
        });
    });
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
            Health::Ready(h) => Some((meaning(h), h.percent(), h.losses().into_iter().map(loss).collect::<Vec<_>>())),
            _ => None,
        })
    });
    move || shown.get().map(|((tone, text), percent, losses)| view! {
        <section class=format!("card exam {}", tone.class()) aria-label=T.health>
            <div class="say">
                <p class=format!("mark n {}", tone.class())><Icon path=tone.icon()/>{percent.map_or_else(|| T.unknown.to_string(), |p| fill(T.health_pct, &[&format!("{p}%")]))}</p>
                <p>{text}</p>
                <ul class="why">{losses.into_iter().map(|l| view! { <li class="warn"><Icon path=Tone::Warn.icon()/><span>{l}</span></li> }).collect_view()}</ul>
            </div>
        </section>
    })
}

pub fn loss((id, n, pct): (u8, u64, f64)) -> String {
    fill(T.health_loss, &[attribute(id), &thousands(n), &ltr(format!("{pct:.0}%"))])
}

/// فاضي إذا مش هارد
pub fn page(card: Card, app: App) -> Option<impl IntoView> {
    matches!(card, Card::Disk(_)).then(|| view! { <HealthNote card app/><SurfaceCard card app/> })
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
