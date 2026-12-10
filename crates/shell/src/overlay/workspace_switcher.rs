//! The workspace switcher: one row for each workspace, "New workspace…" and "Edit workspaces…",
//! which turns the rows into name fields with a button that deletes the workspace. Sizes are
//! the generator's `workspace_popover`.
//!
//! The design draws no editing rows and the core has no action that recolours a workspace, so
//! an editing row is the row's dot, the name field of the tab group menu and the close icon.

use browser_core::commands;
use browser_core::model::{BrowserState, Workspace, WorkspaceId};
use browser_core::state::Action;
use gpui::{
    Anchor, AnyElement, App, AppContext, Div, Edges, Entity, FocusHandle, Focusable, Pixels,
    Stateful, Window, anchored, div, point, prelude::*, px,
};

use super::frame::{MARGIN, menu_item, name_field, pointable, popover, section_label};
use super::selection::stepped;
use super::{Key, Outcome, PointerSink, Scene, typed_name};
use crate::assets::Icon;
use crate::parts::{dot, hairline};
use crate::text_input::TextInput;
use crate::theme::{self, Theme};

const WIDTH: Pixels = px(232.);
const LEFT: Pixels = px(12.);
/// How far above the window's bottom edge the popover ends: above the sidebar's bottom bar.
const BOTTOM: Pixels = px(44.);
const PADDING: Pixels = px(6.);
const CORNER_RADIUS: Pixels = px(12.);
const LABEL_PADDING_X: Pixels = px(10.);
const LABEL_PADDING_Y: Pixels = px(6.);
const ROW_HEIGHT: Pixels = px(36.);
const ROW_PADDING_X: Pixels = px(10.);
const ROW_GAP: Pixels = px(10.);
const ROW_CORNER_RADIUS: Pixels = px(7.);
const DOT_SIZE: Pixels = px(10.);
const SHORTCUT_TEXT_SIZE: Pixels = px(12.);
const HAIRLINE_HEIGHT: Pixels = px(9.);
const NAME_FIELD_HEIGHT: Pixels = px(28.);
const DELETE_ICON_OPACITY: f32 = 0.7;
const HEADING: &str = "WORKSPACES";
const HEADING_WHILE_EDITING: &str = "EDIT WORKSPACES";
const NEW_WORKSPACE: &str = "New workspace…";
const EDIT_WORKSPACES: &str = "Edit workspaces…";
/// Shown in a name field that was emptied.
const NAME_PLACEHOLDER: &str = "Name";

pub struct WorkspaceSwitcher {
    /// The popover's own focus, for the keys while no name is edited.
    focus: FocusHandle,
    /// The row the keys and the pointer are on, counted from the top.
    selected: Option<usize>,
    /// A name field for each workspace, in the order of the rows.
    names: Vec<(WorkspaceId, Entity<TextInput>)>,
    is_editing: bool,
}

/// What the pointer can be on in the switcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A row, counted from the top.
    Row(usize),
    /// The button of an editing row that deletes its workspace.
    Delete(WorkspaceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Workspace(WorkspaceId),
    NewWorkspace,
    EditWorkspaces,
}

/// The rows from the top. While the names are edited there is nothing to choose but a name.
fn rows(state: &BrowserState, is_editing: bool) -> Vec<Row> {
    let workspaces = state
        .workspaces
        .iter()
        .map(|workspace| Row::Workspace(workspace.id));
    if is_editing {
        return workspaces.collect();
    }
    workspaces
        .chain([Row::NewWorkspace, Row::EditWorkspaces])
        .collect()
}

impl WorkspaceSwitcher {
    /// The switcher with the workspace on screen selected.
    pub fn new(state: &BrowserState, window: &Window, cx: &mut App) -> Self {
        let name_input = |workspace: &Workspace, cx: &mut App| {
            cx.new(|cx| {
                let mut input = TextInput::new(NAME_PLACEHOLDER, cx);
                input.set_text(&workspace.name, window, cx);
                input
            })
        };
        Self {
            focus: cx.focus_handle(),
            selected: active_row(state),
            names: state
                .workspaces
                .iter()
                .map(|workspace| (workspace.id, name_input(workspace, cx)))
                .collect(),
            is_editing: false,
        }
    }

    pub fn inputs(&self) -> impl Iterator<Item = &Entity<TextInput>> {
        self.names.iter().map(|(_, input)| input)
    }

