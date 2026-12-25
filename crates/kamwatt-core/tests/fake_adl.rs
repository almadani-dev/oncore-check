//! مكتبة atiadlxx.dll وهمية بنفس التعريفات الرسمية: كرت مدمج (لازم ينتجاهل) وكرت منفصل بمخرجين.
#![crate_type = "cdylib"]
#![allow(non_snake_case)]
use std::ffi::c_void;

type Malloc = unsafe extern "system" fn(i32) -> *mut c_void;

#[no_mangle]
pub unsafe extern "C" fn ADL2_Main_Control_Create(m: Malloc, _connected: i32, ctx: *mut *mut c_void) -> i32 {
    *ctx = m(16);
    0
}
#[no_mangle]
pub extern "C" fn ADL2_Main_Control_Destroy(ctx: *mut c_void) -> i32 {
    if ctx.is_null() { -1 } else { 0 }
}
#[no_mangle]
pub unsafe extern "C" fn ADL2_Adapter_NumberOfAdapters_Get(_: *mut c_void, n: *mut i32) -> i32 {
    *n = 3;
    0
}

#[repr(C)]
struct AdapterInfo {
    size: i32,
    index: i32,
    udid: [u8; 256],
    bus: i32,
    device: i32,
    function: i32,
    vendor: i32,
    name: [u8; 256],
    display: [u8; 256],
    present: i32,
    exist: i32,
    driver: [u8; 256],
    driver_ext: [u8; 256],
    pnp: [u8; 256],
    os_index: i32,
}
#[no_mangle]
pub unsafe extern "C" fn ADL2_Adapter_AdapterInfo_Get(_: *mut c_void, out: *mut AdapterInfo, size: i32) -> i32 {
    if size as usize != 3 * std::mem::size_of::<AdapterInfo>() {
        return -2;
    }
    for (i, bus) in [6, 3, 3].into_iter().enumerate() {
        let a = &mut *out.add(i);
        a.index = i as i32;
        a.bus = bus;
        a.present = 1;
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn ADL2_Adapter_ASICFamilyType_Get(_: *mut c_void, i: i32, kinds: *mut i32, valid: *mut i32) -> i32 {
    *kinds = if i == 0 { 2 } else { 1 };
    *valid = 0xff;
    0
}
#[no_mangle]
pub unsafe extern "C" fn ADL2_New_QueryPMLogData_Get(_: *mut c_void, i: i32, out: *mut i32) -> i32 {
    let mut set = |sensor: usize, v: i32| {
        *out.add(1 + sensor * 2) = 1;
        *out.add(2 + sensor * 2) = v;
    };
    if i == 0 {
        set(23, 99);
    } else {
        set(23, 47);
        set(19, 65);
        set(8, 58);
    }
    0
}
