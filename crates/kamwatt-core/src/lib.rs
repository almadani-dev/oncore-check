//! محرّك «كم واط»: قراءة الحساسات، حساب الاستهلاك، والتخزين. ما إله علاقة بالواجهة.
pub mod accounting;
pub mod battery;
pub mod config;
#[cfg(windows)]
pub mod sensors;
pub mod store;
