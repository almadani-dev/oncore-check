//! الفحص بالإيد: القسم بالشاشة الأولى، والصفحة اللي بتمشي خطوة خطوة. كل قطعة إلها ملف.
mod keyboard;
mod patterns;
mod pointer;
mod ports;
mod radio;
pub mod screen;
mod sound;
mod video;

use crate::exam::{judged, mark};
use crate::icons::{self, Icon};
use crate::text::{fill, T};
use crate::{ask, App};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::{Measured, PartId};
use oncore_device::hand::steps;
use oncore_device::model::Snapshot;
use serde::Serialize;

/// وين وصلنا بالفحص بالإيد
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    steps: Vec<PartId>,
    at: usize,
    /// بنعرض النتيجة، مش الفحص
    shown: bool,
}

impl Guide {
    fn part(&self) -> PartId {
        self.steps[self.at].clone()
    }

    /// ‏Esc هون زر عم ينفحص، والكيبورد بيقرر لحاله متى يطلع
    pub fn owns_escape(&self) -> bool {
        self.part() == PartId::Keyboard && !self.shown
    }
}

pub type Done = Callback<Measured>;

#[derive(Serialize)]
struct Record {
    part: PartId,
    measured: Measured,
}

pub fn touch() -> bool {
    window().navigator().max_touch_points() > 0
}

/// الاسم والأيقونة
pub fn face(part: &PartId) -> (&'static str, &'static str) {
    match part {
        PartId::Keyboard => (T.keyboards, icons::OTHERS),
        PartId::Touchpad => (T.touchpad, icons::TOUCHPAD),
        PartId::Touch => (T.touch, icons::POINTER),
        PartId::Speakers => (T.speakers, icons::SPEAKER),
        PartId::Mic => (T.mic, icons::MIC),
        PartId::Camera => (T.cameras, icons::CAMERA),
        PartId::Wifi => (T.wifi, icons::WIFI),
        PartId::Bluetooth => (T.bluetooth, icons::BLUETOOTH),
        PartId::Ports => (T.ports, icons::USB),
        PartId::Panel => (T.screen, icons::SCREEN),
        _ => (T.screen_out, icons::SCREEN),
    }
}

fn how(part: &PartId) -> &'static str {
    match part {
        PartId::Keyboard => T.how_keyboard,
        PartId::Touchpad => T.how_touchpad,
        PartId::Touch => T.how_touch,
        PartId::Speakers => T.how_speakers,
        PartId::Mic => T.how_mic,
        PartId::Camera => T.how_camera,
        PartId::Wifi => T.how_wifi,
        PartId::Bluetooth => T.how_bluetooth,
        PartId::Ports => T.how_ports,
        _ => T.how_screen,
    }
}

/// تحت شبكة القطع: كل إشي بدّه إيد وعين
#[component]
pub fn HandSection(app: App) -> impl IntoView {
    let all = Memo::new(move |_| app.snap.with(|s| if s.settled() { steps(s, touch()) } else { vec![] }));
    let busy = Memo::new(move |_| app.snap.with(|s| s.exam.running.is_some()));
    view! {
        <Show when=move || !all.with(Vec::is_empty)>
            <section class="hand" aria-label=T.hand>
                <header class="head">
                    <div><h2>{T.hand}</h2><p class="soft">{T.hand_why}</p></div>
                    <button class="main" id="hand-all" disabled=move || busy.get()
                        on:click=move |_| app.guide.set(Some(Guide { steps: all.get(), at: 0, shown: false }))>{T.hand_all}</button>
                </header>
                <div class="grid small-grid">
                    <For each=move || all.get() key=|p| format!("{p:?}") let:part>
                        <HandCard part app/>
                    </For>
                </div>
            </section>
        </Show>
    }
}

#[component]
fn HandCard(part: PartId, app: App) -> impl IntoView {
    let (title, icon) = face(&part);
    let id = format!("hand-{part:?}");
    let (p, q) = (part.clone(), part.clone());
    let score = Memo::new(move |_| app.snap.with(|s| s.exam.result(&p).map(|o| mark(&o.score))));
    let busy = Memo::new(move |_| app.snap.with(|s| s.exam.running.is_some()));
    view! {
        <button class="card hand-card" id=id disabled=move || busy.get() on:click=move |_| {
            let shown = app.snap.with_untracked(|s| s.exam.result(&q).is_some());
            app.guide.set(Some(Guide { steps: vec![q.clone()], at: 0, shown }));
        }>
            <span class="title"><Icon path=icon/>{title}</span>
            {move || {
                let (tone, text) = score.get().unwrap_or((crate::cards::Tone::Quiet, T.untested.into()));
                view! { <b class=format!("n {}", tone.class())>{text}</b> }
            }}
        </button>
    }
}

