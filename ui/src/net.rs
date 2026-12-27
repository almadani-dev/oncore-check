//! تبويب «النت»: السرعة هلق، الاستهلاك من سجل ويندوز، مين بيسحب، والباقة. والنافذة العايمة آخر الملف.
use crate::cards::{gib, Tone};
use crate::icons::{self, Icon};
use crate::plot::{Chart, Unit};
use crate::text::{count, fill, ltr, T};
use crate::{ask, App as Shell, Nothing, Tab};
use gloo_timers::future::TimeoutFuture;
use leptos::ev::{KeyboardEvent, MouseEvent, PointerEvent};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::model::{Live, NetLive};
use oncore_device::usage::{top, Amount, App, Cycle, Kind, Limit, Usage, NEAR};
use serde::Serialize;
use wasm_bindgen::JsCast;

const PERIODS: [(usize, &str); 4] = [(1, T.net_today), (7, T.net_week), (30, T.net_month), (60, T.net_all)];
const SHOWN: usize = 10;

/// ميجا لحد الجيجا، وبعدها جيجا 1024 مثل ويندوز
pub fn size(b: u64) -> String {
    if b < 1 << 30 { fill(T.bench_mb, &[&format!("{:.0}", b as f64 / (1u64 << 20) as f64)]) } else { gib(b) }
}

fn state(c: Cycle) -> (Tone, &'static str) {
    match c.pct() {
        p if p >= 100.0 => (Tone::Bad, T.net_over),
        p if p >= NEAR => (Tone::Warn, T.net_near),
        _ => (Tone::Good, T.net_fine),
    }
}

/// التبويب نفسه بينبّه، حتى لو المستخدم بمكان ثاني
pub fn alarm(app: Shell) -> Option<Tone> {
    app.usage.with(|u| u.as_ref()?.cycle().map(|c| state(c).0)).filter(|t| *t != Tone::Good)
}

async fn load(app: Shell) -> Result<(), String> {
    let u = ask::<Usage>("net_usage", Nothing {}).await?;
    app.usage.set(Some(u));
    Ok(())
}

/// باقة محفوظة لهالجهاز: التنبيه لازم يبيّن بدون ما ينفتح التبويب. غير هيك ما منقرأ إشي
pub fn watch_plan(app: Shell) {
    spawn_local(async move {
        if ask::<bool>("net_limited", Nothing {}).await == Ok(true) {
            follow(app);
        }
    });
}

/// من أول ما ينفتح التبويب: كل دقيقة وهو مفتوح، وكل خمس دقايق إذا لأ
pub fn follow(app: Shell) {
    if app.usage_on.get_value() {
        return;
    }
    app.usage_on.set_value(true);
    spawn_local(async move {
        let mut wait = 0;
        loop {
            let open = app.tab.get_untracked() == Tab::Net && !document().hidden();
            if wait == 0 || (open && wait >= 60) || wait >= 300 {
                let done = load(app).await;
                app.usage_failed.set(done.is_err());
                wait = 0;
            }
            TimeoutFuture::new(1000).await;
            wait += 1;
        }
    });
}

fn flow(l: &Live, f: fn(&NetLive) -> Option<f64>) -> Option<f64> {
    l.net.iter().filter(|n| n.connected).filter_map(f).reduce(|a, b| a + b)
}

#[derive(Serialize)]
struct On {
    on: bool,
}

pub fn float(on: bool) {
    spawn_local(async move {
        let _ = ask::<()>("net_float", On { on }).await;
    });
}

