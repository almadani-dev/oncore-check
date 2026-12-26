//! السماعات والمايك. الصوت بيضل بالذاكرة، وبيروح أول ما تتسكّر الصفحة.
use super::{Choice, Done, Finish};
use crate::icons::{self, Icon};
use crate::text::{fill, ltr, T};
use gloo_timers::future::TimeoutFuture;
use js_sys::{Array, ArrayBuffer, Promise};
use leptos::prelude::{window, *};
use leptos::task::spawn_local;
use oncore_device::exam::Measured;
use oncore_device::hand::{Sound, SpeakersRun};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::*;

type Res<T> = Result<T, JsValue>;
type Slot<T> = StoredValue<Option<T>, LocalStorage>;

/// بيتسكّر لما الصفحة تتسكّر
fn speaker() -> Slot<AudioContext> {
    let ctx = StoredValue::new_local(AudioContext::new().ok());
    on_cleanup(move || {
        if let Some(c) = ctx.try_get_value().flatten() {
            let _ = c.close();
        }
    });
    ctx
}

/// `side`: ‏-1 شمال، 1 يمين
fn tone(ctx: &AudioContext, side: f32, from: f32, to: f32, secs: f64) -> Res<()> {
    let (osc, gain, pan) = (ctx.create_oscillator()?, ctx.create_gain()?, ctx.create_stereo_panner()?);
    let (now, end) = (ctx.current_time(), ctx.current_time() + secs);
    osc.frequency().set_value_at_time(from, now)?;
    osc.frequency().exponential_ramp_to_value_at_time(to, end)?;
    pan.pan().set_value(side);
    // بيبلّش وبيخلص بالتدريج، وإلا بتطلع طقّة بتشبه الخشخشة
    let g = gain.gain();
    g.set_value_at_time(0.0001, now)?;
    g.exponential_ramp_to_value_at_time(0.3, now + 0.15)?;
    g.set_value_at_time(0.3, end - 0.15)?;
    g.exponential_ramp_to_value_at_time(0.0001, end)?;
    osc.connect_with_audio_node(&gain)?.connect_with_audio_node(&pan)?.connect_with_audio_node(&ctx.destination())?;
    osc.start()?;
    osc.stop_with_when(end)
}

#[component]
pub fn Speakers(done: Done) -> impl IntoView {
    let ctx = speaker();
    let play = move |side, from, to, secs| {
        ctx.with_value(|c| c.as_ref().map(|c| tone(c, side, from, to, secs)));
    };
    let (left, right, clean) = (RwSignal::new(None), RwSignal::new(None), RwSignal::new(None));
    let heard = || vec![(T.heard, true), (T.not_heard, false)];
    let button = move |id: &'static str, side: f32, to: f32, secs: f64| {
        let from = if side == 0.0 { 90.0 } else { to };
        view! { <button class="ghost play" id=id on:click=move |_| play(side, from, to, secs)><Icon path=icons::PLAY/>{T.play}</button> }
    };
    let missing = RwSignal::new(false);
    spawn_local(async move {
        if !has_speaker().await.unwrap_or(true) {
            missing.try_set(true);
        }
    });
    let silent = move || left.get() == Some(false) && right.get() == Some(false);
    let ready = Signal::derive(move || left.get().is_some() && right.get().is_some() && (clean.get().is_some() || silent()));
    let asks = move || view! {
        <section class="card asks">
            <div class="ask-row">{button("left", -1.0, 520.0, 1.6)}<Choice label=T.from_left name="left" options=heard() value=left/></div>
            <div class="ask-row">{button("right", 1.0, 520.0, 1.6)}<Choice label=T.from_right name="right" options=heard() value=right/></div>
            <div class="ask-row">{button("sweep", 0.0, 9000.0, 7.0)}
                <Choice label=T.sweep name="sweep" options=vec![(T.clean_sound, true), (T.rattles, false)] value=clean/></div>
        </section>
        <Finish ready on=Callback::new(move |()| {
            let on = |v: RwSignal<Option<bool>>| v.get_untracked() == Some(true);
            done.run(Measured::Speakers(SpeakersRun {
                left: on(left),
                right: on(right),
                rattle: clean.get_untracked() == Some(false),
            }))
        })/>
    };
    view! {
        <Show when=move || !missing.get() fallback=|| view! { <section class="card" role="status">{T.media_missing}</section> }>{asks()}</Show>
    }
}

/// في مخرج صوت بالجهاز؟ بدونه الجواب «ما سمعته» بيظلم السماعات
async fn has_speaker() -> Res<bool> {
    let all: Array = JsFuture::from(window().navigator().media_devices()?.enumerate_devices()?).await?.dyn_into()?;
    Ok(all.iter().filter_map(|d| d.dyn_into::<MediaDeviceInfo>().ok()).any(|d| d.kind() == MediaDeviceKind::Audiooutput))
}

/// ليش ما زبط: بكلام مفهوم
pub fn trouble(e: &JsValue) -> &'static str {
    let name = js_sys::Reflect::get(e, &"name".into()).ok().and_then(|n| n.as_string()).unwrap_or_default();
    match name.as_str() {
        "NotFoundError" | "OverconstrainedError" => T.media_missing,
        "NotAllowedError" => T.media_refused,
        "NotReadableError" | "AbortError" => T.media_busy,
        _ => T.media_failed,
    }
}

