//! WebView2 هو محرّك الواجهة من مايكروسوفت: موجود على ويندوز 11، وممكن ينقص على ويندوز 10 نضيف بدون تحديثات.
//! إذا في مجلد «WebView2» جنب البرنامج بنستعمله، فالنسخة الكاملة على الفلاشة بتشتغل بدون إنترنت ولا تثبيت.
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
