//! تبويب «كم واط»: قديش الجهاز بيسحب كهربا وقديش بيكلّف. القياس كله عند البرنامج، وهون العرض بس.
use crate::cards::Tone;
use crate::icons::{self, Icon};
use crate::plot::Unit;
use crate::text::{fill, ltr, T};
use crate::{ask, Nothing};
use gloo_timers::future::TimeoutFuture;
use leptos::ev::{KeyboardEvent, PointerEvent};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wasm_bindgen::JsCast;

macro_rules! view_of {
    ($($name:ident { $($field:ident: $kind:ty),* $(,)? })*) => {$(
        #[derive(Clone, Debug, Default, PartialEq, Deserialize)]
        #[serde(default)]
        struct $name { $($field: $kind),* }
    )*};
}

// اللي بنحتاجه من لقطة المحرّك (`Meter::snapshot`)
view_of! {
    Reading {
        mode: String, total_w: f64, cpu_w: f64, gpu_w: f64, other_w: f64, charge_w: f64, loss_w: f64, updated: f64,
        cpu_util: Option<f64>, cpu_source: Option<String>, gpu_util: Option<f64>, gpu_temp: Option<f64>,
        gpu_sleep: Option<bool>, gpu_vendor: Option<String>, battery_pct: Option<f64>, brightness: Option<f64>,
    }
    Span { wh: f64, avg_w: f64, peak: f64 }
    Hour { hour: String, wh: f64, sec: f64 }
    Cycle { progress_wh: f64, target_wh: f64, kilos: u32, acked: u32 }
    Session { start: f64, wh: f64, peak: f64, bat_sec: f64 }
    Config { price_per_kwh: f64, currency: String, alert_kwh: f64, charger_watts: f64 }
    Calibration { offset_w: f64, learned_other_w: Option<f64> }
    Accuracy { level: String, note: String, learn_n: u32, measured_pct: Option<f64> }
    Watt {
        now: Reading, current_hour_key: String, today: Span, month: Span, daily: Vec<f64>, rows: Vec<Hour>, total_wh: f64,
        cycle: Cycle, session: Session, cfg: Config, calibration: Calibration, accuracy: Accuracy, trouble: Option<String>,
    }
    Point { t: f64, w: f64, max: f64, cpu: Option<f64>, gpu: Option<f64> }
}

fn watts(v: f64) -> String {
    Unit::Watts.show(v)
}

fn energy(wh: f64) -> String {
    ltr(match unsigned(wh) {
        w if w < 100.0 => format!("{w:.1} Wh"),
        w if w < 1000.0 => format!("{w:.0} Wh"),
        w => format!("{:.2} kWh", w / 1000.0),
    })
}

/// مجموع قائمة فاضية بـ Rust هو -0، وما بدنا «-0.0» بالشاشة
fn unsigned(v: f64) -> f64 {
    v + 0.0
}

/// خانات أكثر لما المبلغ صغير، عشان ما يطلع صفر
fn amount(v: f64) -> String {
    match unsigned(v) {
        v if v >= 100.0 => format!("{v:.1}"),
        v if v >= 1.0 => format!("{v:.2}"),
        v if v >= 0.001 || v == 0.0 => format!("{v:.3}"),
        _ => "<0.001".into(),
    }
}

impl Config {
    fn money(&self, wh: f64) -> String {
        format!("{} {}", ltr(amount(wh / 1000.0 * self.price_per_kwh)), self.currency)
    }
}

fn lasting(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "–".into();
    }
    let (m, h, d) = (secs as u64 / 60, secs as u64 / 3600, secs as u64 / 86400);
    let two = |big: u64, a, small: u64, b| fill(T.watt_and, &[&fill(a, &[&big.to_string()]), &fill(b, &[&small.to_string()])]);
    match (d, h, m) {
        (0, 0, 0) => fill(T.watt_secs, &[&(secs as u64).to_string()]),
        (0, 0, m) => fill(T.watt_mins, &[&m.to_string()]),
        (0, h, m) => two(h, T.watt_hours, m % 60, T.watt_mins),
        (d, h, _) => two(d, T.watt_days, h % 24, T.watt_hours),
    }
}

fn clock_now() -> f64 {
    js_sys::Date::now() / 1000.0
}

