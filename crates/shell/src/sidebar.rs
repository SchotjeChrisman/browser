//! The column left of the page: the toolbar, the address bar and the tabs of the workspace on
//! screen. Sizes are the generator's `sidebar_frame`.

mod address_bar;
mod tab_list;
mod toolbar;

use browser_core::model::BrowserState;
use gpui::{App, Div, Pixels, Window, div, prelude::*, px};

pub use address_bar::AddressBar;
pub use tab_list::TabIcons;

use crate::action_sink::ActionSink;
use crate::theme::{self, Theme};

const PADDING_TOP: Pixels = px(12.);
const PADDING_RIGHT: Pixels = px(8.);
const PADDING_BOTTOM: Pixels = px(12.);
const PADDING_LEFT: Pixels = px(12.);
const GAP: Pixels = px(8.);

pub fn sidebar(
    state: &BrowserState,
    address_bar: &AddressBar,
    tab_icons: TabIcons,
    theme: &Theme,
    on_action: &ActionSink,
    window: &Window,
    cx: &App,
) -> Div {
    let active_tab = state.active_tab();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(GAP)
        .w(theme::SIDEBAR_WIDTH)
        .h_full()
        .pt(PADDING_TOP)
        .pr(PADDING_RIGHT)
        .pb(PADDING_BOTTOM)
        .pl(PADDING_LEFT)
        .child(toolbar::toolbar(active_tab, theme, on_action))
        .child(address_bar.element(active_tab, theme, window, cx))
        .child(tab_list::tab_list(
            state.active_workspace(),
            tab_icons,
            theme,
            on_action,
        ))
}
