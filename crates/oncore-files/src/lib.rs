//! النتائج المحفوظة: المجلد والملفات، وجدول الإكسل.
pub mod excel;
pub mod store;

pub type Res<T> = Result<T, String>;
