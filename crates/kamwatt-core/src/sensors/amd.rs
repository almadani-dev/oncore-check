//! قراءة كرت AMD المنفصل من مكتبة ADL اللي بتيجي مع تعريف الكرت (atiadlxx.dll).
//! التعريفات من adl_defines.h / adl_structures.h الرسمية. الكرت المدمج ما بنحسبه: طاقته ضمن المعالج.
use super::{gpu::Reading, Lib};
use std::ffi::c_void;
use std::path::Path;

const ADL_OK: i32 = 0;
const ADAPTER_INFO_SIZE: usize = 1572;
const ADAPTER_INDEX_AT: usize = 4;
const BUS_AT: usize = 264;
const PRESENT_AT: usize = 792;
const ASIC_DISCRETE: i32 = 1;
const ASIC_INTEGRATED: i32 = 2;
const TEMP_EDGE: usize = 8;
const ACTIVITY_GFX: usize = 19;
const ASIC_POWER: usize = 23;
const BOARD_POWER: usize = 73;
const MAX_SENSORS: usize = 256;

#[repr(C)]
#[derive(Clone, Copy)]
struct Sensor {
    supported: i32,
    value: i32,
}

#[repr(C)]
struct PmLog {
    size: i32,
    sensors: [Sensor; MAX_SENSORS],
}

type Ctx = *mut c_void;
type Malloc = unsafe extern "system" fn(i32) -> *mut c_void;

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
}

unsafe extern "system" fn adl_malloc(n: i32) -> *mut c_void {
    malloc(n.max(0) as usize)
}

pub fn available() -> bool {
    Lib::system("atiadlxx.dll").is_some()
}

pub fn read() -> Option<Reading> {
    unsafe { read_lib(&Lib::system("atiadlxx.dll")?) }
}

/// نفس القراءة من ملف مكتبة محدد (للاختبار بمكتبة وهمية).
#[doc(hidden)]
pub fn read_with(dll: &Path) -> Option<(f64, f64, Option<f64>)> {
    unsafe { read_lib(&Lib::path(dll)?) }.map(|r| (r.watts, r.util, r.temp))
}

unsafe fn read_lib(lib: &Lib) -> Option<Reading> {
    let create: unsafe extern "C" fn(Malloc, i32, *mut Ctx) -> i32 = lib.get(c"ADL2_Main_Control_Create")?;
    let destroy: unsafe extern "C" fn(Ctx) -> i32 = lib.get(c"ADL2_Main_Control_Destroy")?;
    let mut ctx = std::ptr::null_mut();
    if create(adl_malloc, 1, &mut ctx) != ADL_OK {
        return None;
    }
    let r = read_ctx(lib, ctx);
    destroy(ctx);
    r
}

unsafe fn read_ctx(lib: &Lib, ctx: Ctx) -> Option<Reading> {
    let count: unsafe extern "C" fn(Ctx, *mut i32) -> i32 = lib.get(c"ADL2_Adapter_NumberOfAdapters_Get")?;
    let infos: unsafe extern "C" fn(Ctx, *mut c_void, i32) -> i32 = lib.get(c"ADL2_Adapter_AdapterInfo_Get")?;
    let family: unsafe extern "C" fn(Ctx, i32, *mut i32, *mut i32) -> i32 = lib.get(c"ADL2_Adapter_ASICFamilyType_Get")?;
    let query: unsafe extern "C" fn(Ctx, i32, *mut PmLog) -> i32 = lib.get(c"ADL2_New_QueryPMLogData_Get")?;

    let mut n = 0;
    if count(ctx, &mut n) != ADL_OK || !(1..=256).contains(&n) {
        return None;
    }
    let mut buf = vec![0u8; n as usize * ADAPTER_INFO_SIZE];
    if infos(ctx, buf.as_mut_ptr().cast(), buf.len() as i32) != ADL_OK {
        return None;
    }
    let mut buses = vec![];
    let mut total: Option<Reading> = None;
    for a in buf.chunks_exact(ADAPTER_INFO_SIZE) {
        let int = |at: usize| i32::from_le_bytes([a[at], a[at + 1], a[at + 2], a[at + 3]]);
        let (index, bus) = (int(ADAPTER_INDEX_AT), int(BUS_AT));
        // كل مخرج شاشة بيطلع كأنه كرت لحاله: بنعدّ كل كرت مرة
        if int(PRESENT_AT) == 0 || buses.contains(&bus) {
            continue;
        }
        let (mut kinds, mut valid) = (0, 0);
        if family(ctx, index, &mut kinds, &mut valid) != ADL_OK {
            continue;
        }
        let kinds = kinds & valid;
        if kinds & ASIC_DISCRETE == 0 || kinds & ASIC_INTEGRATED != 0 {
            continue;
        }
        let mut log = PmLog { size: 0, sensors: [Sensor { supported: 0, value: 0 }; MAX_SENSORS] };
        log.size = std::mem::size_of::<PmLog>() as i32;
        if query(ctx, index, &mut log) != ADL_OK {
            continue;
        }
        let get = |i: usize| (log.sensors[i].supported != 0).then_some(log.sensors[i].value as f64);
        let Some(w) = get(ASIC_POWER).or_else(|| get(BOARD_POWER)).filter(|w| (0.0..=1000.0).contains(w)) else {
            continue;
        };
        buses.push(bus);
        let t = total.get_or_insert_with(Reading::default);
        t.watts += w;
        t.util = t.util.max(get(ACTIVITY_GFX).unwrap_or(0.0).clamp(0.0, 100.0));
        t.temp = t.temp.or(get(TEMP_EDGE).filter(|c| (1.0..=130.0).contains(c)));
    }
    total
}
