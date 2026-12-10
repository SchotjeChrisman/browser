//! What the shell's keys do to the browser.

use browser_core::model::BrowserState;
use browser_core::state::{Action, Navigation};
use gpui::{App, Context, Div, Window, prelude::*};

use super::BrowserWindow;
use crate::keymap;
use crate::tab_cycle::{self, Direction};

/// Makes the window's root element hear the keys bound in [`keymap`]. gpui hands a key to its
/// binding before any element sees it, so a key bound there never reaches the page.
pub(super) fn listen(root: Div, cx: &mut Context<BrowserWindow>) -> Div {
    root.key_context(keymap::KEY_CONTEXT)
        .on_action(cx.listener(|browser, _: &keymap::EditAddress, window, cx| {
            browser.edit_address(window, cx)
        }))
        .on_action(acts::<keymap::Reload>(|_| Some(RELOAD), cx))
        .on_action(acts::<keymap::GoBack>(|_| Some(GO_BACK), cx))
        .on_action(acts::<keymap::GoForward>(|_| Some(GO_FORWARD), cx))
        .on_action(acts::<keymap::CloseTab>(close_active_tab, cx))
        .on_action(acts::<keymap::NextTab>(
            |state| activate_neighbour(state, Direction::Next),
            cx,
        ))
        .on_action(acts::<keymap::PreviousTab>(
            |state| activate_neighbour(state, Direction::Previous),
            cx,
        ))
        .on_action(|_: &keymap::Quit, _, cx| cx.quit())
}

const RELOAD: Action = Action::Navigate(Navigation::Reload);
const GO_BACK: Action = Action::Navigate(Navigation::Back);
const GO_FORWARD: Action = Action::Navigate(Navigation::Forward);

/// A listener for the key's action `Key` that hands the core what `action_for` picks for the
/// state as it is then, if anything.
fn acts<Key: gpui::Action>(
    action_for: fn(&BrowserState) -> Option<Action>,
    cx: &mut Context<BrowserWindow>,
) -> impl Fn(&Key, &mut Window, &mut App) + 'static {
    cx.listener(move |browser, _: &Key, window, cx| {
        if let Some(action) = action_for(&browser.state) {
            browser.dispatch(action, window, cx);
        }
    })
}

fn close_active_tab(state: &BrowserState) -> Option<Action> {
    let active_tab = state.active_tab()?;
    Some(Action::CloseTab { tab: active_tab.id })
}

fn activate_neighbour(state: &BrowserState, direction: Direction) -> Option<Action> {
    let tab = tab_cycle::neighbour(state.active_workspace(), direction)?;
    Some(Action::ActivateTab { tab })
}
