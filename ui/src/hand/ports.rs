//! المنافذ: ‏USB بيتعلّم لحاله أول ما ينشبك فيه إشي، والباقي بتجاوب عنه.
use super::{Choice, Done, Finish};
use crate::icons::{self, Icon};
use crate::text::{count, fill, ltr, T};
use crate::{ask, App, Nothing};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::Measured;
use oncore_device::hand::PortsRun;
use oncore_device::model::Monitor;
use oncore_device::usb::{Ports, Usb};

#[component]
pub fn PortsPage(app: App, done: Done) -> impl IntoView {
    let ports = RwSignal::new(Ports::default());
    let found = Memo::new(move |_| ports.with(|p| p.found.clone()));
    let total = RwSignal::new(0u32);
    spawn_local(async move {
        // الصفحة تسكّرت: الإشارة راحت، وبنوقف
        while ports.try_get_untracked().is_some() {
            if let Ok(now) = ask::<Vec<Usb>>("ports", Nothing {}).await {
                ports.try_update(|p| p.see(&now));
            }
            TimeoutFuture::new(700).await;
        }
    });
    Effect::new(move |_| {
        let n = found.with(Vec::len) as u32;
        total.update(|t| *t = n.max(*t));
    });
    let (hdmi, audio, lan) = (RwSignal::new(None), RwSignal::new(None), RwSignal::new(None));
    // انشبكت شاشة أو كيبل وهو على الصفحة: الجواب معروف
    Effect::new(move |_| {
        if app.snap.with(|s| s.monitors.ready().is_some_and(|m| m.iter().any(|m| !Monitor::internal(m)))) {
            hdmi.set(Some(true));
        }
    });
    Effect::new(move |_| {
        let wired = |name: &str| {
            app.snap.with_untracked(|s| {
                let all = s.network.ready();
                all.is_some_and(|n| n.iter().any(|n| !n.is_wifi() && n.interface_description.as_deref() == Some(name)))
            })
        };
        if app.now.with(|l| l.as_ref().is_some_and(|l| l.net.iter().any(|n| n.connected && wired(&n.name)))) {
            lan.set(Some(true));
        }
    });
    let run = Memo::new(move |_| {
        let usb = found.with(Vec::len) as u32;
        let others = [hdmi.get(), audio.get(), lan.get()];
        let say = |v: bool| others.iter().filter(|o| **o == Some(v)).count() as u32;
        PortsRun { worked: usb + say(true), failed: total.get().saturating_sub(usb) + say(false) }
    });
    let answers = || vec![(T.works, true), (T.broken, false)];
    view! {
        <section class="card asks">
            <div class="stepper">
                <span>{T.usb_count}</span>
                <button class="ghost" aria-label=T.less on:click=move |_| total.update(|t| *t = t.saturating_sub(1).max(found.with_untracked(Vec::len) as u32))>"−"</button>
                <b class="n">{move || total.get()}</b>
                <button class="ghost" aria-label=T.more on:click=move |_| total.update(|t| *t = (*t + 1).min(20))>"+"</button>
            </div>
            <ul class="why" role="status">
                {move || (0..total.get() as usize).map(|i| {
                    let port = found.with(|f| f.get(i).map(|p| p.1));
                    let speed = |fast| if fast { "USB 3" } else { "USB 2" };
                    let (class, icon, text) = match port {
                        Some(fast) => ("good", icons::OK, fill(T.port_works, &[&(i + 1).to_string(), &ltr(speed(fast))])),
                        None => ("quiet", icons::INFO, fill(T.port_waits, &[&(i + 1).to_string()])),
                    };
                    view! { <li class=class><Icon path=icon/><span class="n">{text}</span></li> }
                }).collect_view()}
            </ul>
            <p class="soft small">{T.usb_note}</p>
        </section>
        <section class="card asks">
            <Choice label=T.port_hdmi name="hdmi" options=answers() value=hdmi/>
            <Choice label=T.port_audio name="audio" options=answers() value=audio/>
            <Choice label=T.port_lan name="lan" options=answers() value=lan/>
            <p class="soft small">{T.ports_skip}</p>
        </section>
        <section class="card exam">
            <p class="say n">{move || run.with(|r| fill(T.ports_sum, &[&count(r.worked.into(), &T.port_noun), &r.failed.to_string()]))}</p>
            <Finish ready=Signal::derive(move || run.with(|r| r.worked + r.failed > 0))
                on=Callback::new(move |()| done.run(Measured::Ports(run.get_untracked())))/>
        </section>
    }
}
