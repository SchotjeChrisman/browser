//! The shell's own keys. A key bound here acts on the browser and never reaches the page; the
//! text input's editing keys are bound in `text_input`. The keys of an open overlay are bound
//! in a context of their own, so that they are the page's again once the overlay is gone.

use browser_core::commands::WORKSPACES_WITH_A_SHORTCUT;
use gpui::{App, KeyBinding, actions};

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
        ShowWorkspace1,
        ShowWorkspace2,
        ShowWorkspace3,
        ShowWorkspace4,
        ShowWorkspace5,
        ShowWorkspace6,
        ShowWorkspace7,
        ShowWorkspace8,
        ShowWorkspace9,
    ]
);

/// The key context of the browser window's root element.
pub const KEY_CONTEXT: &str = "Browser";
/// The key context of an open overlay. A text input inside it has a context of its own, whose
/// Enter and Escape come first.
pub const OVERLAY_KEY_CONTEXT: &str = "Overlay";

/// The key with the modifier of the shell's shortcuts: Command on macOS, Control elsewhere.
/// `KeyBinding::new` takes gpui's `secondary-` literally, so the name is chosen here.
macro_rules! primary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

#[cfg(target_os = "macos")]
const BACK_KEY: &str = "cmd-[";
#[cfg(target_os = "macos")]
const FORWARD_KEY: &str = "cmd-]";
#[cfg(not(target_os = "macos"))]
const BACK_KEY: &str = "alt-left";
#[cfg(not(target_os = "macos"))]
const FORWARD_KEY: &str = "alt-right";

// One action per workspace shortcut: gpui's actions with a value need a dependency the shell
// does not have.
const _: () = assert!(WORKSPACES_WITH_A_SHORTCUT == 9);

/// Binds the shell's keys.
pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new(primary!("l"), EditAddress, context),
        KeyBinding::new(primary!("shift-b"), ToggleSidebar, context),
        KeyBinding::new(primary!("r"), Reload, context),
        KeyBinding::new(BACK_KEY, GoBack, context),
        KeyBinding::new(FORWARD_KEY, GoForward, context),
        KeyBinding::new(primary!("w"), CloseTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new(primary!("t"), OpenCommandBar, context),
        KeyBinding::new(primary!("q"), Quit, context),
        // Control on macOS too, as the core's command list shows them, leaving Command and a
        // digit to the page.
        KeyBinding::new("ctrl-1", ShowWorkspace1, context),
        KeyBinding::new("ctrl-2", ShowWorkspace2, context),
        KeyBinding::new("ctrl-3", ShowWorkspace3, context),
        KeyBinding::new("ctrl-4", ShowWorkspace4, context),
        KeyBinding::new("ctrl-5", ShowWorkspace5, context),
        KeyBinding::new("ctrl-6", ShowWorkspace6, context),
        KeyBinding::new("ctrl-7", ShowWorkspace7, context),
        KeyBinding::new("ctrl-8", ShowWorkspace8, context),
        KeyBinding::new("ctrl-9", ShowWorkspace9, context),
    ]);
    let overlay = Some(OVERLAY_KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, overlay),
        KeyBinding::new("down", SelectNext, overlay),
        KeyBinding::new("enter", Confirm, overlay),
        KeyBinding::new("escape", CloseOverlay, overlay),
    ]);
}

/// Makes the shell's keys win over a native web view, which otherwise sees every key first:
/// on Linux they never reach the page, and so it is here.
#[cfg(target_os = "macos")]
pub fn reserve_keys(view: &gpui::NativeView) {
    view.reserve_action::<EditAddress>();
    view.reserve_action::<ToggleSidebar>();
    view.reserve_action::<Reload>();
    view.reserve_action::<GoBack>();
    view.reserve_action::<GoForward>();
    view.reserve_action::<CloseTab>();
    view.reserve_action::<NextTab>();
    view.reserve_action::<PreviousTab>();
    view.reserve_action::<OpenCommandBar>();
    view.reserve_action::<Quit>();
    view.reserve_action::<ShowWorkspace1>();
    view.reserve_action::<ShowWorkspace2>();
    view.reserve_action::<ShowWorkspace3>();
    view.reserve_action::<ShowWorkspace4>();
    view.reserve_action::<ShowWorkspace5>();
    view.reserve_action::<ShowWorkspace6>();
    view.reserve_action::<ShowWorkspace7>();
    view.reserve_action::<ShowWorkspace8>();
    view.reserve_action::<ShowWorkspace9>();
}
