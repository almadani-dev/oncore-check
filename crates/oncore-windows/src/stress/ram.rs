//! كتابة أنماط على كل الذاكرة اللي بيسمح فيها ويندوز، وقراءتها.
use super::{step_aside, Ctl};
use crate::{text, Res};
use oncore_device::{exam::RamRun, kernels};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use windows::Win32::System::{Memory::*, SystemInformation::*, Threading::*};

const PIECE: usize = 64 << 20;

/// قطعة ذاكرة مقفولة بالرام: ما بتنكتب على الهارد
struct Piece(*mut u64);

unsafe impl Send for Piece {}

impl Piece {
    fn new() -> Option<Self> {
        unsafe {
            let p = VirtualAlloc(None, PIECE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if p.is_null() {
                return None;
            }
            let piece = Self(p.cast());
            VirtualLock(p, PIECE).is_ok().then_some(piece)
        }
    }

    fn words(&mut self) -> &mut [u64] {
        unsafe { std::slice::from_raw_parts_mut(self.0, PIECE / 8) }
    }
}

impl Drop for Piece {
    fn drop(&mut self) {
        let _ = unsafe { VirtualFree(self.0.cast(), 0, MEM_RELEASE) };
    }
}

fn memory() -> Res<(u64, u64)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.map_err(text)?;
    Ok((m.ullTotalPhys, m.ullAvailPhys))
}

/// بترجّع حدود ذاكرة البرنامج زي ما كانت، حتى لو صار خطأ
struct WorkingSet(usize, usize);

impl WorkingSet {
    fn grow(bytes: usize) -> Res<Self> {
        let (mut min, mut max) = (0, 0);
        unsafe {
            GetProcessWorkingSetSize(GetCurrentProcess(), &mut min, &mut max).map_err(text)?;
            SetProcessWorkingSetSize(GetCurrentProcess(), min + bytes, max + bytes + (64 << 20)).map_err(text)?;
        }
        Ok(Self(min, max))
    }
}

impl Drop for WorkingSet {
    fn drop(&mut self) {
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), self.0, self.1) };
    }
}

/// `installed`: حجم الرام كله، عشان نقول كم انفحص من كم
pub fn run(ctl: &Ctl, installed: u64) -> Res<RamRun> {
    let start = Instant::now();
    let (total, free) = memory()?;
    // لويندوز والبرامج المفتوحة
    let keep = (total * 15 / 100).max(3 << 29);
    let want = free.saturating_sub(keep).max(256 << 20) as usize / PIECE;
    let _limits = WorkingSet::grow(want * PIECE)?;
    let mut pieces = vec![];
    while pieces.len() < want && !ctl.over() {
        // ويندوز رفض: بنكتفي باللي أخدناه
        let Some(p) = Piece::new() else { break };
        pieces.push(p);
    }
    if pieces.is_empty() {
        return Err("VirtualLock".into());
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8).min(pieces.len());
    let (errors, tested, passes) = (AtomicU64::new(0), AtomicU64::new(0), AtomicU32::new(u32::MAX));
    let share = pieces.len().div_ceil(threads);
    std::thread::scope(|s| {
        for (t, mine) in pieces.chunks_mut(share).enumerate() {
            let (errors, tested, passes) = (&errors, &tested, &passes);
            s.spawn(move || {
                step_aside();
                let base = |i: usize| ((t * share + i) * PIECE / 8) as u64;
                let mut pass = 0;
                // الكل بينكتب قبل ما ينقرأ إشي، فالقراءة من الرام نفسها مش من كاش المعالج
                'time: loop {
                    let mut written = 0;
                    for (i, p) in mine.iter_mut().enumerate() {
                        // بأول لفة، لو الوقت خلص بنفحص اللي انكتب
                        if ctl.over() {
                            break;
                        }
                        kernels::fill(p.words(), pass, base(i));
                        written += 1;
                    }
                    for (i, p) in mine.iter_mut().enumerate().take(written) {
                        if ctl.stop.load(Relaxed) || (pass > 0 && ctl.over()) {
                            break 'time;
                        }
                        errors.fetch_add(kernels::check(std::hint::black_box(p.words()), pass, base(i)), Relaxed);
                        if pass == 0 {
                            tested.fetch_add(PIECE as u64, Relaxed);
                        }
                    }
                    if ctl.over() {
                        break;
                    }
                    pass += 1;
                }
                passes.fetch_min(pass, Relaxed);
            });
        }
    });
    Ok(RamRun {
        secs: start.elapsed().as_secs_f64(),
        tested: tested.into_inner(),
        total: installed.max(total),
        passes: passes.into_inner(),
        errors: errors.into_inner(),
    })
}
