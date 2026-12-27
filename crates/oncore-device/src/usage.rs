//! استهلاك النت: أرقام ويندوز نفسه، مجموعة حسب المدة والبرنامج والباقة. بدون أي نداء لويندوز.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::iter::Sum;
use std::ops::Add;

/// ويندوز بيحفظ شهرين
pub const DAYS: usize = 60;
/// من هون منّبه
pub const NEAR: f64 = 80.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    pub down: u64,
    pub up: u64,
}

impl Amount {
    pub fn total(self) -> u64 {
        self.down + self.up
    }
}

impl Add for Amount {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self { down: self.down + o.down, up: self.up + o.up }
    }
}

impl Sum for Amount {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), Add::add)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Wifi,
    Mobile,
    Cable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Network {
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    /// الأقدم أول، والأخير اليوم
    pub days: Vec<Amount>,
}

fn last(days: &[Amount], n: usize) -> &[Amount] {
    &days[days.len().saturating_sub(n)..]
}

impl Network {
    pub fn used(&self, days: usize) -> Amount {
        last(&self.days, days).iter().copied().sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct App {
    /// فاضي: ويندوز ما بيعرف لمين
    pub name: String,
    pub amount: Amount,
}

/// باقة المستخدم. الجيجا 1024 مثل ما ويندوز بيعدّها
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub gb: f64,
    /// يوم التجديد بالشهر
    pub day: u32,
    /// فاضي: كل الشبكات
    pub network: Option<String>,
}

impl Limit {
    pub fn valid(&self) -> bool {
        (0.1..=100_000.0).contains(&self.gb) && (1..=31).contains(&self.day)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub networks: Vec<Network>,
    /// ‏(السنة، الشهر، اليوم) عند الجهاز
    pub today: (i32, u32, u32),
    pub limit: Option<Limit>,
}

/// وين وصلنا بالباقة
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycle {
    pub used: u64,
    pub size: u64,
    /// أيام لحد التجديد، ومعها اليوم
    pub days_left: u32,
}

impl Cycle {
    pub fn pct(self) -> f64 {
        self.used as f64 * 100.0 / self.size.max(1) as f64
    }

    pub fn left(self) -> u64 {
        self.size.saturating_sub(self.used)
    }

    pub fn per_day(self) -> u64 {
        self.left() / self.days_left.max(1) as u64
    }
}

impl Usage {
    /// كل يوم من آخر `n` يوم، من كل الشبكات
    pub fn days(&self, n: usize) -> Vec<Amount> {
        let n = n.min(DAYS);
        let mut all = vec![Amount::default(); n];
        for net in &self.networks {
            for (sum, day) in all.iter_mut().rev().zip(net.days.iter().rev()) {
                *sum = *sum + *day;
            }
        }
        all
    }

    pub fn cycle(&self) -> Option<Cycle> {
        let l = self.limit.as_ref()?;
        let (gone, days_left) = renewal(self.today, l.day);
        let wanted = self.networks.iter().filter(|n| l.network.as_ref().is_none_or(|w| *w == n.name));
        Some(Cycle { used: wanted.map(|n| n.used(gone as usize).total()).sum(), size: (l.gb * (1u64 << 30) as f64) as u64, days_left })
    }
}

fn month_length(y: i32, m: u32) -> u32 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// كم يوم من آخر تجديد (ومعهم اليوم)، وكم باقي للجاي (ومعهم اليوم). باقة يوم 31 بشهر 30: آخر يوم بالشهر
pub fn renewal((y, m, d): (i32, u32, u32), day: u32) -> (u32, u32) {
    let this = day.clamp(1, month_length(y, m));
    let next_to = |(y, m): (i32, u32), step: i32| match m as i32 + step {
        0 => (y - 1, 12),
        13 => (y + 1, 1),
        m => (y, m as u32),
    };
    if d >= this {
        let (ny, nm) = next_to((y, m), 1);
        (d - this + 1, month_length(y, m) - d + day.clamp(1, month_length(ny, nm)))
    } else {
        let (py, pm) = next_to((y, m), -1);
        let before = month_length(py, pm);
        (before - day.clamp(1, before) + d + 1, this - d)
    }
}

/// نفس البرنامج من أكثر من شبكة أو نسخة: سطر واحد، والحرف الكبير والصغير نفس الإشي. الأكثر أول
pub fn merge(all: impl IntoIterator<Item = (String, Amount)>) -> Vec<App> {
    // المفتاح بدون فرق حرف كبير وصغير، ومعه الاسم اللي سحب أكثر وكم سحب لحاله
    let mut sums = BTreeMap::<String, (String, u64, Amount)>::new();
    for (name, a) in all {
        let one = sums.entry(name.to_lowercase()).or_default();
        if one.0.is_empty() || a.total() > one.1 {
            (one.0, one.1) = (name, a.total());
        }
        one.2 = one.2 + a;
    }
    let mut out: Vec<App> =
        sums.into_values().filter(|(.., a)| a.total() > 0).map(|(name, _, amount)| App { name, amount }).collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.amount.total()));
    out
}

/// أول `n`، والباقي (كم واحد ومجموعهم)
pub fn top(all: &[App], n: usize) -> (&[App], Option<(usize, Amount)>) {
    let (first, rest) = all.split_at(all.len().min(n));
    (first, (!rest.is_empty()).then(|| (rest.len(), rest.iter().map(|a| a.amount).sum())))
}

