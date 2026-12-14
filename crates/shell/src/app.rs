//! The browser window, the root view. It owns the browser's state and is the one place where
//! that state meets the rest: every action goes to the core here, the effects that come back
//! are carried out here, and what the engine reports comes in here.
//!
//! The parts it draws know nothing of it. They get what they show and a sink for what happens
//! on them: a [`RequestSink`] for the sidebar, an [`InputSink`] for the page. An overlay is one
//! more such part, drawn last in [`BrowserWindow::render`]: which one is open is state for this
//! view (`overlays`), and whatever in it takes the focus takes the keyboard from the page by
//! itself. The sidebar's requests that open an overlay end in
//! [`BrowserWindow::on_sidebar_request`], the keys that do in `key_actions`.

mod address_editing;
mod engine_events;
mod key_actions;
mod overlays;
mod session_saving;
mod sidebar_requests;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use browser_core::address::SearchTemplate;
use browser_core::model::BrowserState;
use browser_core::state::{Action, Effect};
use browser_engine::{Engine, EngineEvent, InputEvent};
use gpui::{ClipboardItem, Context, Div, FocusHandle, Pixels, Task, Window, div, prelude::*, px};

use self::overlays::OpenOverlay;
use crate::assets;
use crate::sidebar::{self, AddressBar, RequestSink};
use crate::theme::{self, Theme};
use crate::web_view::{self, InputSink, PageArea, WebViews};
use crate::window_controls;

/// The generator's default size of a label.
const TEXT_SIZE: Pixels = px(13.);

pub struct BrowserWindow {
    state: BrowserState,
    web_views: WebViews,
    address_bar: AddressBar,
    /// Not saved: a window starts with its sidebar.
    is_sidebar_shown: bool,
    /// The workspace switcher, the command bar or a tab group's menu while one is open.
    overlay: Option<OpenOverlay>,
    /// The focus of the page area: while it is here, keys go to the page.
    page_focus: FocusHandle,
    search_template: SearchTemplate,
    session_file: PathBuf,
    is_session_unsaved: bool,
    /// The wait before the next save. A newer change replaces it, which starts the wait again.
    session_save: Task<()>,
}

/// What `main` has ready when the window opens.
pub struct Start {
    pub state: BrowserState,
    pub engine: Engine,
    pub engine_events: Receiver<EngineEvent>,
    pub session_file: PathBuf,
}

impl BrowserWindow {
    pub fn new(start: Start, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let is_dark = theme::active(window, cx).is_dark;
        let address_bar = AddressBar::new(cx);
        let is_sidebar_shown = true;
        let page_focus = cx.focus_handle();
        window.focus(&page_focus, cx);

        cx.subscribe_in(address_bar.input(), window, Self::on_address_input)
            .detach();
        // In and out, not only on the page area itself: on macOS a native view inside it takes
        // the keyboard.
        cx.on_focus_in(&page_focus, window, Self::sync_keyboard_focus)
            .detach();
        cx.on_focus_out(&page_focus, window, |browser, _, window, cx| {
            browser.sync_keyboard_focus(window, cx)
        })
        .detach();
        cx.observe_window_activation(window, Self::sync_keyboard_focus)
            .detach();
        cx.observe_window_bounds(window, Self::sync_page_area)
            .detach();
        cx.observe_window_appearance(window, Self::sync_dark_mode)
            .detach();
        cx.on_release(|browser, _| browser.save_session()).detach();
        engine_events::listen(start.engine_events, window, cx);

        let mut browser = Self {
            state: start.state,
            web_views: WebViews::new(start.engine, page_area(window, is_sidebar_shown), is_dark),
            address_bar,
            is_sidebar_shown,
            overlay: None,
            page_focus,
            search_template: SearchTemplate::default(),
            session_file: start.session_file,
            is_session_unsaved: false,
            session_save: Task::ready(()),
        };
        // gpui reports no change of focus for the focus a window starts with.
        browser.sync_keyboard_focus(window, cx);
        browser
    }

