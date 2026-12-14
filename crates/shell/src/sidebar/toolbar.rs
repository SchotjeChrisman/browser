//! The sidebar's toggle, then back, forward and reload at the right, as the generator's
//! `sidebar_top` draws them. On macOS the traffic lights come first, and the toolbar's empty
//! space moves the window, as a title bar does.

use browser_core::model::Tab;
use browser_core::state::{Action, Navigation};
use gpui::{Div, MouseButton, Pixels, Stateful, div, prelude::*, px};

use super::{Request, RequestSink};
use crate::assets::Icon;
use crate::sidebar_toggle::sidebar_toggle;
use crate::theme::{self, Theme};
use crate::window_controls;

const HEIGHT: Pixels = px(28.);
const PADDING_X: Pixels = px(4.);
const GAP: Pixels = px(14.);
const ICON_OPACITY: f32 = 0.7;
/// How the design draws forward while there is nowhere forward to go.
const IMPOSSIBLE_ICON_OPACITY: f32 = 0.35;

pub fn toolbar(active_tab: Option<&Tab>, theme: &Theme, on_request: &RequestSink) -> Div {
    let can_go_back = active_tab.is_some_and(|tab| tab.can_go_back);
    let can_go_forward = active_tab.is_some_and(|tab| tab.can_go_forward);
    let can_reload = active_tab.is_some();
    let button = |name, icon, navigation, is_possible| {
        button(name, icon, navigation, is_possible, theme, on_request)
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(GAP)
        .h(HEIGHT)
        .px(PADDING_X)
        .children(traffic_lights_room())
        .child(sidebar_toggle(theme))
        .child(moves_window(div().flex_1().h_full()))
        .child(button(
            "back",
            Icon::ArrowLeft,
            Navigation::Back,
            can_go_back,
        ))
        .child(button(
            "forward",
            Icon::ArrowRight,
            Navigation::Forward,
            can_go_forward,
        ))
        .child(button(
            "reload",
            Icon::RotateClockwise,
            Navigation::Reload,
            can_reload,
        ))
}

fn button(
    name: &'static str,
    icon: Icon,
    navigation: Navigation,
    is_possible: bool,
    theme: &Theme,
    on_request: &RequestSink,
) -> Stateful<Div> {
    let button = div().id(name);
    if !is_possible {
        let dimmed_icon = icon
            .element(theme::ICON_SIZE, theme)
            .opacity(IMPOSSIBLE_ICON_OPACITY);
        return button.child(dimmed_icon);
    }
    let navigate = Request::Act(Action::Navigate(navigation));
    let on_request = on_request.clone();
    button
        .cursor_pointer()
        .on_click(move |_, window, cx| on_request(&navigate, window, cx))
        .child(icon.element(theme::ICON_SIZE, theme).opacity(ICON_OPACITY))
}

/// Where the system draws the traffic lights.
#[cfg(target_os = "macos")]
fn traffic_lights_room() -> Option<Div> {
    let room = div()
        .flex_none()
        .h_full()
        .w(window_controls::TRAFFIC_LIGHTS_WIDTH);
    Some(moves_window(room))
}

#[cfg(not(target_os = "macos"))]
fn traffic_lights_room() -> Option<Div> {
    None
}

/// On macOS the window's title bar is under the toolbar; elsewhere the strip moves the window.
fn moves_window(area: Div) -> Div {
    if cfg!(target_os = "macos") {
        area.on_mouse_down(MouseButton::Left, window_controls::move_or_maximise)
    } else {
        area
    }
}
