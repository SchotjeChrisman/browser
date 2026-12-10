//! Which keys and pointer buttons a page has seen go down, so that it only sees those come up.
//!
//! The release of a key or button can arrive where its press did not: a shell key such as Ctrl+R
//! never reaches the page but its release would, Enter in the address bar moves the focus to
//! the page before the key comes up, and a button pressed on the sidebar can be let go anywhere.
//! A page that acts on a release alone would act on input that was never meant for it.

use browser_engine::{InputEvent, PointerButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Key(u32),
    Button(PointerButton),
}

#[derive(Debug, Default)]
pub struct HeldInputs {
    held: Vec<Held>,
}

impl HeldInputs {
    /// Notes a press or a release and returns whether the page gets the event: everything but a
    /// release whose press it did not get.
    pub fn admits(&mut self, event: &InputEvent) -> bool {
        let (held, is_pressed) = match *event {
            InputEvent::Key {
                keysym, pressed, ..
            } => (Held::Key(keysym), pressed),
            InputEvent::PointerButton {
                button, pressed, ..
            } => (Held::Button(button), pressed),
            InputEvent::PointerMove { .. } | InputEvent::Scroll { .. } => return true,
        };
        let was_held = self.held.contains(&held);
        match (is_pressed, was_held) {
            // A key that stays down repeats its press.
            (true, true) => true,
            (true, false) => {
                self.held.push(held);
                true
            }
            (false, true) => {
                self.held.retain(|candidate| *candidate != held);
                true
            }
            (false, false) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use browser_engine::Modifiers;

    use super::*;

    const KEYSYM_OF_A: u32 = 0x61;
    const KEYSYM_OF_B: u32 = 0x62;

    fn key(keysym: u32, pressed: bool) -> InputEvent {
        InputEvent::Key {
            keysym,
            pressed,
            modifiers: Modifiers::default(),
        }
    }

    fn button(button: PointerButton, pressed: bool) -> InputEvent {
        InputEvent::PointerButton {
            x: 10.,
            y: 10.,
            button,
            pressed,
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn a_press_and_its_release_both_reach_the_page() {
        let mut held = HeldInputs::default();

        assert!(held.admits(&key(KEYSYM_OF_A, true)));
        assert!(held.admits(&key(KEYSYM_OF_A, false)));
    }

    #[test]
    fn a_release_without_its_press_is_kept_from_the_page() {
        let mut held = HeldInputs::default();

        assert!(!held.admits(&key(KEYSYM_OF_A, false)));
        assert!(!held.admits(&button(PointerButton::Primary, false)));
    }

    #[test]
    fn a_release_reaches_the_page_only_once() {
        let mut held = HeldInputs::default();
        held.admits(&button(PointerButton::Primary, true));

        assert!(held.admits(&button(PointerButton::Primary, false)));
        assert!(!held.admits(&button(PointerButton::Primary, false)));
    }

    #[test]
    fn a_repeating_key_keeps_pressing_and_releases_once() {
        let mut held = HeldInputs::default();

        assert!(held.admits(&key(KEYSYM_OF_A, true)));
        assert!(held.admits(&key(KEYSYM_OF_A, true)));
        assert!(held.admits(&key(KEYSYM_OF_A, false)));
        assert!(!held.admits(&key(KEYSYM_OF_A, false)));
    }

    #[test]
    fn keys_and_buttons_are_told_apart() {
        let mut held = HeldInputs::default();
        held.admits(&key(KEYSYM_OF_A, true));
        held.admits(&button(PointerButton::Primary, true));

        assert!(!held.admits(&key(KEYSYM_OF_B, false)));
        assert!(!held.admits(&button(PointerButton::Secondary, false)));
        assert!(held.admits(&key(KEYSYM_OF_A, false)));
        assert!(held.admits(&button(PointerButton::Primary, false)));
    }

    #[test]
    fn moves_and_scrolling_always_reach_the_page() {
        let mut held = HeldInputs::default();
        let modifiers = Modifiers::default();

        assert!(held.admits(&InputEvent::PointerMove {
            x: 1.,
            y: 1.,
            modifiers
        }));
        assert!(held.admits(&InputEvent::Scroll {
            x: 1.,
            y: 1.,
            delta_x: 0.,
            delta_y: -1.,
            precise: false,
            modifiers
        }));
    }
}
