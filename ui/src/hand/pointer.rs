//! التاتش تحت الكيبورد، واللمس على الشاشة.
use super::{Done, Finish};
use crate::icons::{self, Icon};
use crate::text::{fill, T};
use crate::{ask, App};
use leptos::ev::{MouseEvent, PointerEvent, WheelEvent};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::Measured;
use oncore_device::hand::{TouchRun, TouchpadRun};
use serde::Serialize;
use std::collections::HashSet;

/// أقل من هيك رجفة إصبع، مش سحب
const DRAG: i32 = 60;

#[component]
pub fn Touchpad(done: Done) -> impl IntoView {
    let got = RwSignal::new(TouchpadRun::default());
    let from = StoredValue::new((0, 0));
    let moved = move |e: PointerEvent| {
        let (x, y) = from.get_value();
        let dragged = e.buttons() & 1 != 0 && (e.client_x() - x).abs() + (e.client_y() - y).abs() > DRAG;
        got.update(|g| {
            g.moved = true;
            g.drag |= dragged;
        });
    };
    let pressed = move |e: PointerEvent| {
        from.set_value((e.client_x(), e.client_y()));
        got.update(|g| match e.button() {
            0 => g.left = true,
            2 => g.right = true,
            _ => {}
        });
    };
    let item = move |text: &'static str, works: fn(&TouchpadRun) -> bool| {
        let on = Memo::new(move |_| got.with(works));
        view! {
            <li class=move || if on.get() { "good" } else { "quiet" }>
                <Icon path=Signal::derive(move || if on.get() { icons::OK } else { icons::INFO })/><span>{text}</span>
            </li>
        }
    };
    view! {
        <div class="card pad" id="pad" on:pointermove=moved on:pointerdown=pressed
            on:contextmenu=move |e: MouseEvent| e.prevent_default()
            on:wheel=move |e: WheelEvent| { e.prevent_default(); got.update(|g| g.scroll = true) }>
            <p class="soft">{T.pad_here}</p>
        </div>
        <section class="card exam">
            <ul class="why say" role="status">
                {item(T.pad_move, |g| g.moved)}
                {item(T.pad_left, |g| g.left)}
                {item(T.pad_right, |g| g.right)}
                {item(T.pad_drag, |g| g.drag)}
                {item(T.pad_scroll, |g| g.scroll)}
            </ul>
            <Finish ready=true on=Callback::new(move |()| done.run(Measured::Touchpad(got.get_untracked())))/>
        </section>
    }
}

const COLS: usize = 12;
const ROWS: usize = 8;

/// الأزرار بنص الشاشة، فمربعاتها ما بتنحسب
fn under_buttons(i: usize) -> bool {
    (3..5).contains(&(i / COLS)) && (4..8).contains(&(i % COLS))
}

#[derive(Serialize)]
struct Full {
    on: bool,
}

#[component]
pub fn Touch(app: App, done: Done) -> impl IntoView {
    let fullscreen = |on| spawn_local(async move {
        let _ = ask::<()>("fullscreen", Full { on }).await;
    });
    fullscreen(true);
    on_cleanup(move || fullscreen(false));
    let cells = (0..COLS * ROWS).map(|i| RwSignal::new(under_buttons(i))).collect::<Vec<_>>();
    let all = StoredValue::new(cells.clone());
    let total = (0..COLS * ROWS).filter(|i| !under_buttons(*i)).count() as u32;
    // الأصابع اللي على الشاشة هلق، وأكثر عدد مع بعض
    let (down, most) = (StoredValue::new(HashSet::<i32>::new()), RwSignal::new(0u32));
    let missed = Memo::new(move |_| all.with_value(|c| c.iter().filter(|c| !c.get()).count() as u32));
    let finish = move || done.run(Measured::Touch(TouchRun { cells: total, missed: missed.get_untracked(), fingers: most.get_untracked() }));
    let paint = move |e: PointerEvent| {
        if e.pointer_type() != "touch" {
            return;
        }
        down.update_value(|d| {
            d.insert(e.pointer_id());
            most.update(|m| *m = (*m).max(d.len() as u32));
        });
        let size = |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|v| v.as_f64()).unwrap_or(1.0);
        let cell = |at: i32, full: f64, n: usize| ((at.max(0) as f64 / full * n as f64) as usize).min(n - 1);
        let (x, y) = (cell(e.client_x(), size(window().inner_width()), COLS), cell(e.client_y(), size(window().inner_height()), ROWS));
        all.with_value(|c| c[y * COLS + x].set(true));
    };
    let lifted = move |e: PointerEvent| {
        down.update_value(|d| {
            d.remove(&e.pointer_id());
        });
    };
    view! {
        <div class="touch" on:pointermove=paint on:pointerdown=paint on:pointerup=lifted on:pointercancel=lifted>
            {cells.into_iter().map(|c| view! { <i class:on=move || c.get()></i> }).collect_view()}
            <div class="card touch-say">
                <p class="n" role="status">{move || fill(T.touch_left, &[&missed.get().to_string()])}</p>
                <p class="soft small n">{move || fill(T.touch_two, &[&most.get().to_string()])}</p>
                <div class="acts">
                    <button class="main" on:click=move |_| finish()>{T.finish}</button>
                    <button class="ghost" on:click=move |_| app.guide.set(None)>{T.stop}</button>
                </div>
            </div>
        </div>
    }
}
