//! سرعة الشحن/التفريغ من تغيّر شحنة البطارية.
//!
//! في لابتوبات (مثل HP Victus) ويندوز بيقول إن سرعة الشحن 0 وهي فعلياً بتشحن. عدّاد الشحنة نفسه
//! (RemainingCapacity) بيضل صحيح، فبنحسب السرعة منه: ميل آخر دقيقتين، مع تصحيح صغير بيخلّي
//! مجموع الطاقة المحسوبة يساوي الزيادة الفعلية بالشحنة. النافذة طويلة لأن العدّاد ممكن يوقف
//! 40 ثانية وبعدها يقفز 115 mWh مرة وحدة (انشاف على HP Victus قرب الامتلاء).
use crate::accounting::{Sample, NO_VALUE};
use std::collections::VecDeque;

const WINDOW: f64 = 120.0;
/// الدين (طاقة أول الثواني اللي ما انحسبت) بيتوزّع على 5 دقائق، فما بيبيّن كقفزة بالواط
const PAYBACK: f64 = 300.0;
const MIN_SPAN: f64 = 12.0;
/// بالتفريغ بنستنى أكثر: الرقم بيتعلّم منه العداد، فالدقة أهم من السرعة
const MIN_SPAN_DISCHARGE: f64 = 45.0;
const MAX_GAP: f64 = 20.0;
const MAX_W: f64 = 250.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    Charging,
    Discharging,
    Idle,
}

#[derive(Default)]
pub struct RateEstimator {
    flow: Option<Flow>,
    hist: VecDeque<(f64, f64)>,
    start_cap: f64,
    counted_mwh: f64,
    rate_mw: Option<f64>,
}

impl RateEstimator {
    /// طول النافذة (ثواني) اللي انحسبت منها آخر سرعة
    pub fn span(&self) -> f64 {
        self.hist.back().map_or(0.0, |b| b.0 - self.hist[0].0)
    }

    /// `t` بالثواني، و`cap` بالـ mWh. بيرجّع السرعة بالـ mW (موجبة دايماً)، أو None لحد ما تتجمّع قراءات كافية.
    pub fn update(&mut self, t: f64, cap: f64, flow: Flow) -> Option<f64> {
        let last = self.hist.back().copied();
        let jump = last.is_some_and(|(lt, lc)| (cap - lc).abs() > MAX_W * 1000.0 * (t - lt).max(0.0) / 3600.0 + 80.0);
        let gap = last.is_some_and(|(lt, _)| t <= lt || t - lt > MAX_GAP);
        if self.flow != Some(flow) || gap || jump {
            *self = Self { flow: Some(flow), start_cap: cap, ..Default::default() };
            self.hist.push_back((t, cap));
            return None;
        }
        if flow == Flow::Idle {
            self.hist.clear();
            self.hist.push_back((t, cap));
            return None;
        }
        let dt = t - last.map_or(t, |l| l.0);
        if let Some(r) = self.rate_mw {
            self.counted_mwh += r * dt / 3600.0;
        }
        self.hist.push_back((t, cap));
        while self.hist.len() > 2 && t - self.hist[0].0 > WINDOW {
            self.hist.pop_front();
        }
        if self.span() < if flow == Flow::Charging { MIN_SPAN } else { MIN_SPAN_DISCHARGE } {
            return None;
        }
        let sign = if flow == Flow::Charging { 1.0 } else { -1.0 };
        let slope = sign * slope(&self.hist) * 3600.0;
        // التفريغ ما بينعدّ طاقة، بنتعلّم منه بس: فما بدّه تصحيح
        let owed = if flow == Flow::Charging { cap - self.start_cap - self.counted_mwh } else { 0.0 };
        self.rate_mw = Some((slope + owed * 3600.0 / PAYBACK).clamp(0.0, MAX_W * 1000.0));
        self.rate_mw
    }
}

/// قراءة خام من البطارية. `rate_mw` كما بيعطيها ويندوز: موجب بالشحن، سالب بالتفريغ.
pub struct Battery {
    pub charging: bool,
    pub discharging: bool,
    pub remaining_mwh: f64,
    pub rate_mw: Option<f64>,
}

/// بيقرر من وين ناخذ السرعة: من ويندوز إذا بيعطيها، وإلا من تغيّر الشحنة.
#[derive(Default)]
pub struct BatteryTracker {
    rate: RateEstimator,
    /// ويندوز أعطى سرعة شحن حقيقية مرة: منضل نصدّقه
    charge_reported: bool,
}

impl BatteryTracker {
    pub fn fill(&mut self, s: &mut Sample, now: f64, online: bool, b: &Battery) {
        s.online = Some(online);
        s.charging = b.charging;
        s.discharging = b.discharging;
        s.battery_mwh = Some(b.remaining_mwh);
        let flow = match (online, b.charging) {
            (true, true) => Flow::Charging,
            (false, _) => Flow::Discharging,
            _ => Flow::Idle,
        };
        let from_capacity = self.rate.update(now, b.remaining_mwh, flow);
        let reported = b.rate_mw.filter(|r| r.abs() >= 1.0);
        match flow {
            Flow::Charging => {
                let r = reported.filter(|r| *r > 0.0);
                self.charge_reported |= r.is_some();
                s.charge_mw = if self.charge_reported { r.or(Some(0.0)) } else { from_capacity };
                s.discharge_mw = Some(NO_VALUE);
            }
            Flow::Discharging => {
                s.discharge_mw = reported.filter(|r| *r < 0.0).map(f64::abs);
                if s.discharge_mw.is_none() && from_capacity.is_some() {
                    s.discharge_mw = from_capacity;
                    s.discharge_window = Some(self.rate.span());
                }
            }
            Flow::Idle => {}
        }
    }
}