#[component]
pub fn WattPage() -> impl IntoView {
    let state = RwSignal::new(None::<Watt>);
    let failed = RwSignal::new(None::<String>);
    let alive = StoredValue::new(true);
    spawn_local(async move {
        if let Err(e) = ask::<()>("watt_open", Nothing {}).await {
            failed.try_set(Some(e));
            return;
        }
        while alive.try_get_value().is_some() {
            if !document().hidden() {
                if let Ok(w) = ask::<Watt>("watt_state", Nothing {}).await {
                    state.try_set(Some(w));
                }
            }
            TimeoutFuture::new(1000).await;
        }
    });
    let some = move |f: fn(&Watt) -> String| move || state.with(|s| s.as_ref().map(f).unwrap_or_default());
    view! {
        <div class="part watt c-cpu">
            <header class="head">
                <div><h1>{T.watt_title}</h1><p class="soft">{T.watt_sub}</p></div>
            </header>
            {move || failed.get().map(|e| view! { <p class="note bad" role="alert"><Icon path=icons::WARN/><span>{fill(T.watt_failed, &[&ltr(e)])}</span></p> })}
            {move || state.with(|s| s.as_ref().and_then(|s| s.trouble.clone())).map(|e| view! {
                <p class="note warn" role="alert"><Icon path=icons::WARN/><span>{fill(T.watt_unsaved, &[&ltr(e)])}</span></p>
            })}
            <Status state/>
            <Hero state/>
            <div class="tiles">
                <Tile title=T.watt_today state cost=|w| w.today.wh
                    sub=|w| format!("{}، {}", energy(w.today.wh), fill(T.watt_avg, &[&watts(w.today.avg_w)]))
                    bars=|w| (by_hour(w), hour_of(w))/>
                <Tile title=T.watt_hour state cost=|w| this_hour(w).wh
                    sub=|w| {
                        let h = this_hour(w);
                        if h.sec < 60.0 { return T.watt_soon.into() }
                        fill(T.watt_full_hour, &[&w.cfg.money(h.wh / h.sec * 3600.0)])
                    }
                    bars=|_| (vec![], 0)/>
                <Tile title=T.watt_month state cost=|w| w.month.wh
                    sub=|w| format!("{}، {}", energy(w.month.wh), fill(T.watt_peak, &[&watts(w.month.peak)]))
                    bars=|w| (w.daily.clone(), w.daily.len().saturating_sub(1))/>
            </div>
            <Kilo state/>
            <History/>
            <div class="tables">
                <section class="card">
                    <h2>{T.watt_accuracy}</h2>
                    <p>{some(|w| {
                        let level = match w.accuracy.level.as_str() {
                            "excellent" => T.watt_excellent,
                            "high" => T.watt_high,
                            "good" => T.watt_good,
                            _ => T.watt_approx,
                        };
                        let measured = w.accuracy.measured_pct.map(|p| fill(T.watt_measured, &[&format!("{p:.0}%")])).unwrap_or_default();
                        format!("{level}. {measured} {}.", w.accuracy.note)
                    })}</p>
                </section>
                <section class="card">
                    <h2>{T.watt_details}</h2>
                    <dl>{move || state.get().map(|w| details(&w).into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd class="n">{v}</dd></div> }).collect_view())}</dl>
                </section>
            </div>
            <Settings state/>
            <p class="soft small">{T.watt_credit}</p>
        </div>
    }
}

fn hour_of(w: &Watt) -> usize {
    w.current_hour_key.get(11..13).and_then(|h| h.parse().ok()).unwrap_or(0)
}

fn by_hour(w: &Watt) -> Vec<f64> {
    let all: BTreeMap<usize, f64> = w.rows.iter().filter_map(|r| Some((r.hour.get(11..13)?.parse().ok()?, r.wh))).collect();
    (0..24).map(|h| all.get(&h).copied().unwrap_or(0.0)).collect()
}

fn this_hour(w: &Watt) -> Hour {
    w.rows.iter().find(|r| r.hour == w.current_hour_key).cloned().unwrap_or_default()
}

