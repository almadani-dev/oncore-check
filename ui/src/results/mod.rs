//! النتائج: الحفظ والتقرير، القائمة، والمقارنة. الملفات نفسها عند البرنامج.
mod compare;
pub mod report;
mod saved;
mod sheet;

pub use saved::Pages;

use crate::cards::{list, Card, Tone};
use crate::exam::{mark, name, reason};
use crate::icons::{self, Icon};
use crate::text::{fill, ltr, T};
use crate::{ask, call, App, Nothing};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::advice::{advice, Advice};
use oncore_device::exam::{Outcome, PartId};
use oncore_device::model::Snapshot;
use oncore_device::record::{About, Record};
use oncore_device::score::{word, Word};
use serde::{Deserialize, Serialize};

/// ملف انحفظ
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Kept {
    pub name: String,
    pub path: String,
}

#[derive(Serialize)]
struct Save {
    about: About,
    note: String,
}

#[derive(Serialize)]
struct Name {
    name: String,
}

impl App {
    fn note(self, of: &About) -> String {
        self.notes.with(|n| n.iter().find(|(a, _)| a == of).map(|(_, n)| n.clone())).unwrap_or_default()
    }
}

pub async fn pdf(name: String) -> Result<Kept, String> {
    ask::<Kept>("save_pdf", Name { name }).await.map_err(|e| trouble(&e))
}

fn trouble(e: &str) -> String {
    match e {
        "busy" => T.pdf_busy.into(),
        "gone" => T.result_gone.into(),
        e => fill(T.save_failed, &[&ltr(e)]),
    }
}

