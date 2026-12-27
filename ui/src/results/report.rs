//! ورقة الزبون: صفحة A4 بنافذة مخفية، وWebView2 بيطلّعها PDF.
use super::{grade, ready, reasons, specs, tip, title, troubles, Tips};
use crate::cards::{Card, Tone};
use crate::exam::{counted, mark, name};
use crate::hand::steps_of;
use crate::icons::{self, Icon};
use crate::text::{fill, ltr, T};
use crate::{ask, finding, Nothing};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::advice::advice;
use oncore_device::locks::verdict;
use oncore_device::record::{About, Record};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

pub fn is_report_window() -> bool {
    window().location().search().is_ok_and(|s| s == "?report")
}

/// الورقة ما بتنطبع قبل ما توصل الخطوط والشعار
async fn loaded() {
    if let Ok(fonts) = document().fonts().ready() {
        let _ = JsFuture::from(fonts).await;
    }
    let images = document().images();
    for i in 0..images.length() {
        if let Some(img) = images.item(i).and_then(|i| i.dyn_into::<web_sys::HtmlImageElement>().ok()) {
            let _ = JsFuture::from(img.decode()).await;
        }
    }
}

#[component]
pub fn ReportWindow() -> impl IntoView {
    let record = RwSignal::new(None::<Record>);
    spawn_local(async move {
        if let Ok(Some(r)) = ask::<Option<Record>>("report", Nothing {}).await {
            record.set(Some(r));
            // دورة للرسم، وبعدها الخطوط اللي الورقة طلبتها
            gloo_timers::future::TimeoutFuture::new(50).await;
            loaded().await;
            ready();
        }
    });
    move || record.get().map(|r| view! { <Paper r/> })
}

#[component]
fn Paper(r: Record) -> impl IntoView {
    let s = &r.snapshot;
    let machine = r.about == About::Machine;
    let (tone, text) = grade(&r);
    let tips: Vec<(Tone, String)> = advice(s).iter().map(|a| tip(a, s)).collect();
    let locks: Vec<(Tone, String)> = match s.locks.ready().map(verdict) {
        Some(all) if all.is_empty() => vec![(Tone::Good, T.locks_none.into())],
        Some(all) => all.iter().map(finding).collect(),
        None if machine => vec![(Tone::Quiet, T.locks_failed.into())],
        None => vec![],
    };
    let facts: Vec<(&str, String)> = [
        Some((T.col_date, ltr(&r.saved))),
        Some((T.col_note, r.note.clone())).filter(|n| !n.1.is_empty()),
        r.serial().map(|n| (T.col_serial, ltr(n))),
        s.machine.ready().and_then(|m| m.windows.caption.as_deref().map(|c| (T.col_windows, ltr(c.replace("Microsoft ", ""))))),
    ]
    .into_iter()
    .flatten()
    .collect();
    let parts = specs(&r).into_iter().map(|(card, title, details)| {
        let outcome = card.part(s).and_then(|p| s.exam.result(&p).cloned());
        let scored = !matches!(card, Card::Net);
        let score = scored.then(|| outcome.as_ref().map_or_else(|| (Tone::Quiet, T.untested.into()), |o| mark(&o.score)));
        let why = outcome.as_ref().map(reasons);
        view! {
            <tr>
                <th scope="row" class="n">{title}</th>
                <td><span class="n">{details}</span>{why.map(|w| view! { <span class="soft">{w}</span> })}</td>
                <td>{score.map(|(tone, text)| view! { <b class=format!("n grade {}", tone.class())>{text}</b> })}</td>
            </tr>
        }
    }).collect_view();
    let hand = machine.then(|| {
        let rows = steps_of(s).into_iter().map(|p| {
            let outcome = s.exam.result(&p);
            let (tone, text) = outcome.map_or_else(|| (Tone::Quiet, T.untested.into()), |o| mark(&o.score));
            // «كله زبط» ما بدها سطر
            let why = outcome.filter(|_| tone != Tone::Good).map(reasons);
            view! { <li><span>{name(&p, s)}</span><b class=format!("n grade {}", tone.class())>{text}</b>{why.map(|w| view! { <span class="soft">{w}</span> })}</li> }
        }).collect_view();
        view! { <h2>{T.hand_checks}</h2><ul class="checks">{rows}</ul> }
    });
    let bad = troubles(s);
    view! {
        <article class="report">
            <header>
                <div><h1>{match r.about {
                    About::Machine => T.report,
                    About::Monitor(_) => T.report_screen,
                    About::Drive(_) => T.report_drive,
                }}</h1><p class="n">{title(&r)}</p></div>
                <img src="brand/oncore-light.png" alt="OnCore+" width="480" height="189"/>
            </header>
            {s.demo.then(|| view! { <p class="fake">{T.demo}</p> })}
            <section class="top-line">
                <div class=format!("total {}", tone.class())>
                    <span>{if machine { T.average } else { T.score }}</span>
                    <b class="n">{text}</b>
                    {(machine && r.average().is_some()).then(|| view! { <span class="soft n">{counted(s)}</span> })}
                </div>
                <dl>{facts.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd class="n">{v}</dd></div> }).collect_view()}</dl>
            </section>
            <div class="notes">
            {(!bad.is_empty()).then(|| view! { <p class="note bad"><Icon path=icons::WARN/><span>{fill(T.average_bad, &[&bad.join("، ")])}</span></p> })}
            {locks.into_iter().map(|(tone, text)| view! { <p class=format!("note {}", tone.class())><Icon path=tone.icon()/><span>{text}</span></p> }).collect_view()}
            </div>
            <table>
                <thead><tr><th scope="col">{T.col_part}</th><th scope="col">{T.col_details}</th><th scope="col">{T.score}</th></tr></thead>
                <tbody>{parts}</tbody>
            </table>
            {hand}
            {(!tips.is_empty()).then(|| view! { <h2>{T.advice}</h2><Tips tips/> })}
            <footer class="soft"><p>{T.trial}</p><p dir="ltr">{format!("{} {}", T.tag, r.version)}</p></footer>
        </article>
    }
}
