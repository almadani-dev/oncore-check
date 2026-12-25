//! كرت الشاشة المنفصل. القاعدة: إذا نايم ما بنسأله، لأن السؤال نفسه بيصحّيه وبيرفع السحب.
use super::{amd, nvidia, wide};
use crate::accounting::Sample;
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::DEVPKEY_Device_PowerData;

const DISPLAY_CLASS: &str = "{4d36e968-e325-11ce-bfc1-08002be10318}";
/// الكرت الفاضي بنقرأه كل 10 ثواني بس عشان نخلّيه ينام
const IDLE_EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub watts: f64,
    pub util: f64,
    pub temp: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Vendor {
    Nvidia,
    Amd,
}

pub struct Gpu {
    vendor: Option<Vendor>,
    devices: Vec<Vec<u16>>,
    last: Option<(Reading, Instant)>,
    fails: u32,
}

impl Gpu {
    pub fn new() -> Self {
        let ids = display_devices();
        let of = |ven: &str| ids.iter().filter(|i| i.to_ascii_uppercase().contains(ven)).map(|i| wide(i)).collect::<Vec<_>>();
        let (nv, amd) = (of("VEN_10DE"), of("VEN_1002"));
        let (vendor, devices) = if !nv.is_empty() && nvidia::available() {
            (Some(Vendor::Nvidia), nv)
        } else if !amd.is_empty() && amd::available() {
            (Some(Vendor::Amd), amd)
        } else {
            (None, vec![])
        };
        Self { vendor, devices, last: None, fails: 0 }
    }

    pub fn vendor(&self) -> Option<&'static str> {
        self.vendor.map(|v| match v {
            Vendor::Nvidia => "NVIDIA",
            Vendor::Amd => "AMD",
        })
    }

    fn asleep(&self) -> bool {
        self.devices.iter().any(|d| power_state(d) >= 2)
    }

    pub fn read(&mut self, s: &mut Sample) {
        let Some(vendor) = self.vendor else { return };
        s.gpu_vendor = self.vendor().map(Into::into);
        if self.asleep() {
            s.gpu_w = Some(0.0);
            s.gpu_util = Some(0.0);
            s.gpu_sleep = Some(true);
            self.last = None;
            return;
        }
        let due = self.last.is_none_or(|(r, at)| r.util > 0.0 || at.elapsed() >= IDLE_EVERY);
        if due {
            let r = match vendor {
                Vendor::Nvidia => nvidia::read(),
                Vendor::Amd => amd::read(),
            };
            match r {
                Some(r) => {
                    self.last = Some((r, Instant::now()));
                    self.fails = 0;
                }
                None => {
                    self.fails += 1;
                    self.last = None;
                    // كرت AMD مدمج أو مش مدعوم: طاقته داخلة أصلاً بعدّاد المعالج
                    if vendor == Vendor::Amd && self.fails >= 5 {
                        self.vendor = None;
                    }
                }
            }
        }
        if let Some((r, _)) = self.last {
            s.gpu_w = Some(r.watts);
            s.gpu_util = Some(r.util);
            s.gpu_temp = r.temp;
            s.gpu_sleep = Some(false);
        }
    }
}

fn display_devices() -> Vec<String> {
    let filter = wide(DISPLAY_CLASS);
    let flags = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    unsafe {
        let mut len = 0u32;
        if CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), flags) != CR_SUCCESS || len == 0 {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(filter.as_ptr(), buf.as_mut_ptr(), len, flags) != CR_SUCCESS {
            return vec![];
        }
        buf.split(|c| *c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// 1 = شغّال (D0)، 2–4 = نايم (D1–D3)، 0 = غير معروف. ما بتصحّي الكرت.
fn power_state(id: &[u16]) -> u32 {
    unsafe {
        let mut dev = 0u32;
        if CM_Locate_DevNodeW(&mut dev, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return 0;
        }
        let (mut kind, mut size, mut buf) = (0u32, 64u32, [0u8; 64]);
        let r = CM_Get_DevNode_PropertyW(dev, &DEVPKEY_Device_PowerData, &mut kind, buf.as_mut_ptr(), &mut size, 0);
        // CM_POWER_DATA: الحجم، بعدين PD_MostRecentPowerState
        if r != CR_SUCCESS || size < 8 { 0 } else { u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) }
    }
}
