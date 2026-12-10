//! The menu of a tab group: its name in a text input, the six colours, and what can be done
//! with the group. Sizes are the generator's `group_menu`.
//!
//! "Move group to workspace" opens a second popover beside its row with the other workspaces.
//! The design draws the row and its arrow only, so that popover is built from the same parts.

use std::cell::Cell;
use std::rc::Rc;

use browser_core::model::{BrowserState, Entry, GroupColor, GroupId, TabGroup, Workspace};
use browser_core::state::Action;
use gpui::{
    Anchor, App, AppContext, Bounds, Div, Edges, Entity, FocusHandle, Focusable, Pixels, Stateful,
    Window, anchored, div, point, prelude::*, px,
};

use super::frame::{MARGIN, ROW_GAP, menu_item, menu_row, name_field, pointable, popover};
use super::selection::{Step, stepped};
use super::{Key, Outcome, PointerSink, Scene, typed_name};
use crate::parts::{bounds_note, dot, hairline};
use crate::text_input::TextInput;
use crate::theme::{self, Theme};

const WIDTH: Pixels = px(248.);
const SUBMENU_WIDTH: Pixels = px(200.);
const PADDING: Pixels = px(6.);
const CORNER_RADIUS: Pixels = px(12.);
/// The design opens the menu over the right end of the group's header and its lower edge.
const OVERLAP_OF_HEADER_RIGHT: Pixels = px(12.);
const OVERLAP_OF_HEADER_BOTTOM: Pixels = px(5.);
const NAME_FIELD_HEIGHT: Pixels = px(34.);
const COLORS_PADDING: Pixels = px(8.);
const COLORS_GAP: Pixels = px(8.);
const SWATCH_SIZE: Pixels = px(26.);
const SWATCH_RING: Pixels = px(2.);
const SWATCH_DOT_SIZE: Pixels = px(16.);
const WORKSPACE_DOT_SIZE: Pixels = px(10.);
const HAIRLINE_HEIGHT: Pixels = px(9.);
const SUBMENU_ARROW: &str = "›";
/// Shown in the name field once it is emptied.
const NAME_PLACEHOLDER: &str = "Name";

pub struct GroupMenu {
    group: GroupId,
    /// Where the group's header is in the window: the menu opens beside it.
    header: Bounds<Pixels>,
    /// The menu's own focus, for the keys while the name is not edited.
    focus: FocusHandle,
    name: Entity<TextInput>,
    selected: Option<Row>,
    /// Where the row that opens the submenu was last drawn: the submenu opens beside it.
    submenu_row: Rc<Cell<Bounds<Pixels>>>,
}

/// What the pointer can be on in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Row(Row),
    Color(GroupColor),
}

/// A row to choose, counted from the top of its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Item(usize),
    /// A workspace of the submenu.
    Workspace(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    NewTab,
    MoveToWorkspace,
    Pin,
    Unpin,
    CopyLinks,
    Ungroup,
    Close,
}

impl Item {
    fn text(self) -> &'static str {
        match self {
            Item::NewTab => "New tab in group",
            Item::MoveToWorkspace => "Move group to workspace",
            Item::Pin => "Pin group",
            Item::Unpin => "Unpin group",
            Item::CopyLinks => "Copy all links",
            Item::Ungroup => "Ungroup",
            Item::Close => "Close group",
        }
    }
}

/// Where a group is: its workspace, and whether it is among the pinned entries there.
fn place_of(state: &BrowserState, group: GroupId) -> Option<(&Workspace, bool)> {
    let is_the_group = |candidate: &TabGroup| candidate.id == group;
    state.workspaces.iter().find_map(|workspace| {
        let is_among =
            |entries: &[Entry]| entries.iter().filter_map(Entry::group).any(is_the_group);
        if is_among(&workspace.pinned) {
            Some((workspace, true))
        } else if is_among(&workspace.tabs) {
            Some((workspace, false))
        } else {
            None
        }
    })
}

