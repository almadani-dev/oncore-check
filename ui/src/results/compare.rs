//! نتيجتين جنب بعض: قبل وبعد التصليح، أو جهازين.
use super::{grade, specs, title};
use crate::cards::Tone;
use crate::exam::{mark, name};
use crate::icons::{self, Icon};
use crate::text::{ltr, T};
use leptos::prelude::*;
use oncore_device::record::{compare, Record};
use oncore_device::score::Score;

#[component]
pub fn ComparePage(a: Record, b: Record, back: Callback<()>) -> impl IntoView {
    let same = a.same_device(&b);
    let points = |p: Option<u8>| {
        p.map_or_else(|| (Tone::Quiet, T.untested.to_string()), |p| mark(&Score { points: Some(p), ..Default::default() }))
    };
    let marks = compare(&a, &b)
        .into_iter()
        .map(|p| {
            let known = if p.a.is_some() { &a } else { &b };
            (name(&p.part, &known.snapshot), points(p.a), points(p.b), p.a.zip(p.b).map(|(a, b)| i16::from(b) - i16::from(a)))
        })
        .collect::<Vec<_>>();
    let (left, right) = (specs(&a.snapshot), specs(&b.snapshot));
    let mut cards: Vec<_> = left.iter().chain(&right).map(|s| s.0).collect();
    cards.sort_by_key(|c| format!("{c:?}"));
    cards.dedup();
    let order = |c: &crate::cards::Card| left.iter().chain(&right).position(|s| s.0 == *c);
    cards.sort_by_key(order);
    let line = |list: &[(crate::cards::Card, String, String)], c| list.iter().find(|s| s.0 == c).map(|s| s.2.clone());
    let details: Vec<_> = cards
        .into_iter()
        .map(|c| {
            let title = left.iter().chain(&right).find(|s| s.0 == c).map(|s| s.1.clone()).unwrap_or_default();
            (title, line(&left, c), line(&right, c))
        })
        // نفس الجهاز: بس اللي تغيّر
        .filter(|(_, a, b)| !same || a != b)
        .collect();
    let head = |r: &Record, when: &'static str| {
        let (tone, text) = grade(r);
        view! {
            <th scope="col">
                {same.then(|| view! { <span class="soft">{when}</span> })}
                <b>{title(r)}</b>
                <span class="soft small n">{ltr(&r.saved)}{(!r.note.is_empty()).then(|| format!("، {}", r.note))}</span>
                <b class=format!("n grade {}", tone.class())>{text}</b>
            </th>
        }
    };
    let heads = move || view! { <tr><td></td>{head(&a, T.before)}{head(&b, T.after)}</tr> };
    let cell = |(tone, text): (Tone, String), change: Option<i16>| view! {
        <td class=tone.class()><b class="n">{text}</b>
            {change.filter(|c| *c != 0).map(|c| view! {
                <span class=format!("n change {}", if c > 0 { "good" } else { "bad" })>{ltr(format!("{c:+}"))}</span>
            })}
        </td>
    };
    view! {
        <div class="part">
            <header class="head">
                <h1>{if same { T.before_after } else { T.compare_two }}</h1>
                <button class="ghost" id="back" on:click=move |_| back.run(())><Icon path=icons::BACK/>{T.back_results}</button>
            </header>
            <div class="card versus">
                <table>
                    <thead>{heads()}</thead>
                    <tbody>
                        {marks.into_iter().map(|(title, a, b, change)| view! {
                            <tr><th scope="row">{title}</th>{cell(a, None)}{cell(b, change)}</tr>
                        }).collect_view()}
                        {(!details.is_empty()).then(|| view! { <tr class="section"><th colspan="3" scope="colgroup">{T.specs}</th></tr> })}
                        {details.into_iter().map(|(title, a, b)| {
                            let show = |v: Option<String>| v.unwrap_or_else(|| T.missing.into());
                            view! { <tr><th scope="row" class="n">{title}</th><td class="n small">{show(a)}</td><td class="n small">{show(b)}</td></tr> }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </div>
    }
}
