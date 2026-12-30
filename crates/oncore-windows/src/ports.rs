//! شو مشبوك على USB هلق، ومكان كل إشي. سؤال للموزّعات نفسها، بدون صلاحية مدير وبدون ما نلمس الأجهزة.
use crate::{from_wide, text, Res};
use oncore_device::usb::Usb;
use std::fs::{File, OpenOptions};
use std::os::windows::io::AsRawHandle;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::{DeviceAndDriverInstallation::*, Properties::*, Usb::*};
use windows::Win32::Foundation::{DEVPROPKEY, HANDLE};
use windows::Win32::System::IO::DeviceIoControl;

pub fn read() -> Res<Vec<Usb>> {
    let mut all = vec![];
    for name in hubs()? {
        // موزّع انفصل بين السؤالين: بنكمّل بدونه
        if let Some(mut list) = place(&name).and_then(|p| ports(&name, &p)) {
            all.append(&mut list);
        }
    }
    Ok(all)
}

fn hubs() -> Res<Vec<Vec<u16>>> {
    let names = interfaces(&GUID_DEVINTERFACE_USB_HUB)?;
    Ok(names.split(|c| *c == 0).filter(|n| !n.is_empty()).map(|n| [n, &[0]].concat()).collect())
}

/// أسماء كل القطع المشبوكة من هالنوع، وبين كل اسمين صفر
pub(crate) fn interfaces(kind: &GUID) -> Res<Vec<u16>> {
    let mut size = 0;
    unsafe {
        let list = |r: CONFIGRET| if r == CR_SUCCESS { Ok(()) } else { Err(format!("CM {}", r.0)) };
        list(CM_Get_Device_Interface_List_SizeW(
            &mut size,
            kind,
            PCWSTR::null(),
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ))?;
        let mut names = vec![0u16; size as usize];
        list(CM_Get_Device_Interface_ListW(
            kind,
            PCWSTR::null(),
            &mut names,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ))?;
        Ok(names)
    }
}

/// رقم القطعة عند ويندوز، من اسمها (بصفر بآخره)
pub(crate) fn node(name: &[u16]) -> Option<u32> {
    let mut id = [0u16; 512];
    let mut node = 0;
    let mut kind = DEVPROPTYPE::default();
    unsafe {
        let (mut n, key): (u32, *const DEVPROPKEY) = (size_of_val(&id) as u32, &DEVPKEY_Device_InstanceId);
        let r = CM_Get_Device_Interface_PropertyW(PCWSTR(name.as_ptr()), key, &mut kind, Some(id.as_mut_ptr().cast()), &mut n, 0);
        (r == CR_SUCCESS).then_some(())?;
        let r = CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL);
        (r == CR_SUCCESS).then_some(node)
    }
}

/// مكان الموزّع: ‏"PCIROOT(0)#PCI(1400)#USBROOT(0)"
fn place(name: &[u16]) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut kind = DEVPROPTYPE::default();
    let node = node(name)?;
    unsafe {
        let mut n = size_of_val(&path) as u32;
        let r = CM_Get_DevNode_PropertyW(node, &DEVPKEY_Device_LocationPaths, &mut kind, Some(path.as_mut_ptr().cast()), &mut n, 0);
        (r == CR_SUCCESS).then_some(())?;
    }
    // أول واحد من القائمة
    Some(from_wide(&path)).filter(|p| !p.is_empty())
}

fn ask<T>(hub: &File, code: u32, data: &mut T) -> Option<()> {
    let (p, size) = ((&raw mut *data).cast(), size_of::<T>() as u32);
    unsafe { DeviceIoControl(HANDLE(hub.as_raw_handle()), code, Some(p), size, Some(p), size, None, None) }.map_err(text).ok()
}

fn ports(name: &[u16], place: &str) -> Option<Vec<Usb>> {
    let hub = OpenOptions::new().write(true).open(from_wide(name)).ok()?;
    let mut info = USB_NODE_INFORMATION::default();
    ask(&hub, IOCTL_USB_GET_NODE_INFORMATION, &mut info)?;
    let count = unsafe { info.u.HubInformation.HubDescriptor.bNumberOfPorts } as u32;
    Some((1..=count).filter_map(|n| port(&hub, place, n)).collect())
}

/// بعد البنية الأصلية مكان لأنابيب الجهاز، وإلا ويندوز بيرفض السؤال
#[repr(C)]
struct Connection {
    info: USB_NODE_CONNECTION_INFORMATION_EX,
    pipes: [u8; 512],
}

fn port(hub: &File, place: &str, n: u32) -> Option<Usb> {
    let mut c = Connection { info: Default::default(), pipes: [0; 512] };
    c.info.ConnectionIndex = n;
    ask(hub, IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX, &mut c)?;
    let status = c.info.ConnectionStatus;
    if status != DeviceConnected {
        return None;
    }
    let mut speed = USB_NODE_CONNECTION_INFORMATION_EX_V2 { ConnectionIndex: n, ..Default::default() };
    speed.Length = size_of_val(&speed) as u32;
    speed.SupportedUsbProtocols.ul = 4; // Usb300
    let fast = ask(hub, IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2, &mut speed)
        // بت 0: شغال على SuperSpeed أو أسرع
        .is_some_and(|()| unsafe { speed.Flags.ul } & 1 != 0);
    // منفذ USB 3 إله رقمين عند ويندوز: واحد للبطيء وواحد للسريع. بناخد الأصغر
    let mut twin = USB_PORT_CONNECTOR_PROPERTIES { ConnectionIndex: n, ..Default::default() };
    let twin = ask(hub, IOCTL_USB_GET_PORT_CONNECTOR_PROPERTIES, &mut twin)
        .map(|()| (twin.CompanionPortNumber as u32, twin.CompanionHubSymbolicLinkName[0]))
        .filter(|(port, other_hub)| *port > 0 && *other_hub == 0)
        .map_or(n, |(port, _)| port.min(n));
    Some(Usb { path: format!("{place}#USB({twin})"), hub: c.info.DeviceIsHub, fast })
}
