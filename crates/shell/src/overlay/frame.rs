//! What the overlays are built from: the popover and the rows of a menu, as the generator's
//! `popover`, `menu_item` and `section_label` draw them.

use gpui::{
    BoxShadow, Div, ElementId, Entity, FontWeight, Pixels, Rgba, Size, Stateful, div, point,
    prelude::*, px,
};

use super::{Pointed, PointerSink, Target};
use crate::text_input::TextInput;
use crate::theme::{self, Theme};

/// How far an overlay keeps from the edges of the window where it would reach them.
pub const MARGIN: Pixels = px(8.);
/// What the design leaves between the rows of a popover.
pub const ROW_GAP: Pixels = px(2.);

const BORDER: Pixels = px(1.);
const SHADOW_OFFSET_Y: Pixels = px(8.);
/// The design blurs the shadow by 24. gpui asks for the spread of the blur, which is half of it.
const SHADOW_BLUR: Pixels = px(12.);
const ITEM_HEIGHT: Pixels = px(32.);
const ITEM_PADDING_X: Pixels = px(10.);
const ITEM_GAP: Pixels = px(10.);
const ITEM_CORNER_RADIUS: Pixels = px(7.);
const HINT_TEXT_SIZE: Pixels = px(12.);
const SECTION_TEXT_SIZE: Pixels = px(10.);
/// As high as the design draws a line of that size, which sets the height of the heading.
const SECTION_LINE_HEIGHT: Pixels = px(12.);
const NAME_FIELD_PADDING_X: Pixels = px(10.);
const NAME_FIELD_CORNER_RADIUS: Pixels = px(7.);
/// As high as the caret the text input draws.
const NAME_FIELD_LINE_HEIGHT: Pixels = px(16.);

/// The card an overlay stands on. It never grows past the window less [`MARGIN`] on each side;
/// what does not fit is for the caller to scroll. As in the design's pictures, the padding
/// starts inside the border.
pub fn popover(
    padding: Pixels,
    corner_radius: Pixels,
    viewport: Size<Pixels>,
    theme: &Theme,
) -> Div {
    let largest = |window_side: Pixels| (window_side - MARGIN * 2.).max(px(0.));
    let shadow = BoxShadow {
        color: theme::POPOVER_SHADOW.into(),
        offset: point(px(0.), SHADOW_OFFSET_Y),
        blur_radius: SHADOW_BLUR,
        spread_radius: px(0.),
        inset: false,
    };
    div()
        .flex()
        .flex_col()
        .gap(ROW_GAP)
        .line_height(theme::LINE_HEIGHT)
        .max_w(largest(viewport.width))
        .max_h(largest(viewport.height))
        .p(padding)
        .rounded(corner_radius)
        .border(BORDER)
        .border_color(theme.hairline)
        .bg(theme.popover)
        .shadow(vec![shadow])
        // A press on the popover is no press outside the overlay.
        .occlude()
}

/// A row of a menu: its text, and at the right a hint of what it has more.
pub fn menu_item(
    text: &'static str,
    hint: Option<&'static str>,
    color: Rgba,
    is_selected: bool,
    theme: &Theme,
) -> Div {
    let hint = hint.map(|hint| {
        div()
            .flex_none()
            .text_size(HINT_TEXT_SIZE)
            .text_color(theme.text_faint)
            .child(hint)
    });
    menu_row(is_selected, theme)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(text),
        )
        .children(hint)
}

/// The empty row of a menu, highlighted while it is the selected one.
pub fn menu_row(is_selected: bool, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(ITEM_GAP)
        .h(ITEM_HEIGHT)
        .px(ITEM_PADDING_X)
        .rounded(ITEM_CORNER_RADIUS)
        .when(is_selected, |row| row.bg(theme.surface_active))
}

/// The small heading above a section of rows.
pub fn section_label(text: &'static str, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .text_size(SECTION_TEXT_SIZE)
        .line_height(SECTION_LINE_HEIGHT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_faint)
        .child(text)
}

/// The field a name is edited in, as the generator's `group_menu` draws its `name-field`.
pub fn name_field(input: &Entity<TextInput>, height: Pixels, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .h(height)
        .px(NAME_FIELD_PADDING_X)
        .rounded(NAME_FIELD_CORNER_RADIUS)
        .border(BORDER)
        .border_color(theme.text_faint)
        .bg(theme.surface)
        .text_color(theme.strong)
        .line_height(NAME_FIELD_LINE_HEIGHT)
        .child(input.clone())
}

/// Makes the element tell `on_pointed` when the pointer moves on it and when it is clicked.
pub fn pointable(
    element: Div,
    id: impl Into<ElementId>,
    target: Target,
    on_pointed: &PointerSink,
) -> Stateful<Div> {
    let on_move = on_pointed.clone();
    let on_click = on_pointed.clone();
    element
        .id(id)
        .cursor_pointer()
        .on_mouse_move(move |_, window, cx| on_move(&Pointed::Over(target), window, cx))
        .on_click(move |_, window, cx| on_click(&Pointed::Clicked(target), window, cx))
}