/// The workspaces the group can move to, in the order of the workspace list.
fn other_workspaces(state: &BrowserState, group: GroupId) -> Vec<&Workspace> {
    let Some((home, _)) = place_of(state, group) else {
        return Vec::new();
    };
    state
        .workspaces
        .iter()
        .filter(|workspace| workspace.id != home.id)
        .collect()
}

/// The menu's items from the top. Moving is left out while there is no other workspace.
fn items(state: &BrowserState, group: GroupId) -> Vec<Item> {
    let is_pinned = place_of(state, group).is_some_and(|(_, is_pinned)| is_pinned);
    let can_move = !other_workspaces(state, group).is_empty();
    let pin_or_unpin = if is_pinned { Item::Unpin } else { Item::Pin };
    let mut items = vec![Item::NewTab];
    items.extend(can_move.then_some(Item::MoveToWorkspace));
    items.extend([pin_or_unpin, Item::CopyLinks, Item::Ungroup, Item::Close]);
    items
}

impl GroupMenu {
    /// The menu of `group`, whose header is at `header` in the window. Nothing for a group
    /// that is gone.
    pub fn new(
        group: GroupId,
        header: Bounds<Pixels>,
        state: &BrowserState,
        window: &Window,
        cx: &mut App,
    ) -> Option<Self> {
        let name = state.group(group)?.name.clone();
        let name = cx.new(|cx| {
            let mut input = TextInput::new(NAME_PLACEHOLDER, cx);
            input.set_text(&name, window, cx);
            input
        });
        Some(Self {
            group,
            header,
            focus: cx.focus_handle(),
            name,
            selected: None,
            submenu_row: Rc::default(),
        })
    }

    pub fn input(&self) -> &Entity<TextInput> {
        &self.name
    }

