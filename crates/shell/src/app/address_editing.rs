//! Editing the address bar: Ctrl+L or a click opens it, Enter goes where the text says, Escape
//! and anything else that takes the focus away leave the address as it was. The bar is open for
//! as long as its input has the focus, so closing it is giving the focus to the page. The bar is
//! in the sidebar, so Ctrl+L brings a hidden sidebar back.

use browser_core::address::{self, Destination};
use browser_core::state::Action;
use gpui::{Context, Entity, Window};

use super::BrowserWindow;
use crate::text_input::{TextInput, TextInputEvent};

impl BrowserWindow {
    pub(super) fn edit_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        self.set_sidebar_shown(true, window, cx);
        let address = self.state.active_tab().map(|tab| &tab.url);
        self.address_bar.start_editing(address, window, cx);
    }

    pub(super) fn on_address_input(
        &mut self,
        _: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextInputEvent::Changed => {}
            TextInputEvent::Submitted => self.submit_address(window, cx),
            TextInputEvent::Cancelled => self.focus_page(window, cx),
        }
    }

    fn submit_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed_text = self.address_bar.typed_text(cx);
        match address::resolve(&typed_text, &self.search_template) {
            // There is nowhere to go, so the bar stays open for another try.
            Destination::Empty => {}
            Destination::Url(url) | Destination::Search(url) => {
                self.focus_page(window, cx);
                self.dispatch(Action::SubmitAddress { url }, window, cx);
            }
        }
    }
}
