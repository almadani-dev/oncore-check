#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! «فاحص | OnCore Check».
mod elevated;
mod exam;
mod hand;
mod net;
mod reader;
mod results;
mod runtime;
mod watt;

use oncore_device::{
    bench::Bench,
    exam::PartId,
    model::{Live, Snapshot},
    surface::Surface,
};
use reader::State;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

type Shared<'a> = tauri::State<'a, Arc<State>>;

fn owner(w: &WebviewWindow) -> isize {
    w.hwnd().map_or(0, |h| h.0 as isize)
}

#[tauri::command]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command(async)]
fn snapshot(s: Shared) -> Snapshot {
    s.snapshot()
}

#[tauri::command(async)]
fn live(s: Shared) -> Live {
    s.live()
}

#[tauri::command(async)]
fn read_health(s: Shared, window: WebviewWindow) {
    s.read_health(owner(&window))
}

#[tauri::command(async)]
fn measure_speed(s: Shared) {
    s.inner().measure_speed()
}

#[tauri::command(async)]
fn start_exam(s: Shared, window: WebviewWindow, minutes: u32, part: Option<PartId>) {
    exam::start(s.inner(), owner(&window), minutes, part);
}

#[tauri::command(async)]
fn stop_exam(s: Shared) {
    s.exam.stop();
}

#[tauri::command(async)]
fn skip_prompt(s: Shared) {
    s.exam.skip();
}

#[tauri::command(async)]
fn start_surface(s: Shared, window: WebviewWindow, index: u32) {
    exam::start_surface(s.inner(), owner(&window), index);
}

/// `agreed`: المستخدم وافق على الكتابة هالمرة
#[tauri::command(async)]
fn start_bench(s: Shared, window: WebviewWindow, index: u32, volume: String, size: u64, agreed: bool) {
    exam::start_bench(s.inner(), owner(&window), index, volume, size, agreed);
}

#[tauri::command(async)]
fn bench(s: Shared) -> Option<Bench> {
    reader::lock(&s.bench).as_ref().map(|b| b.0.clone())
}

/// خريطة السطح وهو عم ينقرأ. بعدها بتصير جزء من نتيجة الهارد
#[tauri::command(async)]
fn surface(s: Shared) -> Option<Surface> {
    reader::lock(&s.surface).clone()
}

#[tauri::command(async)]
fn save_capture(s: Shared, app: AppHandle) -> Result<String, String> {
    s.save(&results::places(&app)).map(|p| p.display().to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [elevated::FLAG, pipe, indexes] => {
            elevated::serve(pipe, indexes);
            return;
        }
        [elevated::SCAN, pipe, indexes, seconds] => {
            elevated::serve_scan(pipe, indexes, seconds);
            return;
        }
        [elevated::SURFACE, pipe, index] => {
            elevated::serve_surface(pipe, index);
            return;
        }
        ["--demo", file] => State::demo(Path::new(file)).expect("demo file"),
        _ => State::default(),
    };
    if !runtime::ready() {
        return runtime::explain_missing();
    }
    let state = Arc::new(state);
    let last = state.clone();
    tauri::Builder::default()
        .manage(state.clone())
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("فاحص | OnCore Check")
                .inner_size(1180.0, 860.0)
                .min_inner_size(440.0, 560.0)
                .center()
                .data_directory(runtime::data_folder())
                .build()?;
            results::guard(&window, state.clone());
            state.start(owner(&window));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            version,
            snapshot,
            live,
            read_health,
            measure_speed,
            start_exam,
            stop_exam,
            skip_prompt,
            start_surface,
            surface,
            start_bench,
            bench,
            save_capture,
            hand::record_hand,
            hand::wifi_test,
            hand::bluetooth_test,
            hand::ports,
            hand::fullscreen,
            hand::open_screen_test,
            hand::close_screen_test,
            results::save_result,
            results::results,
            results::save_excel,
            results::save_pdf,
            results::open_results,
            results::report,
            results::report_ready,
            results::close_answer,
            watt::watt_open,
            watt::watt_state,
            watt::watt_series,
            watt::watt_settings,
            watt::watt_calibrate,
            watt::watt_kilo,
            net::net_usage,
            net::net_apps,
            net::net_limit,
            net::net_limited,
            net::net_speed,
            net::net_float,
            net::net_drag,
            net::net_show
        ])
        .build(tauri::generate_context!())
        .expect("tauri")
        .run(move |_, event| {
            if let tauri::RunEvent::Exit = event {
                watt::close(&last);
            }
        });
}
