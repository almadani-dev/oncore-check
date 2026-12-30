//! الفحص التلقائي بالواجهة: سطر الفحص، وعلامة كل قطعة وأسبابها. الحكم كله بـ `oncore_device::score`.
use crate::cards::{decimal, gib, warning, Card, Tone};
use crate::icons::{self, Icon};
use crate::plot::Unit;
use crate::results::troubles;
use crate::text::{count, fill, ltr, T};
use crate::{call_with, hand, App, Nothing};
use leptos::prelude::*;
use oncore_device::bench::Refusal;
use oncore_device::exam::*;
use oncore_device::health::Health;
use oncore_device::model::Snapshot;
use oncore_device::score::{average, word, Class, Gesture, Reason, Score, Word};
use serde::Serialize;

const TIMES: [u32; 3] = [5, 10, 20];

#[derive(Serialize)]
struct Start {
    minutes: u32,
    part: Option<PartId>,
}

/// `part` فاضي يعني كل الجهاز
fn start(app: App, part: Option<PartId>) {
    app.asked.set(true);
    call_with(app, "start_exam", Start { minutes: app.minutes.get_untracked(), part });
}

pub fn name(part: &PartId, s: &Snapshot) -> String {
    match crate::cards::list(s).into_iter().find(|c| c.part(s).as_ref() == Some(part)) {
        Some(card) => card.face(s, None).title,
        None => hand::face(part).0.into(),
    }
}

pub fn clock(secs: u64) -> String {
    ltr(match secs / 3600 {
        0 => format!("{}:{:02}", secs / 60, secs % 60),
        h => format!("{h}:{:02}:{:02}", secs / 60 % 60, secs % 60),
    })
}

fn percent(v: f64) -> String {
    ltr(format!("{:.0}%", v * 100.0))
}

pub fn mbps(v: f64) -> String {
    ltr(format!("{v:.0} MB/s"))
}

/// كلمة ولون للعلامة. مش اللون لحاله
pub fn mark(score: &Score) -> (Tone, String) {
    match score.points.map(|p| (p, word(p))) {
        Some((p, Word::Good)) => (Tone::Good, format!("{} {}", ltr(p), T.good)),
        Some((p, Word::Watch)) => (Tone::Warn, format!("{} {}", ltr(p), T.watch)),
        Some((p, Word::Bad)) => (Tone::Bad, format!("{} {}", ltr(p), T.bad)),
        None => (Tone::Quiet, T.no_score.into()),
    }
}

/// السطر الأخير على البطاقة: العلامة، أو «عم ينفحص»، أو «ما انفحص»
pub fn footer(card: Card, s: &Snapshot) -> Option<(Tone, String)> {
    let part = card.part(s)?;
    if testing(&part, s) {
        return Some((Tone::Quiet, T.testing.into()));
    }
    Some(s.exam.result(&part).map_or_else(|| (Tone::Quiet, T.untested.into()), |o| mark(&o.score)))
}

pub fn testing(part: &PartId, s: &Snapshot) -> bool {
    s.exam.running.as_ref().is_some_and(|r| r.parts.contains(part))
}

