//! حساب جوابه معروف: نفس الشغل لازم يعطي نفس الجواب، وإلا القطعة بتغلط.

/// شغلة معالج وحدة: أعداد صحيحة وكسرية مع بعض
pub fn cpu_block(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut f = [1.0f64, 1.5, 2.0, 2.5];
    for _ in 0..20_000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let k = (x >> 12) as f64 / (1u64 << 52) as f64;
        for v in &mut f {
            *v = (*v * 1.000_000_1 + k).sqrt() + 0.5;
        }
    }
    f.iter().fold(x, |h, v| h.rotate_left(17) ^ v.to_bits())
}

/// أنماط معروفة بفحص الذاكرة: العنوان نفسه، عكسه، بتات متبادلة، وعشوائي
fn pattern(pass: u32, at: u64) -> u64 {
    let flip = if pass % 2 == 1 { u64::MAX } else { 0 };
    let word = match pass / 2 % 4 {
        0 => at.wrapping_mul(0x0000_0001_0000_0001),
        1 => 0x5555_5555_5555_5555 ^ at.wrapping_mul(0x0101),
        2 => at.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ at >> 7,
        _ => 0x00FF_00FF_00FF_00FF ^ at.rotate_left(29),
    };
    word ^ flip
}

/// بتعبّي الذاكرة بنمط. `base` مكان أول كلمة، عشان نكشف كلمة انكتبت بمكان غيرها
pub fn fill(words: &mut [u64], pass: u32, base: u64) {
    for (i, w) in words.iter_mut().enumerate() {
        *w = pattern(pass, base + i as u64);
    }
}

/// كم كلمة رجعت غير اللي انكتبت
pub fn check(words: &[u64], pass: u32, base: u64) -> u64 {
    words.iter().enumerate().filter(|(i, w)| **w != pattern(pass, base + *i as u64)).count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_answer_depends_only_on_the_seed() {
        assert_eq!(cpu_block(7), cpu_block(7));
        assert_ne!(cpu_block(7), cpu_block(8));
        assert_ne!(cpu_block(0), 0);
    }

    #[test]
    fn good_memory_has_no_errors() {
        let mut m = vec![0u64; 4099];
        for pass in 0..9 {
            fill(&mut m, pass, 1 << 30);
            assert_eq!(check(&m, pass, 1 << 30), 0, "{pass}");
        }
    }

    #[test]
    fn every_pass_writes_something_else() {
        let words = |pass| {
            let mut m = vec![0u64; 64];
            fill(&mut m, pass, 0);
            m
        };
        for pass in 0..8 {
            assert!(words(pass).iter().zip(words(pass + 1)).all(|(a, b)| *a != b), "{pass}");
        }
    }

    #[test]
    fn one_bad_bit_is_found() {
        for pass in 0..9 {
            let mut m = vec![0u64; 1000];
            fill(&mut m, pass, 0);
            m[517] ^= 1 << 40;
            assert_eq!(check(&m, pass, 0), 1, "{pass}");
        }
    }

    #[test]
    fn word_at_another_address_is_found() {
        let mut m = vec![0u64; 1000];
        fill(&mut m, 0, 0);
        assert_eq!(check(&m, 0, 1000), 1000);
    }
}
