//! القراءة من ويندوز. كل دالة بترجّع أنواع `oncore-device`، والحساب كله هناك.
//! الكتابة الوحيدة بـ `bench`: ملف مؤقت لفحص السرعة، بعد موافقة المستخدم.
#![cfg(windows)]
pub mod bench;
pub mod disks;
pub mod live;
pub mod ports;
pub mod radio;
pub mod screens;
pub mod specs;
pub mod speed;
pub mod stress;
pub mod usage;

use serde::de::DeserializeOwned;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use wmi::WMIConnection;

/// الخطأ كلمة للتشخيص، والواجهة بتقول «ما قدرنا نقرأها»
pub type Res<T> = Result<T, String>;

pub(crate) fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(crate) fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

/// كل خيط بيقرأ لحاله، فكل واحد بيجهّز COM لحاله
pub(crate) fn com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

pub(crate) struct Wmi(WMIConnection);

impl Wmi {
    pub fn open(namespace: &str) -> Res<Self> {
        com();
        WMIConnection::with_namespace_path(namespace).map(Self).map_err(text)
    }

    pub fn cimv2() -> Res<Self> {
        Self::open(r"ROOT\CIMV2")
    }

    /// لازم الأعمدة المطلوبة تكون كل حقول `T`
    pub fn all<T: DeserializeOwned>(&self, query: &str) -> Res<Vec<T>> {
        self.0.raw_query(query).map_err(text)
    }

    pub fn first<T: DeserializeOwned + Default>(&self, query: &str) -> Res<T> {
        Ok(self.all(query)?.into_iter().next().unwrap_or_default())
    }
}
