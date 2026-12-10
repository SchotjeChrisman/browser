//! Turns the shell's input events into the events WPE delivers to a page.

use std::cell::Cell;
use std::time::Instant;

use wpe_platform::{DisplayExt, EventType, InputSource, ViewExt};

use crate::ffi::keycode_for_keysym;
use crate::{InputEvent, Modifiers, PointerButton};

/// WebKit takes a key without a hardware key as text only: the page gets the character but no
/// `KeyboardEvent.code`.
const NO_KEYCODE: u32 = 0;
const NO_PRESS: u32 = 0;

/// Holds what one event cannot say alone: WPE wants the buttons held down on every pointer
/// event, and a clock to tell a double click from two clicks.
pub(crate) struct InputTranslator {
    started: Instant,
    held_buttons: Cell<wpe_platform::Modifiers>,
}

impl InputTranslator {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
            held_buttons: Cell::new(wpe_platform::Modifiers::empty()),
        }
    }

    pub(crate) fn translate(
        &self,
        view: &wpe_platform::View,
        event: InputEvent,
    ) -> wpe_platform::Event {
        let time = self.started.elapsed().as_millis() as u32;
        match event {
            InputEvent::PointerMove { x, y, modifiers } => wpe_platform::Event::pointer_move_new(
                EventType::PointerMove,
                view,
                InputSource::Mouse,
                time,
                keyboard_flags(modifiers) | self.held_buttons.get(),
                x,
                y,
                0.,
                0.,
            ),
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
                modifiers,
            } => {
                let (number, flag) = wpe_button(button);
                let mut held_buttons = self.held_buttons.get();
                held_buttons.set(flag, pressed);
                self.held_buttons.set(held_buttons);
                let (kind, press_count) = match pressed {
                    true => (
                        EventType::PointerDown,
                        view.compute_press_count(x, y, number, time),
                    ),
                    false => (EventType::PointerUp, NO_PRESS),
                };
                wpe_platform::Event::pointer_button_new(
                    kind,
                    view,
                    InputSource::Mouse,
                    time,
                    keyboard_flags(modifiers) | held_buttons,
                    number,
                    x,
                    y,
                    press_count,
                )
            }
            InputEvent::Scroll {
                x,
                y,
                delta_x,
                delta_y,
                precise,
                modifiers,
            } => {
                let is_stop = false;
                wpe_platform::Event::scroll_new(
                    view,
                    InputSource::Mouse,
                    time,
                    keyboard_flags(modifiers) | self.held_buttons.get(),
                    delta_x,
                    delta_y,
                    precise,
                    is_stop,
                    x,
                    y,
                )
            }
            InputEvent::Key {
                keysym,
                pressed,
                modifiers,
            } => {
                let keymap = view.display().and_then(|display| display.keymap());
                let keycode = keymap.and_then(|keymap| keycode_for_keysym(&keymap, keysym));
                let kind = match pressed {
                    true => EventType::KeyboardKeyDown,
                    false => EventType::KeyboardKeyUp,
                };
                wpe_platform::Event::keyboard_new(
                    kind,
                    view,
                    InputSource::Keyboard,
                    time,
                    keyboard_flags(modifiers),
                    keycode.unwrap_or(NO_KEYCODE),
                    keysym,
                )
            }
        }
    }
}

fn wpe_button(button: PointerButton) -> (u32, wpe_platform::Modifiers) {
    use wpe_platform::Modifiers as Flags;
    use wpe_platform::ffi::{WPE_BUTTON_MIDDLE, WPE_BUTTON_PRIMARY, WPE_BUTTON_SECONDARY};
    match button {
        PointerButton::Primary => (WPE_BUTTON_PRIMARY as u32, Flags::POINTER_BUTTON1),
        PointerButton::Middle => (WPE_BUTTON_MIDDLE as u32, Flags::POINTER_BUTTON2),
        PointerButton::Secondary => (WPE_BUTTON_SECONDARY as u32, Flags::POINTER_BUTTON3),
    }
}

fn keyboard_flags(modifiers: Modifiers) -> wpe_platform::Modifiers {
    use wpe_platform::Modifiers as Flags;
    let mut flags = Flags::empty();
    flags.set(Flags::KEYBOARD_SHIFT, modifiers.shift);
    flags.set(Flags::KEYBOARD_CONTROL, modifiers.control);
    flags.set(Flags::KEYBOARD_ALT, modifiers.alt);
    flags.set(Flags::KEYBOARD_META, modifiers.meta);
    flags
}