#[component]
pub fn NetPage(app: Shell) -> impl IntoView {
    let failed = app.usage_failed;
    follow(app);
    let period = RwSignal::new(30usize);
    let floating = Memo::new(move |_| app.now.with(|l| l.as_ref().is_some_and(|l| l.floating)));
    let ready = Memo::new(move |_| app.usage.with(Option::is_some));
    view! {
        <div class="part net">
            <header class="head">
                <div><h1>{T.net_title}</h1><p class="soft">{T.net_sub}</p></div>
                <button class="ghost" id="float" aria-pressed=move || floating.get().to_string() on:click=move |_| float(!floating.get_untracked())>
                    <Icon path=icons::FLOAT/>{move || if floating.get() { T.net_float_off } else { T.net_float_on }}
                </button>
            </header>
            <div class="charts">
                <div class="c-cpu"><Chart label=T.down points=app.flow(|l| flow(l, |n| n.down_bps)) unit=Unit::Rate/></div>
                <div class="c-battery"><Chart label=T.up points=app.flow(|l| flow(l, |n| n.up_bps)) unit=Unit::Rate/></div>
            </div>
            <Package app/>
            <Show when=move || failed.get() && !ready.get()><p class="note bad" role="alert"><Icon path=icons::WARN/><span>{T.net_failed}</span></p></Show>
            <Show when=move || !ready.get() && !failed.get()><p class="soft" role="status">{T.net_wait}</p></Show>
            <Show when=move || ready.get()>
                <fieldset class="times">
                    <legend>{T.watt_range}</legend>
                    {PERIODS.map(|(days, name)| view! {
                        <label><input type="radio" name="period" prop:checked=move || period.get() == days on:change=move |_| period.set(days)/><span>{name}</span></label>
                    }).into_iter().collect_view()}
                </fieldset>
                <Totals app period/>
                <Show when=move || { period.get() > 1 }><Days app period/></Show>
                <div class="tables">
                    <Programs app period/>
                    <Networks app period/>
                </div>
            </Show>
        </div>
    }
}

#[component]
fn Totals(app: Shell, period: RwSignal<usize>) -> impl IntoView {
    let sum = Memo::new(move |_| app.usage.with(|u| u.as_ref().map(|u| u.days(period.get()).into_iter().sum::<Amount>())).unwrap_or_default());
    let tile = move |color: &'static str, name: &'static str, value: fn(Amount, usize) -> u64| view! {
        <section class=format!("card {color}")><h2>{(!color.is_empty()).then(|| view! { <i class="dot"></i> })}{name}</h2>
            <strong class="n">{move || size(value(sum.get(), period.get()))}</strong></section>
    };
    view! {
        <div class="tiles">
            {tile("", T.net_both, |a, _| a.total())}
            {tile("c-cpu", T.down, |a, _| a.down)}
            {tile("c-battery", T.up, |a, _| a.up)}
            <Show when=move || { period.get() > 1 }>{tile("", T.net_daily, |a, n| a.total() / n as u64)}</Show>
        </div>
    }
}

/// ‏"27/12": قبل كم يوم من اليوم
fn date(ago: usize) -> String {
    let back = js_sys::Date::new(&(js_sys::Date::now() - ago as f64 * 86_400_000.0).into());
    ltr(format!("{}/{}", back.get_date(), back.get_month() + 1))
}

/// أعلى المحور رقم مرتّب، بالجيجا أو أجزاءها
fn ceiling(max: u64) -> u64 {
    let unit = if max < 1 << 30 { 1u64 << 20 } else { 1 << 30 };
    let v = (max as f64 / unit as f64).max(1.0);
    let ten = 10f64.powf(v.log10().floor());
    let nice = [1.0, 2.0, 4.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|t| *t >= v).unwrap_or(v);
    (nice * unit as f64) as u64
}

