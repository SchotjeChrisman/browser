//! The bar at the foot of the sidebar: one dot for each workspace, the one on screen ringed,
//! and the plus that adds a workspace. Sizes are the generator's `bottom_bar`.

use browser_core::commands;
use browser_core::model::{BrowserState, Workspace};
use browser_core::state::Action;
use gpui::{Div, Pixels, Stateful, div, prelude::*, px};

use super::{Request, RequestSink};
use crate::assets::Icon;
use crate::parts::dot;
use crate::theme::{self, Theme};

const HEIGHT: Pixels = px(28.);
const PADDING_LEFT: Pixels = px(4.);
const GAP: Pixels = px(8.);
const DOT_GAP: Pixels = px(4.);
const RING_SIZE: Pixels = px(22.);
const DOT_SIZE: Pixels = px(10.);
const PLUS_OPACITY: f32 = 0.6;

pub fn bottom_bar(state: &BrowserState, theme: &Theme, on_request: &RequestSink) -> Div {
    let dots = state.workspaces.iter().map(|workspace| {
        let is_active = workspace.id == state.active_workspace;
        workspace_dot(workspace, is_active, theme, on_request)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(GAP)
        // More dots than fit in one line go on to a next one, and the bar grows.
        .min_h(HEIGHT)
        .pl(PADDING_LEFT)
        .child(
            div()
                .flex()
                .flex_wrap()
                .min_w_0()
                .gap(DOT_GAP)
                .children(dots),
        )
        .child(new_workspace_button(state, theme, on_request))
}

fn workspace_dot(
    workspace: &Workspace,
    is_active: bool,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let switch = Request::Act(Action::SwitchWorkspace {
        workspace: workspace.id,
    });
    let on_request = on_request.clone();
    div()
        .id(("workspace", workspace.id.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(RING_SIZE)
        .rounded_full()
        .when(is_active, |ring| ring.bg(theme.surface_active))
        .cursor_pointer()
        .on_click(move |_, window, cx| on_request(&switch, window, cx))
        .child(dot(DOT_SIZE, theme::workspace_color(workspace.color)))
}

/// Adds the workspace the command bar's "New workspace" would add, and shows it.
fn new_workspace_button(
    state: &BrowserState,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let create = Request::Act(commands::new_workspace(state));
    let on_request = on_request.clone();
    div()
        .id("new-workspace")
        .flex_none()
        .cursor_pointer()
        .on_click(move |_, window, cx| on_request(&create, window, cx))
        .child(
            Icon::Plus
                .element(theme::ICON_SIZE, theme)
                .opacity(PLUS_OPACITY),
        )
}
