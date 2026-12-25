//! الإعدادات وقراءة/كتابة ملفات JSON.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// سعر الكيلوواط ساعة
    pub price_per_kwh: f64,
    pub currency: String,
    /// هدف شريط الكيلو
    pub alert_kwh: f64,
    /// تقدير الشاشة وباقي القطع قبل ما يتعلّمها العداد
    pub other_watts: f64,
    /// أعلى كفاءة للشاحن (بالأحمال المتوسطة)
    pub charger_efficiency: f64,
    /// قدرة الشاحن المكتوبة عليه (لمنحنى الكفاءة)
    pub charger_watts: f64,
    /// فقط للأجهزة بدون عدّاد طاقة للمعالج: السحب وهو خامل / بأقصى حمل
    pub cpu_idle_watts: f64,
    pub cpu_max_watts: f64,
    /// شكل الواجهة: auto (حسب ويندوز)، dark (ليلي)، ice (ثلجي)
    pub theme: String,
    /// خلّص شاشة البداية (السعر والعملة)
    pub setup_done: bool,
    /// انعرض إشعار «البرنامج لسا شغال جنب الساعة»
    pub hide_notice_shown: bool,
}

pub const THEMES: [&str; 3] = ["auto", "dark", "ice"];

/// غلط بإدخال المستخدم، ومعه اسم الحقل عشان الرسالة تطلع تحته
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InputError {
    pub field: String,
    pub msg: String,
}

impl InputError {
    pub fn new(field: &str, msg: impl Into<String>) -> Self {
        Self { field: field.into(), msg: msg.into() }
    }
}

impl From<String> for InputError {
    fn from(msg: String) -> Self {
        Self::new("", msg)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            price_per_kwh: 0.6,
            currency: "₪".into(),
            alert_kwh: 1.0,
            other_watts: 14.0,
            charger_efficiency: 0.90,
            charger_watts: 150.0,
            cpu_idle_watts: 4.0,
            cpu_max_watts: 45.0,
            theme: "auto".into(),
            setup_done: false,
            hide_notice_shown: false,
        }
    }
}

impl Config {
    pub fn target_wh(&self) -> f64 {
        self.alert_kwh * 1000.0
    }

    /// ملف معدّل باليد ممكن يكون فيه قيم بتخرّب الحساب (صفر، سالب): نرجّعها للأصل.
    pub fn sanitized(mut self) -> Self {
        let d = Self::default();
        let fix = |v: &mut f64, lo: f64, hi: f64, def: f64| {
            if !v.is_finite() || *v < lo || *v > hi {
                *v = def
            }
        };
        fix(&mut self.price_per_kwh, 0.0001, 1000.0, d.price_per_kwh);
        fix(&mut self.alert_kwh, 0.01, 1000.0, d.alert_kwh);
        fix(&mut self.other_watts, 0.0, 500.0, d.other_watts);
        fix(&mut self.charger_efficiency, 0.5, 1.0, d.charger_efficiency);
        fix(&mut self.charger_watts, 10.0, 2000.0, d.charger_watts);
        fix(&mut self.cpu_idle_watts, 0.0, 200.0, d.cpu_idle_watts);
        fix(&mut self.cpu_max_watts, 1.0, 1000.0, d.cpu_max_watts);
        if self.currency.trim().is_empty() {
            self.currency = d.currency;
        }
        if !THEMES.contains(&self.theme.as_str()) {
            self.theme = d.theme;
        }
        self
    }

    /// يطبّق تعديلات من شاشة الإعدادات بعد التحقق. يا بتنجح كلها يا ما بيتغيّر شي.
    pub fn apply(&mut self, changes: &serde_json::Map<String, Value>) -> Result<(), InputError> {
        let mut next = self.clone();
        let mut any = false;
        for (key, value) in changes {
            let text = match value {
                Value::String(s) => s.trim().to_string(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if key == "currency" {
                if text.is_empty() {
                    return Err(InputError::new(key, "اكتب العملة، مثل ₪"));
                }
                next.currency = text.chars().take(8).collect();
                any = true;
                continue;
            }
            let (slot, lo, hi, example) = match key.as_str() {
                "price_per_kwh" => (&mut next.price_per_kwh, 0.0001, 1000.0, "0.6"),
                "alert_kwh" => (&mut next.alert_kwh, 0.01, 1000.0, "1"),
                "charger_watts" => (&mut next.charger_watts, 10.0, 2000.0, "150"),
                _ => continue,
            };
            let v = parse_number(&text).ok_or_else(|| InputError::new(key, format!("اكتب رقم، مثل {example}")))?;
            if !(lo..=hi).contains(&v) {
                return Err(InputError::new(key, format!("لازم يكون بين {lo} و {hi}")));
            }
            *slot = v;
            any = true;
        }
        if !any {
            return Err(InputError::new("", "ما في شي يتغيّر"));
        }
        *self = next;
        Ok(())
    }
}

/// بيقبل الأرقام العربية (٠٫٦) والفاصلة بدل النقطة.
pub fn parse_number(text: &str) -> Option<f64> {
    let s: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
            '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
            ',' | '٫' => '.',
            c => c,
        })
        .collect();
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// ملف ناقص = القيمة الافتراضية. ملف تالف = بنحتفظ بنسخة ‎.bad وما بنكتب فوقه.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = fs::read(path) else { return T::default() };
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(_) => {
            let _ = fs::rename(path, path.with_extension("json.bad"));
            T::default()
        }
    }
}

/// كتابة آمنة: ملف مؤقت بعدين تبديل، فانقطاع الكهربا ما بيخرّب الملف.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    use io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(value)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}
