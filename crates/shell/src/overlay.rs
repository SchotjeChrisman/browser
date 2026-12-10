//! What opens above the window: the workspace switcher, the command bar and the tab group menu.
//!
//! An overlay is plain state the window keeps while it is open, at most one at a time. It is
//! told what happens on it — a key, the pointer on one of its [`Target`]s, an event of one of
//! its text inputs — and answers with an [`Outcome`] for the window to carry out. It draws
//! itself on a [`layer`] that covers the window, so nothing under it gets the pointer, and it
//! holds the focus, so the page gets no keys.

mod command_bar;
mod frame;
mod group_menu;
mod selection;
mod workspace_switcher;

use std::rc::Rc;
use std::sync::Arc;

use browser_core::model::{BrowserState, GroupId};
use browser_core::state::Action;
use gpui::{App, Div, Entity, MouseDownEvent, Pixels, RenderImage, Size, Window, div, prelude::*};
use url::Url;

pub use command_bar::CommandBar;
pub use group_menu::GroupMenu;
pub use selection::Step;
pub use workspace_switcher::WorkspaceSwitcher;

use crate::keymap::OVERLAY_KEY_CONTEXT;
use crate::text_input::TextInput;
use crate::theme::Theme;

pub enum Overlay {
    WorkspaceSwitcher(WorkspaceSwitcher),
    CommandBar(CommandBar),
    GroupMenu(GroupMenu),
}

/// What the pointer can be on in an overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Workspaces(workspace_switcher::Target),
    /// A row of the command bar, counted from the top.
    Result(usize),
    GroupMenu(group_menu::Target),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointed {
    /// The pointer moved on the target.
    Over(Target),
    Clicked(Target),
}

/// Called with what the pointer does on an overlay.
pub type PointerSink = Rc<dyn Fn(&Pointed, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Up or down.
    Step(Step),
    Enter,
}

/// What the window does after something happened on the overlay.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    /// The overlay looks different now.
    Redraw,
    Close,
    /// Close, then hand the action to the core.
    Run(Action),
    /// Hand the action to the core and leave the overlay open.
    RunAndStay(Action),
    /// Close, then open the page in a new tab, in the group if one is named.
    OpenTab {
        url: Url,
        group: Option<GroupId>,
    },
    /// Put the command bar in this overlay's place, for a new tab in the group.
    OpenCommandBar {
        group: GroupId,
    },
}

/// Looks up the icon a page at an address goes by, if one is known.
pub type PageIcons<'a> = &'a dyn Fn(&Url) -> Option<Arc<RenderImage>>;

/// What an overlay is drawn with.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub state: &'a BrowserState,
    pub page_icons: PageIcons<'a>,
    pub theme: &'a Theme,
    /// The size of the window, which the overlay stays inside.
    pub viewport: Size<Pixels>,
    pub on_pointed: &'a PointerSink,
}

impl Overlay {
    /// The text inputs whose events [`Overlay::on_input_changed`] and
    /// [`Overlay::on_input_submitted`] are for.
    pub fn inputs(&self) -> Vec<&Entity<TextInput>> {
        match self {
            Overlay::WorkspaceSwitcher(switcher) => switcher.inputs().collect(),
            Overlay::CommandBar(bar) => vec![bar.input()],
            Overlay::GroupMenu(menu) => vec![menu.input()],
        }
    }

    /// Takes the keyboard, which an overlay does when it opens.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Overlay::WorkspaceSwitcher(switcher) => switcher.focus(window, cx),
            Overlay::CommandBar(bar) => bar.focus(window, cx),
            Overlay::GroupMenu(menu) => menu.focus(window, cx),
        }
    }

    pub fn on_key(
        &mut self,
        key: Key,
        state: &BrowserState,
        window: &mut Window,
        cx: &mut App,
    ) -> Outcome {
        match self {
            Overlay::WorkspaceSwitcher(switcher) => switcher.on_key(key, state, window, cx),
            Overlay::CommandBar(bar) => bar.on_key(key),
            Overlay::GroupMenu(menu) => menu.on_key(key, state, window, cx),
        }
    }

    pub fn on_pointed(
        &mut self,
        pointed: &Pointed,
        state: &BrowserState,
        window: &mut Window,
        cx: &mut App,
    ) -> Outcome {
        match (self, *pointed) {
            (Overlay::WorkspaceSwitcher(switcher), Pointed::Over(Target::Workspaces(target))) => {
                switcher.on_pointer_over(target)
            }
            (
                Overlay::WorkspaceSwitcher(switcher),
                Pointed::Clicked(Target::Workspaces(target)),
            ) => switcher.on_click(target, state, window, cx),
            (Overlay::CommandBar(bar), Pointed::Over(Target::Result(row))) => {
                bar.on_pointer_over(row)
            }
            (Overlay::CommandBar(bar), Pointed::Clicked(Target::Result(row))) => bar.on_click(row),
            (Overlay::GroupMenu(menu), Pointed::Over(Target::GroupMenu(target))) => {
                menu.on_pointer_over(target)
            }
            (Overlay::GroupMenu(menu), Pointed::Clicked(Target::GroupMenu(target))) => {
                menu.on_click(target, state)
            }
            // The pointer was on an overlay that another has replaced since it was drawn.
            _ => Outcome::Unchanged,
        }
    }

    /// The user changed the text of one of the overlay's inputs.
    pub fn on_input_changed(&mut self, state: &BrowserState, cx: &mut App) -> Outcome {
        match self {
            Overlay::CommandBar(bar) => bar.on_text_changed(state, cx),
            Overlay::WorkspaceSwitcher(_) | Overlay::GroupMenu(_) => Outcome::Unchanged,
        }
    }

    /// Enter was pressed in `input`.
    pub fn on_input_submitted(&mut self, input: &Entity<TextInput>, cx: &App) -> Outcome {
        match self {
            Overlay::WorkspaceSwitcher(switcher) => switcher.on_name_submitted(input, cx),
            Overlay::CommandBar(bar) => bar.on_key(Key::Enter),
            Overlay::GroupMenu(menu) => menu.on_name_submitted(cx),
        }
    }

    /// The overlay on `layer`.
    pub fn element(&self, layer: Div, scene: &Scene) -> Div {
        match self {
            Overlay::WorkspaceSwitcher(switcher) => switcher.element(layer, scene),
            Overlay::CommandBar(bar) => bar.element(layer, scene),
            Overlay::GroupMenu(menu) => menu.element(layer, scene),
        }
    }
}

/// What an overlay is drawn on: it covers the window, so that nothing under it hears the
/// pointer, and tells of a press that is not on the overlay itself, which closes the overlay
/// and does nothing else. The overlay's keys are bound in its key context.
pub fn layer(on_press_outside: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .key_context(OVERLAY_KEY_CONTEXT)
        .occlude()
        .on_any_mouse_down(on_press_outside)
}

/// The name a workspace or a group gets from what was typed: none when nothing but spaces was.
fn typed_name(text: &str) -> Option<String> {
    let name = text.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_nothing_but_spaces_is_no_name() {
        assert_eq!(
            typed_name("  Reading list "),
            Some("Reading list".to_owned())
        );
        assert_eq!(typed_name(""), None);
        assert_eq!(typed_name("   "), None);
    }
}
