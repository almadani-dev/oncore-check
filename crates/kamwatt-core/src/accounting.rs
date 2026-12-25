//! الحساب: بيحوّل عينات القياس لطاقة من الحيط، موزّعة على الساعات.
//!
//! القاعدة: العداد بيحسب بس والجهاز على الشاحن. الطاقة اللي بتنصرف من البطارية بتنحسب لاحقاً مع الشحن.
//!   المعالج: عدّاد الطاقة (فرق قراءتين) أو تقدير من نسبة الاستخدام، ÷ كفاءة منظّم الجهد
//!   الكرت  : قراءة NVIDIA/AMD (تكامل شبه منحرف)، والنايم = صفر
//!   الشحن  : سرعة شحن البطارية ÷ كفاءة دارة الشحن
//!   الباقي : الشاشة والقطع، بيتعلّمه العداد من فترات البطارية مع أثر السطوع
//!   المجموع ÷ كفاءة الشاحن = السحب من الحيط
//!
//! المعادلات منقولة من PowerMeter (MIT, designibraheem-bot).
use crate::config::Config;
use chrono::{DateTime, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

/// قيمة ويندوز لـ «غير متاح»
pub const NO_VALUE: f64 = -2147483648.0;
/// فجوة أطول (نوم/تعليق) ما بتنحسب
pub const MAX_GAP: f64 = 20.0;
pub const VRM_EFF: f64 = 0.90;
pub const CHARGE_EFF: f64 = 0.95;
/// تقدير أولي: كل 1% سطوع ≈ 0.06 واط
pub const BRIGHT_SLOPE0: f64 = 0.06;
const RECENT_MAX: usize = 400;
/// كم ثانية بنتذكّر من سحب المعالج والكرت (أطول من نافذة تقدير البطارية)
const LOAD_KEEP: f64 = 180.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    /// ملي ثانية من 1970
    pub ts: Option<f64>,
    pub cpu_pwh: Option<f64>,
    pub cpu_mw: Option<f64>,
    pub cpu_util: Option<f64>,
    pub online: Option<bool>,
    pub charging: bool,
    pub discharging: bool,
    pub charge_mw: Option<f64>,
    pub discharge_mw: Option<f64>,
    /// موجود لما `discharge_mw` متوسط محسوب من الشحنة على آخر كذا ثانية، مش قراءة لحظية
    pub discharge_window: Option<f64>,
    pub battery_mwh: Option<f64>,
    pub battery_pct: Option<f64>,
    pub gpu_w: Option<f64>,
    pub gpu_util: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_sleep: Option<bool>,
    pub gpu_vendor: Option<String>,
    pub brightness: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hour {
    pub wh: f64,
    pub cpu: f64,
    pub gpu: f64,
    pub other: f64,
    pub chg: f64,
    pub sec: f64,
    pub peak: f64,
    pub min: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cycle {
    pub base_wh: f64,
    pub kilos: u32,
    pub acked: u32,
    pub warned: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScreenStats {
    pub b: f64,
    pub r: f64,
    pub bb: f64,
    pub br: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Calib {
    /// باقي الجهاز كما تعلّمه العداد
    pub other_w: Option<f64>,
    pub n: u64,
    pub cal_offset_w: f64,
    pub calibrated_at: Option<f64>,
    pub cycle: Cycle,
    pub scr: Option<ScreenStats>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Start,
    Plugged,
    Battery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CpuSource {
    Meter,
    Model,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Live {
    pub total_w: f64,
    pub cpu_w: f64,
    pub gpu_w: f64,
    pub other_w: f64,
    pub charge_w: f64,
    pub loss_w: f64,
    pub cpu_util: Option<f64>,
    pub gpu_util: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_sleep: Option<bool>,
    pub gpu_vendor: Option<String>,
    pub battery_pct: Option<f64>,
    pub brightness: Option<f64>,
    pub online: Option<bool>,
    pub charging: bool,
    pub discharging: bool,
    pub mode: Mode,
    pub cpu_source: Option<CpuSource>,
    pub updated: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Session {
    pub start: f64,
    pub wh: f64,
    pub sec: f64,
    pub peak: f64,
    pub min: Option<f64>,
    pub bat_sec: f64,
}

/// فترة قياس انحسبت (الجهاز على الشاحن)
#[derive(Clone, Debug, Serialize)]
pub struct Interval {
    pub t0: f64,
    pub t1: f64,
    pub dt: f64,
    pub total_wh: f64,
    pub cpu_wh: f64,
    pub gpu_wh: f64,
    pub other_wh: f64,
    pub chg_wh: f64,
    pub total_w: f64,
    pub cpu_w: f64,
    pub gpu_w: f64,
    pub other_w: f64,
    pub chg_w: f64,
    /// (عنوان، نص)
    pub alerts: Vec<(String, String)>,
}

#[derive(Clone, Default)]
struct Prev {
    t: Option<f64>,
    pwh: Option<f64>,
    gpu: Option<f64>,
    dis: Option<f64>,
    online: Option<bool>,
}

pub struct Meter {
    pub cfg: Config,
    pub hours: BTreeMap<String, Hour>,
    pub calib: Calib,
    pub live: Live,
    pub sess: Session,
    pub recent: VecDeque<(f64, f64)>,
    pub total_wh: f64,
    prev: Prev,
    /// (بداية، نهاية، واط المعالج والكرت) لآخر دقايق
    loads: VecDeque<(f64, f64, f64)>,
}

pub fn local(t: f64) -> DateTime<Local> {
    Local.timestamp_millis_opt((t * 1000.0).floor() as i64).single().unwrap_or_else(Local::now)
}

pub fn hour_key(t: f64) -> String {
    local(t).format("%Y-%m-%d %H").to_string()
}

/// بداية الساعة اللي بعد `t`
fn next_hour(t: f64) -> f64 {
    let d = local(t);
    let into = (d.minute() * 60 + d.second()) as f64 + t.rem_euclid(1.0);
    t - into + 3600.0
}

fn valid(v: Option<f64>) -> Option<f64> {
    v.filter(|v| *v != NO_VALUE && *v > 0.0)
}

impl Meter {
    pub fn new(cfg: Config, hours: BTreeMap<String, Hour>, calib: Calib, now: f64) -> Self {
        let total_wh = hours.values().map(|h| h.wh).sum();
        let sess = Session { start: now, ..Default::default() };
        Self { cfg, hours, calib, live: Live::default(), sess, recent: VecDeque::new(), total_wh, prev: Prev::default(), loads: VecDeque::new() }
    }

    /// كفاءة الشاحن حسب الحمل: أقل بالأحمال الخفيفة
    pub fn charger_eff(&self, dc_w: f64) -> f64 {
        let frac = dc_w.max(0.0) / self.cfg.charger_watts.max(30.0);
        (self.cfg.charger_efficiency - 0.10 * (-frac / 0.12).exp()).max(0.5)
    }

    /// أثر السطوع (واط لكل 1%)
    pub fn bright_slope(&self) -> f64 {
        let Some(st) = &self.calib.scr else { return BRIGHT_SLOPE0 };
        let var = st.bb - st.b * st.b;
        let cov = st.br - st.b * st.r;
        let lam = 100.0;
        ((cov + BRIGHT_SLOPE0 * lam) / (var.max(0.0) + lam)).clamp(0.0, 0.2)
    }

    fn learn_other(&mut self, residual: f64, bright: Option<f64>) {
        let c = &mut self.calib;
        c.other_w = Some(c.other_w.map_or(residual, |old| old * 0.98 + residual * 0.02));
        c.n += 1;
        let Some(b) = bright else { return };
        match &mut c.scr {
            None => c.scr = Some(ScreenStats { b, r: residual, bb: b * b, br: b * residual }),
            Some(st) => {
                let a = 0.01;
                st.b += a * (b - st.b);
                st.r += a * (residual - st.r);
                st.bb += a * (b * b - st.bb);
                st.br += a * (b * residual - st.br);
            }
        }
    }

    pub fn other_watts_now(&self) -> f64 {
        let mut base = self.calib.other_w.unwrap_or(self.cfg.other_watts);
        if let (Some(_), Some(st), Some(b)) = (self.calib.other_w, &self.calib.scr, self.live.brightness) {
            base += self.bright_slope() * (b - st.b);
        }
        (base + self.calib.cal_offset_w).max(0.3)
    }

    /// تحذير عند 90% وتنبيه عند الوصول
    fn check_cycle(&mut self) -> Vec<(String, String)> {
        let (target, cost) = (self.cfg.target_wh(), self.cfg.alert_kwh * self.cfg.price_per_kwh);
        let c = &mut self.calib.cycle;
        let mut out = vec![];
        let mut prog = self.total_wh - c.base_wh;
        if prog >= 0.9 * target && prog < target && !c.warned {
            c.warned = true;
            out.push((
                "قرّبت على الكيلو".into(),
                format!("باقي {:.1} واط ساعة وتوصل {} كيلوواط ساعة", target - prog, self.cfg.alert_kwh),
            ));
        }
        while prog >= target {
            c.base_wh += target;
            c.kilos += 1;
            c.warned = false;
            prog = self.total_wh - c.base_wh;
            out.push((
                "وصلت الكيلو ⚡".into(),
                format!(
                    "استهلكت {} كيلوواط ساعة (المرة رقم {}) — التكلفة {:.2} {}",
                    self.cfg.alert_kwh, c.kilos, cost, self.cfg.currency
                ),
            ));
        }
        out
    }

    pub fn reset_cycle(&mut self) {
        self.calib.cycle = Cycle { base_wh: self.total_wh, ..Default::default() };
    }

    pub fn ack_cycle(&mut self) {
        self.calib.cycle.acked = self.calib.cycle.kilos;
    }

    /// بيضبط «باقي الجهاز» ليطابق قراءة قابس ذكي عند الحيط
    pub fn calibrate(&mut self, wall_w: f64, now: f64) -> Result<String, String> {
        if self.live.mode != Mode::Plugged {
            return Err("المعايرة تحتاج الجهاز موصول بالشاحن".into());
        }
        if !(5.0..=500.0).contains(&wall_w) {
            return Err("القراءة خارج المعقول (5–500 واط)".into());
        }
        let since = self.live.updated - 30.0;
        let pts: Vec<f64> = self.recent.iter().filter(|p| p.0 >= since).map(|p| p.1).collect();
        let before = if pts.is_empty() { self.live.total_w } else { pts.iter().sum::<f64>() / pts.len() as f64 };
        let e = self.charger_eff(wall_w * self.cfg.charger_efficiency);
        self.calib.cal_offset_w =
            (self.calib.cal_offset_w + (wall_w - before) * e).min(150.0).max(-self.cfg.other_watts);
        self.calib.calibrated_at = Some(now);
        Ok(format!("تمت المعايرة: العداد كان {before:.1} واط (متوسط 30 ث) والقابس {wall_w:.1} واط"))
    }

    pub fn reset_calibration(&mut self) {
        self.calib.cal_offset_w = 0.0;
        self.calib.calibrated_at = None;
    }

    /// بيوزّع الفترة على الساعات (بتنقسم عند حدود الساعة)
    fn split_add(&mut self, i: &Interval) {
        let span = i.t1 - i.t0;
        let mut t = i.t0;
        while t < i.t1 - 1e-6 {
            let end = i.t1.min(next_hour(t));
            let frac = (end - t) / span;
            let h = self.hours.entry(hour_key(t)).or_default();
            h.wh += i.total_wh * frac;
            h.cpu += i.cpu_wh * frac;
            h.gpu += i.gpu_wh * frac;
            h.other += i.other_wh * frac;
            h.chg += i.chg_wh * frac;
            h.sec += end - t;
            h.peak = h.peak.max(i.total_w);
            h.min = Some(h.min.map_or(i.total_w, |m| m.min(i.total_w)));
            t = end;
        }
    }

    fn cpu_energy(&self, s: &Sample, p: &Prev, dt: f64) -> (f64, CpuSource) {
        let mw = s.cpu_mw.unwrap_or(0.0);
        if s.cpu_pwh.is_none() && mw == 0.0 {
            let util = self.live.cpu_util.unwrap_or(0.0).min(100.0);
            let (lo, hi) = (self.cfg.cpu_idle_watts, self.cfg.cpu_max_watts);
            return ((lo + (hi - lo) * util / 100.0) * dt / 3600.0, CpuSource::Model);
        }
        if let (Some(now), Some(before)) = (s.cpu_pwh, p.pwh) {
            if now >= before {
                return ((now - before) / 1e12, CpuSource::Meter);
            }
        }
        (mw / 1000.0 * dt / 3600.0, CpuSource::Meter) // العدّاد انصفّر: القراءة اللحظية
    }

    /// متوسط سحب المعالج والكرت على آخر `window` ثانية، بنفس أوزان ميل البطارية
    /// (الميل بيتأثر بنص النافذة أكثر من أطرافها).
    fn load_over(&self, now: f64, window: f64) -> Option<f64> {
        let from = now - window;
        let (mut sum, mut weight) = (0.0, 0.0);
        for &(a, b, w) in &self.loads {
            let mid = (a + b) / 2.0;
            if mid > from {
                let k = (mid - from) * (now - mid) * (b - a);
                sum += w * k;
                weight += k;
            }
        }
        (weight > 0.0).then(|| sum / weight)
    }

    /// قراءة متقطّعة (إعادة تشغيل الحساسات): الفترة الجاية بتبدأ من جديد
    pub fn forget_previous(&mut self) {
        self.prev = Prev::default();
    }

    /// بيستقبل عينة. بيرجّع الفترة إذا انحسبت، أو None (بداية، فجوة، أو على البطارية).
    pub fn process(&mut self, s: &Sample, clock: f64) -> Option<Interval> {
        let now = s.ts.filter(|t| *t > 0.0).map_or(clock, |t| t / 1000.0);
        let gpu_w = s.gpu_w.unwrap_or(0.0);
        let online = s.online.unwrap_or(true); // بدون بطارية (مكتبي) = على الكهربا دايماً
        let dis = valid(s.discharge_mw);

        let next = Prev {
            t: Some(now),
            pwh: s.cpu_pwh,
            gpu: Some(gpu_w),
            dis: if online { None } else { dis },
            online: Some(online),
        };
        let p = std::mem::replace(&mut self.prev, next);

        let l = &mut self.live;
        for (slot, v) in [
            (&mut l.cpu_util, s.cpu_util),
            (&mut l.gpu_util, s.gpu_util),
            (&mut l.gpu_temp, s.gpu_temp),
            (&mut l.battery_pct, s.battery_pct),
            (&mut l.brightness, s.brightness),
        ] {
            if v.is_some() {
                *slot = v;
            }
        }
        if s.gpu_vendor.is_some() {
            l.gpu_vendor = s.gpu_vendor.clone();
        }
        l.gpu_sleep = s.gpu_w.map(|_| s.gpu_sleep.unwrap_or(false));
        l.online = Some(online);
        l.charging = s.charging;
        l.discharging = s.discharging;
        l.updated = now;

        let dt = now - p.t?;
        if dt <= 0.0 || dt > MAX_GAP {
            return None;
        }

        let (cpu_wh, source) = self.cpu_energy(s, &p, dt);
        let cpu_w = cpu_wh * 3600.0 / dt;
        let gpu_avg = p.gpu.map_or(gpu_w, |g| (g + gpu_w) / 2.0);
        let gpu_wh = gpu_avg * dt / 3600.0;
        let load = cpu_w / VRM_EFF + gpu_avg;
        self.loads.push_back((now - dt, now, load));
        while self.loads.front().is_some_and(|l| now - l.0 > LOAD_KEEP) {
            self.loads.pop_front();
        }

        // على البطارية: ما بنعدّ. بنعرض السحب وبنتعلّم منه «باقي الجهاز»
        if !online || p.online != Some(true) {
            let batt_w = if let (Some(d), Some(window)) = (dis, s.discharge_window) {
                // سحب البطارية متوسط دقيقتين، فبنطرح منه متوسط الحمل على نفس المدة مش آخر ثانيتين
                let rest = (d / 1000.0 - self.load_over(now, window).unwrap_or(load)).max(0.0);
                self.learn_other(rest, s.brightness);
                rest + load
            } else if let Some(d) = dis {
                let d = d / 1000.0;
                let w = p.dis.map_or(d, |x| (x / 1000.0 + d) / 2.0);
                self.learn_other((w - cpu_w / VRM_EFF - gpu_avg).max(0.0), s.brightness);
                w
            } else {
                cpu_w / VRM_EFF + gpu_avg + self.other_watts_now()
            };
            let l = &mut self.live;
            l.total_w = batt_w;
            l.cpu_w = cpu_w;
            l.gpu_w = gpu_avg;
            l.other_w = (batt_w - cpu_w - gpu_avg).max(0.0);
            l.charge_w = 0.0;
            l.mode = Mode::Battery;
            l.cpu_source = Some(source);
            self.sess.bat_sec += dt;
            return None;
        }

        // على الشاحن: السحب من الحيط
        let charge_dc = if s.charging { valid(s.charge_mw).unwrap_or(0.0) / 1000.0 } else { 0.0 };
        let dc_wh = cpu_wh / VRM_EFF + gpu_wh + (self.other_watts_now() + charge_dc / CHARGE_EFF) * dt / 3600.0;
        let e = self.charger_eff(dc_wh * 3600.0 / dt);
        let total_wh = dc_wh / e;
        let chg_wh = charge_dc * dt / 3600.0 / CHARGE_EFF / e;
        let other_wh = (total_wh - cpu_wh - gpu_wh - chg_wh).max(0.0);
        let per_h = 3600.0 / dt;
        let mut i = Interval {
            t0: p.t?,
            t1: now,
            dt,
            total_wh,
            cpu_wh,
            gpu_wh,
            other_wh,
            chg_wh,
            total_w: total_wh * per_h,
            cpu_w,
            gpu_w: gpu_avg,
            other_w: other_wh * per_h,
            chg_w: chg_wh * per_h,
            alerts: vec![],
        };
        self.split_add(&i);
        self.total_wh += total_wh;
        let l = &mut self.live;
        l.total_w = i.total_w;
        l.cpu_w = cpu_w;
        l.gpu_w = gpu_avg;
        l.other_w = i.other_w;
        l.charge_w = i.chg_w;
        l.loss_w = (total_wh - dc_wh) * per_h + cpu_w * (1.0 / VRM_EFF - 1.0);
        l.mode = Mode::Plugged;
        l.cpu_source = Some(source);
        self.recent.push_back((now, i.total_w));
        if self.recent.len() > RECENT_MAX {
            self.recent.pop_front();
        }
        let ss = &mut self.sess;
        ss.wh += total_wh;
        ss.sec += dt;
        ss.peak = ss.peak.max(i.total_w);
        ss.min = Some(ss.min.map_or(i.total_w, |m| m.min(i.total_w)));
        i.alerts = self.check_cycle();
        Some(i)
    }

    fn agg(&self, prefix: &str) -> Hour {
        let mut a = Hour::default();
        for (_, h) in self.hours.range(prefix.to_string()..).take_while(|(k, _)| k.starts_with(prefix)) {
            a.wh += h.wh;
            a.cpu += h.cpu;
            a.gpu += h.gpu;
            a.chg += h.chg;
            a.sec += h.sec;
            a.peak = a.peak.max(h.peak);
        }
        a
    }

    pub fn today_wh(&self, now: f64) -> f64 {
        self.agg(&hour_key(now)[..10]).wh
    }

    /// (التاريخ، واط ساعة) لآخر `days` يوم، والفاضي بصفر
    pub fn daily(&self, days: i64, now: f64) -> Vec<(String, f64)> {
        let today = local(now).date_naive();
        (0..days)
            .rev()
            .map(|i| {
                let d = (today - chrono::Duration::days(i)).format("%Y-%m-%d").to_string();
                let wh = self.agg(&d).wh;
                (d, wh)
            })
            .collect()
    }

    /// كل شي بتحتاجه الواجهة، بيتحدّث كل ثانية
    pub fn snapshot(&self, now: f64) -> Value {
        let key = hour_key(now);
        let (today, month) = (self.agg(&key[..10]), self.agg(&key[..7]));
        let avg = |h: &Hour| if h.sec > 0.0 { h.wh * 3600.0 / h.sec } else { 0.0 };
        let part = |h: &Hour| json!({"wh": h.wh, "avg_w": avg(h), "peak": h.peak});
        let hours: Vec<Value> = self
            .hours
            .range(key[..10].to_string()..)
            .take_while(|(k, _)| k.starts_with(&key[..10]))
            .map(|(k, h)| json!({"hour": k, "wh": h.wh, "sec": h.sec}))
            .collect();
        let c = &self.calib.cycle;
        json!({
            "now": self.live,
            "current_hour_key": key,
            "today": part(&today),
            "month": part(&month),
            "daily": self.daily(30, now).into_iter().map(|d| d.1).collect::<Vec<_>>(),
            "rows": hours,
            "total_wh": self.total_wh,
            "cycle": {"progress_wh": self.total_wh - c.base_wh, "target_wh": self.cfg.target_wh(), "kilos": c.kilos, "acked": c.acked},
            "session": self.sess,
            "cfg": self.cfg,
            "calibration": {"offset_w": self.calib.cal_offset_w, "learned_other_w": self.calib.other_w},
            "accuracy": self.accuracy(today.wh, today.cpu + today.gpu + today.chg),
        })
    }

    fn accuracy(&self, day_wh: f64, measured_wh: f64) -> Value {
        let model = self.live.cpu_source == Some(CpuSource::Model);
        let no_battery = self.live.mode == Mode::Plugged && self.live.battery_pct.is_none();
        let (level, note) = if self.calib.calibrated_at.is_some() {
            ("excellent", "معايَر بقابس ذكي")
        } else if model {
            ("approx", "جهازك ما فيه عدّاد طاقة للمعالج، فبيتقدّر من نسبة الاستخدام")
        } else if self.calib.n >= 150 {
            ("high", "تعلّم سحب الشاشة والقطع من البطارية")
        } else if no_battery {
            ("good", "جهاز بدون بطارية: للدقة الأعلى استخدم المعايرة بقابس ذكي")
        } else {
            ("good", "بتزيد الدقة لحالها لما تشتغل شوي على البطارية (بيتعلّم سحب الشاشة)")
        };
        // بدون عدّاد للمعالج رقمه تقدير، فما بنعدّه «مقاس»
        let measured = if model { None } else { (day_wh > 0.0).then(|| measured_wh / day_wh * 100.0) };
        json!({"level": level, "note": note, "learn_n": self.calib.n, "measured_pct": measured})
    }
}
