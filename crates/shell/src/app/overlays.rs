//! The overlay that is open, if any: opening one, handing it what happens on it, carrying out
//! what it answers, and closing it. Closing gives the focus back to the page.

use std::rc::Rc;

use browser_core::model::GroupId;
use browser_core::state::Action;
use gpui::{Bounds, Context, Div, Entity, MouseDownEvent, Pixels, Styled, Subscription, Window};
use url::Url;

use super::BrowserWindow;
use crate::overlay::{
    self, CommandBar, GroupMenu, Key, Outcome, Overlay, Pointed, PointerSink, Scene,
    WorkspaceSwitcher,
};
use crate::text_input::{TextInput, TextInputEvent};
use crate::theme::Theme;
use crate::window_controls;

pub(super) struct OpenOverlay {
    overlay: Overlay,
    /// Hearing the overlay's text inputs ends when the overlay goes.
    _input_subscriptions: Vec<Subscription>,
}

impl BrowserWindow {
    pub(super) fn open_workspace_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let switcher = WorkspaceSwitcher::new(&self.state, window, cx);
        self.open_overlay(Overlay::WorkspaceSwitcher(switcher), window, cx);
    }

    /// `group` is where a page chosen in the bar opens, for "New tab in group".
    pub(super) fn open_command_bar(
        &mut self,
        group: Option<GroupId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bar = CommandBar::new(group, &self.state, &self.search_template, cx);
        self.open_overlay(Overlay::CommandBar(bar), window, cx);
    }

    pub(super) fn open_group_menu(
        &mut self,
        group: GroupId,
        header: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(menu) = GroupMenu::new(group, header, &self.state, window, cx) {
            self.open_overlay(Overlay::GroupMenu(menu), window, cx);
        }
    }

    /// Puts the overlay in the place of the one that is open, if one is.
    fn open_overlay(&mut self, overlay: Overlay, window: &mut Window, cx: &mut Context<Self>) {
        let input_subscriptions = overlay
            .inputs()
            .into_iter()
            .map(|input| cx.subscribe_in(input, window, Self::on_overlay_input))
            .collect();
        overlay.focus(window, cx);
        self.overlay = Some(OpenOverlay {
            overlay,
            _input_subscriptions: input_subscriptions,
        });
        cx.notify();
    }

    /// Does nothing while no overlay is open, so that it leaves the focus where it is then.
    pub(super) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.take().is_some() {
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    pub(super) fn on_overlay_key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.overlay else {
            return;
        };
        let outcome = open.overlay.on_key(key, &self.state, window, cx);
        self.carry_out_outcome(outcome, window, cx);
    }

    fn on_overlay_pointed(
        &mut self,
        pointed: &Pointed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &mut self.overlay else {
            return;
        };
        let outcome = open.overlay.on_pointed(pointed, &self.state, window, cx);
        self.carry_out_outcome(outcome, window, cx);
    }

    fn on_overlay_input(
        &mut self,
        input: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &mut self.overlay else {
            return;
        };
        let outcome = match event {
            TextInputEvent::Changed => open.overlay.on_input_changed(&self.state, cx),
            TextInputEvent::Submitted => open.overlay.on_input_submitted(input, cx),
            TextInputEvent::Cancelled => Outcome::Close,
        };
        self.carry_out_outcome(outcome, window, cx);
    }

    fn carry_out_outcome(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        match outcome {
            Outcome::Unchanged => {}
            Outcome::Redraw => cx.notify(),
            Outcome::Close => self.close_overlay(window, cx),
            Outcome::Run(action) => {
                self.close_overlay(window, cx);
                self.dispatch(action, window, cx);
            }
            Outcome::RunAndStay(action) => self.dispatch(action, window, cx),
            Outcome::OpenTab { url, group } => {
                self.close_overlay(window, cx);
                self.dispatch(Action::OpenTab { url, group }, window, cx);
            }
            Outcome::OpenCommandBar { group } => self.open_command_bar(Some(group), window, cx),
        }
    }

    /// The open overlay on its layer, to draw above everything else in the window.
    pub(super) fn overlay_element(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let open = self.overlay.as_ref()?;
        let on_pointed: PointerSink = Rc::new(cx.listener(Self::on_overlay_pointed));
        let on_press_outside = cx
            .listener(|browser, _: &MouseDownEvent, window, cx| browser.close_overlay(window, cx));
        let page_icons = |address: &Url| self.web_views.icon_for(address);
        let scene = Scene {
            state: &self.state,
            page_icons: &page_icons,
            theme,
            viewport: window.viewport_size(),
            on_pointed: &on_pointed,
        };
        // As round as the window, for an overlay that dims the whole of it.
        let layer =
            overlay::layer(on_press_outside).rounded(window_controls::corner_radius(window));
        Some(open.overlay.element(layer, &scene))
    }
}
