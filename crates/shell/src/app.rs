//! The browser window, the root view. It owns the browser's state and is the one place where
//! that state meets the rest: every action goes to the core here, the effects that come back
//! are carried out here, and what the engine reports comes in here.
//!
//! The parts it draws know nothing of it. They get what they show and a sink for what happens
//! on them: an [`ActionSink`] for the sidebar, an [`InputSink`] for the page. An overlay is one
//! more such part, drawn last in [`BrowserWindow::render`]: which one is open is state for this
//! view, and a text input that takes the focus takes the keyboard from the page by itself.

mod address_editing;
mod engine_events;
mod key_actions;
mod session_saving;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use browser_core::address::SearchTemplate;
use browser_core::model::BrowserState;
use browser_core::state::{Action, Effect};
use browser_engine::{Engine, EngineEvent, InputEvent};
use gpui::{ClipboardItem, Context, FocusHandle, Pixels, Task, Window, div, prelude::*, px};

use crate::action_sink::ActionSink;
use crate::assets;
use crate::sidebar::{self, AddressBar};
use crate::theme;
use crate::web_view::{self, InputSink, PageArea, WebViews};
use crate::window_controls;

/// The generator's default size of a label.
const TEXT_SIZE: Pixels = px(13.);

pub struct BrowserWindow {
    state: BrowserState,
    web_views: WebViews,
    address_bar: AddressBar,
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
        let page_focus = cx.focus_handle();
        window.focus(&page_focus, cx);

        cx.subscribe_in(address_bar.input(), window, Self::on_address_input)
            .detach();
        cx.on_focus(&page_focus, window, Self::sync_keyboard_focus)
            .detach();
        cx.on_blur(&page_focus, window, Self::sync_keyboard_focus)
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
            web_views: WebViews::new(start.engine, page_area(window), is_dark),
            address_bar,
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
            Effect::OpenView { tab, url } => self.web_views.open(tab, &url),
            Effect::LoadUrl { tab, url } => self.web_views.load(tab, &url),
            Effect::Navigate { tab, navigation } => self.web_views.navigate(tab, navigation),
            Effect::CloseView { tab } => self.web_views.close(tab, window),
            Effect::ShowView { tab } => self.web_views.show(tab),
            Effect::CopyText(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Effect::PersistSession => self.save_session_soon(cx),
        }
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn sync_keyboard_focus(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let has_keyboard_focus = window.is_window_active() && self.page_focus.is_focused(window);
        self.web_views.set_keyboard_focus(has_keyboard_focus);
    }

    /// Runs when the window's size or its scale changes. The scale of a new window arrives after
    /// its first frame.
    fn sync_page_area(&mut self, window: &mut Window, _: &mut Context<Self>) {
        self.web_views.set_area(page_area(window));
    }

    fn sync_dark_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_dark = theme::active(window, cx).is_dark;
        self.web_views.set_dark_mode(is_dark);
        // gpui redraws nothing by itself when the system switches between dark and light.
        cx.notify();
    }
}

fn page_area(window: &Window) -> PageArea {
    let card = web_view::card_bounds(window.viewport_size());
    web_view::page_area(card, window.scale_factor())
}

impl Render for BrowserWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(window, cx);
        let on_action: ActionSink = Rc::new(cx.listener(|browser, action: &Action, window, cx| {
            browser.dispatch(action.clone(), window, cx)
        }));
        let on_page_input: InputSink = Rc::new(cx.listener(Self::on_page_input));
        let card = web_view::card_bounds(window.viewport_size());
        let tab_icons = |tab| self.web_views.icon(tab);

        let root = div()
            .relative()
            .size_full()
            .bg(theme.background)
            .font_family(assets::FONT_FAMILY)
            .text_size(TEXT_SIZE)
            .text_color(theme.text)
            .child(sidebar::sidebar(
                &self.state,
                &self.address_bar,
                &tab_icons,
                theme,
                &on_action,
                window,
                cx,
            ))
            .child(window_controls::strip(theme))
            .child(
                self.web_views
                    .card(card, &self.page_focus, theme, on_page_input),
            )
            .children(window_controls::resize_edges(window));
        key_actions::listen(root, cx)
    }
}
