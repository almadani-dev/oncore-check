//! بيطبع عينة JSON كل ثانيتين. للتشخيص وللمقارنة مع البرنامج الأصلي:  probe [عدد العينات]
use kamwatt_core::sensors::Sampler;
use std::time::{Duration, Instant};

fn main() {
    let n: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(5);
    let mut s = Sampler::new();
    eprintln!("{}", s.describe());
    for i in 0..n {
        let t = Instant::now();
        let x = s.read();
        let took = t.elapsed();
        println!("{}", serde_json::to_string(&x).unwrap());
        eprintln!("read took {:.1} ms", took.as_secs_f64() * 1000.0);
        if i + 1 < n {
            std::thread::sleep(Duration::from_secs(2).saturating_sub(took));
        }
    }
}
