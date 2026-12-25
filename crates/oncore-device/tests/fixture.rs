use oncore_device::model::Device;

fn victus() -> Device {
    serde_json::from_str(include_str!("../../../fixtures/hp-victus.json")).unwrap()
}

#[test]
fn fixture_loads() {
    let d = victus();
    assert_eq!((d.cpu[0].number_of_cores, d.cpu[0].number_of_logical_processors), (Some(14), Some(20)));
    assert_eq!(d.ram.modules.len(), 2);
    assert_eq!(d.disks[0].size, Some(1000204886016));
    let b = d.battery.unwrap();
    assert_eq!((b.full_mwh, b.design_mwh, b.cycles), (Some(44987), Some(52552), Some(138)));
    assert_eq!(d.locks.bitlocker_c, Some(2));
}

#[test]
fn saved_file_opens_again_the_same() {
    let d = victus();
    let text = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Device>(&text).unwrap(), d);
    assert!(text.contains(r#""Size":"1000204886016""#), "نفس شكل الملف الأصلي");
}

#[test]
fn capture_has_no_serials() {
    let mut d = victus();
    d.bios.serial = Some("ABC123".into());
    d.bios.has_serial = false;
    let text = serde_json::to_string(&d.for_capture()).unwrap();
    assert!(!text.contains("ABC123"));
    assert!(text.contains(r#""has_serial":true"#));
}
