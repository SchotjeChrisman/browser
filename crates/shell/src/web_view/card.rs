//! The page's card: draws what the tab on screen has to show and hears the input meant for it.

use std::rc::Rc;
use std::sync::Arc;

use browser_engine::InputEvent;
use gpui::{
    App, Bounds, Div, FocusHandle, MouseButton, MouseUpEvent, Pixels, RenderImage, Window, canvas,
    div, prelude::*,
};

use super::layout::{self, CARD_RADIUS};
use super::notice::{self, Notice};
use super::page_input::{self, CardOrigin};
use crate::theme::Theme;

/// Called with each pointer, wheel and key event that happens on the card.
pub type InputSink = Rc<dyn Fn(&InputEvent, &mut Window, &mut App)>;

pub enum CardContent {
    /// No tab is on screen, or its page has not drawn yet.
    Nothing,
    Frame(Arc<RenderImage>),
    /// The engine's own view, drawn by the window: on macOS the page is a native view.
    #[cfg(target_os = "macos")]
    NativeView(gpui::NativeView),
    /// The page is not there to show. `address` is the short form of its address.
    Notice {
        notice: Notice,
        address: String,
    },
}

/// The buttons whose release the page hears, also when the pointer has left the card by then.
const PAGE_BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Middle, MouseButton::Right];

pub fn card(
    content: CardContent,
    bounds: Bounds<Pixels>,
    focus: &FocusHandle,
    theme: &Theme,
    on_input: InputSink,
) -> Div {
    let card = div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .rounded(CARD_RADIUS)
        .bg(theme.surface)
        .track_focus(focus);
    let card = with_input_listeners(card, CardOrigin(bounds.origin), on_input);
    match content {
        CardContent::Nothing => card,
        CardContent::Frame(frame) => card.child(frame_canvas(frame)),
        #[cfg(target_os = "macos")]
        CardContent::NativeView(native_view) => card.child(native_view),
        CardContent::Notice { notice, address } => {
            card.child(notice::notice(notice, address, theme))
        }
    }
}

fn with_input_listeners(card: Div, origin: CardOrigin, on_input: InputSink) -> Div {
    let release = {
        let on_input = on_input.clone();
        move |event: &MouseUpEvent, window: &mut Window, cx: &mut App| {
            let released =
                origin.pointer_button(event.button, false, event.position, &event.modifiers);
            if let Some(released) = released {
                on_input(&released, window, cx);
            }
        }
    };
    let card = PAGE_BUTTONS.into_iter().fold(card, |card, button| {
        card.on_mouse_up(button, release.clone())
            .on_mouse_up_out(button, release.clone())
    });
    card.on_any_mouse_down({
        let on_input = on_input.clone();
        move |event, window, cx| {
            let pressed =
                origin.pointer_button(event.button, true, event.position, &event.modifiers);
            if let Some(pressed) = pressed {
                on_input(&pressed, window, cx);
            }
        }
    })
    .on_mouse_move({
        let on_input = on_input.clone();
        move |event, window, cx| {
            let moved = origin.pointer_move(event.position, &event.modifiers);
            on_input(&moved, window, cx);
        }
    })
    .on_scroll({
        let on_input = on_input.clone();
        move |event, window, cx| {
            let scrolled = origin.scroll(event.position, event.delta, &event.modifiers);
            on_input(&scrolled, window, cx);
        }
    })
    .on_key_down({
        let on_input = on_input.clone();
        move |event, window, cx| {
            if let Some(pressed) = page_input::key(&event.keystroke, true) {
                on_input(&pressed, window, cx);
            }
        }
    })
    .on_key_up(move |event, window, cx| {
        if let Some(released) = page_input::key(&event.keystroke, false) {
            on_input(&released, window, cx);
        }
    })
}

fn frame_canvas(frame: Arc<RenderImage>) -> impl IntoElement {
    let paint = move |card: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let bounds = layout::frame_bounds(card, frame.size(0), window.scale_factor());
        let corners = layout::frame_corners(card.size, bounds.size);
        if let Err(error) = window.paint_image(card, bounds, corners, frame, 0, false) {
            eprintln!("browser: the page could not be drawn: {error:#}");
        }
    };
    canvas(|_, _, _| (), paint).size_full()
}