pub fn reason(r: &Reason) -> (Tone, String) {
    use Tone::*;
    let places = |n: u64| count(n, &T.places);
    match r {
        Reason::Capacity(p) => (Quiet, fill(T.capacity_of, &[&format!("{p:.0}%")])),
        Reason::CapacityUnknown => (Quiet, T.why_capacity_unknown.into()),
        Reason::NotDischarged => (Quiet, T.why_not_discharged.into()),
        Reason::Discharged { secs, used_pct, avg_w } => {
            let base = fill(T.why_discharged, &[&format!("{used_pct:.0}%"), &clock(*secs as u64)]);
            (Good, avg_w.map_or(base.clone(), |w| base + &fill(T.why_average, &[&Unit::Watts.show(w)])))
        }
        Reason::SuddenDrop(p) => (Bad, fill(T.why_drop, &[&format!("{p:.0}%")])),
        Reason::LifeLeft(p) => (Quiet, fill(T.life_left, &[&format!("{p}%")])),
        Reason::SpareLeft(p) => (Quiet, crate::disk::spare(*p)),
        Reason::LifeUnknown => (Quiet, T.why_life_unknown.into()),
        Reason::HealthUnread(Health::NeedsAdmin) => (Warn, T.why_no_admin.into()),
        Reason::HealthUnread(_) => (Quiet, T.why_health_unread.into()),
        Reason::DriveWarning(w) => (Bad, warning(w)),
        Reason::MediaErrors(n) => (Warn, fill(T.why_media_errors, &[&count(*n, &T.errors)])),
        Reason::ScanClean(b) => (Good, fill(T.why_scan_clean, &[&decimal(*b)])),
        Reason::ScanErrors(n) => (Bad, fill(T.why_scan_errors, &[&places(*n)])),
        Reason::ScanSlow(n) => (Warn, fill(T.why_scan_slow, &[&places(*n)])),
        Reason::ReadSpeed(v) => (Quiet, fill(T.why_read, &[&mbps(*v)])),
        Reason::ReadSlow { mbps: v, normal } => (Warn, fill(T.why_read_slow, &[&mbps(*v), &mbps(*normal)])),
        Reason::MemoryTested { tested, total, passes } => {
            (Quiet, fill(T.why_memory, &[&gib(*tested), &gib(*total), &count((*passes).into(), &T.times)]))
        }
        Reason::MemoryErrors(n) => (Bad, fill(T.why_memory_errors, &[&count(*n, &T.errors)])),
        Reason::Sustained(v) => (Good, fill(T.why_sustained, &[&percent(*v)])),
        Reason::SustainedLow(v) => (Warn, fill(T.why_sustained_low, &[&percent(*v)])),
        Reason::Steady(v) => (Good, fill(T.why_steady, &[&percent(*v)])),
        Reason::SteadyLow(v) => (Warn, fill(T.why_steady_low, &[&percent(*v)])),
        Reason::Collapsed(v) => (Warn, fill(T.why_collapsed, &[&percent(*v)])),
        Reason::NotScanned => (Warn, T.why_not_scanned.into()),
        Reason::BenchSpeed { read, write } => (Quiet, fill(T.why_bench, &[&mbps(*read), &mbps(*write)])),
        Reason::FlashHasNoHealth => (Quiet, T.why_flash.into()),
        Reason::SurfaceClean(b) => (Good, fill(T.why_surface_clean, &[&decimal(*b)])),
        Reason::SurfacePartial(p) => (Quiet, fill(T.why_surface_partial, &[&ltr(format!("{p:.0}%"))])),
        Reason::SurfaceErrors(n) => (Bad, fill(T.why_surface_errors, &[&places(*n)])),
        Reason::SurfaceSilent => (Bad, T.why_surface_silent.into()),
        Reason::HealthPct(p) => (if *p >= 80 { Quiet } else { Bad }, fill(T.health_pct, &[&format!("{p}%")])),
        Reason::HealthLoss { id, count, pct } => (Warn, crate::disk::loss((*id, *count, *pct))),
        Reason::Worked(h) => (Warn, fill(T.why_worked, &[&count(*h, &T.hours)])),
        Reason::WrongAnswers(n) => (Bad, fill(T.why_wrong, &[&count(*n, &T.errors)])),
        Reason::DriverLost => (Bad, T.why_lost.into()),
        Reason::RepeatOnCharger => (Warn, T.why_charger.into()),
        Reason::AllGood => (Good, T.why_all_good.into()),
        Reason::KeysDead(keys) => (Bad, fill(T.why_keys, &[&ltr(keys.join("  "))])),
        Reason::Missing(all) => {
            let name = |g: &Gesture| match g {
                Gesture::Move => T.pad_move,
                Gesture::Left => T.pad_left,
                Gesture::Right => T.pad_right,
                Gesture::Drag => T.pad_drag,
                Gesture::Scroll => T.pad_scroll,
            };
            (Bad, fill(T.why_missing, &[&all.iter().map(name).collect::<Vec<_>>().join("، ")]))
        }
        Reason::TouchDead { missed, cells } => (Bad, fill(T.why_touch, &[&missed.to_string(), &cells.to_string()])),
        Reason::SpeakerSilent { left, right } => {
            let text = if *left && *right { T.why_silent_both } else if *left { T.why_silent_left } else { T.why_silent_right };
            (Bad, text.into())
        }
        Reason::SpeakerRattle => (Warn, T.why_rattle.into()),
        Reason::SoundWeak => (Warn, T.why_weak.into()),
        Reason::SoundSilent => (Bad, T.why_silent.into()),
        Reason::PictureMarks => (Bad, T.why_marks.into()),
        Reason::PictureBlack => (Bad, T.why_black.into()),
        Reason::NotConnected => (Quiet, T.wifi_off.into()),
        Reason::RouterSilent => (Quiet, T.wifi_silent.into()),
        Reason::Lost { lost: 0, sent } => (Good, fill(T.why_lost_none, &[&sent.to_string()])),
        Reason::Lost { lost, sent } => (Warn, fill(T.why_lost_some, &[&lost.to_string(), &sent.to_string()])),
        Reason::RouterReply(ms) => (Quiet, fill(T.why_reply, &[&ltr(format!("{ms:.0} ms"))])),
        Reason::Signal(bars) => (Quiet, fill(T.why_signal, &[&bars.to_string()])),
        Reason::BluetoothFound(n) => (Good, fill(T.why_found, &[&count((*n).into(), &T.devices)])),
        Reason::BluetoothAlone => (Quiet, T.bluetooth_alone.into()),
        Reason::PortsWork(n) => (Good, fill(T.why_ports_work, &[&n.to_string()])),
        Reason::PortsFailed(n) => (Bad, fill(T.why_ports_failed, &[&n.to_string()])),
        Reason::ScreenBroken => (Bad, T.why_broken.into()),
        Reason::DeadPixels(n) => (Bad, fill(T.why_dead, &[&n.to_string()])),
        Reason::Burn => (Bad, T.why_burn.into()),
        Reason::Fingers(n) => (Good, fill(T.why_fingers, &[&n.to_string()])),
        Reason::Uneven => (Warn, T.why_uneven.into()),
        Reason::BleedSlight => (Quiet, T.why_bleed_slight.into()),
        Reason::BleedClear => (Warn, T.why_bleed_clear.into()),
        Reason::Ghosting => (Quiet, T.why_ghosting.into()),
        Reason::RefreshRate(hz) => (Quiet, fill(T.measured_hz, &[&ltr(format!("{hz:.0} Hz"))])),
    }
}

