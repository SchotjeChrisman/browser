//! A gpui keystroke as the engine wants a key: an X11 keysym and the modifiers held.

use browser_engine::Modifiers;
use gpui::Keystroke;

/// gpui's names for the keys that have a keysym of their own, as its Linux backend spells them.
const NAMED_KEYS: [(&str, u32); 15] = [
    ("enter", 0xff0d),
    ("tab", 0xff09),
    ("backspace", 0xff08),
    ("escape", 0xff1b),
    ("left", 0xff51),
    ("up", 0xff52),
    ("right", 0xff53),
    ("down", 0xff54),
    ("home", 0xff50),
    ("end", 0xff57),
    ("pageup", 0xff55),
    ("pagedown", 0xff56),
    ("delete", 0xffff),
    ("insert", 0xff63),
    ("space", 0x20),
];
const KEYSYM_OF_F1: u32 = 0xffbe;
const FUNCTION_KEYS: std::ops::RangeInclusive<u32> = 1..=12;
/// What X11 adds to a code point outside Latin-1 to make its keysym.
const UNICODE_KEYSYM_BASE: u32 = 0x0100_0000;

/// The keysym of the key, or nothing for a key the engine has no use for (a dead key, a media
/// key).
pub fn keysym(keystroke: &Keystroke) -> Option<u32> {
    named_keysym(&keystroke.key)
        .or_else(|| function_keysym(&keystroke.key))
        .or_else(|| typed_character(keystroke).and_then(character_keysym))
}

pub fn engine_modifiers(modifiers: &gpui::Modifiers) -> Modifiers {
    Modifiers {
        shift: modifiers.shift,
        control: modifiers.control,
        alt: modifiers.alt,
        meta: modifiers.platform,
    }
}

fn named_keysym(key: &str) -> Option<u32> {
    let named = NAMED_KEYS.iter().find(|(name, _)| *name == key);
    named.map(|(_, keysym)| *keysym)
}

fn function_keysym(key: &str) -> Option<u32> {
    let number: u32 = key.strip_prefix('f')?.parse().ok()?;
    FUNCTION_KEYS
        .contains(&number)
        .then(|| KEYSYM_OF_F1 + number - FUNCTION_KEYS.start())
}

/// The character the key types. With Control held gpui reports no typed character, only the
/// key's lower-case name, so Shift is applied here: a page asking for Ctrl+Shift+Z gets `Z`.
fn typed_character(keystroke: &Keystroke) -> Option<char> {
    if let Some(typed) = &keystroke.key_char {
        return only_character(typed.chars());
    }
    let character = only_character(keystroke.key.chars())?;
    if keystroke.modifiers.shift {
        only_character(character.to_uppercase())
    } else {
        Some(character)
    }
}

fn only_character(mut characters: impl Iterator<Item = char>) -> Option<char> {
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}

