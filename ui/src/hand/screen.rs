//! فحص الشاشة: نافذة لحالها على الشاشة نفسها، ملء الشاشة. ألوان وأشكال، وبالآخر الأسئلة.
use super::patterns::{self, Exact, GAMMAS};
use super::{Choice, Record};
use crate::text::{fill, ltr, T};
use crate::{ask, call_for, App, Nothing};
use gloo_timers::future::TimeoutFuture;
use leptos::ev::{KeyboardEvent, MouseEvent};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::{Measured, PartId};
use oncore_device::hand::{refresh_rate, Bleed, ScreenRun};
use oncore_device::model::Snapshot;
use serde::Serialize;

#[derive(Serialize)]
struct Which {
    index: usize,
}

/// بيفتح الفحص على الشاشة، وبينادي `next` إذا انحفظت نتيجة
pub fn test(app: App, index: usize, next: Callback<()>) {
    app.asked.set(true);
    spawn_local(async move {
        let saved = ask::<bool>("open_screen_test", Which { index }).await;
        app.refresh().await;
        app.asked.set(false);
        if saved == Ok(true) {
            next.run(());
        }
    });
}

/// خطوة شاشة اللابتوب بالمشوار الكامل
#[component]
pub fn Launch(app: App, next: Callback<()>) -> impl IntoView {
    let index = move || {
        app.snap.with_untracked(|s| s.monitors.ready().and_then(|m| m.iter().position(|m| m.part() == PartId::Panel))).unwrap_or(0)
    };
    view! {
        <section class="card exam">
            <p class="say soft">{T.screen_keys}</p>
            <div class="acts">
                <button class="main" id="open-screen" disabled=move || app.asked.get() on:click=move |_| test(app, index(), next)>{T.screen_open}</button>
            </div>
        </section>
    }
}

/// الشكل، اسمه، وشو تدوّر عليه
const STAGES: [(&str, &str, &str); 20] = [
    ("master", T.shape_master, T.look_master),
    ("white", T.shape_white, T.look_white),
    ("black", T.shape_black, T.look_black),
    ("red", T.shape_red, T.look_color),
    ("green", T.shape_green, T.look_color),
    ("blue", T.shape_blue, T.look_color),
    ("gray", T.shape_gray, T.look_gray),
    ("bright", T.shape_bright, T.look_bright),
    ("dark", T.shape_dark, T.look_dark),
    ("shades", T.shape_shades, T.look_shades),
    ("steps", T.shape_steps, T.look_steps),
    ("gamma", T.shape_gamma, T.look_gamma),
    ("lines", T.shape_lines, T.look_lines),
    ("words", T.shape_words, T.look_words),
    ("angles", T.shape_angles, T.look_angles),
    ("motion", T.shape_motion, T.look_motion),
    ("response", T.shape_response, T.look_response),
    ("flicker", T.shape_flicker, T.look_flicker),
    ("persist", T.shape_persist, T.look_persist),
    ("asking", T.shape_asking, ""),
];
const MOTION: usize = 15;
const ASKING: usize = STAGES.len() - 1;
/// كبسة ثانية قريبة من دائرة بتشيلها
const NEAR: i32 = 16;

fn index_of_page() -> Option<usize> {
    window().location().search().ok()?.strip_prefix("?screen=")?.parse().ok()
}

/// هالنافذة هي نافذة فحص الشاشة؟
pub fn is_test_window() -> bool {
    index_of_page().is_some()
}

fn leave() {
    spawn_local(async {
        let _ = ask::<()>("close_screen_test", Nothing {}).await;
    });
}

/// بيجمّع أوقات الرسم لثانيتين
fn frames(mut times: Vec<f64>, hz: RwSignal<Option<f64>>) {
    request_animation_frame(move || {
        times.push(window().performance().map_or(0.0, |p| p.now()));
        if times[times.len() - 1] - times[0] < 2000.0 {
            frames(times, hz);
        } else {
            hz.try_set(refresh_rate(&times));
        }
    });
}

