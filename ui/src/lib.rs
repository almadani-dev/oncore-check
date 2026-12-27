//! واجهة «فاحص»: Rust بينترجم لـ WebAssembly، وبيحكي مع البرنامج عن طريق أوامر Tauri.
mod cards;
mod disk;
mod exam;
mod hand;
mod icons;
mod net;
mod part;
mod plot;
mod results;
mod text;
mod watt;

use cards::{Card, Tone, Track};
use gloo_timers::future::TimeoutFuture;
use icons::Icon;
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::record::About;
use oncore_device::locks::{verdict, Check, Finding};
use oncore_device::model::{Live, Section, Snapshot};
use oncore_device::usage::Usage;
use part::{PartPage, Status};
use plot::{Spark, POINTS};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::VecDeque;
use text::{fill, ltr, T};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

pub async fn call_for<R: DeserializeOwned>(cmd: &str) -> Result<R, String> {
    let v = invoke(cmd, JsValue::UNDEFINED).await.map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(v).map_err(|e| e.to_string())
}

/// أمر بدون جواب: النتيجة بتطلع بالقراءة الجاية
pub fn call(cmd: &'static str) {
    spawn_local(async move {
        let _ = invoke(cmd, JsValue::UNDEFINED).await;
    });
}

#[derive(Serialize)]
pub struct Nothing {}

/// أمر معه معلومات، وبيستنّى جوابه
pub async fn ask<R: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<R, String> {
    let args = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| e.to_string())?;
    let v = invoke(cmd, args).await.map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(v).map_err(|e| e.to_string())
}

