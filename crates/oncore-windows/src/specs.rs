//! المواصفات الثابتة.
use crate::{com, from_wide, text, Res, Wmi};
use kamwatt_core::sensors;
use oncore_device::{facts::clean, locks::real_enrollment, model::*};
use serde::Deserialize;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::NetworkManagement::{IpHelper::*, NetManagement::*};
use windows::Win32::UI::Shell::{IShellItem2, PropertiesSystem::PSGetPropertyKeyFromName, SHCreateItemFromParsingName};
use windows_registry::LOCAL_MACHINE;

fn tidy<const N: usize>(list: [&mut Option<String>; N]) {
    for s in list {
        *s = s.take().and_then(|s| clean(&s));
    }
}

/// ‏"20250422000000.000000+000" ← ‏"2025-04-22"
fn day(wmi: Option<String>) -> Option<String> {
    let s = wmi?;
    let d = s.get(..8).filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
    Some(format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]))
}

pub fn machine() -> Res<Machine> {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct BiosRow {
        #[serde(rename = "SMBIOSBIOSVersion")]
        version: Option<String>,
        release_date: Option<String>,
        serial_number: Option<String>,
    }
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct OsRow {
        caption: Option<String>,
        build_number: Option<String>,
        #[serde(rename = "OSArchitecture")]
        arch: Option<String>,
        install_date: Option<String>,
    }
    let con = Wmi::cimv2()?;
    let mut system: System = con.first(
        "SELECT Manufacturer, Model, SystemFamily, PCSystemType, TotalPhysicalMemory, PartOfDomain FROM Win32_ComputerSystem",
    )?;
    let bios: BiosRow = con.first("SELECT SMBIOSBIOSVersion, ReleaseDate, SerialNumber FROM Win32_BIOS")?;
    let mut board: Board = con.first("SELECT Manufacturer, Product FROM Win32_BaseBoard")?;
    let os: OsRow = con.first("SELECT Caption, BuildNumber, OSArchitecture, InstallDate FROM Win32_OperatingSystem")?;
    tidy([&mut system.manufacturer, &mut system.model, &mut system.system_family, &mut board.manufacturer, &mut board.product]);
    let serial = bios.serial_number.and_then(|s| clean(&s));
    let version = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok();
    Ok(Machine {
        system,
        bios: Bios {
            version: bios.version.and_then(|s| clean(&s)),
            date: day(bios.release_date),
            has_serial: serial.is_some(),
            serial,
        },
        board,
        windows: Windows {
            caption: os.caption.and_then(|s| clean(&s)),
            build: os.build_number,
            ubr: version.as_ref().and_then(|k| k.get_u32("UBR").ok()),
            display_version: version.as_ref().and_then(|k| k.get_string("DisplayVersion").ok()),
            arch: os.arch,
            installed: day(os.install_date),
        },
    })
}

pub fn cpu() -> Res<Vec<Cpu>> {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Host {
        hypervisor_present: Option<bool>,
    }
    let con = Wmi::cimv2()?;
    let mut list: Vec<Cpu> = con.all(
        "SELECT Name, Manufacturer, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed, L2CacheSize, L3CacheSize, \
         SocketDesignation, VirtualizationFirmwareEnabled FROM Win32_Processor",
    )?;
    let host: Host = con.first("SELECT HypervisorPresent FROM Win32_ComputerSystem").unwrap_or_default();
    for c in &mut list {
        tidy([&mut c.name, &mut c.manufacturer, &mut c.socket_designation]);
        // لما Hyper-V شغال ويندوز بيقول إنها مسكّرة وهي مفتوحة
        if host.hypervisor_present == Some(true) {
            c.virtualization_firmware_enabled = Some(true);
        }
    }
    Ok(list)
}

pub fn ram() -> Res<Ram> {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Array {
        memory_devices: Option<u32>,
        max_capacity_ex: Option<u64>,
        max_capacity: Option<u64>,
    }
    let con = Wmi::cimv2()?;
    let mut modules: Vec<Module> = con.all(
        "SELECT Capacity, Manufacturer, PartNumber, SMBIOSMemoryType, FormFactor, Speed, ConfiguredClockSpeed, \
         DeviceLocator, BankLabel FROM Win32_PhysicalMemory",
    )?;
    for m in &mut modules {
        tidy([&mut m.manufacturer, &mut m.part_number, &mut m.device_locator, &mut m.bank_label]);
    }
    // ‏Use = 3: ذاكرة النظام، مش ذاكرة BIOS
    let arrays: Vec<Array> =
        con.all("SELECT MemoryDevices, MaxCapacityEx, MaxCapacity FROM Win32_PhysicalMemoryArray WHERE Use = 3")?;
    let slots: u32 = arrays.iter().filter_map(|a| a.memory_devices).sum();
    let max: u64 = arrays.iter().filter_map(|a| a.max_capacity_ex.or(a.max_capacity)).sum();
    Ok(Ram { slots: (slots > 0).then_some(slots), max_kb: (max > 0).then_some(max), modules })
}

