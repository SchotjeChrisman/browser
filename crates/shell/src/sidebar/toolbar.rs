//! Back, forward and reload, as the right half of the generator's `sidebar_top` draws them.

use browser_core::model::Tab;
use browser_core::state::{Action, Navigation};
use gpui::{Div, Pixels, Stateful, div, prelude::*, px};

use crate::action_sink::ActionSink;
use crate::assets::Icon;
use crate::theme::Theme;

const HEIGHT: Pixels = px(28.);
const PADDING_X: Pixels = px(4.);
const GAP: Pixels = px(14.);
const ICON_SIZE: Pixels = px(16.);
const ICON_OPACITY: f32 = 0.7;
/// How the design draws forward while there is nowhere forward to go.
const IMPOSSIBLE_ICON_OPACITY: f32 = 0.35;

pub fn toolbar(active_tab: Option<&Tab>, theme: &Theme, on_action: &ActionSink) -> Div {
    let can_go_back = active_tab.is_some_and(|tab| tab.can_go_back);
    let can_go_forward = active_tab.is_some_and(|tab| tab.can_go_forward);
    let can_reload = active_tab.is_some();
    let button = |name, icon, navigation, is_possible| {
        button(name, icon, navigation, is_possible, theme, on_action)
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .gap(GAP)
        .h(HEIGHT)
        .px(PADDING_X)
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
    on_action: &ActionSink,
) -> Stateful<Div> {
    let button = div().id(name);
    if !is_possible {
        let dimmed_icon = icon
            .element(ICON_SIZE, theme)
            .opacity(IMPOSSIBLE_ICON_OPACITY);
        return button.child(dimmed_icon);
    }
    let on_action = on_action.clone();
    button
        .cursor_pointer()
        .on_click(move |_, window, cx| on_action(&Action::Navigate(navigation), window, cx))
        .child(icon.element(ICON_SIZE, theme).opacity(ICON_OPACITY))
}