/// اسم بينقرأ من معرّف ويندوز، إذا الملف نفسه ما قال اسمه
pub fn plain_name(id: &str) -> String {
    if let Some(file) = id.rsplit('\\').next().filter(|_| id.contains('\\')) {
        return file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file).to_string();
    }
    // ‏"Microsoft.WindowsStore_8wekyb3d8bbwe": آخر كلمة قبل بصمة الناشر
    match id.rsplit_once('_') {
        Some((name, mark)) if mark.len() == 13 => name.rsplit('.').next().unwrap_or(name).to_string(),
        _ => id.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    fn net(name: &str, days: &[u64]) -> Network {
        let days = days.iter().map(|d| Amount { down: d * GB, up: 0 }).collect();
        Network { name: name.into(), kind: Kind::Wifi, connected: false, days }
    }

    #[test]
    fn periods_end_today() {
        let u = Usage { networks: vec![net("a", &[5, 0, 1, 2]), net("b", &[3, 4])], ..Default::default() };
        let gb = |v: Vec<Amount>| v.iter().map(|a| a.down / GB).collect::<Vec<_>>();
        assert_eq!(gb(u.days(3)), [0, 4, 6]);
        assert_eq!(gb(u.days(4)), [5, 0, 4, 6]);
        assert_eq!(u.days(900).len(), DAYS);
        assert_eq!((u.networks[0].used(1).down, u.networks[0].used(99).down), (2 * GB, 8 * GB));
        assert_eq!(Usage::default().days(7), [Amount::default(); 7]);
    }

    #[test]
    fn the_package_renews_on_its_day() {
        for (today, day, want) in [
            ((2026, 12, 27), 1, (27, 5)),
            ((2026, 12, 27), 27, (1, 31)),
            ((2026, 12, 27), 28, (30, 1)),
            ((2027, 1, 5), 10, (27, 5)),
            // باقة يوم 31: بشباط آخر يوم
            ((2027, 2, 28), 31, (1, 31)),
            ((2027, 2, 27), 31, (28, 1)),
            ((2027, 3, 1), 31, (2, 30)),
            ((2028, 2, 29), 30, (1, 30)),
            ((2026, 4, 30), 31, (1, 31)),
        ] {
            assert_eq!(renewal(today, day), want, "{today:?} {day}");
        }
    }

    #[test]
    fn what_is_left_of_the_package() {
        let limit = |gb, network: Option<&str>| Some(Limit { gb, day: 25, network: network.map(Into::into) });
        let u = |l| Usage { networks: vec![net("بيت", &[50, 10, 20, 10]), net("جوال", &[0, 1, 1, 1])], today: (2026, 12, 27), limit: l };
        // من يوم 25: ثلاث أيام
        let c = u(limit(100.0, None)).cycle().unwrap();
        assert_eq!((c.used, c.left(), c.days_left, c.per_day()), (43 * GB, 57 * GB, 29, 57 * GB / 29));
        assert_eq!(u(limit(100.0, Some("جوال"))).cycle().unwrap().used, 3 * GB);
        let over = u(limit(20.0, None)).cycle().unwrap();
        assert_eq!((over.left(), over.per_day(), over.pct().round()), (0, 0, 215.0));
        assert_eq!(u(None).cycle(), None);
        for (gb, day, good) in [(100.0, 1, true), (0.0, 1, false), (f64::NAN, 1, false), (50.0, 32, false), (50.0, 0, false)] {
            assert_eq!(Limit { gb, day, network: None }.valid(), good, "{gb} {day}");
        }
    }

    #[test]
    fn one_program_is_one_line() {
        let a = |down, up| Amount { down, up };
        let all = merge([("Chrome".into(), a(5, 1)), ("Steam".into(), a(9, 0)), ("Chrome".into(), a(7, 0)), ("Idle".into(), a(0, 0))]);
        assert_eq!(all, [App { name: "Chrome".into(), amount: a(12, 1) }, App { name: "Steam".into(), amount: a(9, 0) }]);
        assert_eq!(top(&all, 1), (&all[..1], Some((1, a(9, 0)))));
        assert_eq!(top(&all, 5), (&all[..], None));
        // نفس الاسم بحرف كبير وصغير: بيضل اسم الأكبر
        let one = merge([("claude".into(), a(5, 0)), ("Claude".into(), a(9, 0)), ("CLAUDE".into(), a(1, 0))]);
        assert_eq!(one, [App { name: "Claude".into(), amount: a(15, 0) }]);
    }

    #[test]
    fn names_from_what_windows_gives() {
        for (id, want) in [
            (r"\device\harddiskvolume3\program files\google\chrome\application\chrome.exe", "chrome"),
            (r"\device\harddiskvolume3\tools\UPDATER.EXE", "UPDATER"),
            ("Microsoft.WindowsStore_8wekyb3d8bbwe", "WindowsStore"),
            ("5319275A.WhatsAppDesktop_cv1g1gvanyjgm", "WhatsAppDesktop"),
            ("System", "System"),
            ("some_thing", "some_thing"),
        ] {
            assert_eq!(plain_name(id), want);
        }
    }
}
