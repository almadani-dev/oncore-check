//! بيمرّر عينات JSON من ملف على الحساب وبيطبع النتيجة لكل عينة (للمقارنة مع بايثون).
use kamwatt_core::accounting::{Calib, Meter, Sample};
use kamwatt_core::config::Config;
use serde_json::json;

fn main() {
    let path = std::env::args().nth(1).expect("replay <samples.jsonl>");
    let mut m = Meter::new(Config::default(), Default::default(), Calib::default(), 0.0);
    for line in std::fs::read_to_string(path).unwrap().lines().filter(|l| l.starts_with('{')) {
        let s: Sample = serde_json::from_str(line).unwrap();
        let i = m.process(&s, 0.0);
        println!("{}", json!({"i": i, "live": m.live, "other_w": m.calib.other_w, "total": m.total_wh}));
    }
    println!("{}", json!({"hours": m.hours, "total": m.total_wh, "n": m.calib.n, "slope": m.bright_slope(), "cycle": m.calib.cycle}));
}