pub async fn open(what: &MediaStreamConstraints) -> Res<MediaStream> {
    let p = window().navigator().media_devices()?.get_user_media_with_constraints(what)?;
    JsFuture::from(p).await?.dyn_into()
}

pub fn shut(stream: &MediaStream) {
    stream.get_tracks().iter().filter_map(|t| t.dyn_into::<MediaStreamTrack>().ok()).for_each(|t| t.stop());
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Recording,
    Playing,
    Heard,
    Failed(&'static str),
}

const TAKE_MS: u32 = 4000;
const STEP_MS: u32 = 80;

/// كل حالة المايك. كلها عناوين لأماكنها، فبتننسخ
#[derive(Clone, Copy)]
struct Take {
    ctx: Slot<AudioContext>,
    stream: Slot<MediaStream>,
    stage: RwSignal<Stage>,
    level: RwSignal<f32>,
    peak: RwSignal<f32>,
}

impl Take {
    fn shut(self) {
        if let Some(s) = self.stream.try_get_value().flatten() {
            shut(&s);
        }
    }

    /// بيسجّل، وبعدها بيسمّعك إياه
    async fn run(self) -> Res<()> {
        let voice = MediaTrackConstraints::new();
        // بدنا المايك زي ما هو، بدون تحسينات المتصفح
        voice.set_echo_cancellation(&false.into());
        voice.set_noise_suppression(&false.into());
        voice.set_auto_gain_control(&false.into());
        let what = MediaStreamConstraints::new();
        what.set_audio(&voice);
        let s = open(&what).await?;
        // الصفحة تسكّرت وهو بيستنّى الإذن
        let Some(c) = self.ctx.try_get_value().flatten() else {
            shut(&s);
            return Ok(());
        };
        self.stream.set_value(Some(s.clone()));
        let meter = c.create_analyser()?;
        c.create_media_stream_source(&s)?.connect_with_audio_node(&meter)?;
        let rec = MediaRecorder::new_with_media_stream(&s)?;
        let data = Promise::new(&mut |ok, _| rec.set_ondataavailable(Some(&ok)));
        rec.start()?;
        self.stage.try_set(Stage::Recording);
        let mut wave = vec![0f32; meter.fft_size() as usize];
        for _ in 0..TAKE_MS / STEP_MS {
            meter.get_float_time_domain_data(&mut wave);
            let now = wave.iter().fold(0f32, |m, v| m.max(v.abs()));
            self.level.try_set(now);
            self.peak.try_update(|p| *p = p.max(now));
            TimeoutFuture::new(STEP_MS).await;
        }
        rec.stop()?;
        let blob = JsFuture::from(data).await?.dyn_into::<BlobEvent>()?.data().ok_or(JsValue::NULL)?;
        self.shut();
        let bytes: ArrayBuffer = JsFuture::from(blob.array_buffer()).await?.dyn_into()?;
        let sound: AudioBuffer = JsFuture::from(c.decode_audio_data(&bytes)?).await?.dyn_into()?;
        self.stage.try_set(Stage::Playing);
        let out = c.create_buffer_source()?;
        out.set_buffer(Some(&sound));
        out.connect_with_audio_node(&c.destination())?;
        out.start()?;
        TimeoutFuture::new((sound.duration() * 1000.0) as u32).await;
        self.stage.try_set(Stage::Heard);
        Ok(())
    }
}

#[component]
pub fn Mic(done: Done) -> impl IntoView {
    let ctx = speaker();
    let stream: Slot<MediaStream> = StoredValue::new_local(None);
    let (stage, level, peak) = (RwSignal::new(Stage::Idle), RwSignal::new(0.0f32), RwSignal::new(0.0f32));
    let take = Take { ctx, stream, stage, level, peak };
    on_cleanup(move || take.shut());
    let answer = RwSignal::new(None);

    let start = move |_| {
        level.set(0.0);
        peak.set(0.0);
        spawn_local(async move {
            if let Err(e) = take.run().await {
                take.shut();
                stage.try_set(Stage::Failed(trouble(&e)));
            }
        });
    };
    let busy = move || matches!(stage.get(), Stage::Recording | Stage::Playing);
    view! {
        <section class="card asks">
            <div class="ask-row">
                <button class="main" id="record" disabled=busy on:click=start>
                    {move || if stage.get() == Stage::Idle { T.mic_start } else { T.again }}
                </button>
                <div class="say">
                    <p role="status">{move || match stage.get() {
                        Stage::Idle => T.mic_idle,
                        Stage::Recording => T.mic_recording,
                        Stage::Playing => T.mic_playing,
                        Stage::Heard => T.mic_heard,
                        Stage::Failed(why) => why,
                    }}</p>
                    <progress max="1" prop:value=move || level.get() aria-label=T.mic_level></progress>
                    <Show when=move || stage.get() == Stage::Heard>
                        <p class="soft small n">{move || fill(T.mic_peak, &[&ltr(format!("{:.0}%", peak.get() * 100.0))])}</p>
                    </Show>
                </div>
            </div>
            <Show when=move || stage.get() == Stage::Heard>
                <Choice label=T.mic_ask name="mic" value=answer
                    options=vec![(T.sound_clear, Sound::Clear), (T.sound_weak, Sound::Weak), (T.sound_silent, Sound::Silent)]/>
            </Show>
        </section>
        <Finish ready=Signal::derive(move || stage.get() == Stage::Heard && answer.get().is_some())
            on=Callback::new(move |()| if let Some(a) = answer.get_untracked() { done.run(Measured::Mic(a)) })/>
    }
}