/// أمر بيغيّر الفحص: بنقرأ الحالة على طول، بدون ما نستنّى الدورة الجاية
pub fn call_with(app: App, cmd: &'static str, args: impl Serialize + 'static) {
    spawn_local(async move {
        let _ = ask::<()>(cmd, args).await;
        app.refresh().await;
        app.asked.set(false);
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Check,
    Watt,
    Net,
}

#[derive(Clone, Copy)]
pub struct App {
    pub snap: RwSignal<Snapshot>,
    pub now: RwSignal<Option<Live>>,
    history: RwSignal<VecDeque<Option<Live>>>,
    open: RwSignal<Option<Card>>,
    scroll: RwSignal<f64>,
    pub minutes: RwSignal<u32>,
    /// كبس «افحص» ولسا ما بلّش
    pub asked: RwSignal<bool>,
    pub stopping: RwSignal<bool>,
    /// الفحص بالإيد مفتوح
    pub guide: RwSignal<Option<hand::Guide>>,
    pub tab: RwSignal<Tab>,
    /// استهلاك النت، من أول ما ينفتح تبويبه
    pub usage: RwSignal<Option<Usage>>,
    pub usage_on: StoredValue<bool>,
    pub usage_failed: RwSignal<bool>,
    /// «النتائج المحفوظة» مفتوحة
    pub results: RwSignal<bool>,
    /// رقم أو اسم كل جهاز
    pub notes: RwSignal<Vec<(About, String)>>,
}

impl App {
    fn new() -> Self {
        Self {
            snap: RwSignal::new(Snapshot::default()),
            now: RwSignal::new(None),
            history: RwSignal::new(VecDeque::new()),
            open: RwSignal::new(None),
            scroll: RwSignal::new(0.0),
            minutes: RwSignal::new(10),
            asked: RwSignal::new(false),
            stopping: RwSignal::new(false),
            guide: RwSignal::new(None),
            tab: RwSignal::new(Tab::Check),
            usage: RwSignal::new(None),
            usage_on: StoredValue::new(false),
            usage_failed: RwSignal::new(false),
            results: RwSignal::new(false),
            notes: RwSignal::new(vec![]),
        }
    }

    pub async fn refresh(self) -> bool {
        let Ok(s) = call_for::<Snapshot>("snapshot").await else { return false };
        if s.exam.running.is_none() {
            self.stopping.set(false);
        }
        if self.snap.with_untracked(|old| *old != s) {
            self.snap.with_untracked(|old| self.notes.update(|n| n.retain(|(a, _)| a.still(old, &s))));
            self.snap.set(s);
        }
        true
    }

    pub fn points(self, card: Card, t: Track) -> Signal<Vec<Option<f64>>> {
        Signal::derive(move || {
            self.snap.with(|s| {
                self.history.with(|h| h.iter().map(|l| (t.get)(l.as_ref()?, s, card.index())).collect())
            })
        })
    }

    /// رسم من القراءة الحية نفسها، بدون بطاقة
    pub fn flow(self, get: fn(&Live) -> Option<f64>) -> Signal<Vec<Option<f64>>> {
        Signal::derive(move || self.history.with(|h| h.iter().map(|l| get(l.as_ref()?)).collect()))
    }

    fn show(self, card: Card) {
        self.scroll.set(window().scroll_y().unwrap_or(0.0));
        self.open.set(Some(card));
        request_animation_frame(|| {
            window().scroll_to_with_x_and_y(0.0, 0.0);
            focus("back");
        });
    }

    /// بنرجع لنفس المكان ونفس البطاقة
    pub fn close(self) {
        let Some(card) = self.open.get_untracked() else { return };
        self.open.set(None);
        let y = self.scroll.get_untracked();
        request_animation_frame(move || {
            window().scroll_to_with_x_and_y(0.0, y);
            focus(&card.id());
        });
    }

    fn push(self, live: Option<Live>) {
        self.history.update(|h| {
            h.push_back(live);
            while h.len() > POINTS {
                h.pop_front();
            }
        });
    }
}

pub fn focus(id: &str) {
    if let Some(e) = document().get_element_by_id(id).and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
        let _ = e.focus();
    }
}

/// المواصفات: بسرعة لحد ما كل قسم يخلص، وبعدها بس لما يتغيّر إشي
async fn follow_snapshot(app: App) {
    let mut seen = None;
    loop {
        let rev = app.now.with_untracked(|l| l.as_ref().map(|l| l.rev));
        let settled = app.snap.with_untracked(Snapshot::settled);
        if (!settled || rev != seen) && app.refresh().await {
            seen = rev;
        }
        TimeoutFuture::new(if settled { 1000 } else { 250 }).await;
    }
}

async fn follow_live(app: App) {
    let mut was_hidden = false;
    loop {
        // النافذة مخفية: ما بنقرأ ولا بنرسم، والفجوة بتبيّن بالرسم
        if document().hidden() {
            was_hidden = true;
        } else {
            if std::mem::take(&mut was_hidden) {
                app.push(None);
            }
            let live = call_for::<Live>("live").await.ok();
            app.push(live.clone());
            app.now.set(live);
            // بيستنّاها فحص الصور (cargo xtask shot)
            if app.snap.with_untracked(Snapshot::settled) {
                let _ = document().body().map(|b| b.set_attribute("data-ready", "1"));
            }
        }
        TimeoutFuture::new(1000).await;
    }
}

/// شو الرقم الكبير: 0% جنب «الصحة 100%» بتنفهم إنها صحة الهارد
#[component]
pub fn Unit(card: Card, face: Memo<cards::Face>) -> impl IntoView {
    let label = card.tracks().first().map_or("", |t| t.label);
    move || face.with(|f| f.value.contains('%')).then(|| view! { <small class="soft">{label}</small> })
}

#[component]
fn PartCard(card: Card, app: App) -> impl IntoView {
    let face = Memo::new(move |_| app.snap.with(|s| app.now.with(|l| card.face(s, l.as_ref()))));
    // قطعة مش موجودة أو ما انقرأت ما إلها رسم فاضي
    let shown = Memo::new(move |_| face.with(|f| f.value != T.missing && f.value != T.failed));
    let spark = card.tracks().first().map(|t| {
        let t = *t;
        view! { <Show when=move || shown.get()><Spark points=app.points(card, t) unit=t.unit/></Show> }
    });
    let score = Memo::new(move |_| app.snap.with(|s| exam::footer(card, s)));
    let testing = Memo::new(move |_| app.snap.with(|s| card.part(s).is_some_and(|p| exam::testing(&p, s))));
    view! {
        <button class=format!("card part-card {}", card.color()) class:testing=move || testing.get() id=card.id() on:click=move |_| app.show(card)>
            <span class="title n"><Icon path=Signal::derive(move || face.get().icon)/>{move || face.get().title}</span>
            <strong class="n">{move || face.get().value}<Unit card face/></strong>
            {spark}
            <span class="lines n">
                {move || face.get().lines.into_iter().map(|l| view! { <span>{l}</span> }).collect_view()}
            </span>
            {move || face.get().status.map(|(tone, text)| view! { <Status tone text/> })}
            {move || score.get().map(|(tone, text)| view! {
                <span class=format!("score n {}", tone.class())><span>{T.score}</span><b>{text}</b></span>
            })}
        </button>
    }
}

pub fn finding(f: &Finding) -> (Tone, String) {
    match f {
        Finding::Domain => (Tone::Bad, T.lock_domain.into()),
        Finding::Entra => (Tone::Bad, T.lock_entra.into()),
        Finding::Mdm => (Tone::Bad, T.lock_mdm.into()),
        Finding::Autopilot(tenant) => (Tone::Bad, fill(T.lock_autopilot, &[tenant])),
        Finding::Encrypted => (Tone::Warn, T.lock_encrypted.into()),
        Finding::EncryptionUnclear(n) => (Tone::Warn, fill(T.lock_unclear, &[&n.to_string()])),
        Finding::NotActivated => (Tone::Warn, T.lock_activation.into()),
        Finding::Unread(Check::Company) => (Tone::Quiet, T.lock_unread_company.into()),
        Finding::Unread(Check::BitLocker) => (Tone::Quiet, T.lock_unread_bitlocker.into()),
        Finding::Unread(Check::Activation) => (Tone::Quiet, T.lock_unread_activation.into()),
    }
}

#[component]
fn LockStrip(app: App) -> impl IntoView {
    let list = Memo::new(move |_| {
        app.snap.with(|s| match &s.locks {
            Section::Reading => vec![(Tone::Quiet, T.locks_reading.to_string())],
            Section::Failed(_) => vec![(Tone::Quiet, T.locks_failed.to_string())],
            Section::Ready(l) => match verdict(l)[..] {
                [] => vec![(Tone::Good, T.locks_none.to_string())],
                ref all => all.iter().map(finding).collect(),
            },
        })
    });
    view! {
        <ul class="card locks" role="status">
            {move || list.get().into_iter().map(|(tone, text)| {
                let icon = match tone {
                    Tone::Good => icons::SHIELD_OK,
                    Tone::Quiet => icons::INFO,
                    _ => icons::LOCK,
                };
                view! { <li class=tone.class()><Icon path=icon/><span>{text}</span></li> }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Home(app: App) -> impl IntoView {
    let machine = move || {
        app.snap.with(|s| match &s.machine {
            Section::Ready(m) => {
                let w = &m.windows;
                let parts = [w.caption.as_deref().map(|c| c.replace("Microsoft ", "")), w.display_version.clone()];
                (m.system.title().map_or_else(|| T.unknown.into(), ltr), ltr(parts.into_iter().flatten().collect::<Vec<_>>().join(" ")))
            }
            Section::Reading => (T.reading.to_string(), String::new()),
            Section::Failed(_) => (T.failed.to_string(), String::new()),
        })
    };
    view! {
        <header class="head">
            <div>
                <h1>{move || machine().0}</h1>
                <p class="soft n">{move || machine().1}</p>
            </div>
        </header>
        <exam::ExamBar app/>
        <results::AdviceCard app/>
        <LockStrip app/>
        <nav class="grid" aria-label=T.parts>
            <For each=move || app.snap.with(cards::list) key=|c| *c let:card>
                <PartCard card app/>
            </For>
        </nav>
        <hand::HandSection app/>
        <results::SaveCard app about=About::Machine/>
    }
}

#[component]
fn Root() -> impl IntoView {
    let app = App::new();
    spawn_local(follow_snapshot(app));
    spawn_local(follow_live(app));
    net::watch_plan(app);
    let back = move || if app.tab.get_untracked() != Tab::Check {} else if app.results.get_untracked() { app.results.set(false) } else { app.close() };
    window_event_listener(leptos::ev::keydown, move |e| {
        let asking = app.now.with_untracked(|l| l.as_ref().is_some_and(|l| l.closing));
        if e.key() == "Escape" && !asking {
            match app.guide.get_untracked().filter(|_| app.tab.get_untracked() == Tab::Check) {
                Some(g) if g.owns_escape() => {}
                Some(_) => app.guide.set(None),
                None => back(),
            }
        }
    });
    // زر الرجوع بالماوس
    window_event_listener(leptos::ev::mouseup, move |e| {
        if e.button() == 3 {
            e.prevent_default();
            back();
        }
    });
    // الشاشة اللي انفصلت بتسكّر صفحتها
    Effect::new(move |_| {
        if let Some(card) = app.open.get() {
            if !app.snap.with(|s| cards::list(s).contains(&card)) {
                app.close();
            }
        }
    });
    let demo = Memo::new(move |_| app.snap.with(|s| s.demo));
    let guiding = Memo::new(move |_| app.guide.with(Option::is_some));
    view! {
        <header class="top">
            <div class="brand">
                <img src="logo.svg" alt="" width="42" height="42"/>
                <div><b>{T.app}</b><span dir="ltr">{T.tag}</span></div>
            </div>
            <img class="by on-dark" src="brand/oncore-dark.png" alt="OnCore+" width="480" height="188"/>
            <img class="by on-light" src="brand/oncore-light.png" alt="OnCore+" width="480" height="189"/>
        </header>
        <nav class="tabs" aria-label=T.tabs>
            {[(T.tab_check, Tab::Check, "tab-check"), (T.tab_watt, Tab::Watt, "tab-watt"), (T.tab_net, Tab::Net, "tab-net")].map(|(name, tab, id)| {
                let alarm = Memo::new(move |_| (tab == Tab::Net).then(|| net::alarm(app)).flatten());
                view! {
                    <button id=id aria-current=move || (app.tab.get() == tab).then_some("page") aria-label=move || alarm.get().map(|_| T.tab_net_warn)
                        on:click=move |_| { app.tab.set(tab); window().scroll_to_with_x_and_y(0.0, 0.0) }>
                        {name}{move || alarm.get().map(|t| view! { <span class=t.class()><Icon path=t.icon()/></span> })}
                    </button>
                }
            }).into_iter().collect_view()}
        </nav>
        <Show when=move || demo.get()><p class="demo">{T.demo}</p></Show>
        <main>
            {move || match (guiding.get(), app.results.get(), app.open.get()) {
                _ if app.tab.get() == Tab::Watt => view! { <watt::WattPage/> }.into_any(),
                _ if app.tab.get() == Tab::Net => view! { <net::NetPage app/> }.into_any(),
                (true, ..) => view! { <hand::GuidePage app/> }.into_any(),
                (_, true, _) => view! { <results::Pages app/> }.into_any(),
                (.., Some(card)) => view! { <PartPage card app/> }.into_any(),
                _ => view! { <Home app/> }.into_any(),
            }}
        </main>
        <results::CloseQuestion app/>
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    if hand::screen::is_test_window() {
        mount_to_body(hand::screen::ScreenTest);
    } else if net::is_float_window() {
        mount_to_body(net::Float);
    } else if results::report::is_report_window() {
        mount_to_body(results::report::ReportWindow);
    } else {
        mount_to_body(Root);
    }
}