/// عمود لكل يوم: التنزيل تحت، والرفع فوقه
#[component]
fn Days(app: Shell, period: RwSignal<usize>) -> impl IntoView {
    let days = Memo::new(move |_| app.usage.with(|u| u.as_ref().map(|u| u.days(period.get()))).unwrap_or_default());
    let scale = Memo::new(move |_| ceiling(days.with(|d| d.iter().map(|a| a.total()).max().unwrap_or(0))));
    let hover = RwSignal::new(None::<usize>);
    Effect::new(move |_| {
        period.track();
        hover.set(None);
    });
    let line = |a: Amount| format!("{}: {}، {}: {}", T.down, size(a.down), T.up, size(a.up));
    let readout = move || {
        days.with(|d| match hover.get().and_then(|i| Some((i, *d.get(i)?))) {
            Some((i, a)) => format!("{}، {}", date(d.len() - 1 - i), line(a)),
            None => {
                let (i, most) = d.iter().copied().enumerate().max_by_key(|(_, a)| a.total()).unwrap_or_default();
                fill(T.net_most, &[&date(d.len().saturating_sub(i + 1)), &size(most.total())])
            }
        })
    };
    let moved = move |e: PointerEvent| {
        let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
        let n = days.with(Vec::len);
        hover.set(Some(((e.offset_x() as f64 / el.offset_width().max(1) as f64 * n as f64) as usize).min(n.saturating_sub(1))));
    };
    let step = move |by: isize| {
        let n = days.with_untracked(Vec::len) as isize;
        hover.update(|h| *h = Some(h.map_or(n - 1, |i| (i as isize + by).clamp(0, n - 1)) as usize));
    };
    view! {
        <figure class="card chart">
            <figcaption><b>{T.net_days}</b><span class="n" role="status">{readout}</span></figcaption>
            <div class="frame days" tabindex="0" role="group" aria-label=T.net_days_keys on:pointermove=moved on:pointerleave=move |_| hover.set(None)
                on:keydown=move |e: KeyboardEvent| match e.key().as_str() {
                    "ArrowRight" => { e.prevent_default(); step(1) }
                    "ArrowLeft" => { e.prevent_default(); step(-1) }
                    _ => {}
                }>
                <span class="n max">{move || size(scale.get())}</span>
                <div class="day-bars" dir="ltr">
                    {move || {
                        let part = |b: u64| format!("{:.2}%", b as f64 * 100.0 / scale.get().max(1) as f64);
                        days.get().into_iter().enumerate().map(|(i, a)| view! {
                            <div class:on=move || hover.get() == Some(i)>
                                <i class="c-battery" style:height=part(a.up)></i><i class="c-cpu" style:height=part(a.down)></i>
                            </div>
                        }).collect_view()
                    }}
                </div>
            </div>
            <div class="axis n" dir="ltr" aria-hidden="true"><span>{move || date(period.get() - 1)}</span><span>{T.net_today}</span></div>
            <ul class="legend"><li class="c-cpu"><i class="key"></i>{T.down}</li><li class="c-battery"><i class="key"></i>{T.up}</li></ul>
            <details class="log">
                <summary>{T.net_table}</summary>
                <div class="versus"><table>
                    <thead><tr><th scope="col">{T.net_day}</th><th scope="col">{T.down}</th><th scope="col">{T.up}</th></tr></thead>
                    <tbody>{move || days.get().into_iter().rev().enumerate().map(|(ago, a)| view! {
                        <tr><th scope="row" class="n">{date(ago)}</th><td class="n">{size(a.down)}</td><td class="n">{size(a.up)}</td></tr>
                    }).collect_view()}</tbody>
                </table></div>
            </details>
        </figure>
    }
}

/// اسم، مجموع، وشريط من أكبر واحد. التنزيل والرفع تحته
fn row(name: String, icon: Option<&'static str>, note: String, a: Amount, most: u64) -> impl IntoView {
    let wide = format!("{:.1}%", a.total() as f64 * 100.0 / most.max(1) as f64);
    view! {
        <li>
            <div class="head"><span>{icon.map(|path| view! { <Icon path/> })}{name}</span><b class="n">{size(a.total())}</b></div>
            <i class="share c-cpu" style:width=wide></i>
            <small class="soft n">{format!("{}: {}، {}: {}", T.down, size(a.down), T.up, size(a.up))}{(!note.is_empty()).then(|| format!("، {note}"))}</small>
        </li>
    }
}

fn program(name: &str) -> String {
    match name {
        "" => T.net_unknown.into(),
        "System" => T.net_system.into(),
        n => ltr(n),
    }
}

