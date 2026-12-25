//! الهاردات: المواصفات والصحة. قراءة بس، وما بننفتح أي ملف.
use crate::{text, Res, Wmi};
use oncore_device::{
    facts::clean,
    health::{from_ata, from_nvme, Health},
    model::*,
};
use serde::Deserialize;
use std::ffi::c_void;
use windows::core::{Owned, HSTRING};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::{Ioctl::*, IO::DeviceIoControl};

/// الهاردات الداخلية. الفلاشات والهاردات الخارجية تبعت الفاحص نفسه، فما بتنعرض
pub fn read() -> Res<Disks> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Row {
        device_id: Option<String>,
        friendly_name: Option<String>,
        media_type: Option<u32>,
        bus_type: Option<u32>,
        size: Option<u64>,
        health_status: Option<u32>,
        spindle_speed: Option<u32>,
        firmware_version: Option<String>,
    }
    let rows: Vec<Row> = Wmi::open(r"ROOT\Microsoft\Windows\Storage")?.all(
        "SELECT DeviceId, FriendlyName, MediaType, BusType, Size, HealthStatus, SpindleSpeed, FirmwareVersion FROM MSFT_PhysicalDisk",
    )?;
    let mut disks: Vec<Disk> = rows
        .into_iter()
        .filter(|r| r.bus_type != Some(7))
        .map(|r| {
            let index = r.device_id.and_then(|d| d.trim().parse().ok());
            Disk {
                friendly_name: r.friendly_name.and_then(|s| clean(&s)),
                media_type: named(r.media_type, &[(3, "HDD"), (4, "SSD"), (5, "SCM")]),
                bus_type: named(
                    r.bus_type,
                    &[(3, "ATA"), (8, "RAID"), (10, "SAS"), (11, "SATA"), (12, "SD"), (13, "MMC"), (17, "NVMe"), (19, "UFS")],
                ),
                size: r.size,
                health_status: named(r.health_status, &[(0, "Healthy"), (1, "Warning"), (2, "Unhealthy")]),
                operational_status: None,
                // ‏u32::MAX: مش معروف
                spindle_speed: r.spindle_speed.filter(|s| *s != u32::MAX).map(u64::from),
                firmware_version: r.firmware_version.and_then(|s| clean(&s)),
                health: index.map_or(Health::Unsupported, health),
                index,
            }
        })
        .collect();
    disks.sort_by_key(|d| d.index);
    Ok(Disks { volumes: volumes(&disks)?, disks })
}

fn named(code: Option<u32>, names: &[(u32, &str)]) -> Option<String> {
    names.iter().find(|(c, _)| Some(*c) == code).map(|(_, n)| n.to_string())
}

fn volumes(disks: &[Disk]) -> Res<Vec<Volume>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Row {
        #[serde(rename = "DeviceID")]
        device_id: Option<String>,
        file_system: Option<String>,
        size: Option<u64>,
        free_space: Option<u64>,
    }
    let rows: Vec<Row> =
        Wmi::cimv2()?.all("SELECT DeviceID, FileSystem, Size, FreeSpace FROM Win32_LogicalDisk WHERE DriveType = 3")?;
    Ok(rows
        .into_iter()
        .map(|r| Volume {
            disk: r.device_id.as_deref().and_then(disk_of),
            device_id: r.device_id,
            file_system: r.file_system,
            size: r.size,
            free_space: r.free_space,
        })
        // قسم على هارد خارجي
        .filter(|v| v.disk.is_none_or(|n| disks.iter().any(|d| d.index == Some(n))))
        .collect())
}

fn open(path: &str, access: u32) -> windows::core::Result<Owned<HANDLE>> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .map(|h| Owned::new(h))
    }
}

fn ask(h: &Owned<HANDLE>, code: u32, input: &[u8], out: &mut [u8]) -> windows::core::Result<usize> {
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            **h,
            code,
            Some(input.as_ptr().cast::<c_void>()),
            input.len() as u32,
            Some(out.as_mut_ptr().cast::<c_void>()),
            out.len() as u32,
            Some(&mut got),
            None,
        )?;
    }
    Ok(got as usize)
}