/// ميل خط أفضل ملاءمة (mWh لكل ثانية): أثبت من فرق نقطتين لأن العدّاد بيتحرّك بدرجات.
fn slope(h: &VecDeque<(f64, f64)>) -> f64 {
    let n = h.len() as f64;
    let (t0, c0) = h[0];
    let (mut st, mut sc, mut stt, mut stc) = (0.0, 0.0, 0.0, 0.0);
    for &(t, c) in h {
        let (t, c) = (t - t0, c - c0);
        st += t;
        sc += c;
        stt += t * t;
        stc += t * c;
    }
    let den = n * stt - st * st;
    if den.abs() < 1e-9 { 0.0 } else { (n * stc - st * sc) / den }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// عدّاد البطارية بيتحرّك بدرجات 11.55 mWh وبيتحدّث كل ~7 ثواني.
    fn stepped(true_mwh: f64) -> f64 {
        (true_mwh / 11.55).floor() * 11.55
    }

    #[test]
    fn steady_charge_is_found_and_energy_matches() {
        let mut e = RateEstimator::default();
        let (mut counted, mut last) = (0.0, None);
        for i in 0..300 {
            let t = i as f64 * 2.0;
            let seen = (t / 7.0).floor() * 7.0;
            last = e.update(t, stepped(30000.0 + 28000.0 * seen / 3600.0), Flow::Charging);
            counted += last.unwrap_or(0.0) * 2.0 / 3600.0;
        }
        let w = last.unwrap() / 1000.0;
        assert!((w - 28.0).abs() < 2.5, "{w}");
        let real = 28000.0 * 598.0 / 3600.0;
        assert!((counted - real).abs() < real * 0.02, "{counted} / {real}");
    }

    /// مثل القراءات الحقيقية قرب الامتلاء: 9 واط، والعدّاد بيقفز كل 15 لـ 45 ثانية
    #[test]
    fn rare_big_steps_still_add_up() {
        for minutes in [10, 30, 60] {
            let mut e = RateEstimator::default();
            let (mut counted, mut seen, mut next, mut k, mut worst) = (0.0, 0.0, 0.0, 0u32, 0.0f64);
            for i in 0..minutes * 30 {
                let t = i as f64 * 2.0;
                if t >= next {
                    seen = 9000.0 * t / 3600.0;
                    k += 1;
                    next = t + [15.0, 40.0, 22.0, 45.0, 30.0][k as usize % 5];
                }
                let r = e.update(t, 43000.0 + seen, Flow::Charging).unwrap_or(0.0);
                counted += r * 2.0 / 3600.0;
                if t > 300.0 {
                    worst = worst.max((r - 9000.0).abs());
                }
            }
            let real = 9000.0 * minutes as f64 / 60.0;
            assert!((counted - real).abs() < real * 0.06, "{minutes}د: {counted:.0} بدل {real:.0}");
            assert!(worst < 3500.0, "تذبذب {worst:.0} mW");
        }
    }

    #[test]
    fn discharge_is_positive_and_full_battery_is_zero() {
        let mut e = RateEstimator::default();
        let mut r = None;
        for i in 0..60 {
            r = e.update(i as f64 * 2.0, 40000.0 - 20000.0 * i as f64 * 2.0 / 3600.0, Flow::Discharging);
        }
        assert!((r.unwrap() - 20000.0).abs() < 300.0);
        let mut e = RateEstimator::default();
        for i in 0..60 {
            r = e.update(i as f64 * 2.0, 45000.0, Flow::Charging);
        }
        assert_eq!(r, Some(0.0));
    }

    #[test]
    fn windows_rate_wins_when_it_is_real() {
        let mut k = BatteryTracker::default();
        let mut s = Sample::default();
        let mut b = Battery { charging: true, discharging: false, remaining_mwh: 30000.0, rate_mw: Some(41000.0) };
        k.fill(&mut s, 0.0, true, &b);
        assert_eq!(s.charge_mw, Some(41000.0));
        b.rate_mw = Some(-22000.0);
        b.charging = false;
        let mut s = Sample::default();
        k.fill(&mut s, 2.0, false, &b);
        assert_eq!((s.discharge_mw, s.discharge_window), (Some(22000.0), None));
    }

    #[test]
    fn plug_change_gap_and_recalibration_restart() {
        let mut e = RateEstimator::default();
        for i in 0..20 {
            e.update(i as f64 * 2.0, 30000.0 + i as f64 * 15.0, Flow::Charging);
        }
        assert!(e.update(40.0, 30300.0, Flow::Discharging).is_none(), "تغيّر الشاحن");
        assert!(e.update(100.0, 30200.0, Flow::Discharging).is_none(), "نوم");
        assert!(e.update(102.0, 33000.0, Flow::Discharging).is_none(), "قفزة معايرة");
    }
}
