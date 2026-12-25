//! ما في كرت AMD على جهاز التطوير، فهاد بيفحص منطق القراءة على مكتبة وهمية بس، مش على كرت حقيقي.
use std::process::Command;

#[test]
fn discrete_card_counted_once_and_integrated_ignored() {
    let dir = std::env::temp_dir().join(format!("kamwatt-adl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dll = dir.join("fake_adl.dll");
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake_adl.rs");
    let ok = Command::new("rustc").args(["--edition=2021", "-o"]).arg(&dll).arg(src).status().unwrap().success();
    assert!(ok);
    assert_eq!(kamwatt_core::sensors::amd_read_with(&dll), Some((47.0, 65.0, Some(58.0))));
}
