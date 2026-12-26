//! تشغيل القطع على أعلى شغل، وقياسها. الحكم على الأرقام بـ `oncore_device::score`.
pub mod battery;
pub mod cpu;
pub mod disk;
pub mod gpu;
pub mod ram;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

/// متى بيوقف: خلص الوقت، أو المستخدم كبس «وقّف»
pub struct Ctl<'a> {
    pub stop: &'a AtomicBool,
    pub until: Instant,
}

impl<'a> Ctl<'a> {
    pub fn new(stop: &'a AtomicBool, time: Duration) -> Self {
        Self { stop, until: Instant::now() + time }
    }

    pub fn over(&self) -> bool {
        self.stop.load(Relaxed) || Instant::now() >= self.until
    }

    /// بينام لحد ما يخلص الوقت
    pub fn rest(&self) {
        while self.second() {}
    }

    /// بينام لحد ثانية، وبيصحى إذا خلصنا. بيرجّع إذا لسا في وقت
    pub fn second(&self) -> bool {
        let next = Instant::now() + Duration::from_secs(1);
        while Instant::now() < next {
            if self.over() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    }
}

/// الواجهة وويندوز بياخدوا دورهم قبلنا
fn step_aside() {
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}