    /// The menu opens with its name selected, so that typing renames the group.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.name.update(cx, |name, cx| name.select_all(window, cx));
        window.focus(&self.name.focus_handle(cx), cx);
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
                self.selected = self.stepped(step, state).map_or(self.selected, Some);
                // Enter is for the selected row from here on, not for the name.
                window.focus(&self.focus, cx);
                Outcome::Redraw
            }
            Key::Enter => match self.selected {
                Some(row) => self.choose(row, state),
                None => Outcome::Unchanged,
            },
        }
    }

    /// The keys stay in the list the selection is in: the submenu's workspaces or the items.
    fn stepped(&self, step: Step, state: &BrowserState) -> Option<Row> {
        match self.selected {
            Some(Row::Workspace(workspace)) => {
                let workspace_count = other_workspaces(state, self.group).len();
                stepped(Some(workspace), workspace_count, step).map(Row::Workspace)
            }
            Some(Row::Item(item)) => self.stepped_item(Some(item), step, state),
            None => self.stepped_item(None, step, state),
        }
    }

    fn stepped_item(&self, item: Option<usize>, step: Step, state: &BrowserState) -> Option<Row> {
        let item_count = items(state, self.group).len();
        stepped(item, item_count, step).map(Row::Item)
    }

    pub fn on_pointer_over(&mut self, target: Target) -> Outcome {
        match target {
            Target::Row(row) if self.selected != Some(row) => {
                self.selected = Some(row);
                Outcome::Redraw
            }
            Target::Row(_) | Target::Color(_) => Outcome::Unchanged,
        }
    }

    pub fn on_click(&mut self, target: Target, state: &BrowserState) -> Outcome {
        match target {
            Target::Row(row) => self.choose(row, state),
            // The menu stays, to try another colour.
            Target::Color(color) => Outcome::RunAndStay(Action::RecolorGroup {
                group: self.group,
                color,
            }),
        }
    }

    /// Enter in the name field renames the group.
    pub fn on_name_submitted(&self, cx: &App) -> Outcome {
        match typed_name(self.name.read(cx).text()) {
            Some(name) => Outcome::Run(Action::RenameGroup {
                group: self.group,
                name,
            }),
            None => Outcome::Unchanged,
        }
    }

    fn choose(&mut self, row: Row, state: &BrowserState) -> Outcome {
        let group = self.group;
        let item = match row {
            Row::Item(item) => items(state, group).get(item).copied(),
            Row::Workspace(workspace) => {
                let workspaces = other_workspaces(state, group);
                let Some(workspace) = workspaces.get(workspace) else {
                    return Outcome::Unchanged;
                };
                return Outcome::Run(Action::MoveGroupToWorkspace {
                    group,
                    workspace: workspace.id,
                });
            }
        };
        match item {
            Some(Item::NewTab) => Outcome::OpenCommandBar { group },
            Some(Item::MoveToWorkspace) => {
                self.selected = Some(Row::Workspace(0));
                Outcome::Redraw
            }
            Some(Item::Pin) => Outcome::Run(Action::PinGroup { group }),
            Some(Item::Unpin) => Outcome::Run(Action::UnpinGroup { group }),
            Some(Item::CopyLinks) => Outcome::Run(Action::CopyGroupLinks { group }),
            Some(Item::Ungroup) => Outcome::Run(Action::Ungroup { group }),
            Some(Item::Close) => Outcome::Run(Action::CloseGroup { group }),
            None => Outcome::Unchanged,
        }
    }

    /// The submenu is open while the selection is on the row that opens it or inside it.
    fn is_submenu_open(&self, items: &[Item]) -> bool {
        match self.selected {
            Some(Row::Item(item)) => items.get(item) == Some(&Item::MoveToWorkspace),
            Some(Row::Workspace(_)) => true,
            None => false,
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
        let Some(group) = state.group(self.group) else {
            return layer;
        };
        let items = items(state, self.group);
        let is_submenu_open = self.is_submenu_open(&items);
        let mut menu = popover(PADDING, CORNER_RADIUS, viewport, theme)
            .id("group-menu")
            .overflow_y_scroll()
            .w(WIDTH)
            .track_focus(&self.focus)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .child(name_field(&self.name, NAME_FIELD_HEIGHT, theme)),
            )
            .child(colors(group.color, theme, on_pointed))
            .child(hairline(HAIRLINE_HEIGHT, theme));
        for (index, item) in items.iter().enumerate() {
            let is_selected = self.selected == Some(Row::Item(index))
                || (*item == Item::MoveToWorkspace && is_submenu_open);
            if *item == Item::Ungroup {
                menu = menu.child(hairline(HAIRLINE_HEIGHT, theme));
            }
            menu = menu.child(self.item(index, *item, is_selected, theme, on_pointed));
        }
        let beside_header = point(
            self.header.right() - OVERLAP_OF_HEADER_RIGHT,
            self.header.bottom() - OVERLAP_OF_HEADER_BOTTOM,
        );
        let menu = anchored()
            .position(beside_header)
            .snap_to_window_with_margin(Edges::all(MARGIN))
            .child(menu);
        let submenu = is_submenu_open.then(|| self.submenu(scene));
        layer.child(menu).children(submenu)
    }

    fn item(
        &self,
        index: usize,
        item: Item,
        is_selected: bool,
        theme: &Theme,
        on_pointed: &PointerSink,
    ) -> Stateful<Div> {
        let color = match item {
            Item::Close => theme.danger,
            _ => theme.text,
        };
        let opens_submenu = item == Item::MoveToWorkspace;
        let hint = opens_submenu.then_some(SUBMENU_ARROW);
        let element = menu_item(item.text(), hint, color, is_selected, theme)
            .when(opens_submenu, |row| {
                row.relative().child(bounds_note(self.submenu_row.clone()))
            });
        let target = super::Target::GroupMenu(Target::Row(Row::Item(index)));
        pointable(element, ("group-menu-item", index), target, on_pointed)
    }

    /// The other workspaces, beside the row that opens them: right of it, or left where the
    /// window has no room at the right.
    fn submenu(&self, scene: &Scene) -> impl IntoElement + use<> {
        let Scene {
            state,
            theme,
            viewport,
            on_pointed,
            ..
        } = *scene;
        let workspaces = other_workspaces(state, self.group);
        let rows = workspaces
            .into_iter()
            .enumerate()
            .map(|(index, workspace)| {
                let is_selected = self.selected == Some(Row::Workspace(index));
                let element = menu_row(is_selected, theme)
                    .child(dot(
                        WORKSPACE_DOT_SIZE,
                        theme::workspace_color(workspace.color),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(workspace.name.clone()),
                    );
                let target = super::Target::GroupMenu(Target::Row(Row::Workspace(index)));
                pointable(element, ("group-menu-workspace", index), target, on_pointed)
            });
        let submenu = popover(PADDING, CORNER_RADIUS, viewport, theme)
            .id("group-menu-workspaces")
            .overflow_y_scroll()
            .w(SUBMENU_WIDTH)
            .children(rows);
        // Past the menu's edge, and up by the popover's padding, so that its first row stands
        // level with the row.
        anchored()
            .attach(self.submenu_row.get(), Anchor::TopRight)
            .offset(point(PADDING + ROW_GAP, -PADDING))
            .child(submenu)
    }
}

