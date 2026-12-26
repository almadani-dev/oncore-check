//! خريطة الكيبورد، ومين رد ومين لأ. الأسماء هي `KeyboardEvent.code`: مكان الزر، مهما كانت اللغة.
use crate::hand::KeyboardRun;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    /// موجود بكل كيبورد
    Main,
    /// لوحة الأرقام: بتنحسب بس إذا انكبس منها زر
    Pad,
    /// كثير لابتوبات بدونه، فسكوته مش عطل
    Extra,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub code: &'static str,
    pub label: &'static str,
    /// العرض بربع زر
    pub width: u8,
    pub group: Group,
}

pub const ROWS: [&[Key]; 6] = [&[]; 6];
pub const EXTRA: &[Key] = &[];
pub const PAD: [&[Key]; 5] = [&[]; 5];

pub fn all() -> impl Iterator<Item = &'static Key> {
    ROWS.into_iter().chain([EXTRA]).chain(PAD).flatten()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Pressed,
    /// لسا ما رد
    Silent,
    /// مش محسوب
    Absent,
}

/// مين انكبس بس، بدون ترتيب الكبسات
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys {
    pressed: BTreeSet<&'static str>,
    /// المستخدم غيّر رأينا: موجود أو مش موجود
    flipped: BTreeSet<&'static str>,
}

impl Keys {
    pub fn press(&mut self, code: &str) {
        todo!()
    }

    /// كبسة بالماوس على زر: «مش موجود بجهازي»، أو العكس
    pub fn flip(&mut self, code: &str) {
        todo!()
    }

    pub fn look(&self, key: &Key) -> Look {
        todo!()
    }

    /// أسماء اللي ما ردوا
    pub fn dead(&self) -> Vec<&'static str> {
        todo!()
    }

    pub fn result(&self) -> KeyboardRun {
        KeyboardRun { pressed: self.pressed.len() as u32, dead: self.dead().into_iter().map(Into::into).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every(g: Group) -> impl Iterator<Item = &'static Key> {
        all().filter(move |k| k.group == g)
    }

    /// كل أزرار الكيبورد الأساسية انكبست ما عدا `but`
    fn pressed_but(but: &[&str]) -> Keys {
        let mut k = Keys::default();
        every(Group::Main).filter(|key| !but.contains(&key.code)).for_each(|key| k.press(key.code));
        k
    }

    #[test]
    fn the_map_is_complete_and_has_no_repeats() {
        let codes: BTreeSet<_> = all().map(|k| k.code).collect();
        assert_eq!(codes.len(), all().count());
        for c in ["Escape", "F12", "Digit0", "KeyQ", "KeyM", "Space", "Enter", "ArrowUp", "MetaLeft", "Numpad5", "NumpadEnter", "PrintScreen"] {
            assert!(codes.contains(c), "{c}");
        }
        assert!(all().all(|k| !k.label.is_empty() && k.width > 0));
        // كل صفوف الكيبورد بنفس العرض
        let widths = ROWS.map(|r| r.iter().map(|k| k.width as u32).sum::<u32>());
        assert_eq!(widths, [widths[0]; 6]);
    }

    #[test]
    fn a_pressed_key_is_not_dead() {
        let mut k = pressed_but(&["KeyA", "F5"]);
        assert_eq!(k.dead(), ["F5", "A"]);
        k.press("KeyA");
        assert_eq!(k.result().dead, ["F5"]);
        assert_eq!(k.result().pressed as usize, every(Group::Main).count() - 1);
    }

    #[test]
    fn a_missing_key_can_be_taken_out() {
        let mut k = pressed_but(&["F5"]);
        k.flip("F5");
        assert_eq!(k.dead(), [""; 0]);
        assert_eq!(k.result().pressed as usize, every(Group::Main).count() - 1, "انشال، ما انكبس");
        k.flip("F5");
        assert_eq!(k.dead(), ["F5"]);
        // زر رد ما بينشال
        k.flip("KeyA");
        assert_eq!(k.dead(), ["F5"]);
    }

    #[test]
    fn number_pad_counts_only_where_it_exists() {
        let mut k = pressed_but(&[]);
        assert!(k.dead().is_empty());
        k.press("Numpad5");
        assert_eq!(k.dead().len(), every(Group::Pad).count() - 1);
    }

    #[test]
    fn rare_keys_count_only_when_the_user_says_so() {
        let mut k = pressed_but(&[]);
        let menu = all().find(|k| k.code == "ContextMenu").unwrap();
        assert_eq!(k.look(menu), Look::Absent);
        k.flip("ContextMenu");
        assert_eq!((k.look(menu), k.dead().len()), (Look::Silent, 1));
        k.press("ContextMenu");
        assert_eq!((k.look(menu), k.dead().len()), (Look::Pressed, 0));
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let mut k = Keys::default();
        k.press("BrowserSearch");
        k.flip("LaunchMail");
        assert_eq!(k, Keys::default());
    }
}
