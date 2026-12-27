//! تبويب «النت» والنافذة العايمة. الأرقام من سجل ويندوز، وما بتنقرأ إلا لما المستخدم يفتح التبويب.
//! اللي بينكتب بس: إعدادات الباقة، إذا حفظها.
use crate::{
    reader::{lock, State},
    results::places,
    runtime,
    watt::machine_folder,
    Shared,
};
use chrono::{Datelike, Duration as Days, Local, NaiveTime, TimeZone};
use oncore_device::usage::{merge, Amount, App, Kind, Limit, Network, Usage, DAYS};
use oncore_files::{store, Res};
use oncore_windows::usage;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const FLOAT: &str = "float";
const SIZE: (f64, f64) = (176.0, 62.0);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// أول لحظة من آخر `days` يوم، ومعهم اليوم، بتوقيت الجهاز
fn since(days: usize) -> i64 {
    let day = Local::now().date_naive() - Days::days(days as i64 - 1);
    let midnight = Local.from_local_datetime(&day.and_time(NaiveTime::MIN)).earliest();
    midnight.map_or_else(|| Local::now().timestamp() - days as i64 * 86400, |t| t.timestamp())
}

/// لكل جهاز ملف. `places` بس، بدون ما نعمل مجلد لمجرد القراءة
fn limit_files(app: &AppHandle, s: &State) -> Vec<PathBuf> {
    let name = format!("{}.json", machine_folder(s));
    places(app).into_iter().map(|p| p.join(store::FOLDER).join("net").join(&name)).collect()
}

#[tauri::command(async)]
pub fn net_usage(app: AppHandle, s: Shared) -> Res<Usage> {
    let demo = s.snapshot().demo;
    let now = Local::now();
    let networks = if demo { demo_networks() } else { usage::networks(since(DAYS), now.timestamp())? };
    let limit = if demo {
        lock(&s.demo_limit).clone()
    } else {
        limit_files(&app, &s).iter().find_map(|f| serde_json::from_slice::<Limit>(&std::fs::read(f).ok()?).ok()).filter(Limit::valid)
    };
    Ok(Usage { networks, today: (now.year(), now.month(), now.day()), limit })
}

#[tauri::command(async)]
pub fn net_apps(s: Shared, days: usize) -> Res<Vec<App>> {
    if s.snapshot().demo {
        return Ok(demo_apps(days));
    }
    usage::apps(since(days.clamp(1, DAYS)), Local::now().timestamp())
}

/// فاضي: بينشال الحد
#[tauri::command(async)]
pub fn net_limit(app: AppHandle, s: Shared, limit: Option<Limit>) -> Res<()> {
    if limit.as_ref().is_some_and(|l| !l.valid()) {
        return Err("limit".into());
    }
    if s.snapshot().demo {
        *lock(&s.demo_limit) = limit;
        return Ok(());
    }
    let all = limit_files(&app, &s);
    let new = limit.map(|l| {
        let path = store::Store::new(places(&app)).folder()?.join("net").join(format!("{}.json", machine_folder(&s)));
        replace(&path, &l).map(|()| path)
    });
    let kept = new.transpose()?;
    // نسخة قديمة بمكان ثاني بترجع تطلع إذا هالمكان انقفل. بعد ما الجديد انكتب، مش قبل
    for f in all.iter().filter(|f| Some(*f) != kept.as_ref() && f.exists()) {
        std::fs::remove_file(f).map_err(text)?;
    }
    Ok(())
}

/// ملف جنبه وبعدها تبديل: إذا الكتابة وقفت بالنص، القديم بيضل
fn replace(path: &Path, limit: &Limit) -> Res<()> {
    std::fs::create_dir_all(path.parent().ok_or("folder")?).map_err(text)?;
    let half = path.with_extension("part");
    std::fs::write(&half, serde_json::to_vec_pretty(limit).map_err(text)?).and_then(|()| std::fs::rename(&half, path)).map_err(text)
}

/// في باقة محفوظة لهالجهاز؟ بس وقتها بنقرأ الاستهلاك من أول ما يفتح البرنامج، عشان ننبّه
#[tauri::command(async)]
pub fn net_limited(app: AppHandle, s: Shared) -> bool {
    !s.snapshot().demo && limit_files(&app, &s).iter().any(|f| f.exists())
}

/// بايت بالثانية: تنزيل ورفع
#[tauri::command(async)]
pub fn net_speed(s: Shared) -> Option<(f64, f64)> {
    if s.snapshot().demo {
        return Some((3.4e6, 210e3));
    }
    lock(&s.speed).read()
}

