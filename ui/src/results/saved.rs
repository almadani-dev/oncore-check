//! كل اللي انحفظ: تقرير لأي واحد، مقارنة اثنين، وإكسل للكل.
use super::{compare::ComparePage, grade, listing, open_file, pdf, sheet, title, Kept, Said, SaidLine};
use crate::icons::{self, Icon};
use crate::text::{count, ltr, T};
use crate::{ask, App};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::record::{Listing, Record, Saved};
use serde::Serialize;

#[component]
pub fn Pages(app: App) -> impl IntoView {
    let all = RwSignal::new(None::<Listing>);
    let pair = RwSignal::new(None::<(Record, Record)>);
    spawn_local(async move {
        let found = listing().await;
        all.try_set(Some(found));
    });
    view! {
        {move || match pair.get() {
            Some((a, b)) => view! { <ComparePage a b back=Callback::new(move |()| pair.set(None))/> }.into_any(),
            None => view! { <SavedPage app all pair/> }.into_any(),
        }}
    }
}

#[component]
fn SavedPage(app: App, all: RwSignal<Option<Listing>>, pair: RwSignal<Option<(Record, Record)>>) -> impl IntoView {
    let said = Said::new();
    // أسماء ملفات، وأكثر إشي اثنين
    let picked = RwSignal::new(Vec::<String>::new());
    let pick = move |name: String| {
        picked.update(|p| match p.iter().position(|n| *n == name) {
            Some(i) => {
                p.remove(i);
            }
            None => {
                p.push(name);
                if p.len() > 2 {
                    p.remove(0);
                }
            }
        })
    };
    let compare = move |_| {
        let names = picked.get_untracked();
        let found: Vec<Record> = all.with_untracked(|l| {
            let l = l.iter().flat_map(|l| &l.all);
            // الأحدث أول بالقائمة، وبالمقارنة الأقدم أول
            l.filter(|s| names.contains(&s.name)).map(|s| s.record.clone()).rev().collect()
        });
        if let Ok([a, b]) = <[Record; 2]>::try_from(found) {
            pair.set(Some((a, b)));
        }
    };
    let excel = move |_| {
        #[derive(Serialize)]
        struct Sheets {
            sheets: Vec<sheet::Sheet>,
        }
        let sheets = all.with_untracked(|l| l.as_ref().map(|l| sheet::sheets(&l.all)).unwrap_or_default());
        said.follow(T.open_excel, async move { ask::<Kept>("save_excel", Sheets { sheets }).await.map_err(|e| super::trouble(&e)) });
    };
    let none = move || all.with(|l| l.as_ref().is_some_and(|l| l.all.is_empty()));
    let some = move || all.with(|l| l.as_ref().is_some_and(|l| !l.all.is_empty()));
    view! {
        <div class="part">
            <header class="head">
                <h1>{T.results}</h1>
                <button class="ghost" id="back" on:click=move |_| app.results.set(false)><Icon path=icons::BACK/>{T.back}</button>
            </header>
            <Show when=none><p class="card">{T.results_none}</p></Show>
            {move || all.with(|l| l.as_ref().map_or(0, |l| l.broken)).checked_sub(1).map(|n| view! {
                <p class="note warn"><Icon path=icons::WARN/><span>{count(u64::from(n) + 1, &T.broken_files)}</span></p>
            })}
            <Show when=some>
                <section class="card exam">
                    <p class="say soft">{T.compare_why}</p>
                    <div class="acts">
                        <button class="main" id="compare" disabled=move || picked.with(Vec::len) != 2 on:click=compare>{T.compare}</button>
                        <button class="ghost" id="excel" disabled=move || said.busy() on:click=excel>{T.excel}</button>
                        <button class="ghost" on:click=move |_| open_file(None)>{T.open_folder}</button>
                    </div>
                </section>
            </Show>
            <SaidLine said/>
            <ul class="saved">
                {move || all.get().into_iter().flat_map(|l| l.all).map(|s| view! { <Row s picked pick=Callback::new(pick) said/> }).collect_view()}
            </ul>
        </div>
    }
}

#[component]
fn Row(s: Saved, picked: RwSignal<Vec<String>>, pick: Callback<String>, said: Said) -> impl IntoView {
    let Saved { name, record } = s;
    let (tone, text) = grade(&record);
    let (a, b, c) = (name.clone(), name.clone(), name);
    let on = Memo::new(move |_| picked.with(|p| p.contains(&a)));
    view! {
        <li class="card" class:picked=move || on.get()>
            <label class="pick">
                <input type="checkbox" prop:checked=move || on.get() on:change=move |_| pick.run(b.clone())/>
                <span>
                    <b>{title(&record)}</b>
                    <span class="soft small n">
                        {[Some(ltr(&record.saved)), Some(record.note.clone()).filter(|n| !n.is_empty()), record.serial().map(ltr), record.snapshot.demo.then(|| T.demo_short.into())]
                            .into_iter().flatten().collect::<Vec<_>>().join("، ")}
                    </span>
                </span>
            </label>
            <b class=format!("n grade {}", tone.class())>{text}</b>
            <button class="ghost" disabled=move || said.busy() on:click=move |_| said.follow(T.open_report, pdf(c.clone()))>{T.pdf}</button>
        </li>
    }
}
