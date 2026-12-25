#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! «فاحص | OnCore Check».
mod elevated;
mod reader;
mod runtime;

use oncore_device::model::{Live, Snapshot};
use reader::State;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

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

/// جنب البرنامج، وإذا ما بيسمح: المستندات
#[tauri::command(async)]
fn save_capture(s: Shared, app: AppHandle) -> Result<String, String> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let folders: Vec<_> = beside.into_iter().chain(app.path().document_dir().ok()).collect();
    s.save(&folders).map(|p| p.display().to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [elevated::FLAG, pipe, indexes] => {
            elevated::serve(pipe, indexes);
            return;
        }
        ["--demo", file] => State::demo(Path::new(file)).expect("demo file"),
        _ => State::default(),
    };
    if !runtime::ready() {
        return runtime::explain_missing();
    }
    let state = Arc::new(state);
    tauri::Builder::default()
        .manage(state.clone())
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("فاحص | OnCore Check")
                .inner_size(1180.0, 860.0)
                .min_inner_size(440.0, 560.0)
                .center()
                // مجلد مؤقت، عشان ما نترك أثر جنب ملفات صاحب الجهاز
                .data_directory(std::env::temp_dir().join("oncore-check"))
                .build()?;
            state.start(owner(&window));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![version, snapshot, live, read_health, measure_speed, save_capture])
        .run(tauri::generate_context!())
        .expect("tauri");
}
