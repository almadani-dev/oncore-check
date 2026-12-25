//! على جهاز ويندوز حقيقي أو وهمي: كل قارئ بيخلص، والأرقام معقولة.
#![cfg(windows)]
use oncore_device::health::Health;
use oncore_windows::{disks, live::LiveReader, screens, specs, speed};
use std::time::Duration;

#[test]
fn every_reader_returns() {
    let m = specs::machine().unwrap();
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
    let d = disks::read().unwrap();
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
    let start = std::time::Instant::now();
    let s = speed::measure(false, false, false);
    println!("{s:?} {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(15));
    assert!(s.cpu_single.unwrap() > 0 && s.cpu_multi.unwrap() > 0 && s.ram_gbps.unwrap() > 0.0);
}
