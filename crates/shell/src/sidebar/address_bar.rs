//! The address bar: the short form of the address of the tab on screen, and a text input with
//! the whole address while it is edited. Sizes are the generator's `url_bar`.

use browser_core::address;
use browser_core::model::Tab;
use gpui::{
    App, AppContext, Div, Entity, Focusable, Pixels, Stateful, Window, div, prelude::*, px,
};
use url::Url;

use crate::assets::Icon;
use crate::keymap::EditAddress;
use crate::text_input::TextInput;
use crate::theme::{ICON_SIZE, Theme};

const HEIGHT: Pixels = px(36.);
const PADDING_X: Pixels = px(12.);
const GAP: Pixels = px(8.);
const CORNER_RADIUS: Pixels = px(10.);
const ICON_OPACITY: f32 = 0.5;
/// As high as the caret the text input draws.
const LINE_HEIGHT: Pixels = px(16.);
const SECURE_SCHEME: &str = "https";
/// Shown while there is no address to show. The design has no text for it.
const PLACEHOLDER: &str = "Search or enter address";

pub struct AddressBar {
    input: Entity<TextInput>,
}

impl AddressBar {
    pub fn new(cx: &mut App) -> Self {
        Self {
            input: cx.new(|cx| TextInput::new(PLACEHOLDER, cx)),
        }
    }

    /// The text input, for its owner to hear Enter and Escape.
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// Turns the bar into the text input, holding the whole address and all of it selected, so
    /// that typing replaces it. A bar that is being edited already keeps what was typed.
    pub fn start_editing(&mut self, address: Option<&Url>, window: &mut Window, cx: &mut App) {
        let is_new_edit = !self.is_editing(window, cx);
        self.input.update(cx, |input, cx| {
            if is_new_edit {
                input.set_text(address.map_or("", Url::as_str), window, cx);
            }
            input.select_all(window, cx);
        });
        window.focus(&self.input.focus_handle(cx), cx);
    }

    /// The bar is edited for as long as its input has the focus, and the focus is asked, not
    /// remembered: gpui does not tell of every focus that goes. A window that is not the active
    /// one keeps its focus, so the bar stays open for whoever comes back from another window.
    fn is_editing(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    pub fn typed_text(&self, cx: &App) -> String {
        self.input.read(cx).text().to_owned()
    }

    /// `is_page_shown` is false while the card shows a notice in place of the tab's page.
    pub fn element(
        &self,
        active_tab: Option<&Tab>,
        is_page_shown: bool,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let bar = div()
            .id("address-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(GAP)
            .h(HEIGHT)
            .px(PADDING_X)
            .rounded(CORNER_RADIUS)
            .bg(theme.surface)
            .line_height(LINE_HEIGHT);
        if self.is_editing(window, cx) {
            return bar
                .child(icon_slot(Some(Icon::Search), theme))
                .child(self.input.clone());
        }
        let is_secure = active_tab.is_some_and(|tab| is_secure(&tab.url, is_page_shown));
        let address = match active_tab {
            Some(tab) => div().child(address::short_form(&tab.url)),
            None => div().text_color(theme.text_faint).child(PLACEHOLDER),
        };
        bar.on_click(|_, window, cx| window.dispatch_action(Box::new(EditAddress), cx))
            .child(icon_slot(is_secure.then_some(Icon::Lock), theme))
            .child(address.flex_1().min_w_0().truncate())
    }
}

/// The lock claims a secure connection, so it is drawn for those only: not for a page that did
/// not load or has stopped, whatever its address says.
fn is_secure(address: &Url, is_page_shown: bool) -> bool {
    is_page_shown && address.scheme() == SECURE_SCHEME
}

/// The slot keeps its width without an icon: the address must not jump sideways when the bar is
/// clicked.
fn icon_slot(icon: Option<Icon>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(ICON_SIZE)
        .children(icon.map(|icon| icon.element(ICON_SIZE, theme).opacity(ICON_OPACITY)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_https_page_that_is_shown_gets_the_lock() {
        let https = Url::parse("https://example.org/").unwrap();
        let http = Url::parse("http://example.org/").unwrap();

        assert!(is_secure(&https, true));
        assert!(!is_secure(&https, false));
        assert!(!is_secure(&http, true));
    }
}