#[component]
pub fn ScreenTest() -> impl IntoView {
    let (at, marking, awake) = (RwSignal::new(0usize), RwSignal::new(false), RwSignal::new(true));
    let marks = RwSignal::new(Vec::<(i32, i32)>::new());
    let hz = RwSignal::new(None);
    let part = RwSignal::new(None::<PartId>);
    // حجم الشاشة الحقيقي بالبكسل، والقائمة مفتوحة
    let (size, menu) = (RwSignal::new(None::<(u32, u32)>), RwSignal::new(false));
    spawn_local(async move {
        let s = call_for::<Snapshot>("snapshot").await.unwrap_or_default();
        if let Some(m) = index_of_page().and_then(|i| s.monitors.ready()?.get(i)) {
            part.set(Some(m.part()));
            // بالعرض الشاشة اللي بالملف مش هاي اللي قدامنا
            let here = || {
                let real = |v: Result<wasm_bindgen::JsValue, _>| Some((v.ok()?.as_f64()? * window().device_pixel_ratio()).round() as u32);
                Some((real(window().inner_width())?, real(window().inner_height())?))
            };
            size.set(if s.demo { here() } else { m.current.map(|c| (c.width, c.height)) });
        }
    });
    // الأزرار بتختفي لحالها، عشان ما تغطّي إشي من الشاشة
    let moves = StoredValue::new(0u32);
    let wake = move || {
        awake.set(true);
        moves.update_value(|m| *m += 1);
        let now = moves.get_value();
        spawn_local(async move {
            TimeoutFuture::new(2500).await;
            if moves.try_get_value() == Some(now) {
                awake.try_set(false);
            }
        });
    };
    wake();
    let go = move |to: usize| {
        marking.set(false);
        menu.set(false);
        at.set(to.min(ASKING));
        wake();
        if to == MOTION && hz.get_untracked().is_none() {
            frames(vec![], hz);
        }
    };
    window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        let now = at.get_untracked();
        match e.key().as_str() {
            "Escape" if menu.get_untracked() => menu.set(false),
            "Escape" => leave(),
            // والقائمة مفتوحة الكيبورد لأزرارها
            _ if menu.get_untracked() => return,
            // بالأسئلة الكيبورد للأزرار نفسها
            _ if now == ASKING => return,
            " " | "Enter" | "ArrowLeft" | "ArrowDown" => go(now + 1),
            "ArrowRight" | "ArrowUp" | "Backspace" => go(now.saturating_sub(1)),
            _ => return,
        }
        e.prevent_default();
    });
    let clicked = move |e: MouseEvent| {
        if !marking.get_untracked() {
            return go(at.get_untracked() + 1);
        }
        let (x, y) = (e.client_x(), e.client_y());
        marks.update(|m| {
            let before = m.len();
            m.retain(|(a, b)| (a - x).abs() > NEAR || (b - y).abs() > NEAR);
            if m.len() == before {
                m.push((x, y));
            }
        });
        wake();
    };
    let stage = move || STAGES[at.get()];
    view! {
        <Show when=move || at.get() != ASKING fallback=move || view! { <Questions part marks hz/> }>
            <div class=move || format!("stage {}", stage().0) class:marking=move || marking.get() class:still=move || !awake.get()
                on:click=clicked on:pointermove=move |_| wake()>
                <Show when=move || stage().0 == "words">
                    {(0..6).map(|_| view! { <p>{T.sample}</p><p dir="ltr">{T.sample_latin}</p> }).collect_view()}
                </Show>
                {move || Some(view! { <Exact draw=patterns::of(stage().0)? size=size.get()?/> })}
                <Show when=move || matches!(stage().0, "motion" | "response")><i></i><i></i><i></i></Show>
                <Show when=move || stage().0 == "angles">{(0..5).map(|_| view! { <i></i> }).collect_view()}</Show>
                <Show when=move || stage().0 == "persist"><i></i></Show>
                <Show when=move || stage().0 == "gamma">
                    {GAMMAS.iter().enumerate().map(|(i, g)| view! { <b class="n" style=format!("left:{}%", 10 + i * 20)>{format!("{g:.1}")}</b> }).collect_view()}
                </Show>
                {move || marks.get().into_iter().map(|(x, y)| view! { <s style=format!("left:{x}px;top:{y}px")></s> }).collect_view()}
                <div class="card tools" class:off=move || !awake.get() on:click=move |e: MouseEvent| e.stop_propagation()>
                    <h2>{move || stage().1}</h2>
                    <p><b class="n">{move || fill(T.step_of, &[&(at.get() + 1).to_string(), &ASKING.to_string()])}</b>" "{move || {
                        if marking.get() { T.look_marking } else { stage().2 }
                    }}</p>
                    <div class="acts">
                        <button class="main" on:click=move |_| go(at.get_untracked() + 1)>{T.next}</button>
                        <button class="ghost" aria-pressed=move || marking.get().to_string() on:click=move |_| marking.update(|m| *m = !*m)>
                            {move || if marking.get() { T.mark_done } else { T.mark_pixel }}
                        </button>
                        <button class="ghost" id="shapes" on:click=move |_| menu.set(true)>{T.shapes}</button>
                        <button class="ghost" on:click=move |_| leave()>{T.stop}</button>
                    </div>
                </div>
            </div>
        </Show>
        <Show when=move || menu.get()>
            <div class="questions shapes">
                <section class="card asks">
                    <div class="head"><div><h1>{T.shapes}</h1><p class="soft">{T.shapes_why}</p></div>
                        <button class="ghost" on:click=move |_| menu.set(false)>{T.stay}</button></div>
                    <div class="grid small-grid">
                        {STAGES.iter().enumerate().map(|(i, s)| view! {
                            <button class="card hand-card" class:picked=move || at.get() == i on:click=move |_| go(i)>{s.1}</button>
                        }).collect_view()}
                    </div>
                </section>
            </div>
        </Show>
    }
}