    /// Gives the keyboard to the name field of the selected row while the names are edited,
    /// with the name selected so that typing replaces it, and to the popover otherwise.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let edited_name = self.selected.and_then(|row| self.names.get(row));
        let Some((_, input)) = edited_name.filter(|_| self.is_editing) else {
            window.focus(&self.focus, cx);
            return;
        };
        input.update(cx, |input, cx| input.select_all(window, cx));
        window.focus(&input.focus_handle(cx), cx);
    }

    pub fn on_key(
        &mut self,
        key: Key,
        state: &BrowserState,
        window: &mut Window,
        cx: &mut App,
    ) -> Outcome {
        match key {
            Key::Step(step) => {
                let row_count = rows(state, self.is_editing).len();
                self.selected = stepped(self.selected, row_count, step);
                self.focus(window, cx);
                Outcome::Redraw
            }
            Key::Enter => match self.selected {
                Some(row) => self.choose(row, state, window, cx),
                None => Outcome::Unchanged,
            },
        }
    }

    /// The pointer selects a row to choose, not a name that is being typed.
    pub fn on_pointer_over(&mut self, target: Target) -> Outcome {
        match target {
            Target::Row(row) if !self.is_editing && self.selected != Some(row) => {
                self.selected = Some(row);
                Outcome::Redraw
            }
            Target::Row(_) | Target::Delete(_) => Outcome::Unchanged,
        }
    }

    pub fn on_click(
        &mut self,
        target: Target,
        state: &BrowserState,
        window: &mut Window,
        cx: &mut App,
    ) -> Outcome {
        match target {
            Target::Row(row) => self.choose(row, state, window, cx),
            Target::Delete(workspace) => {
                self.names.retain(|(id, _)| *id != workspace);
                // The name field that had the keyboard may be the one that goes.
                self.selected = None;
                self.focus(window, cx);
                Outcome::RunAndStay(Action::DeleteWorkspace { workspace })
            }
        }
    }

    /// Enter in a name field renames its workspace. The fields stay, for the next name.
    pub fn on_name_submitted(&self, input: &Entity<TextInput>, cx: &App) -> Outcome {
        let renamed = self
            .names
            .iter()
            .find(|(_, candidate)| candidate.entity_id() == input.entity_id());
        let Some((workspace, _)) = renamed else {
            return Outcome::Unchanged;
        };
        match typed_name(input.read(cx).text()) {
            Some(name) => Outcome::RunAndStay(Action::RenameWorkspace {
                workspace: *workspace,
                name,
            }),
            None => Outcome::Unchanged,
        }
    }

    fn choose(
        &mut self,
        row: usize,
        state: &BrowserState,
        window: &mut Window,
        cx: &mut App,
    ) -> Outcome {
        match rows(state, self.is_editing).get(row) {
            Some(Row::Workspace(_)) if self.is_editing => {
                self.selected = Some(row);
                self.focus(window, cx);
                Outcome::Redraw
            }
            Some(Row::Workspace(workspace)) => Outcome::Run(Action::SwitchWorkspace {
                workspace: *workspace,
            }),
            Some(Row::NewWorkspace) => Outcome::Run(commands::new_workspace(state)),
            Some(Row::EditWorkspaces) => {
                self.is_editing = true;
                self.selected = active_row(state);
                self.focus(window, cx);
                Outcome::Redraw
            }
            None => Outcome::Unchanged,
        }
    }

    pub fn element(&self, layer: Div, scene: &Scene) -> Div {
        let Scene {
            state,
            theme,
            viewport,
            on_pointed,
            ..
        } = *scene;
        let heading = if self.is_editing {
            HEADING_WHILE_EDITING
        } else {
            HEADING
        };
        let workspace_rows = state.workspaces.iter().enumerate().map(|(row, workspace)| {
            if self.is_editing {
                self.editing_row(workspace, state, theme, on_pointed)
            } else {
                let is_on_screen = workspace.id == state.active_workspace;
                self.workspace_row(row, workspace, is_on_screen, theme, on_pointed)
                    .into_any_element()
            }
        });
        let popover = popover(PADDING, CORNER_RADIUS, viewport, theme)
            .id("workspace-switcher")
            .overflow_y_scroll()
            .w(WIDTH)
            .track_focus(&self.focus)
            .child(
                section_label(heading, theme)
                    .px(LABEL_PADDING_X)
                    .py(LABEL_PADDING_Y),
            )
            .children(workspace_rows)
            .when(!self.is_editing, |popover| {
                let first_item = state.workspaces.len();
                popover
                    .child(hairline(HAIRLINE_HEIGHT, theme))
                    .child(self.item(NEW_WORKSPACE, first_item, theme, on_pointed))
                    .child(self.item(EDIT_WORKSPACES, first_item + 1, theme, on_pointed))
            });
        let above_bottom_bar = point(LEFT, viewport.height - BOTTOM);
        layer.child(
            anchored()
                .anchor(Anchor::BottomLeft)
                .position(above_bottom_bar)
                .snap_to_window_with_margin(Edges::all(MARGIN))
                .child(popover),
        )
    }

    /// The workspace on screen is marked, more faintly than the row that is selected.
    fn workspace_row(
        &self,
        row: usize,
        workspace: &Workspace,
        is_on_screen: bool,
        theme: &Theme,
        on_pointed: &PointerSink,
    ) -> Stateful<Div> {
        let is_selected = self.selected == Some(row);
        let shortcut = commands::workspace_shortcut(row).map(|shortcut| {
            div()
                .flex_none()
                .text_size(SHORTCUT_TEXT_SIZE)
                .text_color(theme.text_faint)
                .child(shortcut)
        });
        let element = row_frame()
            .rounded(ROW_CORNER_RADIUS)
            .when(is_on_screen, |row| row.bg(theme.surface))
            .when(is_selected, |row| row.bg(theme.surface_active))
            .child(dot_slot(workspace))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(workspace.name.clone()),
            )
            .children(shortcut);
        let target = super::Target::Workspaces(Target::Row(row));
        pointable(
            element,
            ("workspace-row", workspace.id.0),
            target,
            on_pointed,
        )
    }

    fn editing_row(
        &self,
        workspace: &Workspace,
        state: &BrowserState,
        theme: &Theme,
        on_pointed: &PointerSink,
    ) -> AnyElement {
        // The core keeps the last workspace, so that one has no button.
        let can_delete = state.workspaces.len() > 1;
        let name = self.names.iter().find(|(id, _)| *id == workspace.id);
        row_frame()
            .child(dot_slot(workspace))
            .children(name.map(|(_, input)| name_field(input, NAME_FIELD_HEIGHT, theme)))
            .children(can_delete.then(|| delete_button(workspace.id, theme, on_pointed)))
            .into_any_element()
    }

    fn item(
        &self,
        text: &'static str,
        row: usize,
        theme: &Theme,
        on_pointed: &PointerSink,
    ) -> Stateful<Div> {
        let is_selected = self.selected == Some(row);
        let element = menu_item(text, None, theme.text, is_selected, theme);
        let target = super::Target::Workspaces(Target::Row(row));
        pointable(element, ("workspace-item", row), target, on_pointed)
    }
}

