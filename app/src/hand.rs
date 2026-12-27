//! الفحص بالإيد من جهة البرنامج: حفظ النتيجة، الراديو والمنافذ، ونافذة فحص الشاشة.
use crate::{exam::judge, reader::State, runtime, Shared};
use oncore_device::{exam::*, hand::*, usb::Usb};
use oncore_windows::{ports as usb, radio, stress::Ctl, Res};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread::sleep;
use std::time::Duration;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LISTEN: Duration = Duration::from_secs(10);
const SCREEN: &str = "screen";

#[tauri::command(async)]
pub fn record_hand(s: Shared, part: PartId, measured: Measured) -> Res<()> {
    if !measured.fits(&part) {
        return Err("part".into());
    }
    s.change(|s| s.exam.record(part, judge(measured)));
    s.recorded.fetch_add(1, SeqCst);
    Ok(())
}

/// بالعرض: أرقام تمثيلية. وعلى الجهاز: القياس نفسه، والمستخدم بيقدر يتخطّاه
fn listen<T: Send + 'static>(s: &State, example: T, run: fn(&Ctl) -> Res<T>) -> Res<T> {
    if s.snapshot().demo {
        sleep(Duration::from_secs(2));
        return Ok(example);
    }
    run(&Ctl::new(&AtomicBool::new(false), LISTEN))
}

#[tauri::command]
pub async fn wifi_test(s: Shared<'_>) -> Res<WifiRun> {
    let s = s.inner().clone();
    let example = WifiRun { sent: 40, lost: 0, avg_ms: Some(3.0), signal_bars: Some(4) };
    spawn_blocking(move || listen(&s, example, radio::wifi)).await.map_err(|e| e.to_string())?
}

/// فاضي: مطفي أو مش موجود
#[tauri::command]
pub async fn bluetooth_test(s: Shared<'_>) -> Res<Option<u32>> {
    let s = s.inner().clone();
    spawn_blocking(move || listen(&s, Some(7), radio::bluetooth)).await.map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn ports(s: Shared) -> Res<Vec<Usb>> {
    if s.snapshot().demo { Ok(vec![]) } else { usb::read() }
}

#[tauri::command(async)]
pub fn fullscreen(window: WebviewWindow, on: bool) {
    let _ = window.set_fullscreen(on);
}

/// بتفتح فحص الشاشة على الشاشة نفسها، وبترجّع لما يتسكّر: انحفظت نتيجة ولا لأ
#[tauri::command]
pub async fn open_screen_test(app: AppHandle, s: Shared<'_>, index: usize) -> Res<bool> {
    let s = s.inner().clone();
    let before = s.recorded.load(SeqCst);
    let monitor = s.snapshot().monitors.ready().and_then(|m| m.get(index).cloned()).ok_or("monitor")?;
    let mode = monitor.current.ok_or("mode")?;
    let text = |e: tauri::Error| e.to_string();
    let w = WebviewWindowBuilder::new(&app, SCREEN, WebviewUrl::App(format!("index.html?screen={index}").into()))
        .title("فاحص | OnCore Check")
        .decorations(false)
        .always_on_top(true)
        .visible(false)
        .data_directory(runtime::data_folder())
        .build()
        .map_err(text)?;
    w.set_position(PhysicalPosition::new(monitor.left, monitor.top)).map_err(text)?;
    w.set_size(PhysicalSize::new(mode.width, mode.height)).map_err(text)?;
    w.set_fullscreen(true).map_err(text)?;
    // النافذة العايمة فوق كل إشي، وهون بتغطّي جزء من الشاشة
    let float = app.get_webview_window(crate::net::FLOAT);
    if let Some(f) = &float {
        let _ = f.hide();
    }
    w.show().and_then(|()| w.set_focus()).map_err(text)?;
    spawn_blocking(move || {
        while app.get_webview_window(SCREEN).is_some() {
            // الشاشة انفصلت: ويندوز بينقل النافذة لشاشة ثانية، والحكم ما بيعود عليها
            let part = monitor.part();
            if !s.snapshot().monitors.ready().is_some_and(|m| m.iter().any(|m| m.part() == part)) {
                close(&app);
            }
            sleep(Duration::from_millis(250));
        }
        if let Some(f) = &float {
            let _ = f.show();
        }
        s.recorded.load(SeqCst) != before
    })
    .await
    .map_err(|e| e.to_string())
}

fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(SCREEN) {
        let _ = w.destroy();
    }
}

#[tauri::command(async)]
pub fn close_screen_test(app: AppHandle) {
    close(&app);
}
