//! A tab group in the sidebar: a neutral card with a header and, while the group is open, the
//! rows of its tabs. The one thing in the group's colour is the dot in the header. Sizes are the
//! generator's `tab_group`.

use std::cell::Cell;
use std::rc::Rc;

use browser_core::model::{TabGroup, TabId};
use browser_core::state::Action;
use gpui::{Bounds, Div, FontWeight, Pixels, Stateful, div, prelude::*, px};

use super::tab_row::{TabIcons, tab_row};
use super::{Request, RequestSink};
use crate::assets::Icon;
use crate::parts::{bounds_note, dot};
use crate::theme::{self, Theme};

const CARD_PADDING: Pixels = px(4.);
const CARD_GAP: Pixels = px(2.);
const CARD_CORNER_RADIUS: Pixels = px(10.);
const HEADER_HEIGHT: Pixels = px(28.);
const HEADER_GAP: Pixels = px(8.);
const HEADER_PADDING_LEFT: Pixels = px(6.);
const HEADER_PADDING_RIGHT: Pixels = px(8.);
const CHEVRON_OPACITY: f32 = 0.6;
const DOT_SIZE: Pixels = px(8.);
const COUNT_TEXT_SIZE: Pixels = px(11.);

pub fn tab_group(
    group: &TabGroup,
    active_tab: Option<TabId>,
    tab_icons: TabIcons,
    theme: &Theme,
    on_request: &RequestSink,
) -> Div {
    let rows = group.tabs.iter().map(|tab| {
        let is_active = active_tab == Some(tab.id);
        tab_row(tab, is_active, tab_icons(tab.id), theme, on_request)
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(CARD_GAP)
        .p(CARD_PADDING)
        .rounded(CARD_CORNER_RADIUS)
        .bg(theme.surface)
        .child(header(group, theme, on_request))
        .when(!group.is_collapsed, |card| card.children(rows))
}

/// A click opens or collapses the group, a click with the right button asks for its menu.
fn header(group: &TabGroup, theme: &Theme, on_request: &RequestSink) -> Stateful<Div> {
    let group_id = group.id;
    let toggle = Request::Act(Action::ToggleGroupCollapsed { group: group_id });
    let chevron = if group.is_collapsed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let bounds_note = bounds_note(bounds.clone());
    let on_click = on_request.clone();
    let on_right_click = on_request.clone();
    div()
        .id(("group", group_id.0))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(HEADER_GAP)
        .h(HEADER_HEIGHT)
        .pl(HEADER_PADDING_LEFT)
        .pr(HEADER_PADDING_RIGHT)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_click(&toggle, window, cx))
        .on_aux_click(move |click, window, cx| {
            if click.is_right_click() {
                let open_menu = Request::OpenGroupMenu {
                    group: group_id,
                    header: bounds.get(),
                };
                on_right_click(&open_menu, window, cx);
            }
        })
        .child(bounds_note)
        .child(
            chevron
                .element(theme::ICON_SIZE, theme)
                .opacity(CHEVRON_OPACITY),
        )
        .child(dot(DOT_SIZE, theme::group_color(group.color)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(group.name.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_size(COUNT_TEXT_SIZE)
                .text_color(theme.text_faint)
                .child(tab_count(group.tabs.len())),
        )
}

fn tab_count(count: usize) -> String {
    match count {
        1 => "1 tab".to_owned(),
        _ => format!("{count} tabs"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_counts_the_tabs_in_words() {
        assert_eq!(tab_count(1), "1 tab");
        assert_eq!(tab_count(2), "2 tabs");
        assert_eq!(tab_count(12), "12 tabs");
    }
}
