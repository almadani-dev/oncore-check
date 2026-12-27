//! على جهاز ويندوز حقيقي أو وهمي: كل قارئ بيخلص، والأرقام معقولة.
#![cfg(windows)]
use oncore_device::health::Health;
use oncore_windows::stress::{battery, cpu, disk, gpu, ram, Ctl};
use oncore_device::bench::FILL;
use oncore_device::usage::{Amount, DAYS};
use oncore_windows::{bench, disks, live::LiveReader, ports, radio, screens, specs, speed, usage};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Mutex,
};
use std::time::{Duration, Instant};

#[test]
fn every_reader_returns() {
    let mut m = specs::machine().unwrap();
    // نتيجة البناء بتنشاف، والرقم التسلسلي لأ
    assert_eq!(m.bios.serial.take().is_some(), m.bios.has_serial);
    println!("{m:?}");
    assert!(m.windows.caption.unwrap().contains("Windows"));
    assert!(m.windows.installed.unwrap().starts_with("20"));
    let c = specs::cpu().unwrap();
    println!("{c:?}");
    assert!(c[0].number_of_cores.unwrap() > 0 && c[0].name.is_some());
    let r = specs::ram().unwrap();
    println!("{r:?}");
    assert!(r.total_bytes() > 1 << 30);
    println!("{:?}", specs::gpus().unwrap());
    println!("{:?}", specs::battery().unwrap());
    println!("{:?}", specs::network().unwrap());
    let o = specs::others().unwrap();
    println!("{o:?}");
    assert!(o.devices.contains_key("Keyboard"));
}

#[test]
fn locks_are_read_not_guessed() {
    let l = specs::locks().unwrap();
    println!("{l:?}");
    assert!(l.domain_joined.is_some() && l.azure_ad_joined.is_some() && l.mdm_enrolled.is_some());
    assert!(l.bitlocker_c.is_some() && l.windows_license_status.is_some());
}

#[test]
fn disks_and_screens() {
    let mut d = disks::read().unwrap();
    // اسم القطعة فيه رقمها التسلسلي، ونتيجة البناء بتنشاف
    assert!(d.disks.iter_mut().all(|d| !std::mem::take(&mut d.key).is_empty()));
    println!("{d:?}");
    assert!(!d.disks.is_empty() && d.disks[0].size.unwrap() > 1 << 30);
    assert!(d.volumes.iter().any(|v| v.device_id.as_deref() == Some("C:") && v.disk.is_some()));
    assert!(d.disks.iter().all(|d| d.health != Health::Unread));
    println!("{:?}", screens::read());
}

#[test]
fn live_numbers_make_sense() {
    let mut l = LiveReader::new();
    l.read();
    std::thread::sleep(Duration::from_secs(1));
    let v = l.read();
    println!("{v:?}");
    assert!(v.ram_total.unwrap() > 1 << 30 && v.ram_used.unwrap() <= v.ram_total.unwrap());
    assert!(!v.disks.is_empty());
    for p in v.disks.iter().filter_map(|d| d.busy_pct).chain(v.gpus.iter().filter_map(|g| g.pct)).chain(v.cpu_pct) {
        assert!((0.0..=100.0).contains(&p), "{p}");
    }
    assert!(!l.screens_changed());
}

#[test]
fn speed_is_quick_and_real() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let start = Instant::now();
    let s = speed::measure(false, false, false);
    println!("{s:?} {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(15));
    assert!(s.cpu_single.unwrap() > 0 && s.cpu_multi.unwrap() > 0 && s.ram_gbps.unwrap() > 0.0);
}

/// حمل واحد كل مرة، وإلا الوقت ما بيعود إله معنى
static ALONE: Mutex<()> = Mutex::new(());

/// بيشغّل حمل لثواني، وبيتأكد إنه وقف بوقته
fn timed<T: std::fmt::Debug>(secs: u64, run: impl FnOnce(&Ctl) -> T) -> T {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (stop, start) = (AtomicBool::new(false), Instant::now());
    let out = run(&Ctl::new(&stop, Duration::from_secs(secs)));
    println!("{out:?}");
    assert!(start.elapsed() < Duration::from_secs(secs + 3), "{:?}", start.elapsed());
    out
}

#[test]
fn cpu_load_gives_right_answers() {
    let r = timed(8, |c| cpu::run(c, false));
    assert_eq!(r.errors, 0);
    assert!(r.points > 0 && r.vs_peak.is_some());
}

#[test]
fn ram_load_finds_no_errors() {
    let r = timed(8, |c| ram::run(c, 0)).unwrap();
    assert_eq!(r.errors, 0);
    assert!(r.tested >= 128 << 20 && r.tested < r.total);
}

#[test]
fn gpu_load_keeps_the_same_answer() {
    let r = timed(8, |c| gpu::run(c, "Microsoft Basic Render Driver", false)).unwrap();
    assert!(r.errors == 0 && !r.lost && r.gflops > 0.1);
    assert!(gpu::run(&Ctl::new(&AtomicBool::new(false), Duration::from_secs(1)), "no such card", false).is_err());
}

