//! شكل بيانات الجهاز. نفس أسماء ملفات `fixtures/`، فأي قراءة محفوظة بتنفتح بالبرنامج.
use crate::health::Health;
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
    /// للعرض على الشاشة بس. ما بينحفظ بأي ملف: `Device::for_capture`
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

impl Device {
    /// نسخة للحفظ بملف: بدون أي رقم تسلسلي
    pub fn for_capture(mut self) -> Self {
        self.bios.has_serial |= self.bios.serial.take().is_some();
        self
    }
}