#[tauri::command]
pub async fn net_float(app: AppHandle, s: Shared<'_>, on: bool) -> Res<()> {
    let open = app.get_webview_window(FLOAT);
    if !on {
        if let Some(w) = open {
            // بترجع لنفس المكان المرة الجاية
            *lock(&s.float_at) = w.outer_position().ok();
            w.destroy().map_err(text)?;
        }
        s.floating.store(false, SeqCst);
        return Ok(());
    }
    if open.is_some() {
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(&app, FLOAT, WebviewUrl::App("index.html?float".into()))
        .title("OnCore Check: سرعة النت")
        .inner_size(SIZE.0, SIZE.1)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .data_directory(runtime::data_folder())
        .build()
        .map_err(text)?;
    // ممكن تتسكّر من برّا زرها (Alt+F4)، والزر بالتبويب لازم يعرف
    let state = s.inner().clone();
    w.on_window_event(move |e| {
        if let tauri::WindowEvent::Destroyed = e {
            state.floating.store(false, SeqCst);
        }
    });
    let at = lock(&s.float_at).take().or_else(|| corner(&w));
    if let Some(at) = at {
        w.set_position(at).map_err(text)?;
    }
    w.show().map_err(text)?;
    s.floating.store(true, SeqCst);
    Ok(())
}

/// زاوية الشاشة الأساسية تحت على اليمين، فوق شريط المهام
fn corner(w: &WebviewWindow) -> Option<PhysicalPosition<i32>> {
    let m = w.primary_monitor().ok()??;
    let (area, size) = (m.work_area(), w.outer_size().ok()?);
    let gap = (16.0 * m.scale_factor()) as i32;
    let x = area.position.x + area.size.width as i32 - size.width as i32 - gap;
    Some(PhysicalPosition::new(x, area.position.y + area.size.height as i32 - size.height as i32 - gap))
}

#[tauri::command(async)]
pub fn net_drag(window: WebviewWindow) {
    let _ = window.start_dragging();
}

/// كبسة على العايمة: البرنامج نفسه بيطلع قدام
#[tauri::command(async)]
pub fn net_show(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn demo_networks() -> Vec<Network> {
    const MB: u64 = 1 << 20;
    let days = |base: u64, every: usize| {
        (0..DAYS)
            .map(|d| {
                let busy = if d % every == 0 { 3 } else { 1 };
                let down = (base + (d as u64 * 7919) % base) * busy * MB;
                Amount { down, up: down / 9 }
            })
            .collect::<Vec<_>>()
    };
    let mut phone = days(350, 6);
    phone.iter_mut().enumerate().filter(|(d, _)| d % 9 > 1).for_each(|(_, a)| *a = Amount::default());
    vec![
        Network { name: "Home".into(), kind: Kind::Wifi, connected: true, days: days(1900, 7) },
        Network { name: "Phone".into(), kind: Kind::Mobile, connected: false, days: phone },
    ]
}

fn demo_apps(days: usize) -> Vec<App> {
    const NAMES: [(&str, u64); 13] = [
        ("Google Chrome", 910), ("Steam", 640), ("Windows Update", 230), ("OneDrive", 120), ("", 90), ("WhatsApp", 60), ("Spotify", 45),
        ("System", 30), ("Microsoft Teams", 22), ("Visual Studio Code", 11), ("Telegram", 9), ("Zoom", 6), ("Notepad++", 1),
    ];
    merge(NAMES.map(|(n, mb)| {
        let down = (mb * days as u64) << 20;
        (n.to_string(), Amount { down, up: down / 9 })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_starts_at_midnight() {
        let today = Local.timestamp_opt(since(1), 0).unwrap();
        assert_eq!((today.date_naive(), today.time()), (Local::now().date_naive(), NaiveTime::MIN));
        let gap = since(1) - since(DAYS);
        // ساعة زيادة أو ناقصة إذا الساعة تغيّرت بالنص
        assert!((gap - 59 * 86400).abs() <= 3600, "{gap}");
    }

    #[test]
    fn a_failed_save_keeps_the_old_plan() {
        let root = std::env::temp_dir().join(format!("oncore-net-{}", std::process::id()));
        let path = root.join("net").join("a.json");
        let limit = |gb| Limit { gb, day: 1, network: None };
        let read = || serde_json::from_slice::<Limit>(&std::fs::read(&path).unwrap()).unwrap();
        replace(&path, &limit(100.0)).unwrap();
        replace(&path, &limit(200.0)).unwrap();
        assert_eq!(read(), limit(200.0));
        // مجلد مكان الملف المؤقت: الكتابة بتفشل
        std::fs::create_dir(path.with_extension("part")).unwrap();
        assert!(replace(&path, &limit(300.0)).is_err());
        assert_eq!(read(), limit(200.0));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_demo_shows_a_full_page() {
        let u = Usage { networks: demo_networks(), today: (2026, 12, 27), limit: Some(Limit { gb: 200.0, day: 1, network: None }) };
        assert!(u.days(DAYS).iter().all(|d| d.total() > 0) && u.cycle().unwrap().used > 0);
        assert!(demo_apps(30).len() > 10);
    }
}
