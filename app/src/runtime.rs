//! WebView2 هو محرّك الواجهة من مايكروسوفت: موجود على ويندوز 11، وممكن ينقص على ويندوز 10 نضيف بدون تحديثات.
//! إذا في مجلد «WebView2» جنب البرنامج بنستعمله، فالنسخة الكاملة على الفلاشة بتشتغل بدون إنترنت ولا تثبيت.
use std::path::{Path, PathBuf};
use windows::Win32::{
    Foundation::CloseHandle,
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONINFORMATION, MB_RIGHT, MB_RTLREADING,
};

const FOLDER: &str = "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER";

pub fn ready() -> bool {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.join("WebView2")))
    {
        if dir.join("msedgewebview2.exe").is_file() {
            std::env::set_var(FOLDER, dir);
        }
    }
    tauri::webview_version().is_ok()
}

/// ملفات المتصفح المؤقتة: مجلد لكل تشغيلة. المجلد المشترك بيضل محجوز ثواني إذا البرنامج انقطع فجأة،
/// وما بيشتغل عليه برنامج عادي ومدير مع بعض، والنافذة وقتها ما بتفتح أبداً
pub fn data_folder() -> PathBuf {
    let root = std::env::temp_dir().join("oncore-check");
    sweep(&root, |pid| unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(|h| CloseHandle(h)).is_ok()
    });
    root.join(std::process::id().to_string())
}

/// بينضّف ورا تشغيلات قديمة خلصت، عشان ما نترك أثر على الجهاز
fn sweep(root: &Path, alive: impl Fn(u32) -> bool) {
    for f in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if f.file_name().to_str().and_then(|n| n.parse().ok()).is_some_and(|pid| !alive(pid)) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

pub fn explain_missing() {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let text = "هالجهاز ناقصه WebView2، وهو جزء مجاني من مايكروسوفت بتشتغل عليه الواجهة.\n\n\
                • معك إنترنت: نزّله من\n  go.microsoft.com/fwlink/p/?LinkId=2124703\n  وبعدها افتح «فاحص» من جديد.\n\n\
                • بدون إنترنت: استعمل النسخة الكاملة من «فاحص» (الملف اللي معه مجلد WebView2).";
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("فاحص | OnCore Check").as_ptr(),
            MB_ICONINFORMATION | MB_RTLREADING | MB_RIGHT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_finished_runs_are_cleaned() {
        let root = std::env::temp_dir().join(format!("oncore-sweep-{}", std::process::id()));
        for d in ["10", "20", "EBWebView"] {
            std::fs::create_dir_all(root.join(d).join("x")).unwrap();
        }
        sweep(&root, |pid| pid == 20);
        let left = ["10", "20", "EBWebView"].map(|d| root.join(d).exists());
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(left, [false, true, true]);
        sweep(&root, |_| false);
    }
}
