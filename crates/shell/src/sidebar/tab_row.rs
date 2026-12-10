//! One tab in the sidebar: its favicon, its title and the button that closes it. Sizes are the
//! generator's tab component.

use std::sync::Arc;

use browser_core::address;
use browser_core::model::{Tab, TabId};
use browser_core::state::Action;
use gpui::{Div, MouseButton, Pixels, RenderImage, Stateful, div, prelude::*, px};

use super::{Request, RequestSink};
use crate::assets::Icon;
use crate::favicon::favicon;
use crate::theme::{self, Theme};

/// Looks the icon of a tab's page up, if the page has sent one.
pub type TabIcons<'a> = &'a dyn Fn(TabId) -> Option<Arc<RenderImage>>;

const HEIGHT: Pixels = px(34.);
const PADDING_X: Pixels = px(10.);
const GAP: Pixels = px(10.);
const CORNER_RADIUS: Pixels = px(8.);
const CLOSE_ICON_OPACITY: f32 = 0.7;
/// Names the row to its close button, which shows while the pointer is on the row.
const HOVER_GROUP: &str = "tab-row";

pub fn tab_row(
    tab: &Tab,
    is_active: bool,
    icon: Option<Arc<RenderImage>>,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let activate = Request::Act(Action::ActivateTab { tab: tab.id });
    let close = Request::Act(Action::CloseTab { tab: tab.id });
    let on_click = on_request.clone();
    let on_middle_click = on_request.clone();
    let label = label(tab);
    div()
        .id(("tab", tab.id.0))
        .group(HOVER_GROUP)
        .flex()
        .flex_none()
        .items_center()
        .gap(GAP)
        .h(HEIGHT)
        .px(PADDING_X)
        .rounded(CORNER_RADIUS)
        .when(is_active, |row| {
            row.bg(theme.surface_active).text_color(theme.strong)
        })
        .cursor_pointer()
        .on_click(move |_, window, cx| on_click(&activate, window, cx))
        .on_aux_click(move |click, window, cx| {
            if click.is_middle_click() {
                on_middle_click(&close, window, cx);
            }
        })
        .child(favicon(&tab.url, &label, icon, theme))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(close_button_room(tab.id, is_active, theme, on_request)),
        )
}

/// A page that has not named itself goes by its address, and so does a tab that has not loaded
/// yet and has no title saved.
fn label(tab: &Tab) -> String {
    if tab.title.is_empty() {
        address::short_form(&tab.url)
    } else {
        tab.title.clone()
    }
}

/// The room at the end of a row for its close button and the gap before it. The button is there
/// on the active row and on the row under the pointer. On the other rows the room is no wider
/// than nothing, so that a title is cut off only where the row ends, as the design has it.
fn close_button_room(
    tab: TabId,
    is_always_shown: bool,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let width_while_shown = GAP + theme::ICON_SIZE;
    let room = div()
        .id(("close-tab-room", tab.0))
        .flex()
        .flex_none()
        .justify_end()
        .overflow_hidden();
    // The room narrows instead of leaving the layout: gpui 0.3.0 panics when an element leaves
    // the layout between two passes of one frame, which a style for the pointer can do.
    let room = if is_always_shown {
        room.w(width_while_shown)
    } else {
        room.w(px(0.))
            .group_hover(HOVER_GROUP, |style| style.w(width_while_shown))
    };
    room.child(close_button(tab, theme, on_request))
}

fn close_button(tab: TabId, theme: &Theme, on_request: &RequestSink) -> Stateful<Div> {
    let close = Request::Act(Action::CloseTab { tab });
    let on_request = on_request.clone();
    div()
        .id(("close-tab", tab.0))
        .flex_none()
        // A press on the button is not a press on the row: it must not show the tab first.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_request(&close, window, cx))
        .child(
            Icon::Close
                .element(theme::ICON_SIZE, theme)
                .opacity(CLOSE_ICON_OPACITY),
        )
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::*;

    fn tab(address: &str, title: &str) -> Tab {
        Tab {
            id: TabId(1),
            url: Url::parse(address).unwrap(),
            title: title.to_owned(),
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            has_view: false,
        }
    }

    #[test]
    fn a_row_shows_the_title_and_without_one_the_short_address() {
        assert_eq!(label(&tab("https://www.example.org/docs", "Docs")), "Docs");
        assert_eq!(
            label(&tab("https://www.example.org/docs", "")),
            "example.org"
        );
    }
}
