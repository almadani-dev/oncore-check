use kamwatt_core::accounting::{Calib, Interval, Meter, Mode, Sample, NO_VALUE};
use kamwatt_core::battery::{Battery, BatteryTracker};
use kamwatt_core::config::{load_json, parse_number, save_json, Config};
use kamwatt_core::store::Store;
use serde_json::json;
use std::path::PathBuf;

const T0: f64 = 1_790_000_100.0;

fn meter() -> Meter {
    Meter::new(Config::default(), Default::default(), Calib::default(), T0)
}

fn sample(t: f64, watts: f64) -> Sample {
    Sample {
        ts: Some(t * 1000.0),
        cpu_pwh: Some(1e12 + (t - T0) * watts / 3600.0 * 1e12),
        cpu_mw: Some(watts * 1000.0),
        online: Some(true),
        battery_pct: Some(80.0),
        ..Default::default()
    }
}

fn run(m: &mut Meter, from: f64, n: usize, watts: f64, f: impl Fn(&mut Sample)) -> Vec<Interval> {
    (0..n)
        .filter_map(|i| {
            let mut s = sample(from + i as f64 * 2.0, watts);
            f(&mut s);
            m.process(&s, 0.0)
        })
        .collect()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kamwatt-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn charging_adds_to_wall_draw() {
    let (mut a, mut b) = (meter(), meter());
    let plain = run(&mut a, T0, 5, 20.0, |_| {});
    let chg = run(&mut b, T0, 5, 20.0, |s| {
        s.charging = true;
        s.charge_mw = Some(28000.0);
    });
    let extra = chg[3].total_w - plain[3].total_w;
    assert!((30.0..36.0).contains(&extra), "28 واط بالبطارية ≈ 33 من الحيط، طلع {extra}");
}

#[test]
fn battery_time_is_not_billed_but_teaches_the_screen() {
    let mut m = meter();
    let got = run(&mut m, T0, 200, 10.0, |s| {
        s.online = Some(false);
        s.discharging = true;
        s.discharge_mw = Some(25000.0);
        s.brightness = Some(50.0);
    });
    assert!(got.is_empty() && m.total_wh == 0.0 && m.live.mode == Mode::Battery);
    assert!((m.calib.other_w.unwrap() - (25.0 - 10.0 / 0.9)).abs() < 0.01);
    assert!(m.calib.n >= 150);
}

#[test]
fn sleep_gap_and_clock_going_back_are_ignored() {
    let mut m = meter();
    run(&mut m, T0, 3, 20.0, |_| {});
    let before = m.total_wh;
    assert!(m.process(&sample(T0 + 3600.0, 20.0), 0.0).is_none());
    assert!(m.process(&sample(T0 + 100.0, 20.0), 0.0).is_none());
    assert_eq!(before, m.total_wh);
}

#[test]
fn kilo_bar_warns_once_then_alerts_once() {
    let mut m = meter();
    m.cfg.alert_kwh = 0.01;
    let mut alerts = vec![];
    for i in run(&mut m, T0, 400, 60.0, |_| {}) {
        alerts.extend(i.alerts.into_iter().map(|a| a.0));
    }
    let first: Vec<_> = alerts.iter().take(2).map(|a| a.contains("قرّبت")).collect();
    assert_eq!(first, [true, false], "{alerts:?}");
    m.ack_cycle();
    assert_eq!(m.calib.cycle.acked, m.calib.cycle.kilos);
    m.reset_cycle();
    assert_eq!((m.calib.cycle.kilos, m.calib.cycle.base_wh), (0, m.total_wh));
}

#[test]
fn calibration_matches_the_smart_plug() {
    let mut m = meter();
    let w = run(&mut m, T0, 20, 20.0, |_| {}).last().unwrap().total_w;
    m.calibrate(w + 10.0, T0).unwrap();
    let after = run(&mut m, T0 + 40.0, 5, 20.0, |_| {}).last().unwrap().total_w;
    assert!((after - w - 10.0).abs() < 0.6, "{after} / {w}");
    assert!(m.calibrate(2000.0, T0).is_err());
    m.reset_calibration();
    assert_eq!(m.calib.cal_offset_w, 0.0);
}

#[test]
fn settings_are_all_or_nothing() {
    let mut c = Config::default();
    let ok = json!({"price_per_kwh": "٠٫٧", "currency": " JOD ", "alert_kwh": 2, "hack": 1});
    c.apply(ok.as_object().unwrap()).unwrap();
    assert_eq!((c.price_per_kwh, c.currency.as_str(), c.alert_kwh), (0.7, "JOD", 2.0));
    let before = c.clone();
    for bad in [json!({"currency": "X", "price_per_kwh": -1}), json!({"alert_kwh": "abc"}), json!({"currency": "  "}), json!({"port": 1}), json!({"price_per_kwh": "nan"})] {
        assert!(c.apply(bad.as_object().unwrap()).is_err(), "{bad}");
    }
    assert_eq!(c, before);
    let e = c.apply(json!({"price_per_kwh": "0.5", "charger_watts": "كثير"}).as_object().unwrap()).unwrap_err();
    assert_eq!(e.field, "charger_watts", "الغلط لازم يطلع تحت حقله");
    assert_eq!(parse_number("0,55"), Some(0.55));
}

#[test]
fn broken_files_are_kept_aside() {
    let d = tmp("cfg");
    let p = d.join("config.json");
    std::fs::write(&p, "\u{feff}{\"price_per_kwh\": 0.5}").unwrap();
    assert_eq!(load_json::<Config>(&p).price_per_kwh, 0.5);
    std::fs::write(&p, "{\"price_per").unwrap();
    assert_eq!(load_json::<Config>(&p), Config::default());
    assert!(d.join("config.json.bad").exists());
    let odd = Config { charger_watts: 0.0, charger_efficiency: 9.0, theme: "neon".into(), ..Default::default() };
    assert_eq!(odd.sanitized(), Config::default());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn survives_restart_without_losing_or_doubling() {
    let d = tmp("restart");
    let mut m = meter();
    let mut st = Store::open(&d.join("meter.db")).unwrap();
    for i in run(&mut m, T0, 200, 30.0, |_| {}) {
        st.record(&i);
    }
    st.flush().unwrap();
    st.flush().unwrap();
    assert!((st.minutes_total_wh().unwrap() - m.total_wh).abs() < 1e-9);
    save_json(&d.join("hourly.json"), &m.hours).unwrap();
    save_json(&d.join("state.json"), &m.calib).unwrap();
    let back = Meter::new(Config::default(), load_json(&d.join("hourly.json")), load_json(&d.join("state.json")), T0);
    assert!((back.total_wh - m.total_wh).abs() < 1e-9);
    let now = T0 + 400.0;
    let pts = st.series(3600.0, now).unwrap();
    assert!(!pts.is_empty() && pts.iter().all(|p| p.w > 30.0 && p.cpu.is_some()));
    let long = st.series(86400.0, now).unwrap();
    assert!(!long.is_empty() && long[0].cpu.is_none() && (long[0].w - pts[0].w).abs() < 1.0);
    st.prune(now + 5.0 * 86400.0).unwrap();
    assert!(st.series(3600.0, now).unwrap().is_empty());
    drop(st);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn snapshot_has_what_the_window_reads() {
    let mut m = meter();
    run(&mut m, T0, 10, 20.0, |s| s.discharge_mw = Some(NO_VALUE));
    let v = m.snapshot(T0 + 20.0);
    assert_eq!(v["now"]["mode"], "plugged");
    assert_eq!(v["now"]["cpu_source"], "meter");
    assert_eq!(v["daily"].as_array().unwrap().len(), 30);
    assert!((v["today"]["wh"].as_f64().unwrap() - m.total_wh).abs() < 1e-9);
    assert!(v["accuracy"]["measured_pct"].as_f64().unwrap() > 10.0);
}

/// بطارية ويندوز ما بيعطي سرعة تفريغها، والمعالج بيقفز 40 واط 10 ثواني كل دقيقة.
/// «الباقي» الحقيقي 10 واط، ولازم العداد يتعلّمه بدون ما القفزات ترفعه.
#[test]
fn bursty_load_does_not_inflate_the_learned_screen() {
    let (mut m, mut bat) = (meter(), BatteryTracker::default());
    let (mut used, mut cpu_pwh, mut shown) = (0.0, 1e12, vec![]);
    for i in 0..900 {
        let t = T0 + i as f64 * 2.0;
        let cpu = if i % 30 < 5 { 40.0 } else { 4.0 };
        used += (cpu / 0.9 + 10.0) * 2.0 / 3.6;
        cpu_pwh += cpu * 2.0 / 3600.0 * 1e12;
        let mut s = sample(t, cpu);
        s.cpu_pwh = Some(cpu_pwh);
        let remaining_mwh = ((50000.0 - used) / 11.55).floor() * 11.55;
        bat.fill(&mut s, t, false, &Battery { charging: false, discharging: true, remaining_mwh, rate_mw: Some(0.0) });
        m.process(&s, 0.0);
        if i > 450 {
            shown.push((m.live.total_w - (cpu / 0.9 + 10.0)).abs());
        }
    }
    let got = m.calib.other_w.unwrap();
    let off = shown.iter().sum::<f64>() / shown.len() as f64;
    assert!((got - 10.0).abs() < 1.0, "تعلّم {got:.2} بدل 10، وخطأ الواط المعروض {off:.1}");
    assert!(off < 3.0, "الواط المعروض على البطارية غلطان بـ {off:.1}");
}
