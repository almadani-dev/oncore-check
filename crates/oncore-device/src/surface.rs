//! فحص السطح كله: قراءة الهارد من أوله لآخره، وخريطة بأبطأ قراءة بكل مربع. أرقام بس، بدون أي محتوى.
use crate::exam::Progress;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const CELLS: u64 = 600;
/// أبطأ من هيك وما ردّ: ما في داعي نستنّى أكثر
pub const PATIENCE: Duration = Duration::from_secs(30);

/// شو أسوأ إشي صار بالمربع. الترتيب من الأحسن للأسوأ
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum Cell {
    #[default]
    Unread,
    Good,
    Fair,
    Slow,
    VerySlow,
    Bad,
}

impl From<u8> for Cell {
    fn from(n: u8) -> Self {
        [Self::Unread, Self::Good, Self::Fair, Self::Slow, Self::VerySlow].get(n as usize).copied().unwrap_or(Self::Bad)
    }
}

impl From<Cell> for u8 {
    fn from(c: Cell) -> u8 {
        c as u8
    }
}

impl Cell {
    /// وقت قراءة ميجا وحدة. حتى الهارد القديم بيقرأها بـ 20 جزء من الألف
    fn of(time: Duration) -> Self {
        match time.as_millis() {
            0..50 => Self::Good,
            50..150 => Self::Fair,
            150..500 => Self::Slow,
            _ => Self::VerySlow,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Ended {
    #[default]
    Running,
    Complete,
    /// المستخدم وقّفه
    Stopped,
    /// الهارد بطّل يرد
    Silent,
    /// انفصل بالنص: مش عيب فيه
    Gone,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surface {
    pub cells: Vec<Cell>,
    pub total: u64,
    pub read: u64,
    /// أماكن ما انقرأت
    pub errors: u64,
    /// أماكن أخدت أكثر من نص ثانية
    pub slow: u64,
    pub secs: f64,
    pub ended: Ended,
}

/// اللي تغيّر من آخر مرة، عشان ما تنبعت الخريطة كلها كل ربع ثانية
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    from: usize,
    now: Surface,
}

impl Surface {
    pub fn new(total: u64) -> Self {
        Self { cells: vec![Cell::Unread; CELLS as usize], total, ..Default::default() }
    }

    fn cell(&self, at: u64) -> usize {
        ((at as u128 * CELLS as u128 / self.total.max(1) as u128) as usize).min(CELLS as usize - 1)
    }

    /// قراءة خلصت. `time` فاضي: ما انقرأت. بلوك أكبر من مربع بيعبّي كل مربعاته
    pub fn note(&mut self, at: u64, len: u64, time: Option<Duration>) {
        let now = time.map_or(Cell::Bad, Cell::of);
        for i in self.cell(at)..=self.cell((at + len).saturating_sub(1)) {
            self.cells[i] = self.cells[i].max(now);
        }
        self.read += len;
        self.errors += (now == Cell::Bad) as u64;
        self.slow += (now == Cell::VerySlow) as u64;
    }

    /// القراءة بالترتيب، فاللي تغيّر من آخر مربع لهلق
    pub fn patch(&self, from: usize) -> (Patch, usize) {
        let to = self.cell(self.read.saturating_sub(1));
        let cells = self.cells.get(from..=to).unwrap_or_default().to_vec();
        (Patch { from, now: Self { cells, ..self.clone() } }, to)
    }

    pub fn apply(&mut self, p: Patch) {
        let mut cells = std::mem::take(&mut self.cells);
        cells.resize(CELLS as usize, Cell::Unread);
        for (old, new) in cells.iter_mut().skip(p.from).zip(p.now.cells) {
            *old = new;
        }
        *self = Self { cells, ..p.now };
    }

    pub fn pct(&self) -> f64 {
        (self.read as f64 * 100.0 / self.total.max(1) as f64).min(100.0)
    }

    pub fn mbps(&self) -> Option<f64> {
        (self.secs > 0.5).then(|| self.read as f64 / self.secs / 1e6)
    }

    pub fn progress(&self) -> Progress {
        Progress { pct: self.pct(), left_s: self.left_s() }
    }

    pub fn left_s(&self) -> u32 {
        self.mbps().filter(|v| *v > 0.0).map_or(0, |v| (self.total.saturating_sub(self.read) as f64 / v / 1e6) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;
    const fn ms(n: u64) -> Option<Duration> {
        Some(Duration::from_millis(n))
    }

    #[test]
    fn the_worst_read_colours_the_square() {
        let mut s = Surface::new(1200 * MB);
        for (at, time) in [(0, ms(5)), (1, ms(600)), (2, ms(60)), (3, ms(5)), (4, None), (5, ms(5)), (6, ms(200))] {
            s.note(at * MB, MB, time);
        }
        assert_eq!(s.cells[..5], [Cell::VerySlow, Cell::Fair, Cell::Bad, Cell::Slow, Cell::Unread]);
        assert_eq!((s.errors, s.slow, s.read), (1, 1, 7 * MB));
    }

    #[test]
    fn a_small_stick_fills_every_square() {
        let mut s = Surface::new(100 * MB);
        for i in 0..100 {
            s.note(i * MB, MB, ms(5));
        }
        assert!(s.cells.iter().all(|c| *c == Cell::Good));
        assert_eq!(s.pct(), 100.0);
    }

    #[test]
    fn patches_rebuild_the_same_map() {
        let (mut here, mut there, mut from) = (Surface::new(1800 * MB), Surface::new(1800 * MB), 0);
        for i in 0..1800 {
            here.note(i * MB, MB, if i == 700 { None } else { ms(i % 90) });
            here.secs += 0.25;
            if i % 37 == 0 || i == 1799 {
                here.ended = if i == 1799 { Ended::Complete } else { Ended::Running };
                let (p, next) = here.patch(from);
                from = next;
                let text = serde_json::to_string(&p).unwrap();
                assert!(text.len() < 400, "{}", text.len());
                there.apply(serde_json::from_str(&text).unwrap());
                assert_eq!(there, here, "{i}");
            }
        }
    }

    #[test]
    fn time_left_follows_the_speed() {
        let s = Surface { total: 1_000_000_000, read: 250_000_000, secs: 2.5, ..Surface::new(1) };
        assert_eq!((s.pct(), s.mbps(), s.left_s()), (25.0, Some(100.0), 7));
        assert_eq!((Surface::new(5).mbps(), Surface::new(5).left_s()), (None, 0));
    }
}
