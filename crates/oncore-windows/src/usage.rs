//! استهلاك النت من سجل ويندوز نفسه: لكل شبكة ويوم، ولكل برنامج. بدون مدير، وما منسجّل إشي.
use crate::{com, from_wide, specs, text, Res};
use oncore_device::facts::clean;
use oncore_device::usage::{merge, plain_name, Amount, App, Kind, Network, DAYS};
use std::collections::HashMap;
use std::time::Instant;
use windows::core::HSTRING;
use windows::Foundation::DateTime;
use windows::Networking::Connectivity::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, QueryDosDeviceW, VerQueryValueW};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

/// ويندوز بيعدّ من 1601، وبأجزاء من عشرة ملايين
fn moment(unix: i64) -> DateTime {
    DateTime { UniversalTime: (unix + 11_644_473_600) * 10_000_000 }
}

const ANY: NetworkUsageStates = NetworkUsageStates { Roaming: TriStates::DoNotCare, Shared: TriStates::DoNotCare };

/// شبكة ويندوز ما رضي يعطي سجلها ما بتوقّف الباقي. بس إذا كلهم رفضوا فهاد عطل، مش «صفر استهلاك»
#[derive(Default)]
struct Tries {
    worked: bool,
    error: Option<String>,
}

impl Tries {
    fn keep<T>(&mut self, r: windows::core::Result<T>) -> Option<T> {
        match r {
            Ok(v) => {
                self.worked = true;
                Some(v)
            }
            Err(e) => {
                self.error = Some(text(e));
                None
            }
        }
    }

    fn done(self) -> Res<()> {
        self.error.filter(|_| !self.worked).map_or(Ok(()), Err)
    }
}

fn profiles() -> Res<Vec<ConnectionProfile>> {
    com();
    Ok(NetworkInformation::GetConnectionProfiles().map_err(text)?.into_iter().collect())
}

/// `start` أول يوم من الـ 60، بتوقيت الجهاز. shortcut: كل يوم 24 ساعة، فيوم تغيير الساعة حدّه بيزيح ساعة
pub fn networks(start: i64, now: i64) -> Res<Vec<Network>> {
    let (mut out, mut tries) = (vec![], Tries::default());
    for p in profiles()? {
        let Some(list) = tries.keep(p.GetNetworkUsageAsync(moment(start), moment(now), DataUsageGranularity::PerDay, ANY).and_then(|a| a.join())) else {
            continue;
        };
        let mut days: Vec<Amount> = list
            .into_iter()
            .map(|u| Amount { down: u.BytesReceived().unwrap_or(0), up: u.BytesSent().unwrap_or(0) })
            .collect();
        days.resize(DAYS, Amount::default());
        let connected = p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None);
        if !connected && days.iter().all(|d| d.total() == 0) {
            continue;
        }
        out.push(Network {
            name: p.ProfileName().map(|n| n.to_string()).unwrap_or_default(),
            kind: match (p.IsWlanConnectionProfile(), p.IsWwanConnectionProfile()) {
                (Ok(true), _) => Kind::Wifi,
                (_, Ok(true)) => Kind::Mobile,
                _ => Kind::Cable,
            },
            connected,
            days,
        });
    }
    tries.done()?;
    out.sort_by_key(|n| (!n.connected, std::cmp::Reverse(n.used(DAYS).total())));
    Ok(out)
}

pub fn apps(start: i64, now: i64) -> Res<Vec<App>> {
    let (mut by_id, mut tries) = (HashMap::<String, Amount>::new(), Tries::default());
    for p in profiles()? {
        let Some(list) = tries.keep(p.GetAttributedNetworkUsageAsync(moment(start), moment(now), ANY).and_then(|a| a.join())) else { continue };
        for u in list {
            let sum = by_id.entry(u.AttributionId().map(|i| i.to_string()).unwrap_or_default()).or_default();
            *sum = *sum + Amount { down: u.BytesReceived().unwrap_or(0), up: u.BytesSent().unwrap_or(0) };
        }
    }
    tries.done()?;
    let drives = drives();
    Ok(merge(by_id.into_iter().map(|(id, a)| (name(&id, &drives), a))))
}

/// ‏("\device\harddiskvolume3\", "C:\")
fn drives() -> Vec<(String, String)> {
    ('A'..='Z')
        .filter_map(|c| {
            let mut out = [0u16; 512];
            let n = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{c}:")), Some(&mut out)) };
            (n > 0).then(|| (from_wide(&out).to_lowercase() + "\\", format!("{c}:\\")))
        })
        .collect()
}

/// الاسم اللي الشركة كاتبته بالملف، وإذا البرنامج انمسح من مكانه: اسم الملف
fn name(id: &str, drives: &[(String, String)]) -> String {
    let file = drives.iter().find_map(|(device, letter)| Some(letter.clone() + id.to_lowercase().strip_prefix(device.as_str())?));
    let known = match file {
        Some(path) => description(&path),
        None if id.contains('_') => store_name(id),
        None => None,
    };
    known.unwrap_or_else(|| plain_name(id))
}

fn description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        // ‏u32 عشان المحاذاة
        let mut data = vec![0u32; size as usize / 4 + 1];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |what: &str| -> Option<(*const u8, usize)> {
            let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
            VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(what), &mut at, &mut len).as_bool().then_some((at.cast::<u8>().cast_const(), len as usize))
        };
        // أول لغة بالملف
        let (at, len) = query(r"\VarFileInfo\Translation")?;
        let lang = (len >= 4).then(|| std::slice::from_raw_parts(at.cast::<u16>(), 2))?;
        let (at, len) = query(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", lang[0], lang[1]))?;
        clean(&from_wide(std::slice::from_raw_parts(at.cast::<u16>(), len)))
    }
}

/// برنامج من متجر ويندوز: اسمه من قائمة البرامج
fn store_name(family: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{family}!App")), None).ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let out = clean(&from_wide(name.as_wide()));
        windows::Win32::System::Com::CoTaskMemFree(Some(name.0.cast()));
        out
    }
}

/// سرعة كل الكروت الحقيقية مع بعض. قارئ لكل نافذة: الفترة بين قراءتين بتضل إلها
#[derive(Default)]
pub struct NetSpeed(Option<(Instant, u64, u64)>);

impl NetSpeed {
    /// ‏(تنزيل، رفع) بايت بالثانية. أول مرة ما في مع شو نقارن
    pub fn read(&mut self) -> Option<(f64, f64)> {
        let rows = specs::interfaces().ok()?;
        let sum = |f: fn(&windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2) -> u64| rows.iter().map(f).sum::<u64>();
        let now = (Instant::now(), sum(|r| r.InOctets), sum(|r| r.OutOctets));
        let (at, down, up) = self.0.replace(now)?;
        let secs = (now.0 - at).as_secs_f64();
        // كرت انفصل: المجموع بينزل
        (secs > 0.05).then(|| (now.1.saturating_sub(down) as f64 / secs, now.2.saturating_sub(up) as f64 / secs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_failure_is_not_zero_usage() {
        let bad = || Err::<u8, _>(windows::core::Error::from(windows::Win32::Foundation::E_ACCESSDENIED));
        let run = |all: Vec<windows::core::Result<u8>>| {
            let mut t = Tries::default();
            let kept = all.into_iter().filter_map(|r| t.keep(r)).count();
            (kept, t.done().is_ok())
        };
        assert_eq!(run(vec![bad(), Ok(1), bad()]), (1, true));
        assert_eq!(run(vec![bad(), bad()]), (0, false));
        assert_eq!(run(vec![]), (0, true));
    }
}
