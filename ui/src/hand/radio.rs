//! الواي فاي والبلوتوث: القياس عند البرنامج، وهون بس الانتظار والجواب.
use super::Done;
use crate::text::T;
use crate::{ask, Nothing};
use leptos::prelude::*;
use leptos::task::spawn_local;
use oncore_device::exam::Measured;
use oncore_device::hand::{BluetoothRun, WifiRun};
use std::future::Future;

/// بيقيس لحاله أول ما تفتح الصفحة. `run` بترجّع القياس، أو ليش ما في قياس
#[component]
fn Listen<F: Future<Output = Result<Measured, &'static str>> + 'static>(
    wait: &'static str,
    run: fn() -> F,
    done: Done,
) -> impl IntoView {
    let why = RwSignal::new(None::<&'static str>);
    let start = move || {
        why.set(None);
        spawn_local(async move {
            match run().await {
                // تخطّاه وهو عم يقيس: ما في مين يستقبل الجواب
                Ok(m) if why.try_get_untracked().is_some() => done.run(m),
                Ok(_) => {}
                Err(e) => {
                    why.try_set(Some(e));
                }
            }
        });
    };
    start();
    view! {
        <section class="card asks">
            <p role="status">{move || why.get().unwrap_or(wait)}</p>
            {move || if why.get().is_some() {
                view! { <div class="acts"><button class="main" on:click=move |_| start()>{T.again}</button></div> }.into_any()
            } else {
                view! { <progress aria-label=wait></progress> }.into_any()
            }}
        </section>
    }
}

#[component]
pub fn Wifi(done: Done) -> impl IntoView {
    let run = || async {
        match ask::<WifiRun>("wifi_test", Nothing {}).await {
            Ok(w) if w.sent == 0 => Err(T.wifi_off),
            Ok(w) if w.lost == w.sent => Err(T.wifi_silent),
            Ok(w) => Ok(Measured::Wifi(w)),
            Err(_) => Err(T.radio_failed),
        }
    };
    view! { <Listen wait=T.wifi_wait run done/> }
}

#[component]
pub fn Bluetooth(done: Done) -> impl IntoView {
    let run = || async {
        match ask::<Option<u32>>("bluetooth_test", Nothing {}).await {
            Ok(Some(found)) if found > 0 => Ok(Measured::Bluetooth(BluetoothRun { found })),
            Ok(Some(_)) => Err(T.bluetooth_alone),
            Ok(None) => Err(T.bluetooth_off),
            Err(_) => Err(T.radio_failed),
        }
    };
    view! { <Listen wait=T.bluetooth_wait run done/> }
}
