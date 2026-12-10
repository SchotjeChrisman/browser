//! What the sidebar lists for the workspace on screen: its label, its pinned entries, the "New
//! Tab" row and its ordinary entries, stacked as the generator's `build_sidebar` stacks them.
//! The list scrolls when it is longer than the room between the address bar and the bottom bar.

use browser_core::model::{Entry, TabId, Workspace};
use gpui::{AnyElement, Div, FontWeight, Pixels, Stateful, div, prelude::*, px};

use super::tab_group::tab_group;
use super::tab_row::{TabIcons, tab_row};
use super::{Request, RequestSink};
use crate::assets::Icon;
use crate::parts::{dot, hairline};
use crate::theme::{self, Theme};

const GAP: Pixels = px(4.);
const LABEL_HEIGHT: Pixels = px(28.);
const LABEL_PADDING_X: Pixels = px(10.);
const LABEL_GAP: Pixels = px(8.);
const LABEL_DOT_SIZE: Pixels = px(8.);
const LABEL_TEXT_SIZE: Pixels = px(12.);
const HAIRLINE_HEIGHT: Pixels = px(13.);
const NEW_TAB_HEIGHT: Pixels = px(34.);
const NEW_TAB_PADDING_X: Pixels = px(10.);
const NEW_TAB_GAP: Pixels = px(10.);
const NEW_TAB_ICON_OPACITY: f32 = 0.6;
const NEW_TAB: &str = "New Tab";

pub fn tab_list(
    workspace: &Workspace,
    tab_icons: TabIcons,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let entry = |entry| entry_element(entry, workspace.active_tab, tab_icons, theme, on_request);
    div()
        // gpui keeps how far a list is scrolled under its name. With the workspace in the name,
        // a workspace that comes on screen starts at the top, not where the last one was left.
        .id(("tab-list", workspace.id.0))
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(GAP)
        .overflow_y_scroll()
        .child(workspace_label(workspace, theme, on_request))
        .children(workspace.pinned.iter().map(entry))
        .child(hairline(HAIRLINE_HEIGHT, theme))
        .child(new_tab_row(theme, on_request))
        .children(workspace.tabs.iter().map(entry))
}

fn entry_element(
    entry: &Entry,
    active_tab: Option<TabId>,
    tab_icons: TabIcons,
    theme: &Theme,
    on_request: &RequestSink,
) -> AnyElement {
    match entry {
        Entry::Tab(tab) => {
            let is_active = active_tab == Some(tab.id);
            tab_row(tab, is_active, tab_icons(tab.id), theme, on_request).into_any_element()
        }
        Entry::Group(group) => {
            tab_group(group, active_tab, tab_icons, theme, on_request).into_any_element()
        }
    }
}

fn workspace_label(
    workspace: &Workspace,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let on_request = on_request.clone();
    div()
        .id("workspace-label")
        .flex()
        .flex_none()
        .items_center()
        .gap(LABEL_GAP)
        .h(LABEL_HEIGHT)
        .px(LABEL_PADDING_X)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_request(&Request::OpenWorkspaceSwitcher, window, cx))
        .child(dot(LABEL_DOT_SIZE, theme::workspace_color(workspace.color)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(LABEL_TEXT_SIZE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(workspace.name.clone()),
        )
}

fn new_tab_row(theme: &Theme, on_request: &RequestSink) -> Stateful<Div> {
    let on_request = on_request.clone();
    div()
        .id("new-tab")
        .flex()
        .flex_none()
        .items_center()
        .gap(NEW_TAB_GAP)
        .h(NEW_TAB_HEIGHT)
        .px(NEW_TAB_PADDING_X)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_request(&Request::OpenCommandBar, window, cx))
        .child(
            Icon::Plus
                .element(theme::ICON_SIZE, theme)
                .opacity(NEW_TAB_ICON_OPACITY),
        )
        .child(div().text_color(theme.text_muted).child(NEW_TAB))
}