/// The six colours, the group's own ringed.
fn colors(current: GroupColor, theme: &Theme, on_pointed: &PointerSink) -> Div {
    let swatches = GroupColor::ALL
        .into_iter()
        .enumerate()
        .map(|(index, color)| {
            let ring_color = if color == current {
                theme.strong
            } else {
                gpui::transparent_black().into()
            };
            let swatch = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(SWATCH_SIZE)
                .rounded_full()
                .border(SWATCH_RING)
                .border_color(ring_color)
                .child(dot(SWATCH_DOT_SIZE, theme::group_color(color)));
            let target = super::Target::GroupMenu(Target::Color(color));
            pointable(swatch, ("group-color", index), target, on_pointed)
        });
    div()
        .flex()
        .flex_none()
        .gap(COLORS_GAP)
        .p(COLORS_PADDING)
        .children(swatches)
}

#[cfg(test)]
mod tests {
    use browser_core::commands;
    use url::Url;

    use super::*;

    /// A state with one group of one tab, and the group's id.
    fn state_with_a_group() -> (BrowserState, GroupId) {
        let mut state = BrowserState::default();
        state.apply(Action::OpenTab {
            url: Url::parse("https://example.org/").unwrap(),
            group: None,
        });
        let tab = state.active_tab().unwrap().id;
        state.apply(Action::CreateGroup {
            name: "Reading".to_owned(),
            color: GroupColor::Teal,
            tabs: vec![tab],
        });
        let group = state.active_workspace().groups().next().unwrap().id;
        (state, group)
    }

    #[test]
    fn with_one_workspace_there_is_nowhere_to_move_the_group() {
        let (state, group) = state_with_a_group();

        assert_eq!(
            items(&state, group),
            [
                Item::NewTab,
                Item::Pin,
                Item::CopyLinks,
                Item::Ungroup,
                Item::Close
            ]
        );
    }

    #[test]
    fn with_another_workspace_the_group_can_move_there() {
        let (mut state, group) = state_with_a_group();
        let home = state.active_workspace;
        state.apply(commands::new_workspace(&state));
        let other = state.active_workspace;

        assert_eq!(items(&state, group)[1], Item::MoveToWorkspace);
        let others = other_workspaces(&state, group);
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].id, other);
        assert_ne!(other, home);
    }

    #[test]
    fn a_pinned_group_is_offered_unpinning() {
        let (mut state, group) = state_with_a_group();
        state.apply(Action::PinGroup { group });

        assert!(items(&state, group).contains(&Item::Unpin));
        assert!(!items(&state, group).contains(&Item::Pin));
    }
}