fn word(b: &[u8], at: usize) -> usize {
    b.get(at..at + 4).map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()) as usize)
}

/// ‏"C:" ← رقم الهارد
fn disk_of(letter: &str) -> Option<u32> {
    let mut out = [0u8; 12];
    ask(&open(&format!(r"\\.\{letter}"), 0).ok()?, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut out).ok()?;
    Some(word(&out, 4) as u32)
}

fn words(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn nvme_log(h: &Owned<HANDLE>) -> windows::core::Result<Vec<u8>> {
    const HEAD: usize = 8;
    const REQUEST: usize = 40;
    const LOG: usize = 512;
    // ‏STORAGE_PROPERTY_QUERY وبعدها STORAGE_PROTOCOL_SPECIFIC_DATA، ومكان للجواب
    let mut buf = words(&[
        StorageDeviceProtocolSpecificProperty.0 as u32,
        PropertyStandardQuery.0 as u32,
        ProtocolTypeNvme.0 as u32,
        NVMeDataTypeLogPage.0 as u32,
        2, // صفحة الصحة
        0,
        REQUEST as u32,
        LOG as u32,
        0,
        0,
        0,
        0,
    ]);
    buf.resize(HEAD + REQUEST + LOG, 0);
    let input = buf.clone();
    let got = ask(h, IOCTL_STORAGE_QUERY_PROPERTY, &input, &mut buf)?;
    let (at, len) = (HEAD + word(&buf, HEAD + 16), word(&buf, HEAD + 20));
    Ok(buf.get(at..at + len.min(LOG)).filter(|_| got >= at + LOG).unwrap_or_default().to_vec())
}

/// ‏SMART READ DATA (D0) أو READ THRESHOLDS (D1)
fn ata_sector(h: &Owned<HANDLE>, feature: u8) -> windows::core::Result<Vec<u8>> {
    const HEAD: usize = 16;
    // ‏SENDCMDINPARAMS: الحجم، سجلات الهارد، وبعدها فراغ
    let mut input = words(&[512]);
    input.extend([feature, 1, 1, SMART_CYL_LOW as u8, SMART_CYL_HI as u8, 0xA0, SMART_CMD as u8, 0]);
    input.resize(33, 0);
    let mut out = vec![0u8; HEAD + 512];
    ask(h, SMART_RCV_DRIVE_DATA, &input, &mut out)?;
    Ok(out.split_off(HEAD))
}

/// بنجرّب بدون صلاحية أول. ويندوز بيطلب فتح للكتابة لأوامر SMART نفسها، وما بنبعت أي أمر كتابة
pub fn health(index: u32) -> Health {
    let path = format!(r"\\.\PhysicalDrive{index}");
    let refused = |e: &windows::core::Error| e.code() == ERROR_ACCESS_DENIED.to_hresult();
    let mut denied = false;
    for access in [0, GENERIC_READ.0 | GENERIC_WRITE.0] {
        let h = match open(&path, access) {
            Ok(h) => h,
            Err(e) if refused(&e) => {
                denied = true;
                continue;
            }
            Err(e) => return Health::Failed(text(e)),
        };
        match nvme_log(&h) {
            Ok(log) => {
                if let Some(d) = from_nvme(&log) {
                    return Health::Ready(d);
                }
            }
            Err(e) => denied |= refused(&e),
        }
        if access != 0 {
            let values = ata_sector(&h, READ_ATTRIBUTES as u8).unwrap_or_default();
            let limits = ata_sector(&h, READ_THRESHOLDS as u8).unwrap_or_default();
            if let Some(d) = from_ata(&values, &limits) {
                return Health::Ready(d);
            }
            denied = false;
        }
    }
    if denied {
        Health::NeedsAdmin
    } else {
        Health::Unsupported
    }
}
