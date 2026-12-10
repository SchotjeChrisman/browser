//! gpui's pointer, wheel and key events as the engine takes them: positions in logical pixels
//! from the card's top left corner.

use browser_engine::{InputEvent, PointerButton};
use gpui::{Keystroke, Modifiers, MouseButton, Pixels, Point, ScrollDelta};

use crate::key_translation::{engine_modifiers, keysym};

/// gpui's Linux backend reports one step of a wheel as this many lines (its `SCROLL_LINES`),
/// while one unit of the engine's delta already is one step.
const LINES_PER_WHEEL_STEP: f64 = 3.;

/// A place in the page from a place in the window.
#[derive(Debug, Clone, Copy)]
pub struct CardOrigin(pub Point<Pixels>);

impl CardOrigin {
    fn page_position(self, window_position: Point<Pixels>) -> (f64, f64) {
        let in_page = window_position - self.0;
        (f64::from(in_page.x.as_f32()), f64::from(in_page.y.as_f32()))
    }

    pub fn pointer_move(self, position: Point<Pixels>, modifiers: &Modifiers) -> InputEvent {
        let (x, y) = self.page_position(position);
        InputEvent::PointerMove {
            x,
            y,
            modifiers: engine_modifiers(modifiers),
        }
    }

    /// Nothing for a button the engine has no name for, such as the back button of a mouse.
    pub fn pointer_button(
        self,
        button: MouseButton,
        is_pressed: bool,
        position: Point<Pixels>,
        modifiers: &Modifiers,
    ) -> Option<InputEvent> {
        let (x, y) = self.page_position(position);
        Some(InputEvent::PointerButton {
            x,
            y,
            button: engine_button(button)?,
            pressed: is_pressed,
            modifiers: engine_modifiers(modifiers),
        })
    }

    /// gpui's Wayland backend and WPE both turn Wayland's axis value round, so the sign passes
    /// through as it is.
    pub fn scroll(
        self,
        position: Point<Pixels>,
        delta: ScrollDelta,
        modifiers: &Modifiers,
    ) -> InputEvent {
        let (x, y) = self.page_position(position);
        let (delta_x, delta_y, is_precise) = match delta {
            ScrollDelta::Pixels(pixels) => (
                f64::from(pixels.x.as_f32()),
                f64::from(pixels.y.as_f32()),
                true,
            ),
            ScrollDelta::Lines(lines) => (
                f64::from(lines.x) / LINES_PER_WHEEL_STEP,
                f64::from(lines.y) / LINES_PER_WHEEL_STEP,
                false,
            ),
        };
        InputEvent::Scroll {
            x,
            y,
            delta_x,
            delta_y,
            precise: is_precise,
            modifiers: engine_modifiers(modifiers),
        }
    }
}

/// Nothing for a key without a keysym, which the engine has no use for.
pub fn key(keystroke: &Keystroke, is_pressed: bool) -> Option<InputEvent> {
    Some(InputEvent::Key {
        keysym: keysym(keystroke)?,
        pressed: is_pressed,
        modifiers: engine_modifiers(&keystroke.modifiers),
    })
}

fn engine_button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Left => Some(PointerButton::Primary),
        MouseButton::Middle => Some(PointerButton::Middle),
        MouseButton::Right => Some(PointerButton::Secondary),
        MouseButton::Navigate(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use browser_engine::Modifiers as EngineModifiers;
    use gpui::{NavigationDirection, point, px};

    use super::*;

    const ORIGIN: CardOrigin = CardOrigin(Point {
        x: px(264.),
        y: px(34.),
    });

    #[test]
    fn a_position_is_counted_from_the_cards_corner() {
        let moved = ORIGIN.pointer_move(point(px(300.5), px(134.)), &Modifiers::default());

        assert_eq!(
            moved,
            InputEvent::PointerMove {
                x: 36.5,
                y: 100.,
                modifiers: EngineModifiers::default()
            }
        );
    }

    #[test]
    fn the_three_buttons_of_a_mouse_reach_the_engine_with_the_modifiers_held() {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let buttons = [
            (MouseButton::Left, PointerButton::Primary),
            (MouseButton::Middle, PointerButton::Middle),
            (MouseButton::Right, PointerButton::Secondary),
        ];

        for (pressed_button, expected_button) in buttons {
            let pressed = ORIGIN.pointer_button(pressed_button, true, ORIGIN.0, &shift);

            assert_eq!(
                pressed,
                Some(InputEvent::PointerButton {
                    x: 0.,
                    y: 0.,
                    button: expected_button,
                    pressed: true,
                    modifiers: EngineModifiers {
                        shift: true,
                        ..EngineModifiers::default()
                    }
                })
            );
        }
    }

    #[test]
    fn a_navigation_button_is_no_page_input() {
        let back = MouseButton::Navigate(NavigationDirection::Back);

        assert_eq!(
            ORIGIN.pointer_button(back, true, ORIGIN.0, &Modifiers::default()),
            None
        );
    }

    #[test]
    fn one_wheel_step_down_is_one_negative_unit() {
        let one_step_down = ScrollDelta::Lines(point(0., -3.));

        let scrolled = ORIGIN.scroll(ORIGIN.0, one_step_down, &Modifiers::default());

        assert_eq!(
            scrolled,
            InputEvent::Scroll {
                x: 0.,
                y: 0.,
                delta_x: 0.,
                delta_y: -1.,
                precise: false,
                modifiers: EngineModifiers::default()
            }
        );
    }

    #[test]
    fn a_touchpad_scrolls_by_its_own_pixels() {
        let touchpad = ScrollDelta::Pixels(point(px(4.), px(-12.5)));

        let scrolled = ORIGIN.scroll(ORIGIN.0, touchpad, &Modifiers::default());

        assert_eq!(
            scrolled,
            InputEvent::Scroll {
                x: 0.,
                y: 0.,
                delta_x: 4.,
                delta_y: -12.5,
                precise: true,
                modifiers: EngineModifiers::default()
            }
        );
    }

    #[test]
    fn a_key_carries_its_keysym_and_modifiers() {
        let keystroke = Keystroke::parse("ctrl-a").unwrap();

        assert_eq!(
            key(&keystroke, true),
            Some(InputEvent::Key {
                keysym: 0x61,
                pressed: true,
                modifiers: EngineModifiers {
                    control: true,
                    ..EngineModifiers::default()
                }
            })
        );
    }
}
