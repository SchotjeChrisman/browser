//! The shell's own keys. A key bound here acts on the browser and never reaches the page; the
//! text input's editing keys are bound in `text_input`.

use gpui::{App, KeyBinding, actions};

actions!(
    browser,
    [
        EditAddress,
        Reload,
        GoBack,
        GoForward,
        CloseTab,
        NextTab,
        PreviousTab,
        Quit,
    ]
);

/// The key context of the browser window's root element.
pub const KEY_CONTEXT: &str = "Browser";

/// Binds the shell's keys. gpui 0.3.0 does not resolve `secondary-`, and Milestone 1 is Linux,
/// so the bindings name Control.
pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-l", EditAddress, context),
        KeyBinding::new("ctrl-r", Reload, context),
        KeyBinding::new("alt-left", GoBack, context),
        KeyBinding::new("alt-right", GoForward, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("ctrl-q", Quit, context),
    ]);
}