#[component]
fn Questions(part: RwSignal<Option<PartId>>, marks: RwSignal<Vec<(i32, i32)>>, hz: RwSignal<Option<f64>>) -> impl IntoView {
    let dead = RwSignal::new(marks.with_untracked(Vec::len) as u32);
    let no_yes = || vec![(T.no, false), (T.yes, true)];
    let (broken, uneven, ghosting, burn) = (RwSignal::new(None), RwSignal::new(None), RwSignal::new(None), RwSignal::new(None));
    let bleed = RwSignal::new(None);
    let ready = move || broken.get().is_some() && uneven.get().is_some() && ghosting.get().is_some() && burn.get().is_some() && bleed.get().is_some();
    let save = move |_| {
        let on = |v: RwSignal<Option<bool>>| v.get_untracked() == Some(true);
        let run = ScreenRun {
            dead_pixels: dead.get_untracked(),
            broken: on(broken),
            uneven: on(uneven),
            bleed: bleed.get_untracked().unwrap_or_default(),
            ghosting: on(ghosting),
            burn: on(burn),
            hz: hz.get_untracked(),
        };
        let Some(part) = part.get_untracked() else { return };
        spawn_local(async move {
            let _ = ask::<()>("record_hand", Record { part, measured: Measured::Screen(run) }).await;
            leave();
        });
    };
    view! {
        <div class="questions">
            <section class="card asks">
                <h1>{T.screen_ask}</h1>
                <div class="stepper">
                    <span>{T.dead_count}</span>
                    <button class="ghost" aria-label=T.less on:click=move |_| dead.update(|d| *d = d.saturating_sub(1))>"−"</button>
                    <b class="n">{move || dead.get()}</b>
                    <button class="ghost" aria-label=T.more on:click=move |_| dead.update(|d| *d += 1)>"+"</button>
                </div>
                <Choice label=T.ask_broken name="broken" options=no_yes() value=broken/>
                <Choice label=T.ask_uneven name="uneven" options=no_yes() value=uneven/>
                <Choice label=T.ask_bleed name="bleed" value=bleed
                    options=vec![(T.no, Bleed::None), (T.slight, Bleed::Slight), (T.clear, Bleed::Clear)]/>
                <Choice label=T.ask_ghosting name="ghosting" options=no_yes() value=ghosting/>
                <Choice label=T.ask_burn name="burn" options=no_yes() value=burn/>
                {move || hz.get().map(|v| view! { <p class="soft n">{fill(T.measured_hz, &[&ltr(format!("{v:.0} Hz"))])}</p> })}
                <div class="acts">
                    <button class="main" id="finish" disabled=move || !ready() on:click=save>{T.finish}</button>
                    <button class="ghost" on:click=move |_| leave()>{T.stop}</button>
                </div>
            </section>
        </div>
    }
}
