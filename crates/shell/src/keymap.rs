//! The shell's own keys. A key bound here acts on the browser and never reaches the page; the
//! text input's editing keys are bound in `text_input`. The keys of an open overlay are bound
//! in a context of their own, so that they are the page's again once the overlay is gone.

use browser_core::commands::WORKSPACES_WITH_A_SHORTCUT;
use gpui::{App, KeyBinding, Keystroke, Modifiers, actions};

actions!(
    browser,
    [
        EditAddress,
        ToggleSidebar,
        Reload,
        GoBack,
        GoForward,
        CloseTab,
        NextTab,
        PreviousTab,
        OpenCommandBar,
        Quit,
        SelectPrevious,
        SelectNext,
        Confirm,
        CloseOverlay,
    ]
);

/// The key context of the browser window's root element.
pub const KEY_CONTEXT: &str = "Browser";
/// The key context of an open overlay. A text input inside it has a context of its own, whose
/// Enter and Escape come first.
pub const OVERLAY_KEY_CONTEXT: &str = "Overlay";

/// Binds the shell's keys. gpui 0.3.0 does not resolve `secondary-`, and Milestone 1 is Linux,
/// so the bindings name Control.
pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-l", EditAddress, context),
        KeyBinding::new("ctrl-shift-b", ToggleSidebar, context),
        KeyBinding::new("ctrl-r", Reload, context),
        KeyBinding::new("alt-left", GoBack, context),
        KeyBinding::new("alt-right", GoForward, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("ctrl-t", OpenCommandBar, context),
        KeyBinding::new("ctrl-q", Quit, context),
    ]);
    let overlay = Some(OVERLAY_KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, overlay),
        KeyBinding::new("down", SelectNext, overlay),
        KeyBinding::new("enter", Confirm, overlay),
        KeyBinding::new("escape", CloseOverlay, overlay),
    ]);
}

/// The place in the workspace list, counted from 0, that a key switches to: Ctrl with a digit
/// from 1 to as many as the core gives a shortcut. gpui's actions with a value need a
/// dependency the shell does not have, so these keys are read as they are pressed.
pub fn workspace_place(keystroke: &Keystroke) -> Option<usize> {
    if keystroke.modifiers != Modifiers::control() {
        return None;
    }
    let number: usize = keystroke.key.parse().ok()?;
    (1..=WORKSPACES_WITH_A_SHORTCUT)
        .contains(&number)
        .then(|| number - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(keys: &'static str) -> Option<usize> {
        workspace_place(&Keystroke::parse(keys).unwrap())
    }

    #[test]
    fn control_with_a_digit_names_a_workspace_by_its_place() {
        assert_eq!(place("ctrl-1"), Some(0));
        assert_eq!(place("ctrl-9"), Some(8));
    }

    #[test]
    fn zero_and_keys_that_are_no_digit_name_none() {
        assert_eq!(place("ctrl-0"), None);
        assert_eq!(place("ctrl-a"), None);
        assert_eq!(place("ctrl-f1"), None);
    }

    #[test]
    fn a_digit_alone_or_with_other_modifiers_names_none() {
        assert_eq!(place("1"), None);
        assert_eq!(place("ctrl-shift-1"), None);
        assert_eq!(place("alt-1"), None);
    }
}
