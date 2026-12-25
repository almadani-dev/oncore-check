//! الشاحن والبطارية وسطوع الشاشة.
use super::wide;
use crate::battery::Battery;
use windows_sys::Win32::Devices::Display::{DISPLAY_BRIGHTNESS, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::IO::DeviceIoControl;

pub struct AcLine {
    pub online: Option<bool>,
    pub battery_pct: Option<f64>,
}

pub fn ac_line() -> AcLine {
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) } == 0 {
        return AcLine { online: None, battery_pct: None };
    }
    let has_battery = p.BatteryFlag & 128 == 0 || p.BatteryFlag == 255;
    AcLine {
        online: match p.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        battery_pct: (has_battery && p.BatteryLifePercent <= 100).then_some(p.BatteryLifePercent as f64),
    }
}

const UNKNOWN: u32 = u32::MAX;

/// بنسأل البطارية نفسها: ملخّص ويندوز (CallNtPowerInformation) بيحدّث الشحنة كل كم دقيقة بس.
/// لو في أكثر من بطارية بنجمعهم.
pub fn battery() -> Option<Battery> {
    let mut sum: Option<Battery> = None;
    for path in battery_paths() {
        let Some(st) = (unsafe { battery_status(&path) }) else { continue };
        if st.Capacity == UNKNOWN {
            continue;
        }
        let rate = (st.Rate != i32::MIN).then_some(st.Rate as f64);
        let b = sum.get_or_insert(Battery { charging: false, discharging: false, remaining_mwh: 0.0, rate_mw: None });
        b.charging |= st.PowerState & BATTERY_CHARGING != 0;
        b.discharging |= st.PowerState & BATTERY_DISCHARGING != 0;
        b.remaining_mwh += st.Capacity as f64;
        if let Some(r) = rate {
            b.rate_mw = Some(b.rate_mw.unwrap_or(0.0) + r);
        }
    }
    sum
}

fn battery_paths() -> Vec<Vec<u16>> {
    unsafe {
        let mut len = 0u32;
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVICE_BATTERY, std::ptr::null(), flags) != CR_SUCCESS || len < 2 {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVICE_BATTERY, std::ptr::null(), buf.as_mut_ptr(), len, flags) != CR_SUCCESS {
            return vec![];
        }
        buf.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| p.iter().copied().chain([0]).collect()).collect()
    }
}

unsafe fn ioctl<I, O>(h: HANDLE, code: u32, input: &I, out: &mut O) -> bool {
    let mut got = 0u32;
    DeviceIoControl(
        h,
        code,
        (input as *const I).cast(),
        std::mem::size_of::<I>() as u32,
        (out as *mut O).cast(),
        std::mem::size_of::<O>() as u32,
        &mut got,
        std::ptr::null_mut(),
    ) != 0
}

unsafe fn battery_status(path: &[u16]) -> Option<BATTERY_STATUS> {
    let h = CreateFileW(
        path.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        std::ptr::null(),
        OPEN_EXISTING,
        0,
        std::ptr::null_mut(),
    );
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let r = (|| {
        let (wait, mut tag) = (0u32, 0u32);
        if !ioctl(h, IOCTL_BATTERY_QUERY_TAG, &wait, &mut tag) || tag == 0 {
            return None;
        }
        // بطاريات بتعطي نسبة بدل mWh (مثل بعض أجهزة UPS): ما بتنفع للحساب
        let q = BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: BatteryInformation, AtRate: 0 };
        let mut info = BATTERY_INFORMATION::default();
        if ioctl(h, IOCTL_BATTERY_QUERY_INFORMATION, &q, &mut info)
            && (info.Capabilities & BATTERY_CAPACITY_RELATIVE != 0 || info.Capabilities & BATTERY_SYSTEM_BATTERY == 0)
        {
            return None;
        }
        let w = BATTERY_WAIT_STATUS { BatteryTag: tag, ..Default::default() };
        let mut st = BATTERY_STATUS::default();
        ioctl(h, IOCTL_BATTERY_QUERY_STATUS, &w, &mut st).then_some(st)
    })();
    CloseHandle(h);
    r
}

/// سطوع شاشة اللابتوب (الشاشات الخارجية ما بتعطيه)
pub fn brightness(online: bool) -> Option<f64> {
    unsafe {
        let h = CreateFileW(
            wide(r"\\.\LCD").as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut d = DISPLAY_BRIGHTNESS::default();
        let mut got = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            std::ptr::null(),
            0,
            (&mut d as *mut DISPLAY_BRIGHTNESS).cast(),
            std::mem::size_of::<DISPLAY_BRIGHTNESS>() as u32,
            &mut got,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        let v = if online { d.ucACBrightness } else { d.ucDCBrightness };
        (ok != 0 && v <= 100).then_some(v as f64)
    }
}
