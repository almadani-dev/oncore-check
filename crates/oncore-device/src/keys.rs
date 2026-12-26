//! خريطة الكيبورد، ومين رد ومين لأ. الأسماء هي `KeyboardEvent.code`: مكان الزر، مهما كانت اللغة.
use crate::hand::KeyboardRun;
use std::collections::BTreeSet;
use Group::*;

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

const fn key(code: &'static str, label: &'static str, width: u8, group: Group) -> Key {
    Key { code, label, width, group }
}

pub const ROWS: [&[Key]; 6] = [
    &[
        key("Escape", "Esc", 4, Main),
        key("F1", "F1", 4, Main),
        key("F2", "F2", 4, Main),
        key("F3", "F3", 4, Main),
        key("F4", "F4", 4, Main),
        key("F5", "F5", 4, Main),
        key("F6", "F6", 4, Main),
        key("F7", "F7", 4, Main),
        key("F8", "F8", 4, Main),
        key("F9", "F9", 4, Main),
        key("F10", "F10", 4, Main),
        key("F11", "F11", 4, Main),
        key("F12", "F12", 4, Main),
        key("PrintScreen", "PrtSc", 4, Extra),
        key("Insert", "Ins", 4, Extra),
        key("Delete", "Del", 4, Main),
    ],
    &[
        key("Backquote", "`", 4, Main),
        key("Digit1", "1", 4, Main),
        key("Digit2", "2", 4, Main),
        key("Digit3", "3", 4, Main),
        key("Digit4", "4", 4, Main),
        key("Digit5", "5", 4, Main),
        key("Digit6", "6", 4, Main),
        key("Digit7", "7", 4, Main),
        key("Digit8", "8", 4, Main),
        key("Digit9", "9", 4, Main),
        key("Digit0", "0", 4, Main),
        key("Minus", "-", 4, Main),
        key("Equal", "=", 4, Main),
        key("Backspace", "Backspace", 12, Main),
    ],
    &[
        key("Tab", "Tab", 6, Main),
        key("KeyQ", "Q", 4, Main),
        key("KeyW", "W", 4, Main),
        key("KeyE", "E", 4, Main),
        key("KeyR", "R", 4, Main),
        key("KeyT", "T", 4, Main),
        key("KeyY", "Y", 4, Main),
        key("KeyU", "U", 4, Main),
        key("KeyI", "I", 4, Main),
        key("KeyO", "O", 4, Main),
        key("KeyP", "P", 4, Main),
        key("BracketLeft", "[", 4, Main),
        key("BracketRight", "]", 4, Main),
        key("Backslash", "\\", 10, Main),
    ],
    &[
        key("CapsLock", "Caps", 7, Main),
        key("KeyA", "A", 4, Main),
        key("KeyS", "S", 4, Main),
        key("KeyD", "D", 4, Main),
        key("KeyF", "F", 4, Main),
        key("KeyG", "G", 4, Main),
        key("KeyH", "H", 4, Main),
        key("KeyJ", "J", 4, Main),
        key("KeyK", "K", 4, Main),
        key("KeyL", "L", 4, Main),
        key("Semicolon", ";", 4, Main),
        key("Quote", "'", 4, Main),
        key("Enter", "Enter", 13, Main),
    ],
    &[
        key("ShiftLeft", "Shift", 9, Main),
        key("KeyZ", "Z", 4, Main),
        key("KeyX", "X", 4, Main),
        key("KeyC", "C", 4, Main),
        key("KeyV", "V", 4, Main),
        key("KeyB", "B", 4, Main),
        key("KeyN", "N", 4, Main),
        key("KeyM", "M", 4, Main),
        key("Comma", ",", 4, Main),
        key("Period", ".", 4, Main),
        key("Slash", "/", 4, Main),
        key("ShiftRight", "Shift", 15, Main),
    ],
    &[
        key("ControlLeft", "Ctrl", 6, Main),
        key("MetaLeft", "Win", 5, Main),
        key("AltLeft", "Alt", 5, Main),
        key("Space", "Space", 22, Main),
        key("AltRight", "Alt", 5, Main),
        key("ControlRight", "Ctrl", 5, Main),
        key("ArrowLeft", "←", 4, Main),
        key("ArrowUp", "↑", 4, Main),
        key("ArrowDown", "↓", 4, Main),
        key("ArrowRight", "→", 4, Main),
    ],
];

pub const EXTRA: &[Key] = &[
    key("IntlBackslash", "< >", 4, Extra),
    key("MetaRight", "Win", 4, Extra),
    key("ContextMenu", "Menu", 4, Extra),
    key("Home", "Home", 4, Extra),
    key("End", "End", 4, Extra),
    key("PageUp", "PgUp", 4, Extra),
    key("PageDown", "PgDn", 4, Extra),
    key("ScrollLock", "ScrLk", 4, Extra),
    key("Pause", "Pause", 4, Extra),
];

pub const PAD: [&[Key]; 5] = [
    &[
        key("NumLock", "Num", 4, Pad),
        key("NumpadDivide", "/", 4, Pad),
        key("NumpadMultiply", "*", 4, Pad),
        key("NumpadSubtract", "-", 4, Pad),
    ],
    &[
        key("Numpad7", "7", 4, Pad),
        key("Numpad8", "8", 4, Pad),
        key("Numpad9", "9", 4, Pad),
        key("NumpadAdd", "+", 4, Pad),
    ],
    &[
        key("Numpad4", "4", 4, Pad),
        key("Numpad5", "5", 4, Pad),
        key("Numpad6", "6", 4, Pad),
    ],
    &[
        key("Numpad1", "1", 4, Pad),
        key("Numpad2", "2", 4, Pad),
        key("Numpad3", "3", 4, Pad),
        key("NumpadEnter", "Enter", 4, Pad),
    ],
    &[
        key("Numpad0", "0", 8, Pad),
        key("NumpadDecimal", ".", 4, Pad),
    ],
];

pub fn all() -> impl Iterator<Item = &'static Key> {
    ROWS.into_iter().chain([EXTRA]).chain(PAD).flatten()
}

fn known(code: &str) -> Option<&'static str> {
    all().find(|k| k.code == code).map(|k| k.code)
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
        self.pressed.extend(known(code));
    }

    /// كبسة بالماوس على زر: «مش موجود بجهازي»، أو العكس
    pub fn flip(&mut self, code: &str) {
        if let Some(c) = known(code) {
            if !self.flipped.remove(c) {
                self.flipped.insert(c);
            }
        }
    }

    pub fn look(&self, key: &Key) -> Look {
        let usual = match key.group {
            Main => true,
            Pad => PAD.into_iter().flatten().any(|k| self.pressed.contains(k.code)),
            Extra => false,
        };
        if self.pressed.contains(key.code) {
            Look::Pressed
        } else if usual != self.flipped.contains(key.code) {
            Look::Silent
        } else {
            Look::Absent
        }
    }

    /// أسماء اللي ما ردوا
    pub fn dead(&self) -> Vec<&'static str> {
        all().filter(|k| self.look(k) == Look::Silent).map(|k| k.label).collect()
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