/// مدة الفحص: نفس الاختيار لكل الجهاز ولقطعة وحدة
#[component]
fn Times(app: App) -> impl IntoView {
    view! {
        <fieldset class="times">
            <legend>{T.exam_time}</legend>
            {TIMES.map(|m| view! {
                <label>
                    <input type="radio" name="minutes" prop:checked=move || app.minutes.get() == m on:change=move |_| app.minutes.set(m)/>
                    <span class="n">{count(m.into(), &T.minutes)}</span>
                </label>
            }).collect_view()}
        </fieldset>
    }
}

/// والفحص شغال: القطعة، التقدّم، الوقت الباقي، والسؤال إذا في
#[component]
pub fn Running(app: App) -> impl IntoView {
    let running = Memo::new(move |_| app.snap.with(|s| s.exam.running.clone()));
    let prompt = Memo::new(move |_| running.get().and_then(|r| r.prompt));
    let names = Memo::new(move |_| {
        app.snap.with(|s| {
            let r = s.exam.running.as_ref()?;
            let mut all: Vec<String> = r.parts.iter().map(|p| name(p, s)).collect();
            all.dedup();
            Some(all.join("، "))
        })
    });
    let progress = Memo::new(move |_| app.now.with(|l| l.as_ref().and_then(|l| l.exam)).unwrap_or_default());
    view! {
        <section class="card exam running" aria-label=T.exam>
            <div class="say" role="status">
                {move || match prompt.get() {
                    None => {
                        let what = match running.get().and_then(|r| r.job) {
                            None => T.exam_now,
                            Some(Job::Surface) => T.surface_now,
                            Some(Job::Bench) => T.bench_now,
                        };
                        view! { <b>{fill(what, &[&names.get().unwrap_or_default()])}</b> }.into_any()
                    }
                    Some(p) => {
                        let (icon, title, why) = match p {
                            Prompt::PlugIn => (icons::PLUG, T.plug_in, T.plug_in_why),
                            Prompt::Unplug => (icons::UNPLUG, T.unplug, T.unplug_why),
                        };
                        view! { <b class="ask-title"><Icon path=icon/>{title}</b><p class="soft">{why}</p> }.into_any()
                    }
                }}
            </div>
            <div class="bar">
                <progress max="100" prop:value=move || progress.get().pct aria-label=T.exam_progress></progress>
                <span class="n soft">{move || fill(T.exam_left, &[&clock(progress.get().left_s.into())])}</span>
            </div>
            <div class="acts">
                {move || prompt.get().map(|p| view! {
                    <button class="main" on:click=move |_| call_with(app, "skip_prompt", Nothing {})>
                        {if p == Prompt::PlugIn { T.without_charger } else { T.skip }}
                    </button>
                })}
                <button class="ghost" disabled=move || app.stopping.get() on:click=move |_| {
                    app.stopping.set(true);
                    call_with(app, "stop_exam", Nothing {});
                }>
                    {move || if app.stopping.get() { T.stopping } else { T.stop }}
                </button>
            </div>
        </section>
    }
}

