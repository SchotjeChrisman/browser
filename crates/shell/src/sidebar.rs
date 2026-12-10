//! The column left of the page: the toolbar, the address bar, the entries of the workspace on
//! screen and the bar that switches workspace. Sizes are the generator's `sidebar_frame`.
//!
//! What is clicked here reaches the window as a [`Request`] through a [`RequestSink`].

mod address_bar;
mod bottom_bar;
mod tab_group;
mod tab_list;
mod tab_row;
mod toolbar;

use std::rc::Rc;

use browser_core::model::{BrowserState, GroupId};
use browser_core::state::Action;
use gpui::{App, Bounds, Div, Pixels, Stateful, Window, div, prelude::*, px};

pub use address_bar::AddressBar;
pub use tab_row::TabIcons;

use crate::theme::{self, Theme};

const PADDING_TOP: Pixels = px(12.);
const PADDING_RIGHT: Pixels = px(8.);
const PADDING_BOTTOM: Pixels = px(12.);
const PADDING_LEFT: Pixels = px(12.);
const GAP: Pixels = px(8.);

/// What a click on the sidebar asks the window for.
pub enum Request {
    /// An action for the core.
    Act(Action),
    /// The workspace label was clicked.
    OpenWorkspaceSwitcher,
    /// The "New Tab" row was clicked.
    OpenCommandBar,
    /// The header of a tab group was clicked with the right button.
    OpenGroupMenu {
        group: GroupId,
        /// Where the header is in the window, for the menu to open beside it.
        header: Bounds<Pixels>,
    },
}

pub type RequestSink = Rc<dyn Fn(&Request, &mut Window, &mut App)>;

pub fn sidebar(
    state: &BrowserState,
    address_bar: Stateful<Div>,
    tab_icons: TabIcons,
    theme: &Theme,
    on_request: &RequestSink,
) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(GAP)
        .line_height(theme::LINE_HEIGHT)
        .w(theme::SIDEBAR_WIDTH)
        .h_full()
        .pt(PADDING_TOP)
        .pr(PADDING_RIGHT)
        .pb(PADDING_BOTTOM)
        .pl(PADDING_LEFT)
        .child(toolbar::toolbar(state.active_tab(), theme, on_request))
        .child(address_bar)
        .child(tab_list::tab_list(
            state.active_workspace(),
            tab_icons,
            theme,
            on_request,
        ))
        .child(bottom_bar::bottom_bar(state, theme, on_request))
}
