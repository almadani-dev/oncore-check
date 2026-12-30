//! الهاردات: المواصفات والصحة. قراءة بس، وما بننفتح أي ملف.
use crate::{from_wide, text, Res, Wmi};
use oncore_device::{
    bridge::{Bridge, Step},
    facts::clean,
    health::{from_ata, from_nvme, DiskHealth, Health},
    model::*,
};
use serde::Deserialize;
use std::collections::hash_map::RandomState;
use std::ffi::c_void;
use std::hash::{BuildHasher, Hash};
use std::sync::OnceLock;
use windows::core::{Owned, HSTRING};
use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::IscsiDisc::*;
use windows::Win32::Storage::FileSystem::{BusTypeUsb, CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::{Ioctl::*, IO::DeviceIoControl};

/// الهاردات الداخلية أول، وبعدها اللي على USB وكروت الذاكرة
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
        unique_id: Option<String>,
        serial_number: Option<String>,
    }
    let rows: Vec<Row> = Wmi::open(r"ROOT\Microsoft\Windows\Storage")?.all(
        "SELECT DeviceId, FriendlyName, MediaType, BusType, Size, HealthStatus, SpindleSpeed, FirmwareVersion, UniqueId, SerialNumber FROM MSFT_PhysicalDisk",
    )?;
    let mut disks: Vec<Disk> = rows
        .into_iter()
        .map(|r| {
            let index = r.device_id.and_then(|d| d.trim().parse().ok());
            // ‏7: ‏USB، و12: كرت ذاكرة
            let external = matches!(r.bus_type, Some(7 | 12));
            let card = index.filter(|_| external).and_then(described).unwrap_or_default();
            Disk {
                external,
                flash: external && (r.bus_type == Some(12) || card.removable && index.and_then(bridge).is_none()),
                key: mark(&(r.unique_id, r.serial_number, r.size)),
                friendly_name: r.friendly_name.and_then(|s| clean(&s)),
                media_type: named(r.media_type, &[(3, "HDD"), (4, "SSD"), (5, "SCM")]),
                bus_type: named(
                    r.bus_type,
                    &[(3, "ATA"), (7, "USB"), (8, "RAID"), (10, "SAS"), (11, "SATA"), (12, "SD"), (13, "MMC"), (17, "NVMe"), (19, "UFS")],
                ),
                size: r.size,
                health_status: named(r.health_status, &[(0, "Healthy"), (1, "Warning"), (2, "Unhealthy")]),
                operational_status: None,
                // ‏u32::MAX: مش معروف
                spindle_speed: r.spindle_speed.filter(|s| *s != u32::MAX).map(u64::from),
                firmware_version: r.firmware_version.and_then(|s| clean(&s)),
                index,
                ..Default::default()
            }
        })
        .collect();
    for d in &mut disks {
        d.set_health(d.index.map_or(Health::Unsupported, health));
    }
    disks.sort_by_key(|d| (d.external, d.index));
    Ok(Disks { volumes: volumes(&disks)?, disks })
}