/// سطر الفحص بالشاشة الأولى: قبل، ووقت الفحص، وبعد
#[component]
pub fn ExamBar(app: App) -> impl IntoView {
    let running = Memo::new(move |_| app.snap.with(|s| s.exam.running.is_some()));
    let ready = Memo::new(move |_| app.snap.with(Snapshot::settled) && !app.asked.get());
    let done = Memo::new(move |_| app.snap.with(|s| !s.exam.results.is_empty()));
    view! {
        {move || if running.get() {
            view! { <Running app/> }.into_any()
        } else {
            view! {
                <section class="card exam" aria-label=T.exam>
                    <div class="say">
                        {move || if done.get() {
                            view! { <Average app/> }.into_any()
                        } else {
                            view! { <b>{T.exam}</b><p class="soft">{T.exam_why}</p> }.into_any()
                        }}
                        <Notes app/>
                    </div>
                    <Times app/>
                    <div class="acts">
                        <button class="main" id="exam-all" disabled=move || !ready.get() on:click=move |_| start(app, None)>
                            {move || if done.get() { T.exam_again } else { T.exam_all }}
                        </button>
                    </div>
                </section>
            }.into_any()
        }}
    }
}

/// ليش الفحص وقف لحاله
#[component]
fn Notes(app: App) -> impl IntoView {
    let notice = Memo::new(move |_| app.snap.with(|s| s.exam.notice));
    move || notice.get().map(|n| {
        let text = match n {
            Notice::LowBattery => T.low_battery,
            Notice::NeedsAdmin => T.needs_admin,
            Notice::DiskGone => T.disk_gone,
            Notice::BenchRefused(Refusal::Failing) => T.bench_failing,
            Notice::BenchRefused(Refusal::HealthUnread) => T.bench_unread,
            Notice::BenchRefused(Refusal::NoRoom) => T.bench_no_room,
            Notice::BenchRefused(Refusal::NoVolume) => T.bench_no_volume,
            Notice::BenchFailed => T.bench_failed,
        };
        view! { <p class="note warn" role="status"><Icon path=icons::WARN/>{text}</p> }
    })
}

/// «محسوب من 6 قطع من أصل 15»: 97 من ست قطع مش زي 97 من الكل
pub fn counted(s: &Snapshot) -> String {
    let scored = s.exam.own().iter().filter(|s| s.points.is_some()).count();
    fill(T.average_of, &[&count(scored as u64, &T.pieces), &hand::count_all(s).to_string()])
}

