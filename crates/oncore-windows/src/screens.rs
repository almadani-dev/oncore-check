//! الشاشات المشبوكة هلق، الداخلية والخارجية.
use crate::{from_wide, text, Res};
use oncore_device::{edid, facts::clean, model::*};
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_DISPLAY_SETTINGS_MODE};
use windows_registry::LOCAL_MACHINE;

fn active() -> Res<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    // ممكن تنشبك شاشة بين السؤالين، فبنعيد
    for _ in 0..3 {
        let (mut paths, mut modes) = (0, 0);
        unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).ok().map_err(text)?;
            let mut p = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
            let mut m = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, p.as_mut_ptr(), &mut modes, m.as_mut_ptr(), None).is_ok() {
                p.truncate(paths as usize);
                m.truncate(modes as usize);
                return Ok((p, m));
            }
        }
    }
    Err("QueryDisplayConfig".into())
}

/// بيتغيّر لما تنشبك شاشة أو تنفصل، أو تتغيّر دقتها أو ترددها
pub fn signature() -> Vec<(u32, i32, u32, u32, u32, u32)> {
    let Ok((paths, modes)) = active() else { return vec![] };
    paths
        .iter()
        .map(|p| {
            let (w, h) = source(p, &modes).map(|s| (s.width, s.height)).unwrap_or_default();
            let t = &p.targetInfo;
            (t.adapterId.LowPart, t.adapterId.HighPart, t.id, w, h, t.refreshRate.Numerator / t.refreshRate.Denominator.max(1))
        })
        .collect()
}

fn source(p: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> Option<DISPLAYCONFIG_SOURCE_MODE> {
    let m = modes.get(unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
    (m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE).then_some(unsafe { m.Anonymous.sourceMode })
}

pub fn read() -> Res<Vec<Monitor>> {
    let (paths, modes) = active()?;
    let mut list: Vec<Monitor> = paths.iter().map(|p| monitor(p, &modes)).collect();
    list.sort_by_key(|m| !m.internal());
    Ok(list)
}

fn monitor(p: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> Monitor {
    let t = &p.targetInfo;
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    target.header.size = size_of_val(&target) as u32;
    target.header.adapterId = t.adapterId;
    target.header.id = t.id;
    let mut device = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    device.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
    device.header.size = size_of_val(&device) as u32;
    device.header.adapterId = p.sourceInfo.adapterId;
    device.header.id = p.sourceInfo.id;
    let (has_target, has_source) = unsafe {
        (DisplayConfigGetDeviceInfo(&mut target.header) == 0, DisplayConfigGetDeviceInfo(&mut device.header) == 0)
    };
    let card = has_target.then(|| raw_edid(&from_wide(&target.monitorDevicePath))).flatten().and_then(|b| edid::parse(&b));
    let friendly = has_target.then(|| clean(&from_wide(&target.monitorFriendlyDeviceName))).flatten();
    let rate = t.refreshRate;
    let place = source(p, modes);
    let current = place.map(|s| Mode {
        width: s.width,
        height: s.height,
        hz: if rate.Denominator > 0 { rate.Numerator as f64 / rate.Denominator as f64 } else { 0.0 },
    });
    let native = card.as_ref().and_then(|c| c.native).map(|m| (m.width, m.height));
    let mut m = Monitor {
        connection: Some(t.outputTechnology.0 as u32),
        current,
        left: place.map_or(0, |s| s.position.x),
        top: place.map_or(0, |s| s.position.y),
        best: has_source.then(|| best_mode(&device.viewGdiDeviceName, native)).flatten(),
        ..Default::default()
    };
    if let Some(c) = card {
        m.name = friendly.or(c.name);
        m.manufacturer = Some(c.maker);
        m.product = Some(format!("{:04X}", c.product));
        (m.year, m.week) = (c.year, c.week);
        (m.width_cm, m.height_cm) = (Some(c.width_cm), Some(c.height_cm));
    } else {
        m.name = friendly;
    }
    m
}

/// ‏"\\?\DISPLAY#CMN1521#4&abc&0&UID8388688#{…}" ← مكانها بالريجستري
fn raw_edid(path: &str) -> Option<Vec<u8>> {
    let mut parts = path.strip_prefix(r"\\?\")?.split('#');
    let (bus, model, instance) = (parts.next()?, parts.next()?, parts.next()?);
    let key = format!(r"SYSTEM\CurrentControlSet\Enum\{bus}\{model}\{instance}\Device Parameters");
    Some(LOCAL_MACHINE.open(key).ok()?.get_value("EDID").ok()?.to_vec())
}

/// أعلى تردد على الدقة الأصلية. بدون EDID: أكبر دقة بيعرضها ويندوز
fn best_mode(device: &[u16; 32], native: Option<(u32, u32)>) -> Option<Mode> {
    let mut all = vec![];
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let mut i = 0;
    while unsafe { EnumDisplaySettingsW(PCWSTR(device.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut d) }.as_bool() {
        all.push(Mode { width: d.dmPelsWidth, height: d.dmPelsHeight, hz: d.dmDisplayFrequency as f64 });
        i += 1;
    }
    let area = |m: &Mode| m.width as u64 * m.height as u64;
    let wanted = native
        .filter(|(w, h)| all.iter().any(|m| (m.width, m.height) == (*w, *h)))
        .or_else(|| all.iter().max_by_key(|m| area(m)).map(|m| (m.width, m.height)))?;
    all.into_iter().filter(|m| (m.width, m.height) == wanted).max_by(|a, b| a.hz.total_cmp(&b.hz))
}
