//! What the shell's keys do to the browser.

use browser_core::model::BrowserState;
use browser_core::state::{Action, Navigation};
use gpui::{App, Context, Div, Window, prelude::*};

use super::BrowserWindow;
use crate::keymap;
use crate::overlay::{Key, Step};
use crate::tab_cycle::{self, Direction};

/// Makes the window's root element hear the keys bound in [`keymap`]. gpui hands a key to its
/// binding before any element sees it, so a key bound there never reaches the page.
pub(super) fn listen(root: Div, cx: &mut Context<BrowserWindow>) -> Div {
    root.key_context(keymap::KEY_CONTEXT)
        .on_action(cx.listener(|browser, _: &keymap::EditAddress, window, cx| {
            browser.edit_address(window, cx)
        }))
        .on_action(
            cx.listener(|browser, _: &keymap::ToggleSidebar, window, cx| {
                browser.toggle_sidebar(window, cx)
            }),
        )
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
        .on_action(
            cx.listener(|browser, _: &keymap::OpenCommandBar, window, cx| {
                browser.open_command_bar(None, window, cx)
            }),
        )
        .on_action(overlay_key::<keymap::SelectPrevious>(
            Key::Step(Step::Previous),
            cx,
        ))
        .on_action(overlay_key::<keymap::SelectNext>(Key::Step(Step::Next), cx))
        .on_action(overlay_key::<keymap::Confirm>(Key::Enter, cx))
        .on_action(
            cx.listener(|browser, _: &keymap::CloseOverlay, window, cx| {
                browser.close_overlay(window, cx)
            }),
        )
        .on_action(shows_workspace::<keymap::ShowWorkspace1>(0, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace2>(1, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace3>(2, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace4>(3, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace5>(4, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace6>(5, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace7>(6, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace8>(7, cx))
        .on_action(shows_workspace::<keymap::ShowWorkspace9>(8, cx))
        .on_action(|_: &keymap::Quit, _, cx| cx.quit())
}

const RELOAD: Action = Action::Navigate(Navigation::Reload);
const GO_BACK: Action = Action::Navigate(Navigation::Back);
const GO_FORWARD: Action = Action::Navigate(Navigation::Forward);

/// A listener for the key's action `Bound` that hands the core what `action_for` picks for
/// the state as it is then, if anything. An open overlay closes first: what it shows was for
/// the state before.
fn acts<Bound: gpui::Action>(
    action_for: impl Fn(&BrowserState) -> Option<Action> + 'static,
    cx: &mut Context<BrowserWindow>,
) -> impl Fn(&Bound, &mut Window, &mut App) + 'static {
    cx.listener(move |browser, _: &Bound, window, cx| {
        browser.close_overlay(window, cx);
        if let Some(action) = action_for(&browser.state) {
            browser.dispatch(action, window, cx);
        }
    })
}

/// A listener for the key's action `Bound` that hands `key` to the open overlay.
fn overlay_key<Bound: gpui::Action>(
    key: Key,
    cx: &mut Context<BrowserWindow>,
) -> impl Fn(&Bound, &mut Window, &mut App) + 'static {
    cx.listener(move |browser, _: &Bound, window, cx| browser.on_overlay_key(key, window, cx))
}

/// A listener for the key's action `Bound` that shows the workspace at `place` in the list,
/// counted from 0, if there is one there.
fn shows_workspace<Bound: gpui::Action>(
    place: usize,
    cx: &mut Context<BrowserWindow>,
) -> impl Fn(&Bound, &mut Window, &mut App) + 'static {
    acts::<Bound>(
        move |state| {
            let workspace = state.workspaces.get(place)?.id;
            Some(Action::SwitchWorkspace { workspace })
        },
        cx,
    )
}

fn close_active_tab(state: &BrowserState) -> Option<Action> {
    let active_tab = state.active_tab()?;
    Some(Action::CloseTab { tab: active_tab.id })
}

fn activate_neighbour(state: &BrowserState, direction: Direction) -> Option<Action> {
    let tab = tab_cycle::neighbour(state.active_workspace(), direction)?;
    Some(Action::ActivateTab { tab })
}
