//! شكل بيانات الجهاز. نفس أسماء ملفات `fixtures/`، فأي قراءة محفوظة بتنفتح بالبرنامج.
use crate::{
    exam::{Exam, Progress},
    health::Health,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub captured: String,
    pub admin: bool,
    pub system: System,
    pub bios: Bios,
    pub board: Board,
    pub windows: Windows,
    pub cpu: Vec<Cpu>,
    pub ram: Ram,
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
    pub gpus: Vec<Gpu>,
    pub monitors: Vec<Monitor>,
    pub battery: Option<Battery>,
    pub network: Vec<Net>,
    pub devices: BTreeMap<String, Vec<Part>>,
    pub problem_devices: Vec<Part>,
    pub locks: Locks,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct System {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub system_family: Option<String>,
    #[serde(rename = "PCSystemType")]
    pub pc_system_type: Option<u32>,
    pub total_physical_memory: Option<u64>,
    pub part_of_domain: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bios {
    pub version: Option<String>,
    pub date: Option<String>,
    pub has_serial: bool,
    /// بينحفظ مع النتيجة اللي المستخدم طلب يحفظها. وما بيطلع بملف التطوير: `Device::for_capture`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Board {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Windows {
    pub caption: Option<String>,
    pub build: Option<String>,
    pub ubr: Option<u32>,
    pub display_version: Option<String>,
    pub arch: Option<String>,
    pub installed: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Cpu {
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub number_of_cores: Option<u32>,
    pub number_of_logical_processors: Option<u32>,
    pub max_clock_speed: Option<u32>,
    #[serde(rename = "L2CacheSize")]
    pub l2_cache_size: Option<u32>,
    #[serde(rename = "L3CacheSize")]
    pub l3_cache_size: Option<u32>,
    pub socket_designation: Option<String>,
    pub virtualization_firmware_enabled: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ram {
    pub slots: Option<u32>,
    pub max_kb: Option<u64>,
    pub modules: Vec<Module>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Module {
    pub capacity: Option<u64>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    #[serde(rename = "SMBIOSMemoryType")]
    pub smbios_memory_type: Option<u32>,
    pub form_factor: Option<u32>,
    pub speed: Option<u32>,
    pub configured_clock_speed: Option<u32>,
    pub device_locator: Option<String>,
    pub bank_label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Disk {
    pub friendly_name: Option<String>,
    pub media_type: Option<String>,
    pub bus_type: Option<String>,
    #[serde(with = "text_number")]
    pub size: Option<u64>,
    pub health_status: Option<String>,
    pub operational_status: Option<String>,
    #[serde(with = "text_number")]
    pub spindle_speed: Option<u64>,
    pub firmware_version: Option<String>,
    /// رقم الهارد عند ويندوز: ‎\\.\PhysicalDriveN
    pub index: Option<u32>,
    pub health: Health,
    /// على USB أو قارئ كروت: مش من الجهاز
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub external: bool,
    /// فلاشة أو كرت ذاكرة: ما إلها سجل صحة
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flash: bool,
    /// بصمة القطعة لهالتشغيلة بس، عشان نعرف إذا تبدّلت. ما بتنحفظ
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
}

/// ويندوز بيعطي هالأرقام كنص، والملفات المحفوظة فيها الشكلين
mod text_number {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
        v.map(|n| n.to_string()).serialize(s)
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Number(u64),
        Text(String),
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        Ok(match Option::<Raw>::deserialize(d)? {
            Some(Raw::Number(n)) => Some(n),
            Some(Raw::Text(t)) => t.trim().parse().ok(),
            None => None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volume {
    #[serde(rename = "DeviceID")]
    pub device_id: Option<String>,
    #[serde(rename = "FileSystem")]
    pub file_system: Option<String>,
    #[serde(rename = "Size")]
    pub size: Option<u64>,
    #[serde(rename = "FreeSpace")]
    pub free_space: Option<u64>,
    pub disk: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Gpu {
    pub name: Option<String>,
    pub adapter_compatibility: Option<String>,
    #[serde(rename = "AdapterRAM")]
    pub adapter_ram: Option<u64>,
    pub driver_version: Option<String>,
    pub status: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub hz: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub name: Option<String>,
    pub year: Option<u32>,
    pub week: Option<u32>,
    pub width_cm: Option<u32>,
    pub height_cm: Option<u32>,
    /// ‏D3DKMDT_VIDEO_OUTPUT_TECHNOLOGY
    pub connection: Option<u32>,
    pub current: Option<Mode>,
    pub best: Option<Mode>,
    /// مكانها على سطح المكتب
    pub left: i32,
    pub top: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battery {
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub design_mwh: Option<u64>,
    pub full_mwh: Option<u64>,
    pub cycles: Option<u32>,
    pub remaining_mwh: Option<u64>,
    pub voltage_mv: Option<u32>,
    pub online: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Net {
    pub interface_description: Option<String>,
    pub media_type: Option<String>,
    pub physical_media_type: Option<String>,
    pub link_speed: Option<String>,
    pub status: Option<String>,
    pub driver_version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub name: Option<String>,
    pub status: Option<String>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Locks {
    pub azure_ad_joined: Option<bool>,
    pub domain_joined: Option<bool>,
    pub enterprise_joined: Option<bool>,
    pub mdm_enrolled: Option<bool>,
    pub autopilot_tenant: Option<String>,
    pub bitlocker_c: Option<i32>,
    pub windows_license_status: Option<u32>,
    pub secure_boot: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub system: System,
    pub bios: Bios,
    pub board: Board,
    pub windows: Windows,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Disks {
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Others {
    pub devices: BTreeMap<String, Vec<Part>>,
    pub problem_devices: Vec<Part>,
}

/// قياس السرعة الخفيف
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Speed {
    /// نقاط: 1000 = Core i7-12700H على الشاحن
    pub cpu_single: Option<u32>,
    pub cpu_multi: Option<u32>,
    pub ram_gbps: Option<f64>,
    pub disk_mbps: Option<f64>,
    pub on_battery: bool,
    /// الجهاز كان مشغول وقت القياس
    pub busy: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Section<T> {
    #[default]
    Reading,
    Ready(T),
    Failed(String),
}

impl<T> Section<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(v) => Some(v),
            _ => None,
        }
    }
}

/// اللي بتعرضه الواجهة: كل قسم بيجهز لحاله
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub demo: bool,
    pub admin: bool,
    pub machine: Section<Machine>,
    pub cpu: Section<Vec<Cpu>>,
    pub ram: Section<Ram>,
    pub disks: Section<Disks>,
    pub gpus: Section<Vec<Gpu>>,
    pub monitors: Section<Vec<Monitor>>,
    pub battery: Section<Option<Battery>>,
    pub network: Section<Vec<Net>>,
    pub others: Section<Others>,
    pub locks: Section<Locks>,
    pub speed: Section<Speed>,
    pub exam: Exam,
}

impl From<Device> for Snapshot {
    fn from(d: Device) -> Self {
        use Section::Ready;
        Self {
            demo: false,
            admin: d.admin,
            machine: Ready(Machine { system: d.system, bios: d.bios, board: d.board, windows: d.windows }),
            cpu: Ready(d.cpu),
            ram: Ready(d.ram),
            disks: Ready(Disks { disks: d.disks, volumes: d.volumes }),
            gpus: Ready(d.gpus),
            monitors: Ready(d.monitors),
            battery: Ready(d.battery),
            network: Ready(d.network),
            others: Ready(Others { devices: d.devices, problem_devices: d.problem_devices }),
            locks: Ready(d.locks),
            speed: Ready(Speed::default()),
            exam: Exam::default(),
        }
    }
}

impl Snapshot {
    /// اللي انقرأ لحد هلق، بشكل ملفات `fixtures/`
    pub fn device(&self, captured: String) -> Device {
        fn got<T: Clone + Default>(s: &Section<T>) -> T {
            s.ready().cloned().unwrap_or_default()
        }
        let (m, d, o) = (got(&self.machine), got(&self.disks), got(&self.others));
        Device {
            captured,
            admin: self.admin,
            system: m.system,
            bios: m.bios,
            board: m.board,
            windows: m.windows,
            cpu: got(&self.cpu),
            ram: got(&self.ram),
            disks: d.disks,
            volumes: d.volumes,
            gpus: got(&self.gpus),
            monitors: got(&self.monitors),
            battery: got(&self.battery),
            network: got(&self.network),
            devices: o.devices,
            problem_devices: o.problem_devices,
            locks: got(&self.locks),
        }
    }

    /// ما ضل إشي عم ينقرأ
    pub fn settled(&self) -> bool {
        fn done<T>(s: &Section<T>) -> bool {
            !matches!(s, Section::Reading)
        }
        done(&self.machine)
            && done(&self.cpu)
            && done(&self.ram)
            && done(&self.disks)
            && done(&self.gpus)
            && done(&self.monitors)
            && done(&self.battery)
            && done(&self.network)
            && done(&self.others)
            && done(&self.locks)
            && done(&self.speed)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    /// بيزيد كل ما تغيّر إشي بـ `Snapshot`
    pub rev: u32,
    pub cpu_pct: Option<f64>,
    pub cpu_w: Option<f64>,
    pub online: Option<bool>,
    pub battery_pct: Option<f64>,
    pub charge_w: Option<f64>,
    pub discharge_w: Option<f64>,
    pub ram_used: Option<u64>,
    pub ram_total: Option<u64>,
    pub disks: Vec<DiskLive>,
    pub gpus: Vec<GpuLive>,
    pub net: Vec<NetLive>,
    /// فاضي إذا ما في فحص شغال
    pub exam: Option<Progress>,
    /// بدّه يسكّر، وفي نتيجة ما انحفظت
    pub closing: bool,
    /// النافذة العايمة مفتوحة
    pub floating: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskLive {
    pub index: u32,
    pub busy_pct: Option<f64>,
    pub read_bps: Option<f64>,
    pub write_bps: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuLive {
    pub name: String,
    pub pct: Option<f64>,
    pub watts: Option<f64>,
    pub temp_c: Option<f64>,
    pub asleep: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetLive {
    pub name: String,
    pub connected: bool,
    pub link_bps: Option<f64>,
    pub down_bps: Option<f64>,
    pub up_bps: Option<f64>,
}

impl Net {
    pub fn is_wifi(&self) -> bool {
        self.physical_media_type.as_deref() == Some("Native 802.11")
    }
}

impl Device {
    /// نسخة للحفظ بملف: بدون أي رقم تسلسلي
    pub fn for_capture(mut self) -> Self {
        self.bios.has_serial |= self.bios.serial.take().is_some();
        self.disks.iter_mut().for_each(|d| d.key.clear());
        self
    }
}
