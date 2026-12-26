//! كل زر بينكبس بيضوّي. بنعرف مين انكبس بس، بدون ترتيب.
use super::{Done, Finish};
use crate::text::{fill, ltr, T};
use crate::App;
use leptos::ev::{keydown, keyup, KeyboardEvent};
use leptos::prelude::*;
use oncore_device::exam::Measured;
use oncore_device::keys::{Key, Keys, Look, EXTRA, PAD, ROWS};

#[component]
pub fn Keyboard(app: App, done: Done) -> impl IntoView {
    let keys = RwSignal::new(Keys::default());
    let escaped = StoredValue::new(false);
    let down = window_event_listener(keydown, move |e: KeyboardEvent| {
        e.prevent_default();
        let code = e.code();
        if e.repeat() {
            return;
        }
        // ‏Esc كمان زر لازم ينفحص، فالطلعة بكبستين ورا بعض
        if code == "Escape" && escaped.get_value() {
            return app.guide.set(None);
        }
        escaped.set_value(code == "Escape");
        keys.update(|k| k.press(&code));
    });
    let up = window_event_listener(keyup, move |e: KeyboardEvent| {
        e.prevent_default();
        // ويندوز بيبعت رفعة هالزر بس. لغيره الرفعة ممكن تكون من كبسة قبل ما تفتح الصفحة
        if e.code() == "PrintScreen" {
            keys.update(|k| k.press("PrintScreen"));
        }
    });
    on_cleanup(move || {
        down.remove();
        up.remove();
    });
    let key = move |k: &'static Key| {
        let look = move || keys.with(|all| all.look(k));
        view! {
            <button class="key n" tabindex="-1" style=format!("flex-grow:{};flex-basis:0", k.width)
                class:on=move || look() == Look::Pressed class:out=move || look() == Look::Absent
                on:click=move |_| keys.update(|all| all.flip(k.code))>{k.label}</button>
        }
    };
    let row = move |r: &'static [Key]| view! { <div class="keys-row">{r.iter().map(key).collect_view()}</div> };
    let left = Memo::new(move |_| keys.with(|k| k.dead()).join("  "));
    let pressed = Memo::new(move |_| keys.with(|k| k.result().pressed));
    view! {
        <section class="card keys" dir="ltr">
            <div class="board">{ROWS.map(row).collect_view()}{row(EXTRA)}</div>
            <div class="pad-keys">{PAD.map(row).collect_view()}</div>
        </section>
        <section class="card exam">
            <div class="say">
                <p class="n" role="status">{move || {
                    if pressed.get() == 0 {
                        T.keys_start.to_string()
                    } else if left.with(String::is_empty) {
                        T.keys_all.to_string()
                    } else {
                        fill(T.keys_left, &[&ltr(left.get())])
                    }
                }}</p>
                <p class="soft small">{T.keys_absent}</p>
                <p class="soft small">{T.keys_limits}</p>
            </div>
            <Finish ready=Signal::derive(move || pressed.get() > 0)
                on=Callback::new(move |()| done.run(Measured::Keyboard(keys.with_untracked(Keys::result))))/>
        </section>
    }
}