fn active_row(state: &BrowserState) -> Option<usize> {
    state
        .workspaces
        .iter()
        .position(|workspace| workspace.id == state.active_workspace)
}

fn row_frame() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(ROW_GAP)
        .h(ROW_HEIGHT)
        .px(ROW_PADDING_X)
}

/// The workspace's dot in the room the design gives a row's picture.
fn dot_slot(workspace: &Workspace) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(theme::ICON_SIZE)
        .child(dot(DOT_SIZE, theme::workspace_color(workspace.color)))
}

fn delete_button(workspace: WorkspaceId, theme: &Theme, on_pointed: &PointerSink) -> Stateful<Div> {
    let icon = Icon::Close
        .element(theme::ICON_SIZE, theme)
        .opacity(DELETE_ICON_OPACITY);
    let target = super::Target::Workspaces(Target::Delete(workspace));
    pointable(
        div().flex_none().child(icon),
        ("delete-workspace", workspace.0),
        target,
        on_pointed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_two_workspaces() -> BrowserState {
        let mut state = BrowserState::default();
        state.apply(commands::new_workspace(&state));
        state
    }

    #[test]
    fn the_rows_are_the_workspaces_then_new_and_edit() {
        let state = state_with_two_workspaces();
        let [first, second] = [state.workspaces[0].id, state.workspaces[1].id];

        assert_eq!(
            rows(&state, false),
            [
                Row::Workspace(first),
                Row::Workspace(second),
                Row::NewWorkspace,
                Row::EditWorkspaces
            ]
        );
    }

    #[test]
    fn while_the_names_are_edited_the_rows_are_the_workspaces_only() {
        let state = state_with_two_workspaces();

        assert_eq!(rows(&state, true).len(), 2);
    }

    #[test]
    fn the_selection_starts_on_the_workspace_on_screen() {
        let state = state_with_two_workspaces();

        assert_eq!(active_row(&state), Some(1));
    }
}