/// شو صار بعد كبسة: ملف جديد وبينفتح، أو ليش ما زبط
#[derive(Clone, Copy)]
pub struct Said(RwSignal<Option<Result<(&'static str, Kept), String>>>, RwSignal<bool>);

impl Said {
    pub fn new() -> Self {
        Self(RwSignal::new(None), RwSignal::new(false))
    }

    pub fn busy(self) -> bool {
        self.1.get()
    }

    /// `open`: كلمة زر الفتح
    pub fn follow(self, open: &'static str, work: impl std::future::Future<Output = Result<Kept, String>> + 'static) {
        self.0.set(None);
        self.1.set(true);
        spawn_local(async move {
            let done = work.await;
            self.0.try_set(Some(done.map(|k| (open, k))));
            self.1.try_set(false);
        });
    }
}

#[component]
pub fn SaidLine(said: Said) -> impl IntoView {
    view! {
        <div class="said" role="status">
            {move || said.busy().then(|| view! { <p class="soft">{T.working}</p> })}
            {move || said.0.get().map(|r| match r {
                Ok((open, kept)) => {
                    // بدون اسم: المجلد
                    let name = Some(kept.name).filter(|n| !n.is_empty());
                    view! {
                        <p class="note good"><Icon path=icons::OK/><span>{fill(T.saved, &[&ltr(kept.path)])}</span></p>
                        <button class="ghost" on:click=move |_| open_file(name.clone())>{open}</button>
                    }.into_any()
                }
                Err(e) => view! { <p class="note bad"><Icon path=icons::WARN/><span>{e}</span></p> }.into_any(),
            })}
        </div>
    }
}

pub fn open_file(name: Option<String>) {
    #[derive(Serialize)]
    struct Open {
        name: Option<String>,
    }
    spawn_local(async move {
        let _ = ask::<()>("open_results", Open { name }).await;
    });
}

/// «احفظ» و«تقرير PDF»: للجهاز بالشاشة الأولى، وللشاشة الخارجية بصفحتها
#[component]
pub fn SaveCard(app: App, about: About) -> impl IntoView {
    let said = Said::new();
    let machine = about == About::Machine;
    let why = match about {
        About::Machine => T.result_why,
        About::Monitor(_) => T.result_screen_why,
        About::Drive(_) => T.result_drive_why,
    };
    let ready = Memo::new(move |_| app.snap.with(|s| s.settled() && s.exam.running.is_none()));
    let off = move || !ready.get() || said.busy();
    let about = StoredValue::new(about);
    let note = move || about.with_value(|a| app.note(a));
    let go = move |report: bool| {
        let save = Save { about: about.get_value(), note: untrack(note) };
        let open = if report { T.open_report } else { T.open_folder };
        said.follow(open, async move {
            let kept = ask::<Kept>("save_result", save).await.map_err(|e| trouble(&e))?;
            if report {
                return pdf(kept.name).await;
            }
            Ok(Kept { name: String::new(), ..kept })
        });
    };
    let typed = move |e| {
        let (of, text) = (about.get_value(), event_target_value(&e));
        app.notes.update(|n| {
            n.retain(|(a, _)| *a != of);
            n.push((of, text));
        });
    };
    view! {
        <section class="card results" aria-label=T.result>
            <div class="say">
                <b>{T.result}</b>
                <p class="soft">{why}</p>
            </div>
            <label class="field">
                <span>{T.note}</span>
                <input type="text" maxlength="80" id="note" prop:value=note on:input=typed/>
            </label>
            <div class="acts">
                <button class="main" id="save-pdf" disabled=off on:click=move |_| go(true)>{T.pdf}</button>
                <button class="ghost" id="save" disabled=off on:click=move |_| go(false)>{T.keep}</button>
                {machine.then(|| view! {
                    <button class="ghost" id="results" on:click=move |_| app.results.set(true)>{T.results}</button>
                })}
            </div>
            <SaidLine said/>
        </section>
    }
}

/// نصيحة وحدة: قدّيش مهمة، وشو تعمل
pub fn tip(a: &Advice, s: &Snapshot) -> (Tone, String) {
    use PartId::*;
    match a {
        Advice::Fix(part) => {
            let what = match part {
                Disk(_) | Drive(_) => T.fix_disk,
                Ram => T.fix_ram,
                Cpu | Gpu(_) => T.fix_heat,
                Battery => T.fix_battery,
                Panel | Monitor(_) | Touch => T.fix_screen,
                Keyboard => T.fix_keyboard,
                Wifi => T.fix_wifi,
                Ports => T.fix_ports,
                _ => T.fix_part,
            };
            (Tone::Bad, format!("{}: {what}", name(part, s)))
        }
        Advice::Ssd => (Tone::Warn, T.tip_ssd.into()),
        Advice::Ram { gb, empty } => {
            let slots = empty.filter(|n| *n > 0).map(|n| fill(T.tip_slots, &[&n.to_string()]));
            (Tone::Warn, fill(T.tip_ram, &[&gb.to_string()]) + &slots.unwrap_or_default())
        }
        Advice::BatterySoon(_) => (Tone::Warn, T.tip_battery.into()),
    }
}

#[component]
pub fn AdviceCard(app: App) -> impl IntoView {
    let tips = Memo::new(move |_| app.snap.with(|s| if s.settled() { advice(s).iter().map(|a| tip(a, s)).collect() } else { vec![] }));
    view! {
        <Show when=move || !tips.with(Vec::is_empty)>
            <section class="card advice" aria-label=T.advice>
                <h2>{T.advice}</h2>
                <Tips tips=tips.get()/>
            </section>
        </Show>
    }
}

#[component]
pub fn Tips(tips: Vec<(Tone, String)>) -> impl IntoView {
    view! {
        <ul class="why">
            {tips.into_iter().map(|(tone, text)| view! { <li class=tone.class()><Icon path=tone.icon()/><span>{text}</span></li> }).collect_view()}
        </ul>
    }
}

/// اسم اللي انفحص: الجهاز، أو شاشة، أو هارد
pub fn title(r: &Record) -> String {
    let s = &r.snapshot;
    match &r.about {
        About::Machine => s.machine.ready().and_then(|m| m.system.title()).map_or_else(|| T.unknown.into(), ltr),
        About::Drive(_) => s.disks.ready().and_then(|d| d.disks.first()?.friendly_name.clone()).map_or_else(|| T.unknown.into(), ltr),
        About::Monitor(_) => s.monitors.ready().and_then(|m| m.first()).map_or_else(|| T.unknown.into(), crate::cards::screen_name),
    }
}

/// علامة النتيجة كلها. بدون فحص ما في كلمة، وقطعة خربانة ما بتتخبّى ورا معدل عالي
pub fn grade(r: &Record) -> (Tone, String) {
    match r.average() {
        None => (Tone::Quiet, T.untested.into()),
        Some(p) if !troubles(&r.snapshot).is_empty() => (Tone::Bad, format!("{} {}", ltr(p), T.bad)),
        points => mark(&oncore_device::score::Score { points, ..Default::default() }),
    }
}

/// بطاقات فيها مواصفات قطعة: العنوان والتفاصيل
pub fn specs(r: &Record) -> Vec<(Card, String, String)> {
    let s = &r.snapshot;
    list(s)
        .into_iter()
        .filter(|c| match c {
            Card::Machine | Card::Others => false,
            // تقرير الشاشة أو الهارد الخارجي ما فيه إشي عن اللابتوب
            c => match r.about {
                About::Machine => true,
                About::Monitor(_) => matches!(c, Card::Screen(_)),
                About::Drive(_) => matches!(c, Card::Disk(_)),
            },
        })
        .map(|c| {
            let f = c.face(s, None);
            let mut lines = f.lines;
            // العمر الباقي والسعة، ودقة الشاشة وترددها
            lines.extend(f.status.map(|(_, t)| t));
            // بدون فحص ما في أسباب، والصحة معروفة لحالها
            if c.part(s).is_some_and(|p| s.exam.result(&p).is_none()) {
                lines.extend(crate::disk::summary(c, s));
            }
            if matches!(c, Card::Screen(_)) || lines.is_empty() {
                lines.push(f.value);
            }
            (c, f.title, lines.join("، "))
        })
        .collect()
}

/// القطع اللي فيها مشكلة، ومعها علامتها
pub fn troubles(s: &Snapshot) -> Vec<String> {
    let bad = |o: &Outcome| o.score.points.filter(|p| word(*p) == Word::Bad);
    s.exam.results.iter().filter_map(|(p, o)| Some(format!("{} {}", name(p, s), ltr(bad(o)?)))).collect()
}

pub fn reasons(o: &Outcome) -> String {
    // مش كل سبب بيخلص بنقطة، وبدونها «3» و«بقع» بيصيروا «3 بقع»
    o.score.reasons.iter().map(|r| format!("{}.", reason(r).1.trim_end_matches('.'))).collect::<Vec<_>>().join(" ")
}

/// بدّه يسكّر وفي نتيجة ما انحفظت
#[component]
pub fn CloseQuestion(app: App) -> impl IntoView {
    #[derive(Serialize)]
    struct Leave {
        leave: bool,
    }
    let failed = RwSignal::new(None::<String>);
    let open = Memo::new(move |_| app.now.with(|l| l.as_ref().is_some_and(|l| l.closing)));
    let answer = |leave| spawn_local(async move {
        let _ = ask::<()>("close_answer", Leave { leave }).await;
    });
    let keep = move |_| spawn_local(async move {
        let mut all: Vec<About> = vec![];
        app.snap.with_untracked(|s| {
            for (p, _) in &s.exam.results {
                let about = About::of(p);
                if !all.contains(&about) {
                    all.push(about);
                }
            }
        });
        for about in all {
            let note = untrack(|| app.note(&about));
            if let Err(e) = ask::<Kept>("save_result", Save { about, note }).await {
                return failed.set(Some(trouble(&e)));
            }
        }
        answer(true);
    });
    // ‏<dialog>: المتصفح بيحبس الكيبورد جواه لحاله
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| {
        let Some(d) = dialog.get() else { return };
        if open.get() {
            failed.set(None);
            let _ = d.show_modal();
        } else {
            d.close();
        }
    });
    let stay = move |e: web_sys::Event| {
        e.prevent_default();
        answer(false);
    };
    view! {
        <dialog class="card asks" node_ref=dialog aria-label=T.unsaved on:cancel=stay>
            <h2>{T.unsaved}</h2>
            <p class="soft">{T.unsaved_why}</p>
            {move || failed.get().map(|e| view! { <p class="note bad" role="alert"><Icon path=icons::WARN/><span>{e}</span></p> })}
            <div class="acts">
                <button class="main" autofocus on:click=keep>{T.keep_leave}</button>
                <button class="ghost" on:click=move |_| answer(true)>{T.just_leave}</button>
                <button class="ghost" on:click=move |_| answer(false)>{T.stay}</button>
            </div>
        </dialog>
    }
}

/// التقرير جاهز للطباعة
pub fn ready() {
    call("report_ready");
}

pub async fn listing() -> oncore_device::record::Listing {
    ask("results", Nothing {}).await.unwrap_or_default()
}
