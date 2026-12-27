//! النتائج: حفظ، PDF، وإكسل. وسؤال قبل التسكير إذا في نتيجة ما انحفظت.
use crate::{
    reader::{lock, State},
    runtime, Shared,
};
use oncore_device::record::{About, Listing, Record};
use oncore_files::{
    excel::{self, Sheet},
    store::{read, Store},
    Res,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, PrintToPdfCompletedHandler};
use windows::core::{w, Interface, HSTRING};
use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

const REPORT: &str = "report";
const PATIENCE: Duration = Duration::from_secs(30);

/// التقرير اللي عم ينطبع، ومين بيستنّى الصفحة تجهز
pub struct Report {
    record: Record,
    ready: mpsc::Sender<()>,
}

/// ملف انحفظ
#[derive(Serialize)]
pub struct Kept {
    name: String,
    path: String,
}

impl From<PathBuf> for Kept {
    fn from(p: PathBuf) -> Self {
        Self { name: p.file_name().unwrap_or_default().to_string_lossy().into(), path: p.display().to_string() }
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// جنب البرنامج، وإذا ما بيسمح: المستندات
pub fn places(app: &AppHandle) -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    beside.into_iter().chain(app.path().document_dir().ok()).collect()
}

fn store(app: &AppHandle) -> Store {
    Store::new(places(app))
}

impl State {
    /// بالعرض ما في إشي ينخسر
    pub fn unsaved(&self) -> bool {
        let s = self.snapshot();
        let kept = lock(&self.kept);
        !s.demo && s.exam.results.iter().any(|r| !kept.contains(r))
    }
}

/// نفس التشغيلة ونفس الجهاز: نفس الملف
#[tauri::command(async)]
pub fn save_result(app: AppHandle, s: Shared, about: About, note: String) -> Res<Kept> {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let r = Record::of(&s.snapshot(), about.clone(), &note, now, env!("CARGO_PKG_VERSION")).ok_or("gone")?;
    let store = store(&app);
    let mut files = lock(&s.files);
    let old = files.iter().position(|(a, p)| *a == about && p.exists()).map(|i| files.swap_remove(i).1);
    // الفلاشة انشالت أو انقفلت من آخر مرة: ملف جديد
    let path = store.save(&r, old.as_deref()).or_else(|_| store.save(&r, None))?;
    files.push((about, path.clone()));
    lock(&s.kept).extend(r.snapshot.exam.results);
    Ok(path.into())
}

#[tauri::command(async)]
pub fn results(app: AppHandle) -> Listing {
    store(&app).list()
}

/// كل مرة ملف جديد: القديم ممكن يكون فيه تعديلات بإيد المستخدم
#[tauri::command(async)]
pub fn save_excel(app: AppHandle, sheets: Vec<Sheet>) -> Res<Kept> {
    let name = chrono::Local::now().format("oncore-check-%Y-%m-%d-%H%M%S.xlsx").to_string();
    let path = store(&app).folder()?.join(name);
    excel::write(&path, &sheets)?;
    Ok(path.into())
}

/// `name` فاضي: المجلد نفسه
#[tauri::command(async)]
pub fn open_results(app: AppHandle, name: Option<String>) -> Res<()> {
    let store = store(&app);
    let path = match name {
        Some(n) => store.find(&n).ok_or("gone")?,
        None => store.folder()?,
    };
    let done = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL) };
    // أكبر من 32 يعني زبط
    if done.0 as isize > 32 { Ok(()) } else { Err(format!("ShellExecute {}", done.0 as isize)) }
}