    /// Hands the action to the core and carries out what the core asks for in return.
    pub fn dispatch(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        for effect in self.state.apply(action) {
            self.carry_out(effect, window, cx);
        }
        cx.notify();
    }

    fn carry_out(&mut self, effect: Effect, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            Effect::OpenView { tab, url } => {
                self.web_views.open(tab, &url);
                #[cfg(target_os = "macos")]
                {
                    let background = theme::active(window, cx).background;
                    self.web_views
                        .attach_native_view(tab, background, window, cx);
                }
            }
            Effect::LoadUrl { tab, url } => self.web_views.load(tab, &url),
            Effect::Navigate { tab, navigation } => self.web_views.navigate(tab, navigation),
            Effect::CloseView { tab } => self.web_views.close(tab, window),
            Effect::ShowView { tab } => {
                let had_the_keyboard = self.page_focus.contains_focused(window, cx);
                self.web_views.show(tab);
                // On macOS the keyboard is the shown view's own; the new one takes it over.
                if had_the_keyboard {
                    self.focus_page(window, cx);
                }
            }
            Effect::CopyText(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Effect::PersistSession => self.save_session_soon(cx),
        }
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(native_view) = self.web_views.shown_native_view() {
            return window.focus(&gpui::Focusable::focus_handle(native_view, cx), cx);
        }
        window.focus(&self.page_focus, cx);
    }

    fn on_page_input(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let InputEvent::PointerButton { pressed: true, .. } = event {
            self.focus_page(window, cx);
            // gpui tells of the new focus after this event, and the page must have the keyboard
            // before it hears the press that gave it.
            self.web_views.set_keyboard_focus(true);
        }
        self.web_views.forward_input(*event);
    }

    fn sync_keyboard_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_keyboard_focus =
            window.is_window_active() && self.page_focus.contains_focused(window, cx);
        self.web_views.set_keyboard_focus(has_keyboard_focus);
    }

    /// Runs when the window's size or its scale changes, and when the sidebar comes or goes.
    /// The scale of a new window arrives after its first frame.
    fn sync_page_area(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let area = page_area(window, self.is_sidebar_shown);
        self.web_views.set_area(area);
    }

    fn sync_dark_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = theme::active(window, cx);
        self.web_views.set_dark_mode(theme.is_dark);
        #[cfg(target_os = "macos")]
        self.web_views.set_native_background(theme.background, cx);
        // gpui redraws nothing by itself when the system switches between dark and light.
        cx.notify();
    }

    fn sidebar(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        let on_request: RequestSink = Rc::new(cx.listener(Self::on_sidebar_request));
        let active_tab = self.state.active_tab();
        let is_page_shown = active_tab.is_some_and(|tab| self.web_views.shows_page(tab.id));
        let address_bar = self
            .address_bar
            .element(active_tab, is_page_shown, theme, window, cx);
        let tab_icons = |tab| self.web_views.icon(tab);
        sidebar::sidebar(&self.state, address_bar, &tab_icons, theme, &on_request)
    }
}

fn page_area(window: &Window, is_sidebar_shown: bool) -> PageArea {
    let card = web_view::card_bounds(window.viewport_size(), is_sidebar_shown);
    web_view::page_area(card, window.scale_factor())
}

impl Render for BrowserWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(window, cx);
        let on_page_input: InputSink = Rc::new(cx.listener(Self::on_page_input));
        let card = web_view::card_bounds(window.viewport_size(), self.is_sidebar_shown);
        let sidebar = self
            .is_sidebar_shown
            .then(|| self.sidebar(theme, window, cx));
        let overlay = self.overlay_element(theme, window, cx);

        let root = div()
            .relative()
            .size_full()
            .rounded(window_controls::corner_radius(window))
            .bg(theme.background)
            .font_family(assets::FONT_FAMILY)
            .text_size(TEXT_SIZE)
            .text_color(theme.text)
            .children(sidebar)
            .children(window_controls::strip(theme, self.is_sidebar_shown))
            .child(
                self.web_views
                    .card(card, &self.page_focus, theme, on_page_input),
            )
            .children(overlay)
            .children(window_controls::resize_edges(window));
        key_actions::listen(root, cx)
    }
}