/// المعدل، وجنبه أي قطعة فيها مشكلة، عشان المعدل ما يخبّيها
#[component]
fn Average(app: App) -> impl IntoView {
    let shown = Memo::new(move |_| {
        app.snap.with(|s| {
            let scores = s.exam.own();
            (average(&scores), counted(s), troubles(s))
        })
    });
    move || {
        let (points, counted, bad) = shown.get();
        view! {
            <div class="avg">
                <strong class="n">{points.map_or_else(|| "–".to_string(), ltr)}</strong>
                <div>
                    <b>{T.average}</b>
                    <p class="soft n">{counted}</p>
                </div>
            </div>
            {(!bad.is_empty()).then(|| view! {
                <p class="note bad"><Icon path=icons::WARN/>{fill(T.average_bad, &[&bad.join("، ")])}</p>
            })}
            <p class="soft small">{T.trial}</p>
        }
    }
}

/// العلامة، ليش، والقوة ومتى
pub fn judged(o: Outcome) -> impl IntoView {
    let (tone, text) = mark(&o.score);
    let class = o.score.class.map(|c| match c {
        Class::Weak => T.weak,
        Class::Medium => T.medium,
        Class::Strong => T.strong,
    });
    let empty = o.score.reasons.is_empty().then(|| (Tone::Quiet, T.why_nothing.to_string()));
    view! {
        <p class=format!("mark n {}", tone.class())><Icon path=tone.icon()/>{text}</p>
        <ul class="why">
            {empty.into_iter().chain(o.score.reasons.iter().map(reason)).map(|(tone, text)| view! {
                <li class=tone.class()><Icon path=tone.icon()/><span>{text}</span></li>
            }).collect_view()}
        </ul>
        <p class="soft small n">
            {class.map(|c| fill(T.class, &[c]) + "، ")}{fill(T.tested_at, &[&o.at])}
        </p>
    }
}

/// بصفحة القطعة: علامتها وليش، وزر فحصها لحالها
#[component]
pub fn Verdict(card: Card, app: App) -> impl IntoView {
    let part = Memo::new(move |_| app.snap.with(|s| card.part(s)));
    let running = Memo::new(move |_| app.snap.with(|s| s.exam.running.is_some()));
    let ready = Memo::new(move |_| app.snap.with(Snapshot::settled) && !app.asked.get());
    let outcome = Memo::new(move |_| app.snap.with(|s| s.exam.result(&card.part(s)?).cloned()));
    let time = move || {
        let steps = part.get().map(|p| plan(app.minutes.get(), &[p])).unwrap_or_default();
        steps.first().map(|s| fill(T.takes, &[&clock(s.1.as_secs())]))
    };
    let go = move |_| match card {
        Card::Screen(i) => hand::screen::test(app, i, Callback::new(|()| ())),
        _ => start(app, part.get_untracked()),
    };
    let about = match card {
        Card::Cpu => T.about_cpu,
        Card::Ram => T.about_ram,
        Card::Disk(_) => T.about_disk,
        Card::Gpu(_) => T.about_gpu,
        Card::Screen(_) => T.about_screen,
        _ => T.about_battery,
    };
    view! {
        <Show when=move || part.get().is_some()>
            {move || if running.get() {
                view! { <Running app/> }.into_any()
            } else {
                view! {
                    <section class="card exam" aria-label=T.exam>
                        <div class="say">
                            {move || match outcome.get() {
                                Some(o) => judged(o).into_any(),
                                None => view! { <b>{T.untested}</b><p class="soft">{about}</p> }.into_any(),
                            }}
                            <Notes app/>
                        </div>
                        <div class="acts">
                            <button class="main" disabled=move || !ready.get() on:click=go>
                                {T.exam_part}
                            </button>
                            <span class="soft small n">{time}</span>
                        </div>
                    </section>
                }.into_any()
            }}
        </Show>
    }
}