#[test]
fn disk_samples_are_readable() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (start, mut last, mut calls) = (Instant::now(), vec![], 0);
    disk::scan_all(&[0, 63], Duration::from_secs(4), |now| {
        (last, calls) = (now.to_vec(), calls + 1);
        true
    });
    println!("{last:?}");
    assert!(start.elapsed() < Duration::from_secs(7) && calls > 0, "{:?} {calls}", start.elapsed());
    assert!(last.iter().all(|d| d.done) && last[1].scan.is_none());
    if !unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool() {
        // بدون مدير السطح ما بينقرأ، ولازم يبيّن هيك بدون أخطاء وهمية
        assert!(last[0].scan.is_none());
        return;
    }
    let scan = last[0].scan.as_ref().unwrap();
    assert!(scan.errors == 0 && scan.read_bytes > 1 << 20 && scan.mbps.is_some());

    // الطرف الثاني قال «وقّف»
    let start = Instant::now();
    disk::scan_all(&[0], Duration::from_secs(60), |_| start.elapsed() < Duration::from_secs(1));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn the_whole_surface_is_read_and_stops_when_asked() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (start, mut last) = (Instant::now(), None);
    let done = disk::surface(0, |now| {
        last = Some(now.clone());
        start.elapsed() < Duration::from_secs(2)
    });
    if done.is_err() {
        assert!(!unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool(), "{done:?}");
        return;
    }
    let map = last.unwrap();
    println!("{} MB, {:?} MB/s, {} slow", map.read >> 20, map.mbps(), map.slow);
    assert!(map.read > 16 << 20 && map.errors == 0 && map.total > map.read);
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[test]
fn speed_is_measured_and_the_file_is_gone() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let left = || {
        let all = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten();
        all.filter(|f| f.file_name().to_string_lossy().starts_with("oncore-check-speed-")).count()
    };
    let (stop, size, before) = (AtomicBool::new(false), 64 << 20, left());
    let drive = std::env::var("SystemDrive").unwrap();
    // أول لفّتين قراءة بيكفوا
    let b = bench::bench(&drive, size, &stop, |_, done| {
        assert!(done == 0 || left() == before + 1, "الملف موجود وقت الفحص");
        done < FILL + 2
    });
    let b = b.unwrap();
    println!("{b:?}");
    assert!(b.rows[0].read.unwrap() > 1e6 && b.rows[1].read.is_none() && !b.complete());
    assert_eq!(left(), before, "الملف المؤقت لازم ينمسح");
    assert!(bench::bench("?:", size, &stop, |_, _| true).is_err());
}

/// أسماء البرامج والشبكات ما بتنكتب هون: نتيجة البناء بتنشاف
#[test]
fn windows_own_usage_log_is_read() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let start = Instant::now();
    let nets = match usage::networks(now - 59 * 86400, now) {
        // ‏E_NOTIMPL: ‏Windows Server (جهاز البناء) ما فيه هالسجل. على ويندوز 10 و11 موجود، وأي خطأ ثاني فشل
        Err(e) if e.contains("0x80004001") => return println!("no usage log on this Windows: {e}"),
        r => r.unwrap(),
    };
    let apps = usage::apps(now - 30 * 86400, now).unwrap();
    let sum = |a: Amount| a.total() as f64 / (1u64 << 30) as f64;
    let (by_net, by_app) = (nets.iter().map(|n| sum(n.used(30))).sum::<f64>(), apps.iter().map(|a| sum(a.amount)).sum::<f64>());
    println!("{} networks {by_net:.1} GB, {} programs {by_app:.1} GB, {:?}", nets.len(), apps.len(), start.elapsed());
    assert!(nets.iter().all(|n| n.days.len() == DAYS));
    // الاسم الفاضي مسموح: ويندوز نفسه ما بيعرف لمين
    assert!(apps.iter().all(|a| !a.name.contains('\\')));
    let mut speed = usage::NetSpeed::default();
    assert!(speed.read().is_none());
    std::thread::sleep(Duration::from_millis(300));
    assert!(speed.read().is_some_and(|(down, up)| down >= 0.0 && up >= 0.0));
}

#[test]
fn battery_without_a_battery_is_not_tested() {
    let r = timed(3, |c| battery::run(c, None));
    assert_eq!((r.secs, r.health_pct), (0.0, None));
}

#[test]
fn stop_is_quick() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            stop.store(true, Relaxed);
        });
        let start = Instant::now();
        let _ = ram::run(&Ctl::new(&stop, Duration::from_secs(60)), 0);
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    });
}

/// بالـ runner ما في راديو: لازم يقولوا هيك بسرعة، بدون ما يعلقوا
#[test]
fn radios_and_ports_answer_quickly() {
    let (stop, start) = (AtomicBool::new(false), Instant::now());
    let ctl = || Ctl::new(&stop, Duration::from_secs(2));
    let (wifi, bluetooth, usb) = (radio::wifi(&ctl()), radio::bluetooth(&ctl()), ports::read());
    println!("{wifi:?} {bluetooth:?} {usb:?}");
    assert!(start.elapsed() < Duration::from_secs(9), "{:?}", start.elapsed());
    let wifi = wifi.unwrap();
    assert!(wifi.lost <= wifi.sent);
    // مشبوك والراوتر بيرد: لازم يكون في إشارة. الصفر كان من شبكة محفوظة مش مشبوكة
    assert!(wifi.lost == wifi.sent || wifi.signal_bars != Some(0), "{wifi:?}");
    assert!(bluetooth.is_ok());
    assert!(usb.unwrap().iter().all(|u| u.path.contains("#USB(")));
}
