//! واجهة «فاحص»: Rust بينترجم لـ WebAssembly، وبيحكي مع البرنامج عن طريق أوامر Tauri.
mod text;

use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use serde::Deserialize;
use text::T;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str) -> Result<JsValue, JsValue>;
}

#[derive(Clone, Deserialize)]
struct Live {
    version: String,
    sample: Sample,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Sample {
    cpu_util: Option<f64>,
    battery_pct: Option<f64>,
    gpu_vendor: Option<String>,
    online: Option<bool>,
}

async fn read_live() -> Result<Live, String> {
    let v = invoke("live").await.map_err(|e| format!("{e:?}"))?;
    serde_wasm_bindgen::from_value(v).map_err(|e| e.to_string())
}

#[component]
fn Percent(value: Option<f64>, missing: &'static str) -> impl IntoView {
    match value {
        Some(v) => view! { <bdi dir="ltr" class="n">{format!("{v:.0}%")}</bdi> }.into_any(),
        None => missing.into_any(),
    }
}

#[component]
fn Readings(live: Live) -> impl IntoView {
    let s = live.sample;
    let power = if s.online.unwrap_or(true) {
        T.plugged
    } else {
        T.unplugged
    };
    view! {
        <dl class="kv">
            <dt>{T.cpu_use}</dt><dd><Percent value=s.cpu_util missing=T.unread/></dd>
            <dt>{T.battery}</dt><dd><Percent value=s.battery_pct missing=T.none/></dd>
            <dt>{T.gpu}</dt><dd>{s.gpu_vendor.unwrap_or_else(|| T.none.into())}</dd>
            <dt>{T.power}</dt><dd>{power}</dd>
            <dt>{T.version}</dt><dd><bdi dir="ltr" class="n">{live.version}</bdi></dd>
        </dl>
    }
}

#[component]
fn App() -> impl IntoView {
    let live = RwSignal::new(None::<Result<Live, String>>);
    leptos::task::spawn_local(async move {
        loop {
            // النافذة مخفية: ما بنقرأ ولا بنرسم
            if !document().hidden() {
                live.set(Some(read_live().await));
                // بيستنّاها فحص الصور (cargo xtask shot)
                let _ = document()
                    .body()
                    .map(|b| b.set_attribute("data-ready", "1"));
            }
            TimeoutFuture::new(1000).await;
        }
    });
    view! {
        <div class="app">
            <aside class="side">
                <div class="brand">
                    <img src="logo.svg" alt="" width="44" height="44"/>
                    <div><b>{T.app}</b><span dir="ltr">{T.tag}</span></div>
                </div>
                <div class="by">
                    <img class="on-dark" src="brand/oncore-dark.png" alt="OnCore+" width="480" height="188"/>
                    <img class="on-light" src="brand/oncore-light.png" alt="OnCore+" width="480" height="189"/>
                </div>
            </aside>
            <main class="page">
                <h1>{T.setup_title}</h1>
                <div class="note"><p>{T.setup_text}</p></div>
                <section class="card">
                    <h2>{T.live}</h2>
                    {move || live.get().map(|r| match r {
                        Ok(l) => view! { <Readings live=l/> }.into_any(),
                        Err(e) => view! { <p class="bad" role="alert">{T.failed}": "{e}</p> }.into_any(),
                    })}
                </section>
            </main>
        </div>
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