fn details(w: &Watt) -> Vec<(&'static str, String)> {
    let plugged = w.now.mode == "plugged";
    [
        Some((T.watt_loss, if plugged { watts(w.now.loss_w) } else { "–".into() })),
        w.now.gpu_temp.filter(|_| w.now.gpu_sleep != Some(true)).map(|t| (T.watt_gpu_temp, ltr(format!("{t:.0} °C")))),
        Some((T.watt_since, lasting(clock_now() - w.session.start))),
        Some((T.watt_since_used, format!("{}، {}", energy(w.session.wh), w.cfg.money(w.session.wh)))),
        Some((T.watt_since_peak, watts(w.session.peak))),
        Some((T.watt_on_battery, lasting(w.session.bat_sec))),
        Some((T.watt_total, format!("{}، {}", energy(w.total_wh), w.cfg.money(w.total_wh)))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

type State = RwSignal<Option<Watt>>;

#[component]
fn Status(state: State) -> impl IntoView {
    let shown = Memo::new(move |_| {
        state.with(|s| match s {
            None => (Tone::Quiet, icons::INFO, T.watt_wait, T.watt_wait_why),
            Some(w) if w.now.mode == "start" => (Tone::Quiet, icons::INFO, T.watt_wait, T.watt_wait_why),
            Some(w) if clock_now() - w.now.updated > 15.0 => (Tone::Warn, icons::WARN, T.watt_stuck, T.watt_stuck_why),
            Some(w) if w.now.mode == "battery" => (Tone::Quiet, icons::BATTERY, T.watt_battery, T.watt_battery_why),
            Some(w) => (Tone::Good, icons::PLUG, T.watt_plugged, if w.now.charge_w > 0.5 { T.watt_charging_why } else { T.watt_plugged_why }),
        })
    });
    let reached = Memo::new(move |_| {
        state.with(|s| s.as_ref().filter(|w| w.cycle.kilos > w.cycle.acked).map(|w| {
            fill(T.watt_reached, &[&ltr(format!("{} kWh", w.cfg.alert_kwh)), &w.cfg.money(w.cycle.target_wh)])
        }))
    });
    view! {
        <section class="card exam" role="status">
            {move || {
                let (tone, icon, title, why) = shown.get();
                view! { <div class=format!("say {}", tone.class())><b class="ask-title"><Icon path=icon/>{title}</b><p class="soft">{why}</p></div> }
            }}
        </section>
        {move || reached.get().map(|text| view! {
            <section class="card ask">
                <p class="note warn"><Icon path=icons::WARN/><span>{text}</span></p>
                <button class="ghost" on:click=move |_| kilo(false)>{T.watt_ok}</button>
            </section>
        })}
    }
}

fn kilo(reset: bool) {
    #[derive(Serialize)]
    struct Kilo {
        reset: bool,
    }
    spawn_local(async move {
        let _ = ask::<()>("watt_kilo", Kilo { reset }).await;
    });
}

const RADIUS: f64 = 122.0;

/// القوس والرقم، وجنبه وين بتروح الكهربا
#[component]
fn Hero(state: State) -> impl IntoView {
    let now = Memo::new(move |_| state.with(|s| s.as_ref().map(|w| w.now.clone())).unwrap_or_default());
    let top = Memo::new(move |_| [100.0, 300.0, 600.0].into_iter().find(|t| now.get().total_w <= *t).unwrap_or(1200.0));
    let round = 2.0 * std::f64::consts::PI * RADIUS;
    let arc = round * 0.75;
    let cost = move || {
        state.with(|s| match s {
            Some(w) if w.now.mode == "plugged" => fill(T.watt_per_hour, &[&w.cfg.money(w.now.total_w)]),
            Some(w) if w.now.mode == "battery" => T.watt_free.into(),
            _ => String::new(),
        })
    };
    let rows = move || {
        let n = now.get();
        let busy = |v: Option<f64>| v.map(|v| fill(T.watt_busy, &[&format!("{v:.0}%")])).unwrap_or_default();
        let gpu = match (&n.gpu_vendor, n.gpu_sleep) {
            (None, _) => T.watt_no_gpu.to_string(),
            (_, Some(true)) => T.asleep.to_string(),
            _ => busy(n.gpu_util),
        };
        let cpu = if n.cpu_source.as_deref() == Some("model") { format!("{}، {}", busy(n.cpu_util), T.watt_guess) } else { busy(n.cpu_util) };
        [
            ("c-cpu", icons::CPU, T.cpu, cpu, n.cpu_w),
            ("c-battery", icons::GPU, T.gpu, gpu, n.gpu_w),
            ("c-ram", icons::SCREEN, T.watt_rest, n.brightness.map(|b| fill(T.watt_bright, &[&format!("{b:.0}%")])).unwrap_or_default(), n.other_w),
            ("c-disk", icons::BATTERY, T.watt_charge, n.battery_pct.map_or_else(|| T.missing.to_string(), |p| ltr(format!("{p:.0}%"))), n.charge_w),
        ]
    };
    view! {
        <section class="card hero" class:dim=move || now.get().mode == "battery">
            <div class="dial" role="img" aria-label=move || fill(T.watt_now, &[&watts(now.get().total_w)])>
                <svg viewBox="0 0 300 262" aria-hidden="true">
                    <circle class="track" cx="150" cy="146" r=RADIUS transform="rotate(135 150 146)" stroke-dasharray=format!("{arc} {round}")/>
                    <circle class="value" cx="150" cy="146" r=RADIUS transform="rotate(135 150 146)"
                        style:stroke-dasharray=move || format!("{} {round}", (now.get().total_w / top.get()).clamp(0.0, 1.0) * arc)
                        class:off=move || { now.get().total_w <= 0.5 }/>
                    <text x="64" y="258">"0"</text><text x="236" y="258">{move || format!("{:.0}", top.get())}</text>
                </svg>
                <div class="dial-in">
                    <strong class="n">{move || { let n = now.get(); if n.mode.is_empty() || n.mode == "start" { "–".into() } else { format!("{:.0}", n.total_w) } }}</strong>
                    <span>{T.watt_unit}</span>
                </div>
                <p class="soft n">{cost}</p>
            </div>
            <div class="split">
                <h2>{T.watt_where}</h2>
                <div class="stack" aria-hidden="true">
                    {move || rows().into_iter().filter(|r| r.4 > 0.05).map(|r| view! { <i class=r.0 style:flex-grow=format!("{:.2}", r.4)></i> }).collect_view()}
                </div>
                <ul>
                    {move || rows().into_iter().map(|(color, icon, name, note, w)| view! {
                        <li class=color><i class="dot"></i><Icon path=icon/><span>{name}<small class="soft n">{note}</small></span><b class="n">{watts(w)}</b></li>
                    }).collect_view()}
                </ul>
            </div>
        </section>
    }
}

/// مبلغ كبير، تحته شرح، وأعمدة صغيرة
#[component]
fn Tile(title: &'static str, state: State, cost: fn(&Watt) -> f64, sub: fn(&Watt) -> String, bars: fn(&Watt) -> (Vec<f64>, usize)) -> impl IntoView {
    let text = Memo::new(move |_| state.with(|s| s.as_ref().map(|w| (w.cfg.money(cost(w)), sub(w)))));
    let columns = Memo::new(move |_| state.with(|s| s.as_ref().map(bars)).unwrap_or_default());
    view! {
        <section class="card">
            <h2>{title}</h2>
            <strong class="n">{move || text.get().map_or_else(|| "–".to_string(), |t| t.0)}</strong>
            <p class="soft n">{move || text.get().map(|t| t.1)}</p>
            {move || {
                let (all, now) = columns.get();
                let top = all.iter().copied().fold(1e-9, f64::max);
                (!all.is_empty()).then(|| view! {
                    <div class="columns" dir="ltr" aria-hidden="true">
                        {all.iter().enumerate().map(|(i, v)| view! { <i class:now=i == now style:height=format!("{:.0}%", (v / top * 100.0).max(5.0)) class:none=*v <= 0.0></i> }).collect_view()}
                    </div>
                })
            }}
        </section>
    }
}

#[component]
fn Kilo(state: State) -> impl IntoView {
    let sure = RwSignal::new(false);
    let shown = Memo::new(move |_| {
        state.with(|s| {
            let w = s.as_ref()?;
            let (used, target) = (w.cycle.progress_wh.max(0.0), w.cycle.target_wh.max(1.0));
            let left = (target - used).max(0.0);
            let eta = if w.now.mode != "plugged" || w.now.total_w < 1.0 { "–".into() } else { lasting(left / w.now.total_w * 3600.0) };
            Some((
                (used / target * 100.0).min(100.0),
                [
                    (T.watt_used, format!("{}، {}", energy(used), w.cfg.money(used))),
                    (T.watt_left, format!("{}، {}", energy(left), w.cfg.money(left))),
                    (T.watt_eta, eta),
                ],
                ltr(format!("{} kWh", w.cfg.alert_kwh)),
            ))
        })
    });
    let reset = move |_| {
        // أول كبسة بتسأل، والثانية بتنفّذ
        if sure.get_untracked() {
            sure.set(false);
            return kilo(true);
        }
        sure.set(true);
        spawn_local(async move {
            TimeoutFuture::new(4000).await;
            sure.try_set(false);
        });
    };
    view! {
        <section class="card">
            <div class="head">
                <h2>{T.watt_kilo}" "<span class="soft n">{move || shown.get().map(|s| s.2)}</span></h2>
                <button class="ghost" on:click=reset>{move || if sure.get() { T.watt_sure } else { T.watt_reset }}</button>
            </div>
            <div class="bar">
                <progress max="100" prop:value=move || shown.get().map_or(0.0, |s| s.0) aria-label=T.watt_kilo></progress>
                <b class="n">{move || shown.get().map(|s| ltr(format!("{:.0}%", s.0)))}</b>
            </div>
            <dl class="facts">{move || shown.get().map(|s| s.1.map(|(k, v)| view! { <div><dt>{k}</dt><dd class="n">{v}</dd></div> }).collect_view())}</dl>
        </section>
    }
}

const RANGES: [(&str, f64); 6] =
    [(T.watt_5m, 300.0), (T.watt_1h, 3600.0), (T.watt_6h, 21600.0), (T.watt_24h, 86400.0), (T.watt_7d, 604_800.0), (T.watt_30d, 2_592_000.0)];

/// ساعة المكان، ومعها التاريخ للمدد الطويلة
fn stamp(t: f64, long: bool) -> String {
    let d = js_sys::Date::new(&(t * 1000.0).into());
    let hour = format!("{:02}:{:02}", d.get_hours(), d.get_minutes());
    ltr(if long { format!("{}/{} {hour}", d.get_date(), d.get_month() + 1) } else { hour })
}

/// أعلى المحور رقم مرتّب
fn ceiling(max: f64) -> f64 {
    let step = [5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0].into_iter().find(|s| max / s <= 4.0).unwrap_or(500.0);
    (max / step).ceil().max(1.0) * step
}

/// السحب مع الوقت. الفراغ بالخط: على البطارية أو البرنامج مسكّر
#[component]
fn History() -> impl IntoView {
    let range = RwSignal::new(3600.0);
    let points = RwSignal::new((Vec::<Point>::new(), 0.0));
    let hover = RwSignal::new(None::<usize>);
    #[derive(Serialize)]
    struct Series {
        seconds: f64,
    }
    let load = move || async move {
        let seconds = range.try_get_untracked().unwrap_or(3600.0);
        if let Ok(p) = ask::<Vec<Point>>("watt_series", Series { seconds }).await {
            // المدة تغيّرت وإحنا بنستنّى: هالجواب للمدة القديمة
            if range.try_get_untracked() == Some(seconds) {
                points.try_set((p, clock_now()));
            }
        }
    };
    Effect::new(move |_| {
        range.track();
        hover.set(None);
        spawn_local(load());
    });
    spawn_local(async move {
        while range.try_get_untracked().is_some() {
            TimeoutFuture::new(if range.try_get_untracked().unwrap_or_default() > 21600.0 { 30000 } else { 3000 }).await;
            if !document().hidden() {
                load().await;
            }
        }
    });
    let place = move |t: f64| points.with(|p| ((t - (p.1 - range.get())) / range.get()).clamp(0.0, 1.0));
    let top = Memo::new(move |_| points.with(|p| ceiling(p.0.iter().map(|p| p.w.max(p.max)).fold(10.0, f64::max))));
    let path = move |get: fn(&Point) -> Option<f64>| {
        points.with(|(all, _)| {
            let gap = (2.5 * range.get() / 240.0).max(10.0);
            let (mut d, mut last) = (String::new(), f64::NEG_INFINITY);
            for p in all {
                let Some(v) = get(p) else { continue };
                d += &format!("{}{:.1} {:.1}", if p.t - last > gap { "M" } else { "L" }, place(p.t) * 1000.0, 98.0 - (v / top.get()).min(1.0) * 96.0);
                last = p.t;
            }
            d
        })
    };
    let long = move || range.get() > 21600.0;
    let step = move |by: isize| {
        let n = points.with_untracked(|p| p.0.len());
        if n > 0 {
            hover.update(|h| *h = Some(h.map_or(n - 1, |i| (i as isize + by).clamp(0, n as isize - 1) as usize)));
        }
    };
    let moved = move |e: PointerEvent| {
        let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
        let at = e.offset_x() as f64 / el.offset_width().max(1) as f64;
        hover.set(points.with(|p| {
            let near = |p: &Point| (place(p.t) - at).abs();
            (0..p.0.len()).min_by(|a, b| near(&p.0[*a]).total_cmp(&near(&p.0[*b])))
        }));
    };
    let readout = move || {
        points.with(|(all, _)| match hover.get().and_then(|i| all.get(i)) {
            Some(p) => {
                let parts = p.cpu.zip(p.gpu).map(|(c, g)| format!("، {} {}، {} {}", T.cpu, watts(c), T.gpu, watts(g))).unwrap_or_default();
                format!("{}: {}{parts}", stamp(p.t, long()), watts(p.w))
            }
            None if all.is_empty() => T.watt_empty.into(),
            None => {
                let mean = all.iter().map(|p| p.w).sum::<f64>() / all.len() as f64;
                fill(T.watt_mean_high, &[&watts(mean), &watts(all.iter().map(|p| p.max).fold(0.0, f64::max))])
            }
        })
    };
    view! {
        <figure class="card chart">
            <figcaption>
                <b>{T.watt_history}</b>
                <span class="n" role="status">{readout}</span>
            </figcaption>
            <fieldset class="times">
                <legend>{T.watt_range}</legend>
                {RANGES.map(|(name, secs)| view! {
                    <label><input type="radio" name="range" prop:checked=move || range.get() == secs on:change=move |_| range.set(secs)/><span>{name}</span></label>
                }).into_iter().collect_view()}
            </fieldset>
            <div class="frame" tabindex="0" role="group" aria-label=T.watt_chart_keys on:pointermove=moved on:pointerleave=move |_| hover.set(None)
                on:keydown=move |e: KeyboardEvent| match e.key().as_str() {
                    "ArrowRight" => { e.prevent_default(); step(1) }
                    "ArrowLeft" => { e.prevent_default(); step(-1) }
                    _ => {}
                }>
                <span class="n max">{move || watts(top.get()).replace(".0", "")}</span>
                <svg class="plot" viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
                    <path class="line c-battery" d=move || path(|p| p.gpu)/>
                    <path class="line c-cpu" d=move || path(|p| p.cpu)/>
                    <path class="line whole" d=move || path(|p| Some(p.w))/>
                </svg>
                {move || hover.get().and_then(|i| points.with(|p| p.0.get(i).map(|p| place(p.t)))).map(|x| view! { <i class="cross" style:left=format!("{:.2}%", x * 100.0)></i> })}
            </div>
            <div class="axis n" dir="ltr" aria-hidden="true">
                {move || { let end = points.with(|p| p.1); [1.0, 0.5, 0.0].map(|k| view! { <span>{stamp(end - range.get() * k, long())}</span> }).into_iter().collect_view() }}
            </div>
            <ul class="legend">
                <li class="whole"><i class="dot"></i>{T.watt_all}</li>
                <Show when=move || !long()><li class="c-cpu"><i class="dot"></i>{T.cpu}</li><li class="c-battery"><i class="dot"></i>{T.gpu}</li></Show>
            </ul>
        </figure>
    }
}

/// خانة، شرحها، وغلطها تحتها
#[component]
fn Field(name: &'static str, label: &'static str, hint: &'static str, value: RwSignal<String>, wrong: RwSignal<Option<(String, String)>>) -> impl IntoView {
    let error = Memo::new(move |_| wrong.get().filter(|w| w.0 == name).map(|w| w.1));
    let about = format!("about-{name}");
    view! {
        <label class="field">
            <span>{label}</span>
            <input type="text" id=format!("watt-{name}") autocomplete="off" aria-describedby=about.clone() aria-invalid=move || error.get().is_some().to_string()
                prop:value=move || value.get() on:input=move |e| { value.set(event_target_value(&e)); wrong.set(None) }/>
            <small id=about class=move || if error.get().is_some() { "bad" } else { "soft" }>{move || error.get().unwrap_or_else(|| hint.into())}</small>
        </label>
    }
}

/// اسمه بالمحرّك، عنوانه، شرحه، وقيمته هلق
type Setting = (&'static str, &'static str, &'static str, fn(&Config) -> String);

#[component]
fn Settings(state: State) -> impl IntoView {
    let fields: [Setting; 4] = [
        ("price_per_kwh", T.watt_price, T.watt_price_why, |c| c.price_per_kwh.to_string()),
        ("currency", T.watt_currency, T.watt_currency_why, |c| c.currency.clone()),
        ("alert_kwh", T.watt_goal, T.watt_goal_why, |c| c.alert_kwh.to_string()),
        ("charger_watts", T.watt_charger, T.watt_charger_why, |c| c.charger_watts.to_string()),
    ];
    let values = fields.map(|_| RwSignal::new(String::new()));
    let (wrong, said) = (RwSignal::new(None), RwSignal::new(None::<(Tone, String)>));
    let filled = StoredValue::new(false);
    Effect::new(move |_| {
        // ما بنكتب فوق إشي المستخدم عم يعدّله
        state.with(|s| if let Some(w) = s.as_ref().filter(|_| !filled.get_value()) {
            fields.iter().zip(values).for_each(|(f, v)| v.set((f.3)(&w.cfg)));
            filled.set_value(true);
        })
    });
    #[derive(Serialize)]
    struct Changes {
        changes: BTreeMap<&'static str, String>,
    }
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let changes = fields.iter().zip(values).map(|(f, v)| (f.0, v.get_untracked())).collect();
        spawn_local(async move {
            match ask::<()>("watt_settings", Changes { changes }).await {
                Ok(()) => said.set(Some((Tone::Good, T.watt_saved.into()))),
                Err(e) => match e.split_once('|') {
                    Some((field, text)) if !field.is_empty() => {
                        wrong.set(Some((field.into(), text.into())));
                        crate::focus(&format!("watt-{field}"));
                    }
                    other => said.set(Some((Tone::Bad, other.map_or(e.clone(), |o| o.1.into())))),
                },
            }
        });
    };
    let plug = RwSignal::new(String::new());
    #[derive(Serialize)]
    struct Plug {
        watts: Option<String>,
    }
    let calibrate = move |watts: Option<String>| spawn_local(async move {
        let clear = watts.is_none();
        said.set(Some(match ask::<String>("watt_calibrate", Plug { watts }).await {
            Ok(_) if clear => (Tone::Good, T.watt_uncalibrated.into()),
            Ok(text) => (Tone::Good, text),
            Err(e) => (Tone::Bad, e),
        }));
    });
    let learned = move || {
        state.with(|s| s.as_ref().map(|w| {
            let rest = w.calibration.learned_other_w.map_or_else(|| T.watt_learning.to_string(), watts);
            fill(T.watt_learned, &[&rest, &watts(w.calibration.offset_w)])
        }))
    };
    view! {
        <section class="card scan-card">
            <h2>{T.watt_settings}</h2>
            <form class="form" novalidate on:submit=save>
                {fields.into_iter().zip(values).map(|(f, value)| view! { <Field name=f.0 label=f.1 hint=f.2 value wrong/> }).collect_view()}
                <button class="main" type="submit">{T.keep}</button>
            </form>
            <h2>{T.watt_plug}</h2>
            <p class="soft">{T.watt_plug_why}</p>
            <form class="form" novalidate on:submit=move |e| { e.prevent_default(); calibrate(Some(plug.get_untracked())) }>
                <label class="field"><span>{T.watt_plug_read}</span>
                    <input type="text" inputmode="decimal" autocomplete="off" prop:value=move || plug.get() on:input=move |e| plug.set(event_target_value(&e))/></label>
                <button class="ghost" type="submit">{T.watt_calibrate}</button>
                <button class="ghost" type="button" on:click=move |_| calibrate(None)>{T.watt_uncalibrate}</button>
            </form>
            <p class="soft small n">{learned}</p>
            {move || said.get().map(|(tone, text)| view! { <p class=format!("note {}", tone.class()) role="status"><Icon path=tone.icon()/><span>{text}</span></p> })}
        </section>
    }
}