/// بصمة بملح عشوائي لكل تشغيلة: منها ما بينعرف الرقم التسلسلي، وما بتنفع برّا هالتشغيلة
fn mark(what: &impl Hash) -> String {
    static SALT: OnceLock<RandomState> = OnceLock::new();
    format!("{:016x}", SALT.get_or_init(RandomState::new).hash_one(what))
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
        Wmi::cimv2()?.all("SELECT DeviceID, FileSystem, Size, FreeSpace FROM Win32_LogicalDisk WHERE DriveType = 2 OR DriveType = 3")?;
    Ok(rows
        .into_iter()
        .map(|r| Volume {
            disk: r.device_id.as_deref().and_then(disk_of),
            device_id: r.device_id,
            file_system: r.file_system,
            size: r.size,
            free_space: r.free_space,
        })
        // قارئ كروت فاضي بيطلع حرف بدون هارد ولا حجم
        .filter(|v| v.disk.map_or(v.size.is_some(), |n| disks.iter().any(|d| d.index == Some(n))))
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
    number(&format!(r"\\.\{letter}"))
}

fn number(path: &str) -> Option<u32> {
    let mut out = [0u8; 12];
    ask(&open(path, 0).ok()?, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut out).ok()?;
    Some(word(&out, 4) as u32)
}

/// القطعة اللي الهارد مشبوك فيها: ‏"USB\VID_0BDA&PID_9210\..." لعلبة. فيه رقم تسلسلي، وما بيطلع من هون
fn parent(index: u32) -> Option<String> {
    let names = signature();
    let mine = names.split(|c| *c == 0).find(|n| !n.is_empty() && number(&from_wide(n)) == Some(index))?;
    let below = crate::ports::node(&[mine, &[0]].concat())?;
    let (mut above, mut id) = (0, [0u16; 512]);
    let found = unsafe { CM_Get_Parent(&mut above, below, 0) == CR_SUCCESS && CM_Get_Device_IDW(above, &mut id, 0) == CR_SUCCESS };
    found.then(|| from_wide(&id))
}

/// علبة USB فيها هارد NVMe، ومنعرف أمرها
fn bridge(index: u32) -> Option<Bridge> {
    parent(index).and_then(|p| Bridge::of(&p))
}

fn words(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// شو الهارد بيقول عن حاله
#[derive(Default)]
struct Card {
    model: String,
    usb: bool,
    /// فلاشة: بتقول عن حالها إنها بتنشال
    removable: bool,
}

fn described(index: u32) -> Option<Card> {
    open(&format!(r"\\.\PhysicalDrive{index}"), 0).ok().map(|h| card(&h))
}

/// بيتغيّر لما ينشبك هارد أو فلاشة أو ينفصل
pub fn signature() -> Vec<u16> {
    crate::ports::interfaces(&GUID_DEVINTERFACE_DISK).unwrap_or_default()
}

fn card(h: &Owned<HANDLE>) -> Card {
    let mut out = [0u8; 1024];
    let query = words(&[StorageDeviceProperty.0 as u32, PropertyStandardQuery.0 as u32, 0]);
    if ask(h, IOCTL_STORAGE_QUERY_PROPERTY, &query, &mut out).is_err() {
        return Card::default();
    }
    // ‏STORAGE_DEVICE_DESCRIPTOR: أماكن الأسماء جوّا نفس الجواب
    let name = |at: usize| match word(&out, at) {
        0 => String::new(),
        at => out[at.min(out.len())..].iter().take_while(|b| **b != 0).map(|b| *b as char).collect(),
    };
    Card { model: format!("{} {}", name(12).trim(), name(16).trim()).trim().into(), usb: word(&out, 28) == BusTypeUsb.0 as usize, removable: out[10] != 0 }
}

/// أمر ATA بيرجّع قطاع واحد. قراءة بس: كل الأوامر اللي منبعتها مكتوبة تحت
#[derive(Clone, Copy)]
struct Task {
    feature: u8,
    /// ‏LBA من الأوطى
    lba: [u8; 3],
    command: u8,
    wide: bool,
}

const fn smart(feature: u8) -> Task {
    Task { feature, lba: [1, SMART_CYL_LOW as u8, SMART_CYL_HI as u8], command: SMART_CMD as u8, wide: false }
}

/// ‏READ LOG EXT: ‏Device Statistics، صفحة العمر
const WEAR: Task = Task { feature: 0, lba: [4, 7, 0], command: 0x2F, wide: true };
/// منه بس «بيلف ولا لأ». فيه كمان رقمه التسلسلي، وما بيطلع من هون
const IDENTIFY: Task = Task { feature: 0, lba: [0; 3], command: 0xEC, wide: false };
const SECONDS: u32 = 5;

fn direct(h: &Owned<HANDLE>, t: Task) -> windows::core::Result<Vec<u8>> {
    #[repr(C)]
    struct Ask(ATA_PASS_THROUGH_EX, [u8; 512]);
    let mut a = Ask(Default::default(), [0; 512]);
    a.0.Length = size_of::<ATA_PASS_THROUGH_EX>() as u16;
    a.0.AtaFlags = (ATA_FLAGS_DATA_IN | ATA_FLAGS_DRDY_REQUIRED | if t.wide { ATA_FLAGS_48BIT_COMMAND } else { 0 }) as u16;
    a.0.DataTransferLength = 512;
    a.0.TimeOutValue = SECONDS;
    a.0.DataBufferOffset = std::mem::offset_of!(Ask, 1);
    a.0.CurrentTaskFile = [t.feature, 1, t.lba[0], t.lba[1], t.lba[2], 0xA0, t.command, 0];
    pass(h, IOCTL_ATA_PASS_THROUGH, &mut a)?;
    // بت 0 بالحالة: الهارد رفض الأمر
    Ok(if a.0.CurrentTaskFile[6] & 1 == 0 { a.1.to_vec() } else { vec![] })
}

/// نفس الأمر لهارد جوّا علبة USB: المعيار اسمه SAT، والعلبة هي اللي بتترجمه
fn through_usb(h: &Owned<HANDLE>, t: Task) -> windows::core::Result<Vec<u8>> {
    // ‏ATA PASS-THROUGH (16): قراءة PIO، وقطاع واحد من الهارد
    let [low, mid, high] = t.lba;
    scsi(h, &[0x85, 4 << 1 | t.wide as u8, 0x0E, 0, t.feature, 0, 1, 0, low, 0, mid, 0, high, 0xA0, t.command, 0], None)
}

/// هارد NVMe جوّا علبة: أمر شريحتها
fn through_bridge(h: &Owned<HANDLE>, b: Bridge) -> Option<DiskHealth> {
    let one = |s: Step| scsi(h, &s.cdb, s.send.as_ref()).ok().filter(|a| !a.is_empty());
    b.health(&b.steps().into_iter().map(one).collect::<Option<Vec<_>>>()?)
}

/// أمر واحد ومعه 512 بايت: `send` بتنبعت، وبدونها بنقرأ. جواب فاضي: انرفض
fn scsi(h: &Owned<HANDLE>, cdb: &[u8], send: Option<&[u8; 512]>) -> windows::core::Result<Vec<u8>> {
    #[repr(C)]
    struct Ask(SCSI_PASS_THROUGH, [u8; 32], [u8; 512]);
    let mut a = Ask(Default::default(), [0; 32], *send.unwrap_or(&[0; 512]));
    a.0.Length = size_of::<SCSI_PASS_THROUGH>() as u16;
    a.0.SenseInfoLength = 32;
    a.0.SenseInfoOffset = std::mem::offset_of!(Ask, 1) as u32;
    a.0.DataIn = if send.is_some() { SCSI_IOCTL_DATA_OUT } else { SCSI_IOCTL_DATA_IN } as u8;
    a.0.DataTransferLength = 512;
    a.0.TimeOutValue = SECONDS;
    a.0.DataBufferOffset = std::mem::offset_of!(Ask, 2);
    a.0.CdbLength = cdb.len() as u8;
    a.0.Cdb[..cdb.len()].copy_from_slice(cdb);
    pass(h, IOCTL_SCSI_PASS_THROUGH, &mut a)?;
    Ok(if a.0.ScsiStatus == 0 { a.2.to_vec() } else { vec![] })
}

fn pass<T>(h: &Owned<HANDLE>, code: u32, data: &mut T) -> windows::core::Result<()> {
    let (p, size) = ((&raw mut *data).cast(), size_of::<T>() as u32);
    unsafe { DeviceIoControl(**h, code, Some(p), size, Some(p), size, Some(&mut 0), None) }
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
    let chip = bridge(index);
    // فلاشة أو كرت: ما إلها سجل، وفي منها بيعلّق على أوامر ما بيعرفها
    if chip.is_none() && described(index).is_some_and(|c| c.removable) {
        return Health::Unsupported;
    }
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
            // في علب بتاخد NVMe أو SATA: إذا ما زبط منكمّل على طريقة SATA
            if let Some(d) = chip.and_then(|b| through_bridge(&h, b)) {
                return Health::Ready(d);
            }
            let card = card(&h);
            let (sector, log): (fn(&_, u8) -> _, fn(&_, Task) -> _) = if card.usb {
                (|h, feature| through_usb(h, smart(feature)), through_usb)
            } else {
                (ata_sector, direct)
            };
            let values = sector(&h, READ_ATTRIBUTES as u8).unwrap_or_default();
            let limits = sector(&h, READ_THRESHOLDS as u8).unwrap_or_default();
            if let Some(d) = from_ata(&values, &limits) {
                return Health::Ready(d.with_life(&card.model, &log(&h, IDENTIFY).unwrap_or_default(), &log(&h, WEAR).unwrap_or_default()));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// الاسم فيه رقم تسلسلي، ونتيجة البناء بتنشاف: ما بينطبع
    #[test]
    fn windows_says_where_a_drive_is_plugged() {
        let index = disk_of("C:").unwrap();
        let bus = parent(index).and_then(|p| p.split_once('\\').map(|(bus, _)| bus.to_string()));
        println!("{bus:?}");
        assert!(bus.is_some_and(|b| !b.is_empty()));
        assert!(parent(9_999).is_none());
    }
}
