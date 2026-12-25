//! حساب جوابه معروف: نفس الشغل لازم يعطي نفس الجواب، وإلا القطعة بتغلط.

/// شغلة معالج وحدة: أعداد صحيحة وكسرية مع بعض
pub fn cpu_block(_seed: u64) -> u64 {
    0
}

/// بتعبّي الذاكرة بنمط. `base` مكان أول كلمة، عشان نكشف كلمة انكتبت بمكان غيرها
pub fn fill(_words: &mut [u64], _pass: u32, _base: u64) {}

/// كم كلمة رجعت غير اللي انكتبت
pub fn check(_words: &[u64], _pass: u32, _base: u64) -> u64 {
    0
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