#[component]
fn Programs(app: Shell, period: RwSignal<usize>) -> impl IntoView {
    #[derive(Serialize)]
    struct Period {
        days: usize,
    }
    let list = RwSignal::new(None::<(usize, Result<Vec<App>, String>)>);
    Effect::new(move |_| {
        // مع كل قراءة جديدة للاستهلاك، ومع كل مدة
        app.usage.track();
        let days = period.get();
        spawn_local(async move {
            let found = ask::<Vec<App>>("net_apps", Period { days }).await;
            // المدة تغيّرت وإحنا بنستنّى
            if period.try_get_untracked() == Some(days) {
                list.try_set(Some((days, found)));
            }
        });
    });
    view! {
        <section class="card usage">
            <h2>{T.net_programs}</h2>
            {move || match list.get().filter(|l| l.0 == period.get()) {
                None => view! { <p class="soft" role="status">{T.net_wait}</p> }.into_any(),
                Some((_, Err(_))) => view! { <p class="note bad" role="alert"><Icon path=icons::WARN/><span>{T.net_failed}</span></p> }.into_any(),
                Some((_, Ok(all))) if all.is_empty() => view! { <p class="soft">{T.net_nothing}</p> }.into_any(),
                Some((_, Ok(all))) => {
                    let (first, rest) = top(&all, SHOWN);
                    let most = first.first().map_or(1, |a| a.amount.total());
                    view! {
                        <ol>
                            {first.iter().map(|a| row(program(&a.name), None, String::new(), a.amount, most)).collect_view()}
                            {rest.map(|(n, a)| row(fill(T.net_rest, &[&count(n as u64, &T.programs)]), None, String::new(), a, most))}
                        </ol>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Networks(app: Shell, period: RwSignal<usize>) -> impl IntoView {
    let rows = move || {
        let mut all: Vec<_> = app.usage.with(|u| {
            let nets = u.iter().flat_map(|u| &u.networks);
            nets.map(|n| (n.name.clone(), n.kind, n.connected, n.used(period.get()))).filter(|n| n.2 || n.3.total() > 0).collect()
        });
        all.sort_by_key(|n| std::cmp::Reverse(n.3.total()));
        let most = all.first().map_or(1, |n| n.3.total());
        all.into_iter().map(|(name, kind, on, a)| {
            let icon = match kind { Kind::Wifi => icons::WIFI, Kind::Mobile => icons::MOBILE, Kind::Cable => icons::LAN };
            row(ltr(name), Some(icon), if on { T.connected.into() } else { String::new() }, a, most)
        }).collect_view()
    };
    view! { <section class="card usage"><h2>{T.net_networks}</h2><ol>{rows}</ol><p class="soft small">{T.net_source}</p></section> }
}

/// كم انصرف من الباقة وكم باقي، وإعداداتها
#[component]
fn Package(app: Shell) -> impl IntoView {
    let editing = RwSignal::new(false);
    let cycle = Memo::new(move |_| app.usage.with(|u| u.as_ref()?.cycle()));
    let shown = Memo::new(move |_| app.usage.with(Option::is_some));
    let (gb, day, network) = (RwSignal::new(String::new()), RwSignal::new("1".to_string()), RwSignal::new(String::new()));
    let wrong = RwSignal::new(None::<String>);
    let bad = move || wrong.set(Some(T.net_wrong.into()));
    let edit = move |_| {
        app.usage.with_untracked(|u| if let Some(l) = u.as_ref().and_then(|u| u.limit.as_ref()) {
            gb.set(l.gb.to_string());
            day.set(l.day.to_string());
            network.set(l.network.clone().unwrap_or_default());
        });
        wrong.set(None);
        editing.set(true);
    };
    #[derive(Serialize)]
    struct Set {
        limit: Option<Limit>,
    }
    let send = move |limit: Option<Limit>| spawn_local(async move {
        match ask::<()>("net_limit", Set { limit }).await {
            Ok(()) => {
                let _ = load(app).await;
                editing.try_set(false);
            }
            Err(e) => {
                wrong.try_set(Some(fill(T.net_unsaved, &[&ltr(e)])));
            }
        }
    });
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let number = |s: String| latin(&s).parse::<f64>().ok();
        let limit = number(gb.get_untracked()).zip(number(day.get_untracked())).map(|(gb, day)| Limit {
            gb,
            day: day as u32,
            network: Some(network.get_untracked()).filter(|n| !n.is_empty()),
        });
        match limit.filter(Limit::valid) {
            Some(l) => send(Some(l)),
            None => bad(),
        }
    };
    let names = move || app.usage.with(|u| u.iter().flat_map(|u| &u.networks).map(|n| n.name.clone()).collect::<Vec<_>>());
    view! {
        <Show when=move || shown.get()>
            <section class="card scan-card" aria-label=T.net_package>
                <div class="head">
                    <h2>{T.net_package}</h2>
                    <Show when=move || !editing.get()>
                        <button class="ghost" id="package" on:click=edit>{move || if cycle.get().is_some() { T.net_edit } else { T.net_set }}</button>
                    </Show>
                </div>
                {move || match cycle.get().filter(|_| !editing.get()) {
                    Some(c) => {
                        let (tone, word) = state(c);
                        view! {
                            <div class="bar"><progress max="100" class=tone.class() prop:value=c.pct().min(100.0) aria-label=T.net_package></progress><b class="n">{ltr(format!("{:.0}%", c.pct()))}</b></div>
                            <p class=format!("note {}", tone.class()) role="status"><Icon path=tone.icon()/><span>{word}</span></p>
                            <dl class="facts">
                                <div><dt>{T.watt_used}</dt><dd class="n">{fill(T.net_of, &[&size(c.used), &size(c.size)])}</dd></div>
                                <div><dt>{T.net_left}</dt><dd class="n">{size(c.left())}</dd></div>
                                <div><dt>{T.net_renews}</dt><dd class="n">{count(c.days_left.into(), &T.days)}</dd></div>
                                <div><dt>{T.net_per_day}</dt><dd class="n">{size(c.per_day())}</dd></div>
                            </dl>
                            <p class="soft small">{T.net_only_here}</p>
                        }.into_any()
                    }
                    None if !editing.get() => view! { <p class="soft">{T.net_package_why}</p> }.into_any(),
                    None => view! {
                        <form class="form" novalidate on:submit=save>
                            <label class="field"><span>{T.net_gb}</span><input type="text" inputmode="decimal" id="package-gb" autocomplete="off" prop:value=move || gb.get() on:input=move |e| { gb.set(event_target_value(&e)); wrong.set(None) }/></label>
                            <label class="field"><span>{T.net_day_of}</span><input type="text" inputmode="numeric" autocomplete="off" prop:value=move || day.get() on:input=move |e| { day.set(event_target_value(&e)); wrong.set(None) }/></label>
                            <label class="field"><span>{T.net_which}</span>
                                <select prop:value=move || network.get() on:change=move |e| network.set(event_target_value(&e))>
                                    <option value="">{T.net_every}</option>
                                    {names().into_iter().map(|n| view! { <option value=n.clone()>{n.clone()}</option> }).collect_view()}
                                </select></label>
                            <button class="main" id="package-save" type="submit">{T.keep}</button>
                            <button class="ghost" type="button" on:click=move |_| editing.set(false)>{T.stay}</button>
                            <Show when=move || cycle.get().is_some()><button class="ghost" type="button" on:click=move |_| send(None)>{T.net_remove}</button></Show>
                        </form>
                        {move || wrong.get().map(|w| view! { <p class="note bad" role="alert"><Icon path=icons::WARN/><span>{w}</span></p> })}
                    }.into_any(),
                }}
            </section>
        </Show>
    }
}

/// أرقام عربية وفاصلة، من كيبورد عربي
fn latin(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
            ',' | '٫' => '.',
            c => c,
        })
        .collect()
}

pub fn is_float_window() -> bool {
    window().location().search().is_ok_and(|s| s == "?float")
}

/// النافذة العايمة: سطرين، بتنسحب من أي مكان، وزر التسكير بيبيّن مع الماوس أو الكيبورد
#[component]
pub fn Float() -> impl IntoView {
    let speed = RwSignal::new(None::<(f64, f64)>);
    spawn_local(async move {
        loop {
            speed.set(ask::<Option<(f64, f64)>>("net_speed", Nothing {}).await.ok().flatten());
            TimeoutFuture::new(1000).await;
        }
    });
    let run = |cmd: &'static str| spawn_local(async move {
        let _ = ask::<()>(cmd, Nothing {}).await;
    });
    let show = move |f: fn((f64, f64)) -> f64| move || speed.get().map_or_else(|| "…".to_string(), |s| Unit::Rate.show(f(s)));
    view! {
        <div class="float" on:mousedown=move |e: MouseEvent| match (e.button(), e.detail()) {
            // السحب بيبلع الكبسة الثانية، فبنعرفها من عدّاد الكبسات
            (0, 2) => run("net_show"),
            (0, _) => run("net_drag"),
            _ => {}
        } title=T.net_float_how>
            <p class="c-cpu"><Icon path=icons::DOWN/><span class="n" aria-label=T.down>{show(|s| s.0)}</span></p>
            <p class="c-battery"><Icon path=icons::UP/><span class="n" aria-label=T.up>{show(|s| s.1)}</span></p>
            <button aria-label=T.net_float_off on:mousedown=move |e: MouseEvent| e.stop_propagation() on:click=move |_| float(false)>"×"</button>
        </div>
    }
}