/// التقرير صفحة من الواجهة بنافذة مخفية، وWebView2 بيطلّعها PDF جنب ملف النتيجة
#[tauri::command]
pub async fn save_pdf(app: AppHandle, s: Shared<'_>, name: String) -> Res<Kept> {
    let from = store(&app).find(&name).ok_or("gone")?;
    let record = read(&from).ok_or("broken")?;
    let to = from.with_extension("pdf");
    if to.exists() {
        // مفتوح ببرنامج ثاني: ويندوز ما بيخلّينا نكتب فوقه
        std::fs::OpenOptions::new().write(true).open(&to).map_err(|_| "busy")?;
    }
    let (ready, page) = mpsc::channel();
    *lock(&s.report) = Some(Report { record, ready });
    if let Some(old) = app.get_webview_window(REPORT) {
        old.destroy().map_err(text)?;
    }
    let window = WebviewWindowBuilder::new(&app, REPORT, WebviewUrl::App("index.html?report".into()))
        .visible(false)
        .inner_size(800.0, 1130.0)
        .data_directory(runtime::data_folder())
        .build()
        .map_err(text)?;
    let (w, path) = (window.clone(), to.clone());
    let done = spawn_blocking(move || {
        page.recv_timeout(PATIENCE).map_err(|_| "report page")?;
        print(&w, &path)
    });
    let done = done.await.map_err(text);
    let _ = window.destroy();
    done??;
    Ok(to.into())
}

fn print(window: &WebviewWindow, to: &Path) -> Res<()> {
    let (tx, rx) = mpsc::channel::<Res<()>>();
    let path = HSTRING::from(to.as_os_str());
    window
        .with_webview(move |v| {
            let after = tx.clone();
            let run = || -> windows::core::Result<()> {
                unsafe {
                    let settings = v.environment().cast::<ICoreWebView2Environment6>()?.CreatePrintSettings()?;
                    // ‏A4 بالإنش
                    settings.SetPageWidth(8.27)?;
                    settings.SetPageHeight(11.69)?;
                    settings.SetMarginTop(0.4)?;
                    settings.SetMarginBottom(0.4)?;
                    settings.SetMarginLeft(0.45)?;
                    settings.SetMarginRight(0.45)?;
                    settings.SetShouldPrintBackgrounds(true)?;
                    settings.SetShouldPrintHeaderAndFooter(false)?;
                    let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                        let _ = after.send(result.map_err(text).and_then(|()| if ok { Ok(()) } else { Err("pdf".into()) }));
                        Ok(())
                    }));
                    v.controller().CoreWebView2()?.cast::<ICoreWebView2_7>()?.PrintToPdf(&path, &settings, &handler)
                }
            };
            if let Err(e) = run() {
                let _ = tx.send(Err(text(e)));
            }
        })
        .map_err(text)?;
    rx.recv_timeout(PATIENCE).map_err(text)?
}

/// صفحة التقرير بتسأل شو تعرض
#[tauri::command(async)]
pub fn report(s: Shared) -> Option<Record> {
    lock(&s.report).as_ref().map(|r| r.record.clone())
}

/// والصفحة جاهزة: الخطوط والصور محمّلة
#[tauri::command(async)]
pub fn report_ready(s: Shared) {
    if let Some(r) = lock(&s.report).as_ref() {
        let _ = r.ready.send(());
    }
}

/// جواب السؤال قبل التسكير. الحفظ نفسه بيصير قبله
#[tauri::command(async)]
pub fn close_answer(app: AppHandle, s: Shared, leave: bool) {
    s.closing(false);
    if leave {
        app.exit(0);
    }
}

/// بنسأل بدل ما نسكّر، إذا في إشي بيروح
pub fn guard(window: &WebviewWindow, state: Arc<State>) {
    let app = window.app_handle().clone();
    window.on_window_event(move |e| {
        // النافذة العايمة لحالها ما بتخلّي البرنامج شغال
        if let tauri::WindowEvent::Destroyed = e {
            app.exit(0);
        }
        if let tauri::WindowEvent::CloseRequested { api, .. } = e {
            if state.unsaved() && !state.insists() {
                api.prevent_close();
                state.closing(true);
            }
        }
    });
}
