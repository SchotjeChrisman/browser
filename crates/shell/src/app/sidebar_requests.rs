//! What is asked on the sidebar, and hiding and showing the sidebar itself.

use gpui::{Context, Window};

use super::BrowserWindow;
use crate::sidebar::Request;

impl BrowserWindow {
    /// Whatever is asked on the sidebar gives the focus back to the page first. That closes an
    /// address bar left open: what was typed there was meant for the page then on screen. An
    /// overlay that opens takes the focus from there.
    pub(super) fn on_sidebar_request(
        &mut self,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_page(window, cx);
        match request {
            Request::Act(action) => self.dispatch(action.clone(), window, cx),
            Request::OpenWorkspaceSwitcher => self.open_workspace_switcher(window, cx),
            Request::OpenCommandBar => self.open_command_bar(None, window, cx),
            Request::OpenGroupMenu { group, header } => {
                self.open_group_menu(*group, *header, window, cx)
            }
        }
    }

    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        // The address bar goes away with the sidebar, and an edit of it too.
        self.focus_page(window, cx);
        self.set_sidebar_shown(!self.is_sidebar_shown, window, cx);
    }

    pub(super) fn set_sidebar_shown(
        &mut self,
        is_shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_sidebar_shown = is_shown;
        self.sync_page_area(window, cx);
        cx.notify();
    }
}