pub fn gpus() -> Res<Vec<Gpu>> {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Row {
        name: Option<String>,
        adapter_compatibility: Option<String>,
        #[serde(rename = "AdapterRAM")]
        adapter_ram: Option<u64>,
        driver_version: Option<String>,
        status: Option<String>,
        #[serde(rename = "PNPDeviceID")]
        id: Option<String>,
    }
    let rows: Vec<Row> = Wmi::cimv2()?.all(
        "SELECT Name, AdapterCompatibility, AdapterRAM, DriverVersion, Status, PNPDeviceID FROM Win32_VideoController",
    )?;
    Ok(rows
        .into_iter()
        // كروت حقيقية بس، مش شاشات وهمية لبرامج التحكم عن بعد
        .filter(|r| r.id.as_deref().is_some_and(|i| i.to_ascii_uppercase().starts_with(r"PCI\")))
        .map(|r| Gpu {
            // ‏WMI رقمه 32 بت، فبيوقف عند 4 جيجا. الرقم الصحيح بالريجستري
            adapter_ram: r.name.as_deref().and_then(video_memory).or(r.adapter_ram),
            name: r.name.and_then(|s| clean(&s)),
            adapter_compatibility: r.adapter_compatibility,
            driver_version: r.driver_version,
            status: r.status,
        })
        .collect())
}

fn video_memory(name: &str) -> Option<u64> {
    let class = LOCAL_MACHINE.open(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}").ok()?;
    let keys: Vec<String> = class.keys().ok()?.collect();
    keys.iter()
        .filter_map(|k| class.open(k).ok())
        .filter(|k| k.get_string("DriverDesc").is_ok_and(|d| d == name))
        .find_map(|k| k.get_u64("HardwareInformation.qwMemorySize").ok())
}

/// أكثر من بطارية بتنجمع بوحدة
pub fn battery() -> Res<Option<Battery>> {
    let sum = |list: &[sensors::BatteryDetails], f: fn(&sensors::BatteryDetails) -> Option<u32>| {
        list.iter().filter_map(f).map(u64::from).reduce(|a, b| a + b)
    };
    let list = sensors::battery_details();
    let Some(first) = list.first() else { return Ok(None) };
    Ok(Some(Battery {
        manufacturer: first.manufacturer.as_deref().and_then(clean),
        chemistry: first.chemistry.as_deref().and_then(clean),
        design_mwh: sum(&list, |b| b.design_mwh),
        full_mwh: sum(&list, |b| b.full_mwh),
        cycles: list.iter().filter_map(|b| b.cycles).max(),
        remaining_mwh: sum(&list, |b| b.remaining_mwh),
        voltage_mv: first.voltage_mv,
        online: None,
    }))
}

/// صفوف كروت الشبكة الحقيقية. الجدول محجوز من ويندوز وبيتحرر هون
pub(crate) fn interfaces() -> Res<Vec<MIB_IF_ROW2>> {
    let mut table = std::ptr::null_mut();
    unsafe {
        GetIfTable2(&mut table).ok().map_err(text)?;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
            .iter()
            // ‏0x1 قطعة حقيقية، 0x2 فلتر برنامج فوقها. ‏9 واي فاي، 14 كيبل
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 3 == 1 && matches!(r.PhysicalMediumType.0, 9 | 14))
            .copied()
            .collect();
        FreeMibTable(table.cast());
        Ok(rows)
    }
}

pub fn network() -> Res<Vec<Net>> {
    Ok(interfaces()?
        .iter()
        .map(|r| {
            let kind = Some(if r.PhysicalMediumType.0 == 9 { "Native 802.11" } else { "802.3" }.to_string());
            Net {
                interface_description: clean(&from_wide(&r.Description)),
                media_type: kind.clone(),
                physical_media_type: kind,
                link_speed: link(r).map(|bps| format!("{} Mbps", bps / 1e6)),
                status: Some(if r.OperStatus.0 == 1 { "Up" } else { "Disconnected" }.into()),
                driver_version: None,
            }
        })
        .collect())
}

pub(crate) fn link(r: &MIB_IF_ROW2) -> Option<f64> {
    (r.OperStatus.0 == 1 && r.TransmitLinkSpeed > 0 && r.TransmitLinkSpeed != u64::MAX).then_some(r.TransmitLinkSpeed as f64)
}

pub fn others() -> Res<Others> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Row {
        name: Option<String>,
        status: Option<String>,
        #[serde(rename = "PNPClass")]
        class: Option<String>,
        #[serde(rename = "PNPDeviceID")]
        id: Option<String>,
        config_manager_error_code: Option<u32>,
    }
    let rows: Vec<Row> = Wmi::cimv2()?
        .all("SELECT Name, Status, PNPClass, PNPDeviceID, ConfigManagerErrorCode FROM Win32_PnPEntity")?;
    let id = |r: &Row| r.id.as_deref().unwrap_or_default().to_ascii_uppercase();
    // أسماء سماعات وتلفونات صاحب الجهاز ممكن يكون فيها اسمه: ما بنعرضها ولا بنحفظها
    let paired: Vec<String> = rows
        .iter()
        .filter(|r| id(r).starts_with("BTH"))
        .filter_map(|r| r.name.as_deref().and_then(clean))
        .filter(|n| n.len() > 3)
        .collect();
    let personal = |r: &Row| {
        id(r).starts_with("BTH") || r.name.as_deref().is_some_and(|n| paired.iter().any(|p| n.contains(p.as_str())))
    };
    let mut out = Others::default();
    for class in ["Camera", "AudioEndpoint", "Keyboard", "Mouse", "Bluetooth", "Biometric"] {
        out.devices.insert(class.into(), vec![]);
    }
    for r in rows.iter().filter(|r| !personal(r)) {
        let code = r.config_manager_error_code.unwrap_or(0);
        let part = Part {
            // قطعة بدون تعريف ما إلها اسم. الجزء الأخير من رقمها ممكن يكون تسلسلي، فبينشال
            name: r
                .name
                .as_deref()
                .and_then(clean)
                .or_else(|| r.id.as_deref()?.rsplit_once('\\').map(|(model, _)| model.to_string())),
            status: r.status.clone(),
            problem: Some(if code == 0 { "CM_PROB_NONE".into() } else { code.to_string() }),
        };
        let class = match r.class.as_deref() {
            Some("Image") => "Camera",
            Some(c) => c,
            None => "",
        };
        if let Some(list) = out.devices.get_mut(class) {
            list.push(part.clone());
        }
        // ‏45: مش مشبوكة هلق
        if code != 0 && code != 45 {
            out.problem_devices.push(part);
        }
    }
    Ok(out)
}

pub fn locks() -> Res<Locks> {
    com();
    let secure = LOCAL_MACHINE
        .open(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State")
        .and_then(|k| k.get_u32("UEFISecureBootEnabled"));
    Ok(Locks {
        azure_ad_joined: entra(),
        domain_joined: domain(),
        // ما بنقرأها، فما بنقول «لأ»
        enterprise_joined: None,
        mdm_enrolled: mdm(),
        autopilot_tenant: LOCAL_MACHINE
            .open(r"SOFTWARE\Microsoft\Provisioning\Diagnostics\AutoPilot")
            .and_then(|k| k.get_string("CloudAssignedTenantDomain"))
            .ok()
            .and_then(|s| clean(&s)),
        bitlocker_c: bitlocker(),
        windows_license_status: license(),
        secure_boot: secure.ok(),
    })
}

/// حساب شغل مضاف على ويندوز (نوع 2) مش قفل على الجهاز
fn entra() -> Option<bool> {
    unsafe {
        let info = NetGetAadJoinInformation(PCWSTR::null()).ok()?;
        let joined = info.as_ref().is_some_and(|i| i.joinType == DSREG_DEVICE_JOIN);
        if !info.is_null() {
            NetFreeAadJoinInformation(Some(info));
        }
        Some(joined)
    }
}

fn domain() -> Option<bool> {
    let (mut name, mut status) = (PWSTR::null(), NETSETUP_JOIN_STATUS::default());
    unsafe {
        if NetGetJoinInformation(PCWSTR::null(), &mut name, &mut status) != 0 {
            return None;
        }
        NetApiBufferFree(Some(name.0.cast()));
    }
    Some(status == NetSetupDomainName)
}

fn mdm() -> Option<bool> {
    let root = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Enrollments").ok()?;
    let keys: Vec<String> = root.keys().ok()?.collect();
    Some(keys.iter().filter_map(|k| root.open(k).ok()).any(|k| {
        let value = |name| k.get_string(name).unwrap_or_default();
        real_enrollment(&value("ProviderID"), &value("UPN"), k.get_u32("EnrollmentState").unwrap_or(0))
    }))
}

/// نفس اللي بيعرضه «هذا الكمبيوتر»، وما بدّه صلاحية مدير
fn bitlocker() -> Option<i32> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    unsafe {
        let mut key = Default::default();
        PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &mut key).ok()?;
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!(r"{drive}\")), None).ok()?;
        item.GetInt32(&key).ok()
    }
}

fn license() -> Option<u32> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Row {
        license_status: Option<u32>,
    }
    // رقم ويندوز نفسه، مش أوفيس
    let rows: Vec<Row> = Wmi::cimv2()
        .ok()?
        .all(
            "SELECT LicenseStatus FROM SoftwareLicensingProduct WHERE \
             ApplicationID = '55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL",
        )
        .ok()?;
    let all: Vec<u32> = rows.iter().filter_map(|r| r.license_status).collect();
    // ما في مفتاح أبداً = مش مفعّل
    Some(if all.contains(&1) { 1 } else { all.first().copied().unwrap_or(0) })
}

