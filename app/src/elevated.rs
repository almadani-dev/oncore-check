//! صحة الهارد بصلاحية مدير. الواجهة بتضل بصلاحية عادية، ونسخة ثانية من نفس الملف بتقرأ الصحة،
//! بتبعتها بأنبوب، وبتسكّر. هالنسخة ما بتستقبل أوامر: اسم الأنبوب، وأرقام الهاردات، وكم ثانية بس.
use oncore_device::{health::Health, surface::Surface};
use oncore_windows::{disks, stress::disk};
use std::collections::hash_map::RandomState;
use std::fs::{File, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::{fs::OpenOptionsExt, io::{AsRawHandle, FromRawHandle}};
use std::time::{Duration, Instant};
use windows::core::{w, Owned, HSTRING};
use windows::Win32::Foundation::{ERROR_PIPE_LISTENING, HANDLE, HWND};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::{Pipes::*, Threading::GetProcessId};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

pub const FLAG: &str = "--read-health";
pub const SCAN: &str = "--scan-disk";
pub const SURFACE: &str = "--read-surface";
const ANSWER_LIMIT: u64 = 1 << 20;
/// سطر كل ربع ثانية لحد 10 دقايق
const SCAN_LIMIT: u64 = 1 << 27;
/// سطر صغير كل ربع ثانية ليومين: هارد كبير على USB قديم
const SURFACE_LIMIT: u64 = 1 << 30;
const LONGEST_SCAN: u64 = 600;
/// من لحظة ما المستخدم وافق
const CONNECT_LIMIT: Duration = Duration::from_secs(20);

fn arguments(pipe: &str, indexes: &str) -> Option<(String, Vec<u32>)> {
    let id = pipe.strip_prefix("oncore-")?;
    let safe = id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let list: Vec<u32> = indexes.split(',').map(|i| i.parse().ok()).collect::<Option<_>>()?;
    (safe && list.len() <= 64).then(|| (pipe.into(), list))
}

fn seconds(s: &str) -> Option<Duration> {
    s.parse().ok().filter(|s| (1..=LONGEST_SCAN).contains(s)).map(Duration::from_secs)
}

fn answer_to(pipe: &str) -> Option<File> {
    OpenOptions::new()
        .write(true)
        // اللي على الطرف الثاني ما بيقدر يستعمل صلاحيتنا
        .security_qos_flags(0)
        .open(format!(r"\\.\pipe\{pipe}"))
        .ok()
}

/// جهة المدير وقت الفحص: سطر كل ربع ثانية فيه النتايج لحد هلق.
/// البرنامج سكّر الأنبوب (وقّف أو انطفى): الكتابة بتفشل، وهالنسخة بتسكّر
pub fn serve_scan(pipe: &str, indexes: &str, time: &str) -> Option<()> {
    let ((pipe, indexes), time) = (arguments(pipe, indexes)?, seconds(time)?);
    let mut out = answer_to(&pipe)?;
    disk::scan_all(&indexes, time, |now| {
        serde_json::to_string(now).is_ok_and(|line| out.write_all(format!("{line}\n").as_bytes()).is_ok())
    });
    out.sync_all().ok()
}

/// جهة المدير لفحص السطح: كل سطر فيه اللي تغيّر بالخريطة بس
pub fn serve_surface(pipe: &str, index: &str) -> Option<()> {
    let (pipe, indexes) = arguments(pipe, index)?;
    let [index] = indexes[..] else { return None };
    let mut out = answer_to(&pipe)?;
    let mut from = 0;
    let _ = disk::surface(index, |now| {
        let (patch, next) = now.patch(from);
        from = next;
        serde_json::to_string(&patch).is_ok_and(|line| out.write_all(format!("{line}\n").as_bytes()).is_ok())
    });
    out.sync_all().ok()
}

/// جهة المدير
pub fn serve(pipe: &str, indexes: &str) -> Option<()> {
    let (pipe, indexes) = arguments(pipe, indexes)?;
    let mut out = answer_to(&pipe)?;
    let list: Vec<(u32, Health)> = indexes.into_iter().map(|i| (i, disks::health(i))).collect();
    serde_json::to_writer(&mut out, &list).ok()?;
    // بيستنّى لحد ما البرنامج يقرأ كل إشي
    out.sync_all().ok()
}

/// جهة البرنامج. بترجع خطأ إذا المستخدم رفض
pub fn ask(owner: isize, indexes: &[u32]) -> Result<Vec<(u32, Health)>, String> {
    let mut text = String::new();
    connect(owner, FLAG, indexes, "")?.take(ANSWER_LIMIT).read_to_string(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `each` بتاخد النتايج لحد هلق، وبترجّع إذا نكمّل
pub fn scan(owner: isize, indexes: &[u32], time: Duration, mut each: impl FnMut(&[disk::Scanned]) -> bool) -> Result<(), String> {
    let pipe = connect(owner, SCAN, indexes, &format!(" {}", time.as_secs().clamp(1, LONGEST_SCAN)))?;
    for line in BufReader::new(pipe.take(SCAN_LIMIT)).lines() {
        let now: Vec<disk::Scanned> = serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !each(&now) {
            break;
        }
    }
    Ok(())
}

/// `each` بتاخد الخريطة لحد هلق، وبترجّع إذا نكمّل
pub fn surface(owner: isize, index: u32, mut each: impl FnMut(&Surface) -> bool) -> Result<(), String> {
    let pipe = connect(owner, SURFACE, &[index], "")?;
    let mut map = Surface::default();
    for line in BufReader::new(pipe.take(SURFACE_LIMIT)).lines() {
        map.apply(serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?);
        if !each(&map) {
            break;
        }
    }
    Ok(())
}

/// بيشغّل نسخة المدير وبيستنّاها تشبك على أنبوب ما حدا غيرها بيعرفه
fn connect(owner: isize, flag: &str, indexes: &[u32], rest: &str) -> Result<File, String> {
    // قبل ما نشغّل المدير، ومع FIRST_PIPE_INSTANCE ما حدا بيقدر يسبقنا على الاسم
    let (name, pipe) = listen()?;
    let list = indexes.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let helper = start(owner, &format!("{flag} {name} {list}{rest}"))?;
    accept(pipe, unsafe { GetProcessId(*helper) })
}

fn listen() -> Result<(String, File), String> {
    let half = || RandomState::new().build_hasher().finish();
    let name = format!("oncore-{:016x}{:016x}", half(), half());
    let pipe = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(format!(r"\\.\pipe\{name}")),
            // منقرأ بس. بس ويندوز ما بيخلّينا نغيّر وضع الأنبوب تحت بدون صلاحية كتابة عليه
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            1 << 16,
            0,
            None,
        )
    };
    if pipe.is_invalid() {
        return Err(windows::core::Error::from_thread().to_string());
    }
    // من هون `File` بيسكّر الأنبوب
    Ok((name, unsafe { File::from_raw_handle(pipe.0) }))
}

/// بيستنّى `helper` بس، وبعدها القراءة بتستنّى الجواب
fn accept(file: File, helper: u32) -> Result<File, String> {
    let pipe = HANDLE(file.as_raw_handle());
    let deadline = Instant::now() + CONNECT_LIMIT;
    while let Err(e) = unsafe { ConnectNamedPipe(pipe, None) } {
        // أي جواب غير «لسا بستنّى» يعني حدا شبك
        if e.code() != ERROR_PIPE_LISTENING.to_hresult() {
            break;
        }
        if Instant::now() > deadline {
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut client = 0u32;
    unsafe {
        GetNamedPipeClientProcessId(pipe, &mut client).map_err(|e| e.to_string())?;
        if client != helper {
            return Err("unexpected client".into());
        }
        SetNamedPipeHandleState(pipe, Some(&(PIPE_READMODE_BYTE | PIPE_WAIT)), None, None).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

fn start(owner: isize, arguments: &str) -> Result<Owned<HANDLE>, String> {
    let exe = HSTRING::from(std::env::current_exe().map_err(|e| e.to_string())?.as_path());
    let arguments = HSTRING::from(arguments);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: HWND(owner as *mut _),
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(exe.as_ptr()),
        lpParameters: windows::core::PCWSTR(arguments.as_ptr()),
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| e.to_string())?;
        Ok(Owned::new(info.hProcess))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// نفس طريق نسخة المدير، بدون سؤال ويندوز
    #[test]
    fn the_helper_is_heard() {
        let (name, pipe) = listen().unwrap();
        let helper = std::thread::spawn(move || {
            let mut out = answer_to(&name).unwrap();
            // الجواب بيجي بعد الشبك بشوي، والقراءة لازم تستنّاه
            std::thread::sleep(Duration::from_millis(300));
            out.write_all(b"[]").unwrap();
        });
        let mut text = String::new();
        accept(pipe, std::process::id()).unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, "[]");
        helper.join().unwrap();
    }

    #[test]
    fn a_stranger_is_refused() {
        let (name, pipe) = listen().unwrap();
        let stranger = answer_to(&name).unwrap();
        assert!(accept(pipe, std::process::id() + 1).is_err());
        drop(stranger);
    }

    #[test]
    fn helper_rejects_bad_arguments() {
        let good = "oncore-0123456789abcdef0123456789abcdef";
        assert_eq!(arguments(good, "0,2"), Some((good.into(), vec![0, 2])));
        for pipe in ["", "oncore-", "other-0123456789abcdef0123456789abcdef", r"oncore-..\..\0123456789abcdef0123456", &good.to_uppercase()] {
            assert_eq!(arguments(pipe, "0"), None, "{pipe}");
        }
        for list in ["", "a", "0,", "-1", "0;1", "4294967296"] {
            assert_eq!(arguments(good, list), None, "{list}");
        }
        assert_eq!(arguments(good, &vec!["0"; 65].join(",")), None);
        assert_eq!(seconds("90"), Some(Duration::from_secs(90)));
        for s in ["", "0", "601", "-1", "9x", "1 2"] {
            assert_eq!(seconds(s), None, "{s}");
        }
    }
}
