//! الواي فاي والبلوتوث. بنحكي مع الراوتر بس، وبنعدّ أجهزة البلوتوث بدون أسماء.
use crate::{com, stress::Ctl, text, Res};
use oncore_device::hand::WifiRun;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Devices::Bluetooth::{Advertisement::*, BluetoothAdapter};
use windows::Devices::Radios::RadioState;
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

/// أربع أسئلة بالثانية. ثانية كاملة بدون جواب يعني ضاع
const EVERY: Duration = Duration::from_millis(250);
const LOST_MS: u32 = 1000;

/// مش مشبوك على واي فاي: `sent` صفر
pub fn wifi(ctl: &Ctl) -> Res<WifiRun> {
    let Some(router) = gateway()? else { return Ok(WifiRun::default()) };
    let icmp = Icmp(unsafe { IcmpCreateFile() }.map_err(text)?);
    let (mut run, mut total) = (WifiRun::default(), 0u32);
    while !ctl.over() {
        let next = Instant::now() + EVERY;
        run.sent += 1;
        match icmp.ask(router) {
            Some(ms) => total += ms,
            None => run.lost += 1,
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    run.avg_ms = (run.sent > run.lost).then(|| total as f64 / (run.sent - run.lost) as f64);
    run.signal_bars = bars();
    Ok(run)
}

/// عنوان الراوتر من كرت الواي فاي نفسه: ممكن يكون في كيبل مشبوك كمان
fn gateway() -> Res<Option<u32>> {
    let mut size = 32u32 << 10;
    // ‏u64 عشان محاذاة الذاكرة
    let mut buffer: Vec<u64>;
    loop {
        buffer = vec![0; size as usize / 8 + 1];
        let list = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        match unsafe { GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(list), &mut size) } {
            0 => break,
            111 => continue, // ERROR_BUFFER_OVERFLOW، و`size` صار فيه الحجم المطلوب
            e => return Err(format!("GetAdaptersAddresses {e}")),
        }
    }
    let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while let Some(a) = unsafe { next.as_ref() } {
        if a.IfType == IF_TYPE_IEEE80211 && a.OperStatus == IfOperStatusUp {
            if let Some(g) = unsafe { a.FirstGatewayAddress.as_ref().and_then(|g| g.Address.lpSockaddr.as_ref()) } {
                if g.sa_family == AF_INET {
                    let v4 = unsafe { &*(&raw const *g).cast::<SOCKADDR_IN>() };
                    return Ok(Some(unsafe { v4.sin_addr.S_un.S_addr }));
                }
            }
        }
        next = a.Next;
    }
    Ok(None)
}

struct Icmp(HANDLE);

impl Icmp {
    fn ask(&self, router: u32) -> Option<u32> {
        let question = [0u8; 32];
        let mut reply = [0u64; 16];
        let got = unsafe {
            IcmpSendEcho(
                self.0,
                router,
                question.as_ptr().cast(),
                question.len() as u16,
                None,
                reply.as_mut_ptr().cast(),
                size_of_val(&reply) as u32,
                LOST_MS,
            )
        };
        let r = unsafe { &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>() };
        (got > 0 && r.Status == 0).then_some(r.RoundTripTime)
    }
}

impl Drop for Icmp {
    fn drop(&mut self) {
        let _ = unsafe { IcmpCloseHandle(self.0) };
    }
}

/// من 5. مش من Native Wifi: ويندوز 11 بيطلب إذن الموقع لنفس الرقم من هناك
fn bars() -> Option<u8> {
    com();
    let all = NetworkInformation::GetConnectionProfiles().ok()?;
    // القائمة فيها كل الشبكات المحفوظة، والمش مشبوكة بتعطي صفر
    let wifi = all.into_iter().find(|p| {
        p.IsWlanConnectionProfile() == Ok(true) && p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None)
    })?;
    wifi.GetSignalBars().ok()?.Value().ok()
}

/// كم جهاز حوالينا. فاضي: ما في بلوتوث، أو مطفي
pub fn bluetooth(ctl: &Ctl) -> Res<Option<u32>> {
    com();
    // بدون بلوتوث ويندوز بيرجّع «ولا إشي»، وهاد بيوصلنا كخطأ
    let Ok(adapter) = BluetoothAdapter::GetDefaultAsync().and_then(|a| a.join()) else { return Ok(None) };
    let on = adapter.GetRadioAsync().and_then(|r| r.join()).and_then(|r| r.State()).map_err(text)? == RadioState::On;
    if !on {
        return Ok(None);
    }
    // shortcut: بنسمع BLE بس، والبلوتوث اللي قبل 2012 ما فيه. إذا لزم: بحث كلاسيكي
    if !adapter.IsLowEnergySupported().map_err(text)? {
        return Err("BLE".into());
    }
    let seen = Arc::new(Mutex::new(HashSet::new()));
    let watcher = BluetoothLEAdvertisementWatcher::new().map_err(text)?;
    let add = seen.clone();
    let handler = TypedEventHandler::new(
        move |_: windows::core::Ref<BluetoothLEAdvertisementWatcher>,
              e: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            add.lock().unwrap_or_else(|e| e.into_inner()).insert(e.ok()?.BluetoothAddress()?);
            Ok(())
        },
    );
    watcher.Received(&handler).map_err(text)?;
    watcher.Start().map_err(text)?;
    ctl.rest();
    let _ = watcher.Stop();
    let count = seen.lock().unwrap_or_else(|e| e.into_inner()).len();
    Ok(Some(count as u32))
}
