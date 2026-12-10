//! The button that hides and shows the sidebar. It sits at the left of the sidebar's toolbar,
//! and at the left end of the window's strip while the sidebar is hidden.

use gpui::{Div, MouseButton, Stateful, div, prelude::*};

use crate::assets::Icon;
use crate::keymap::ToggleSidebar;
use crate::theme::{self, Theme};

const ICON_OPACITY: f32 = 0.7;

pub fn sidebar_toggle(theme: &Theme) -> Stateful<Div> {
    div()
        .id("sidebar-toggle")
        .cursor_pointer()
        // On the strip a press would move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx))
        .child(
            Icon::PanelLeft
                .element(theme::ICON_SIZE, theme)
                .opacity(ICON_OPACITY),
        )
}
