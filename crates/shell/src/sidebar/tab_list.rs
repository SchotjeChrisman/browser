//! The tabs of the workspace on screen as plain rows to click, to prove the wiring. The designed
//! list with pinned tabs and groups takes its place. Sizes are the generator's tab component.

use std::sync::Arc;

use browser_core::address;
use browser_core::model::{Tab, TabId, Workspace};
use browser_core::state::Action;
use gpui::{Div, Pixels, RenderImage, Stateful, div, img, prelude::*, px};

use crate::action_sink::ActionSink;
use crate::theme::Theme;

/// Looks the icon of a tab's page up, if the page has sent one.
pub type TabIcons<'a> = &'a dyn Fn(TabId) -> Option<Arc<RenderImage>>;

const ROW_HEIGHT: Pixels = px(34.);
const ROW_PADDING_X: Pixels = px(10.);
const ROW_GAP: Pixels = px(10.);
const ROW_CORNER_RADIUS: Pixels = px(8.);
const LIST_GAP: Pixels = px(4.);
const ICON_SIZE: Pixels = px(16.);

pub fn tab_list(
    workspace: &Workspace,
    tab_icons: TabIcons,
    theme: &Theme,
    on_action: &ActionSink,
) -> Div {
    let rows = workspace.visible_tabs().map(|tab| {
        let is_active = workspace.active_tab == Some(tab.id);
        row(tab, is_active, tab_icons(tab.id), theme, on_action)
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .gap(LIST_GAP)
        .children(rows)
}

fn row(
    tab: &Tab,
    is_active: bool,
    icon: Option<Arc<RenderImage>>,
    theme: &Theme,
    on_action: &ActionSink,
) -> Stateful<Div> {
    let activate = Action::ActivateTab { tab: tab.id };
    let on_action = on_action.clone();
    div()
        .id(("tab", tab.id.0))
        .flex()
        .flex_none()
        .items_center()
        .gap(ROW_GAP)
        .h(ROW_HEIGHT)
        .px(ROW_PADDING_X)
        .rounded(ROW_CORNER_RADIUS)
        .when(is_active, |row| {
            row.bg(theme.surface_active).text_color(theme.strong)
        })
        .cursor_pointer()
        .on_click(move |_, window, cx| on_action(&activate, window, cx))
        .children(icon.map(|icon| img(icon).size(ICON_SIZE).flex_none()))
        .child(div().flex_1().min_w_0().truncate().child(label(tab)))
}

/// A page that has not named itself yet goes by its address.
fn label(tab: &Tab) -> String {
    if tab.title.is_empty() {
        address::short_form(&tab.url)
    } else {
        tab.title.clone()
    }
}
