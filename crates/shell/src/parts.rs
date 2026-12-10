//! Small pieces that more than one part of the window draws.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, Div, Pixels, Rgba, canvas, div, prelude::*, px};

use crate::theme::Theme;

const HAIRLINE_THICKNESS: Pixels = px(1.);

/// The dot that stands for a workspace or a tab group in its colour.
pub fn dot(size: Pixels, color: Rgba) -> Div {
    div().flex_none().size(size).rounded_full().bg(color)
}

/// A line across, in the middle of a strip of the given height.
pub fn hairline(height: Pixels, theme: &Theme) -> Div {
    let line = div().flex_1().h(HAIRLINE_THICKNESS).bg(theme.hairline);
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(height)
        .child(line)
}

/// A child for a `relative` element that notes where that element is in the window each time
/// it is laid out. gpui tells a click where the pointer is, not where the element is.
pub fn bounds_note(noted: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let note = canvas(move |bounds, _, _| noted.set(bounds), |_, (), _, _| {});
    // Without a place of its own it would start after the element's padding.
    note.absolute().top_0().left_0().size_full()
}
