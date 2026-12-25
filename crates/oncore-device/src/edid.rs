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

pub fn parse(b: &[u8]) -> Option<Edid> {
    let b = b.get(..128)?;
    if b[..8] != [0, 255, 255, 255, 255, 255, 255, 0] || b.iter().fold(0u8, |a, x| a.wrapping_add(*x)) != 0 {
        return None;
    }
    let maker = u16::from_be_bytes([b[8], b[9]]);
    let letter = |shift: u16| (b'@' + (maker >> shift & 31) as u8) as char;
    Some(Edid {
        maker: [letter(10), letter(5), letter(0)].iter().collect(),
        product: u16::from_le_bytes([b[10], b[11]]),
        name: b[54..126].as_chunks::<18>().0.iter().find(|d| d[..4] == [0, 0, 0, 0xfc]).and_then(|d| {
            let text: String = d[5..].iter().take_while(|c| **c != b'\n').map(|c| *c as char).collect();
            crate::facts::clean(&text)
        }),
        week: (1..=54).contains(&b[16]).then_some(b[16] as u32),
        year: (b[17] > 0).then_some(1990 + b[17] as u32),
        width_cm: b[21] as u32,
        height_cm: b[22] as u32,
        native: timing(&b[54..72]),
    })
}

/// أول توقيت بالبطاقة هو الدقة الأصلية
fn timing(d: &[u8]) -> Option<Mode> {
    let clock = u16::from_le_bytes([d[0], d[1]]) as f64 * 10_000.0;
    let size = |low: usize, high: u8| d[low] as u32 | (high as u32) << 8;
    let (width, h_blank) = (size(2, d[4] >> 4), size(3, d[4] & 15));
    let (height, v_blank) = (size(5, d[7] >> 4), size(6, d[7] & 15));
    (clock > 0.0 && width > 0 && height > 0).then(|| Mode {
        width,
        height,
        hz: clock / ((width + h_blank) as f64 * (height + v_blank) as f64),
    })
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
