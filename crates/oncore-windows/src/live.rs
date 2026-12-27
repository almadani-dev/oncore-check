//! القراءات الحية، مرة بالثانية.
use crate::{disks, from_wide, screens, specs};
use kamwatt_core::sensors::Sampler;
use oncore_device::{counters, model::*};
use std::collections::BTreeMap;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::{Performance::*, SystemInformation::*};

struct Pdh {
    query: PDH_HQUERY,
    idle: PDH_HCOUNTER,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
    gpu: PDH_HCOUNTER,
}

impl Pdh {
    /// أسماء إنجليزية: بتشتغل على أي لغة ويندوز. العداد الناقص بيضل فاضي
    fn new() -> Self {
        let mut query = PDH_HQUERY::default();
        unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        let add = |path: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            unsafe { PdhAddEnglishCounterW(query, path, 0, &mut c) };
            c
        };
        let me = Self {
            idle: add(w!(r"\PhysicalDisk(*)\% Idle Time")),
            read: add(w!(r"\PhysicalDisk(*)\Disk Read Bytes/sec")),
            write: add(w!(r"\PhysicalDisk(*)\Disk Write Bytes/sec")),
            gpu: add(w!(r"\GPU Engine(*)\Utilization Percentage")),
            query,
        };
        me.collect();
        me
    }

    fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    fn rows(&self, c: PDH_HCOUNTER) -> Vec<(String, f64)> {
        if c.is_invalid() {
            return vec![];
        }
        let (mut size, mut count) = (0u32, 0u32);
        unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
        // ‏u64 عشان المحاذاة، والأسماء بتنكتب بنفس الذاكرة بعد العناصر
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let first = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if size == 0 || unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(first)) } != 0 {
            return vec![];
        }
        unsafe { std::slice::from_raw_parts(first, count as usize) }
            .iter()
            .filter(|i| i.FmtValue.CStatus <= 1)
            .map(|i| unsafe { (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue) })
            .collect()
    }

    fn disks(&self) -> Vec<DiskLive> {
        let mut all = BTreeMap::<u32, DiskLive>::new();
        let mut put = |c, set: fn(&mut DiskLive, f64)| {
            for (name, v) in self.rows(c) {
                if let Some(index) = counters::disk_index(&name) {
                    set(all.entry(index).or_insert(DiskLive { index, ..Default::default() }), v);
                }
            }
        };
        put(self.idle, |d, v| d.busy_pct = Some((100.0 - v).clamp(0.0, 100.0)));
        put(self.read, |d, v| d.read_bps = Some(v));
        put(self.write, |d, v| d.write_bps = Some(v));
        all.into_values().collect()
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// الكروت الحقيقية وأرقامها. بينسأل مرة وحدة أول ما يفتح البرنامج
fn adapters() -> Vec<(u64, String)> {
    const SOFTWARE: u32 = 2;
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return vec![] };
    (0..)
        .map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok())
        .filter_map(|a| unsafe { a.GetDesc1() }.ok())
        .filter(|d| d.Flags & SOFTWARE == 0)
        .map(|d| ((d.AdapterLuid.HighPart as u32 as u64) << 32 | d.AdapterLuid.LowPart as u64, from_wide(&d.Description)))
        .collect()
}

/// الشاحن شابك؟ وكم نسبة البطارية
pub fn power() -> (Option<bool>, Option<f64>) {
    let p = kamwatt_core::sensors::ac_line();
    (p.online, p.battery_pct)
}

pub struct LiveReader {
    sampler: Sampler,
    pdh: Pdh,
    adapters: Vec<(u64, String)>,
    net: BTreeMap<u32, (Instant, u64, u64)>,
    screens: Vec<(u32, i32, u32, u32, u32, u32)>,
    drives: Vec<u16>,
}

// المؤشرات بتنستعمل من ورا قفل واحد
unsafe impl Send for LiveReader {}

impl Default for LiveReader {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveReader {
    pub fn new() -> Self {
        Self {
            sampler: Sampler::new(),
            pdh: Pdh::new(),
            adapters: adapters(),
            net: BTreeMap::new(),
            screens: screens::signature(),
            drives: disks::signature(),
        }
    }

    /// انشبك هارد أو فلاشة، أو انفصل، من آخر سؤال
    pub fn drives_changed(&mut self) -> bool {
        let now = disks::signature();
        now != std::mem::replace(&mut self.drives, now.clone())
    }

    /// انشبكت شاشة، أو انفصلت، أو تغيّرت دقتها من آخر سؤال
    pub fn screens_changed(&mut self) -> bool {
        let now = screens::signature();
        let changed = now != self.screens;
        self.screens = now;
        changed
    }

    pub fn read(&mut self) -> Live {
        let s = self.sampler.read();
        self.pdh.collect();
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let ram = unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok();
        let watts = |mw: Option<f64>| mw.filter(|v| *v >= 0.0).map(|v| v / 1000.0);
        let rows = self.pdh.rows(self.pdh.gpu);
        let usage = counters::gpu_usage(rows.iter().map(|(n, v)| (n.as_str(), *v)));
        Live {
            rev: 0,
            closing: false,
            floating: false,
            cpu_pct: s.cpu_util,
            cpu_w: watts(s.cpu_mw),
            online: s.online,
            battery_pct: s.battery_pct,
            charge_w: watts(s.charge_mw).filter(|_| s.charging),
            discharge_w: watts(s.discharge_mw),
            ram_used: ram.then(|| m.ullTotalPhys - m.ullAvailPhys),
            ram_total: ram.then_some(m.ullTotalPhys),
            disks: self.pdh.disks(),
            gpus: self
                .adapters
                .iter()
                .map(|(luid, name)| {
                    let known = s.gpu_vendor.as_deref().is_some_and(|v| name.to_ascii_uppercase().contains(v));
                    let asleep = known && s.gpu_sleep == Some(true);
                    GpuLive {
                        name: name.clone(),
                        // كرت ما عليه أي برنامج ما بيطلع بالعدادات، يعني صفر
                        pct: (!rows.is_empty()).then(|| if asleep { 0.0 } else { usage.get(luid).copied().unwrap_or(0.0) }),
                        watts: s.gpu_w.filter(|_| known),
                        temp_c: s.gpu_temp.filter(|_| known),
                        asleep,
                    }
                })
                .collect(),
            net: self.net(),
            exam: None,
        }
    }

    fn net(&mut self) -> Vec<NetLive> {
        let rows = specs::interfaces().unwrap_or_default();
        rows.iter()
            .map(|r| {
                let now = (Instant::now(), r.InOctets, r.OutOctets);
                let rate = self.net.insert(r.InterfaceIndex, now).and_then(|(at, down, up)| {
                    let secs = (now.0 - at).as_secs_f64();
                    // العداد بيرجع صفر لما ينطفى الكرت
                    (secs > 0.05).then(|| (now.1.saturating_sub(down) as f64 / secs, now.2.saturating_sub(up) as f64 / secs))
                });
                NetLive {
                    name: from_wide(&r.Description),
                    connected: r.OperStatus.0 == 1,
                    link_bps: specs::link(r),
                    down_bps: rate.map(|r| r.0),
                    up_bps: rate.map(|r| r.1),
                }
            })
            .collect()
    }
}
