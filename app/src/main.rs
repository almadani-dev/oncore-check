#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! «فاحص | OnCore Check». هاد الهيكل: بيفتح النافذة وبيقرأ القراءات الحية.
mod runtime;

use kamwatt_core::sensors::Sampler;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};

struct Live(Mutex<Sampler>);

#[tauri::command(async)]
fn live(s: State<Live>) -> Value {
    let sample = s.0.lock().unwrap_or_else(|e| e.into_inner()).read();
    json!({ "version": env!("CARGO_PKG_VERSION"), "sample": sample })
}

fn main() {
    if !runtime::ready() {
        return runtime::explain_missing();
    }
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Live(Mutex::new(Sampler::new())));
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("فاحص | OnCore Check")
                .inner_size(1180.0, 860.0)
                .min_inner_size(440.0, 560.0)
                .center()
                // مجلد مؤقت، عشان ما نترك أثر جنب ملفات صاحب الجهاز
                .data_directory(std::env::temp_dir().join("oncore-check"))
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![live])
        .run(tauri::generate_context!())
        .expect("tauri");
}