#[component]
pub fn GuidePage(app: App) -> impl IntoView {
    let guide = Memo::new(move |_| app.guide.get());
    let next = move || {
        app.guide.update(|g| {
            let Some(now) = g else { return };
            if now.at + 1 < now.steps.len() {
                now.at += 1;
            } else {
                *g = None;
            }
        })
    };
    let done = move |part: PartId| {
        Callback::new(move |measured: Measured| {
            let part = part.clone();
            spawn_local(async move {
                let _ = ask::<()>("record_hand", Record { part, measured }).await;
                app.refresh().await;
                advance(app, next);
            })
        })
    };
    let body = move || {
        let g = guide.get()?;
        let part = g.part();
        if g.shown {
            let result = app.snap.with(|s| s.exam.result(&part).cloned());
            return Some(
                view! {
                    <section class="card exam">
                        <div class="say">{result.map(judged)}</div>
                        <div class="acts">
                            <button class="main" on:click=move |_| app.guide.update(|g| if let Some(g) = g { g.shown = false })>{T.again}</button>
                        </div>
                    </section>
                }
                .into_any(),
            );
        }
        let done = done(part.clone());
        Some(match part {
            PartId::Keyboard => view! { <keyboard::Keyboard app done/> }.into_any(),
            PartId::Touchpad => view! { <pointer::Touchpad done/> }.into_any(),
            PartId::Touch => view! { <pointer::Touch app done/> }.into_any(),
            PartId::Speakers => view! { <sound::Speakers done/> }.into_any(),
            PartId::Mic => view! { <sound::Mic done/> }.into_any(),
            PartId::Camera => view! { <video::Camera done/> }.into_any(),
            PartId::Wifi => view! { <radio::Wifi done/> }.into_any(),
            PartId::Bluetooth => view! { <radio::Bluetooth done/> }.into_any(),
            PartId::Ports => view! { <ports::PortsPage app done/> }.into_any(),
            _ => view! { <screen::Launch app next=Callback::new(move |()| advance(app, next))/> }.into_any(),
        })
    };
    let head = Memo::new(move |_| {
        guide.get().map(|g| {
            let place = (g.steps.len() > 1).then(|| fill(T.step_of, &[&(g.at + 1).to_string(), &g.steps.len().to_string()]));
            (face(&g.part()), how(&g.part()), place, g.shown)
        })
    });
    view! {
        <div class="part guide">
            {move || head.get().map(|((title, icon), how, place, shown)| {
                let many = place.is_some();
                view! {
                    <header class="head">
                        <div>
                            {place.map(|p| view! { <p class="soft n">{p}</p> })}
                            <h1 class="title"><Icon path=icon/>{title}</h1>
                        </div>
                        <div class="acts">
                            {many.then(|| view! { <button class="ghost" id="skip" on:click=move |_| next()>{T.skip}</button> })}
                            <button class="ghost" on:click=move |_| app.guide.set(None)>{if many { T.stop } else { T.back }}</button>
                        </div>
                    </header>
                    {(!shown).then(|| view! { <p class="how">{how}</p> })}
                }
            })}
            {body}
        </div>
    }
}

/// بالمشوار الكامل بنكمّل للي بعدها، وبقطعة لحالها بنعرض نتيجتها
fn advance(app: App, next: impl Fn()) {
    match app.guide.get_untracked() {
        Some(g) if g.steps.len() == 1 => app.guide.set(Some(Guide { shown: true, ..g })),
        Some(_) => next(),
        None => {}
    }
}

/// سؤال وجوابه بأزرار كبيرة
#[component]
pub fn Choice<V: Copy + PartialEq + Send + Sync + 'static>(
    label: &'static str,
    name: &'static str,
    options: Vec<(&'static str, V)>,
    value: RwSignal<Option<V>>,
) -> impl IntoView {
    view! {
        <fieldset class="times choice">
            <legend>{label}</legend>
            {options.into_iter().map(|(text, v)| view! {
                <label>
                    <input type="radio" name=name prop:checked=move || value.get() == Some(v) on:change=move |_| value.set(Some(v))/>
                    <span>{text}</span>
                </label>
            }).collect_view()}
        </fieldset>
    }
}

/// ‏«خلصت»: بتشتغل بس لما يكون في جواب
#[component]
pub fn Finish(#[prop(into)] ready: Signal<bool>, on: Callback<()>) -> impl IntoView {
    view! { <div class="acts"><button class="main" id="finish" disabled=move || !ready.get() on:click=move |_| on.run(())>{T.finish}</button></div> }
}

/// اللي بينفحص بالإيد بنتيجة محفوظة. الشاشة إلها سطر مع القطع، واللمس بيبيّن بس إذا انفحص
pub fn steps_of(s: &Snapshot) -> Vec<PartId> {
    let touched = s.exam.result(&PartId::Touch).is_some();
    steps(s, touched).into_iter().filter(|p| *p != PartId::Panel).collect()
}

/// كم قطعة إلها علامة بهالجهاز: التلقائي وبالإيد
pub fn count_all(s: &Snapshot) -> usize {
    oncore_device::exam::parts(s).len() + steps(s, touch()).len()
}
