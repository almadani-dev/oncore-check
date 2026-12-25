//! بطاقة تعريف الشاشة (EDID): أول 128 بايت بتبعتهم الشاشة نفسها.
use crate::model::Mode;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edid {
    pub maker: String,
    pub product: u16,
    pub name: Option<String>,
    pub week: Option<u32>,
    pub year: Option<u32>,
    pub width_cm: u32,
    pub height_cm: u32,
    pub native: Option<Mode>,
}

pub fn parse(_b: &[u8]) -> Option<Edid> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CMN 1521، ‏1920×1080 على 144
    fn sample() -> [u8; 128] {
        let mut b = [0u8; 128];
        b[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        let maker = ((b'C' - 64) as u16) << 10 | ((b'M' - 64) as u16) << 5 | (b'N' - 64) as u16;
        b[8..10].copy_from_slice(&maker.to_be_bytes());
        b[10..12].copy_from_slice(&0x1521u16.to_le_bytes());
        b[16] = 10;
        b[17] = 30;
        b[21] = 34;
        b[22] = 19;
        // 2080 × 1130 × 144 = 338,457,600 هرتز
        b[54..56].copy_from_slice(&33846u16.to_le_bytes());
        b[56] = (1920 & 0xff) as u8;
        b[57] = 160;
        b[58] = ((1920 >> 8) << 4) as u8;
        b[59] = (1080 & 0xff) as u8;
        b[60] = 50;
        b[61] = ((1080 >> 8) << 4) as u8;
        b[72..90].copy_from_slice(b"\0\0\0\xfc\0TEST PANEL\n  ");
        seal(&mut b);
        b
    }

    fn seal(b: &mut [u8; 128]) {
        b[127] = 0;
        b[127] = 0u8.wrapping_sub(b.iter().fold(0u8, |a, x| a.wrapping_add(*x)));
    }

    #[test]
    fn reads_a_panel() {
        let e = parse(&sample()).unwrap();
        assert_eq!((e.maker.as_str(), e.product), ("CMN", 0x1521));
        assert_eq!((e.week, e.year), (Some(10), Some(2020)));
        assert_eq!((e.width_cm, e.height_cm), (34, 19));
        assert_eq!(e.name.as_deref(), Some("TEST PANEL"));
        let m = e.native.unwrap();
        assert_eq!((m.width, m.height, m.hz.round()), (1920, 1080, 144.0));
    }

    #[test]
    fn broken_blocks_are_refused() {
        assert_eq!(parse(&sample()[..20]), None);
        let mut b = sample();
        b[0] = 1;
        seal(&mut b);
        assert_eq!(parse(&b), None, "بداية غلط");
        let mut b = sample();
        b[30] ^= 1;
        assert_eq!(parse(&b), None, "مجموع غلط");
    }

    #[test]
    fn no_timing_is_not_a_guess() {
        let mut b = sample();
        b[54..72].fill(0);
        b[72..90].fill(0);
        b[16] = 255;
        seal(&mut b);
        let e = parse(&b).unwrap();
        assert_eq!((e.native, e.name, e.week), (None, None, None));
    }
}
