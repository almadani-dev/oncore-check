//! الكاميرا: صورة لايف بس، بدون حفظ.
use super::sound::{open, shut, trouble};
use super::{Choice, Done, Finish};
use crate::text::{fill, ltr, T};
use leptos::html::Video;
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::Measured;
use oncore_device::hand::Picture;
use web_sys::{MediaStream, MediaStreamConstraints};

#[component]
pub fn Camera(done: Done) -> impl IntoView {
    let video: NodeRef<Video> = NodeRef::new();
    let stream: StoredValue<Option<MediaStream>, LocalStorage> = StoredValue::new_local(None);
    let (size, failed, answer) = (RwSignal::new(None), RwSignal::new(None::<&'static str>), RwSignal::new(None));
    on_cleanup(move || {
        if let Some(s) = stream.try_get_value().flatten() {
            shut(&s);
        }
    });
    let start = move || {
        failed.set(None);
        spawn_local(async move {
            let what = MediaStreamConstraints::new();
            what.set_video(&true.into());
            match open(&what).await {
                // الصفحة تسكّرت وهو بيستنّى الإذن: `try_set` بيرجّعها
                Ok(s) => match video.try_get_untracked().flatten() {
                    Some(v) => {
                        v.set_src_object(Some(&s));
                        stream.set_value(Some(s));
                    }
                    None => shut(&s),
                },
                Err(e) => {
                    failed.try_set(Some(trouble(&e)));
                }
            }
        });
    };
    start();
    view! {
        <section class="card camera">
            <video node_ref=video autoplay muted playsinline
                on:loadedmetadata=move |_| size.set(video.get_untracked().map(|v| (v.video_width(), v.video_height())))></video>
            <p class="soft n" role="status">{move || match (failed.get(), size.get()) {
                (Some(why), _) => why.to_string(),
                (_, Some((w, h))) => fill(T.camera_size, &[&ltr(format!("{w}×{h}"))]),
                _ => T.camera_wait.to_string(),
            }}</p>
            <Show when=move || failed.get().is_some()>
                <button class="ghost" on:click=move |_| start()>{T.again}</button>
            </Show>
        </section>
        <Show when=move || size.get().is_some()>
            <section class="card asks">
                <Choice label=T.camera_ask name="camera" value=answer
                    options=vec![(T.picture_clear, Picture::Clear), (T.picture_marks, Picture::Marks), (T.picture_black, Picture::Black)]/>
            </section>
        </Show>
        <Finish ready=Signal::derive(move || answer.get().is_some())
            on=Callback::new(move |()| if let Some(a) = answer.get_untracked() { done.run(Measured::Camera(a)) })/>
    }
}