/// X11's rule: a printable Latin-1 character is its own keysym, any other its code point above
/// [`UNICODE_KEYSYM_BASE`].
fn character_keysym(character: char) -> Option<u32> {
    match u32::from(character) {
        latin_1 @ (0x20..=0x7e | 0xa0..=0xff) => Some(latin_1),
        _ if character.is_control() => None,
        code_point => Some(UNICODE_KEYSYM_BASE | code_point),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(key: &str, key_char: Option<&str>) -> Keystroke {
        Keystroke {
            modifiers: gpui::Modifiers::default(),
            key: key.to_owned(),
            key_char: key_char.map(str::to_owned),
        }
    }

    #[test]
    fn a_typed_latin_1_character_is_its_code_point() {
        assert_eq!(keysym(&pressed("a", Some("a"))), Some(0x61));
        assert_eq!(keysym(&pressed("a", Some("A"))), Some(0x41));
        assert_eq!(keysym(&pressed("1", Some("!"))), Some(0x21));
        assert_eq!(keysym(&pressed("~", Some("~"))), Some(0x7e));
        assert_eq!(keysym(&pressed("e", Some("é"))), Some(0xe9));
        assert_eq!(keysym(&pressed("y", Some("ÿ"))), Some(0xff));
    }

    #[test]
    fn a_typed_character_outside_latin_1_is_a_unicode_keysym() {
        assert_eq!(keysym(&pressed("e", Some("€"))), Some(0x0100_20ac));
        assert_eq!(keysym(&pressed("q", Some("ๆ"))), Some(0x0100_0e46));
        assert_eq!(keysym(&pressed("z", Some("Ā"))), Some(0x0100_0100));
        assert_eq!(keysym(&pressed("e", Some("🙂"))), Some(0x0101_f642));
    }

    #[test]
    fn the_typed_character_wins_over_the_key_it_is_printed_on() {
        assert_eq!(keysym(&pressed("s", Some("ß"))), Some(0xdf));
    }

    #[test]
    fn a_key_that_types_nothing_is_the_character_printed_on_it() {
        let control_a = Keystroke {
            modifiers: gpui::Modifiers::control(),
            ..pressed("a", None)
        };
        assert_eq!(keysym(&control_a), Some(0x61));
        let control_shift_z = Keystroke {
            modifiers: gpui::Modifiers::control_shift(),
            ..pressed("z", None)
        };
        assert_eq!(keysym(&control_shift_z), Some(0x5a));
        let shift_1 = Keystroke {
            modifiers: gpui::Modifiers::shift(),
            ..pressed("1", None)
        };
        assert_eq!(keysym(&shift_1), Some(0x31));
    }

    #[test]
    fn named_keys_come_from_the_table() {
        let expected = [
            ("enter", 0xff0d),
            ("tab", 0xff09),
            ("backspace", 0xff08),
            ("escape", 0xff1b),
            ("left", 0xff51),
            ("up", 0xff52),
            ("right", 0xff53),
            ("down", 0xff54),
            ("home", 0xff50),
            ("end", 0xff57),
            ("pageup", 0xff55),
            ("pagedown", 0xff56),
            ("delete", 0xffff),
            ("insert", 0xff63),
        ];
        for (key, expected_keysym) in expected {
            assert_eq!(keysym(&pressed(key, None)), Some(expected_keysym), "{key}");
        }
    }

    #[test]
    fn space_is_a_named_key_even_though_it_types_a_character() {
        assert_eq!(keysym(&pressed("space", Some(" "))), Some(0x20));
        assert_eq!(keysym(&pressed("space", None)), Some(0x20));
    }

    #[test]
    fn enter_and_tab_ignore_the_control_character_they_type() {
        assert_eq!(keysym(&pressed("enter", Some("\r"))), Some(0xff0d));
        assert_eq!(keysym(&pressed("tab", Some("\t"))), Some(0xff09));
    }

    #[test]
    fn function_keys_run_from_f1_to_f12() {
        assert_eq!(keysym(&pressed("f1", None)), Some(0xffbe));
        assert_eq!(keysym(&pressed("f5", None)), Some(0xffc2));
        assert_eq!(keysym(&pressed("f12", None)), Some(0xffc9));
        assert_eq!(keysym(&pressed("f0", None)), None);
        assert_eq!(keysym(&pressed("f13", None)), None);
    }

    #[test]
    fn the_letter_f_is_a_letter() {
        assert_eq!(keysym(&pressed("f", Some("f"))), Some(0x66));
    }

    #[test]
    fn keys_without_a_keysym_give_nothing() {
        assert_eq!(keysym(&pressed("", None)), None);
        assert_eq!(keysym(&pressed("audioplay", None)), None);
        assert_eq!(keysym(&pressed("dead_acute", None)), None);
        assert_eq!(keysym(&pressed("a", Some("\u{7}"))), None);
        assert_eq!(keysym(&pressed("a", Some("\u{85}"))), None);
        assert_eq!(keysym(&pressed("a", Some("ab"))), None);
    }

    #[test]
    fn modifiers_keep_their_meaning_and_the_platform_key_is_meta() {
        let all = gpui::Modifiers {
            control: true,
            alt: true,
            shift: true,
            platform: true,
            function: true,
        };
        let expected = Modifiers {
            shift: true,
            control: true,
            alt: true,
            meta: true,
        };
        assert_eq!(engine_modifiers(&all), expected);
        assert_eq!(
            engine_modifiers(&gpui::Modifiers::default()),
            Modifiers::default()
        );
        let only_shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(engine_modifiers(&gpui::Modifiers::shift()), only_shift);
    }
}
