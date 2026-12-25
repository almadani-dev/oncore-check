//! رسم آخر دقيقة: أحدث قراءة عاليمين، والفجوة بتضل فاضية.
use crate::text::{fill, ltr, T};
use leptos::prelude::*;

pub const POINTS: usize = 60;
const STEP: f64 = 10.0;
const WIDTH: f64 = (POINTS - 1) as f64 * STEP;

#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Percent,
    Watts,
    /// بايت بالثانية
    Rate,
}

impl Unit {
    pub fn show(self, v: f64) -> String {
        match self {
            Self::Percent => ltr(format!("{v:.0}%")),
            Self::Watts => fill(T.watts, &[&format!("{v:.1}")]),
            Self::Rate if v < 1e6 => ltr(format!("{:.0} KB/s", v / 1e3)),
            Self::Rate => ltr(format!("{:.1} MB/s", v / 1e6)),
        }
    }

    /// أعلى الرسم. النسبة دايماً 100 عشان ما تكبّر حركة صغيرة، والباقي حسب أعلى قراءة
    fn top(self, points: &[Option<f64>]) -> f64 {
        let (floor, max) = (if self == Self::Watts { 10.0 } else { 1e6 }, points.iter().flatten().copied().fold(0.0, f64::max));
        if self == Self::Percent {
            return 100.0;
        }
        let max = (max * 1.1).max(floor);
        let unit = 10f64.powf(max.log10().floor());
        [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * unit).find(|t| *t >= max).unwrap_or(max)
    }
}

/// المساحة والخط، كمسارات SVG على 590×100
fn paths(points: &[Option<f64>], top: f64) -> (String, String) {
    let (mut area, mut line) = (String::new(), String::new());
    let start = POINTS.saturating_sub(points.len());
    let mut i = 0;
    while i < points.len() {
        let run = points[i..].iter().take_while(|p| p.is_some()).count();
        if run > 1 {
            let at = |k: usize| (start + k) as f64 * STEP;
            let xy: Vec<String> = (i..i + run)
                .map(|k| format!("{:.0} {:.1}", at(k), 98.0 - (points[k].unwrap_or(0.0) / top).clamp(0.0, 1.0) * 96.0))
                .collect();
            line += &format!("M{}", xy.join("L"));
            area += &format!("M{:.0} 100L{}L{:.0} 100Z", at(i), xy.join("L"), at(i + run - 1));
        }
        i += run + 1;
    }
    (area, line)
}

#[component]
pub fn Spark(points: Signal<Vec<Option<f64>>>, unit: Unit) -> impl IntoView {
    let d = Memo::new(move |_| points.with(|p| paths(p, unit.top(p))));
    view! {
        <svg class="plot" viewBox=format!("0 0 {WIDTH} 100") preserveAspectRatio="none" aria-hidden="true">
            <path class="area" d=move || d.get().0/>
            <path class="line" d=move || d.get().1/>
        </svg>
    }
}

/// رسم كبير مع محور، وقيمة المكان اللي عليه الماوس، وأقل ومتوسط وأعلى قراءة
#[component]
pub fn Chart(label: &'static str, points: Signal<Vec<Option<f64>>>, unit: Unit) -> impl IntoView {
    let hover = RwSignal::new(None::<usize>);
    let top = move || points.with(|p| unit.show(unit.top(p)).replace(".0", ""));
    let place = move |e: leptos::ev::PointerEvent| {
        let Some(el) = e.current_target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlElement>(t).ok()) else { return };
        // محتوى الإطار ما بيمسك الماوس (style.css)، فالمكان محسوب من الإطار نفسه
        let part = e.offset_x() as f64 / el.offset_width().max(1) as f64;
        hover.set(Some((part.clamp(0.0, 1.0) * (POINTS - 1) as f64).round() as usize));
    };
    let readout = move || {
        let ago = POINTS - 1 - hover.get()?;
        let v = points.with(|p| p.len().checked_sub(ago + 1).and_then(|i| p[i]))?;
        Some(fill(T.seconds_ago, &[&ago.to_string(), &unit.show(v)]))
    };
    let summary = move || {
        points.with(|p| {
            let all: Vec<f64> = p.iter().flatten().copied().collect();
            if all.is_empty() {
                return T.reading.to_string();
            }
            let low = all.iter().copied().fold(f64::INFINITY, f64::min);
            let high = all.iter().copied().fold(0.0, f64::max);
            let mid = all.iter().sum::<f64>() / all.len() as f64;
            fill(T.low_mid_high, &[&unit.show(low), &unit.show(mid), &unit.show(high)])
        })
    };
    view! {
        <figure class="card chart">
            <figcaption>
                <b>{label}</b>
                <span class="n">{move || readout().unwrap_or_else(summary)}</span>
            </figcaption>
            <div class="frame" on:pointermove=place on:pointerleave=move |_| hover.set(None)>
                <span class="n max">{top}</span>
                <Spark points unit/>
                {move || hover.get().map(|i| {
                    view! { <i class="cross" style:left=format!("{:.2}%", i as f64 / (POINTS - 1) as f64 * 100.0)></i> }
                })}
            </div>
            <div class="axis" aria-hidden="true"><span>{T.now}</span><span>{T.minute_ago}</span></div>
        </figure>
    }
}
