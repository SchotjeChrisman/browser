//! The reducer: [`BrowserState::apply`] takes an [`Action`], changes the state and returns the
//! [`Effect`]s the shell has to carry out. Nothing else changes the state.

use url::Url;

use crate::address;
use crate::history::History;
use crate::model::{
    BrowserState, Entry, GroupColor, GroupId, Tab, TabGroup, TabId, Workspace, WorkspaceColor,
    WorkspaceId,
};

/// Something the user or the web engine did. An action naming a tab, group or workspace that does
/// not exist changes nothing and yields no effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Sent once after the state is loaded, so the tab on screen gets its web view.
    Start,

    /// Opens a tab and shows it: at the end of the group, or at the top of the active workspace's
    /// ordinary entries.
    OpenTab {
        url: Url,
        group: Option<GroupId>,
    },
    CloseTab {
        tab: TabId,
    },
    /// Shows the tab, switching to its workspace and expanding its group where needed.
    ActivateTab {
        tab: TabId,
    },
    /// Moves the tab to the end of the pinned entries, out of any group.
    PinTab {
        tab: TabId,
    },
    /// Moves the tab to the top of the ordinary entries, out of any group.
    UnpinTab {
        tab: TabId,
    },

    /// Gathers the listed tabs of the active workspace into a new group where the first of them
    /// sits. They keep their sidebar order and leave any group they were in.
    CreateGroup {
        name: String,
        color: GroupColor,
        tabs: Vec<TabId>,
    },
    RenameGroup {
        group: GroupId,
        name: String,
    },
    RecolorGroup {
        group: GroupId,
        color: GroupColor,
    },
    ToggleGroupCollapsed {
        group: GroupId,
    },
    /// The group stays pinned or ordinary, and the active workspace stays where it is.
    MoveGroupToWorkspace {
        group: GroupId,
        workspace: WorkspaceId,
    },
    PinGroup {
        group: GroupId,
    },
    UnpinGroup {
        group: GroupId,
    },
    /// Copies the URLs of the group's tabs, one per line.
    CopyGroupLinks {
        group: GroupId,
    },
    /// Leaves the group's tabs where the group was.
    Ungroup {
        group: GroupId,
    },
    CloseGroup {
        group: GroupId,
    },

    SwitchWorkspace {
        workspace: WorkspaceId,
    },
    /// Adds an empty workspace and switches to it.
    CreateWorkspace {
        name: String,
        color: WorkspaceColor,
    },
    RenameWorkspace {
        workspace: WorkspaceId,
        name: String,
    },
    /// Closes the workspace's tabs with it. The last workspace cannot be deleted.
    DeleteWorkspace {
        workspace: WorkspaceId,
    },

    /// Loads the URL in the tab on screen, or in a new tab when none is.
    SubmitAddress {
        url: Url,
    },
    /// Applies to the tab on screen.
    Navigate(Navigation),
    /// The engine reports that a tab's page changed.
    PageChanged {
        tab: TabId,
        change: PageChange,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Back,
    Forward,
    Reload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageChange {
    Title(String),
    Url(Url),
    Loading(bool),
    History {
        can_go_back: bool,
        can_go_forward: bool,
    },
}

/// What a tab shows instead of a URL the engine may not be asked to load.
pub const BLANK_PAGE: &str = "about:blank";

/// What the shell must do after an action, in the order given. A URL to load always has one of
/// [`address::LOADABLE_SCHEMES`]: for a tab whose URL has another scheme it is [`BLANK_PAGE`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Create the tab's web view and load the URL in it.
    OpenView {
        tab: TabId,
        url: Url,
    },
    LoadUrl {
        tab: TabId,
        url: Url,
    },
    Navigate {
        tab: TabId,
        navigation: Navigation,
    },
    CloseView {
        tab: TabId,
    },
    /// Put this tab's web view on screen instead of the current one; `None` leaves the page area
    /// empty.
    ShowView {
        tab: Option<TabId>,
    },
    /// Put the text on the clipboard.
    CopyText(String),
    /// The saved part of the state changed.
    PersistSession,
}

impl BrowserState {
    /// Changes the state as the action asks and returns what the shell must do about it.
    ///
    /// # Panics
    /// If the active workspace does not exist, which [`BrowserState::validate`] rules out.
    pub fn apply(&mut self, action: Action) -> Vec<Effect> {
        let shown_before = self.active_workspace().active_tab;
        // ponytail: walks every tab on every action. Snapshot only the workspace an action touches
        // if this ever shows up in a profile.
        let visible_before: Vec<(WorkspaceId, Vec<TabId>)> = self
            .workspaces
            .iter()
            .map(|workspace| (workspace.id, visible_tab_ids(workspace)))
            .collect();

        let address_with_sign_in = address_with_sign_in(&action);
        let mut effects = Vec::new();
        let is_saved_state_changed = self.change(action, &mut effects);
        for workspace in &mut self.workspaces {
            let visible_before = visible_before
                .iter()
                .find(|(id, _)| *id == workspace.id)
                .map_or(&[][..], |(_, tabs)| tabs.as_slice());
            settle_active_tab(workspace, visible_before);
        }
        self.show_active_tab(shown_before, &mut effects);
        if let Some(address) = &address_with_sign_in {
            effects
                .iter_mut()
                .for_each(|effect| load_with_sign_in(effect, address));
        }
        // Every effect of every action passes here, so no action can get an unloadable URL
        // through, whether it was typed, restored from the session file or handed over by a page.
        effects.iter_mut().for_each(blank_unloadable_url);
        if is_saved_state_changed {
            effects.push(Effect::PersistSession);
        }
        effects
    }

    /// Drops the user name and password from every tab's URL and every visited URL, so that
    /// none survives from a session saved before the browser kept addresses without them.
    pub fn forget_sign_in(&mut self) {
        for tab in self.workspaces.iter_mut().flat_map(tabs_mut) {
            tab.url = address::without_sign_in(&tab.url);
        }
        self.history.forget_sign_in();
    }

    /// Carries out the action and returns whether the saved part of the state changed. Active
    /// tabs left pointing at a tab that is gone or hidden are settled by the caller.
    fn change(&mut self, action: Action, effects: &mut Vec<Effect>) -> bool {
        match action {
            Action::Start => false,
            Action::OpenTab { url, group: None } => self.open_tab(address::without_sign_in(&url)),
            Action::OpenTab {
                url,
                group: Some(group),
            } => self.open_tab_in_group(address::without_sign_in(&url), group),
            Action::CloseTab { tab } => self.close_tab(tab, effects),
            Action::ActivateTab { tab } => self.activate_tab(tab),
            Action::PinTab { tab } => self.set_tab_pinned(tab, true),
            Action::UnpinTab { tab } => self.set_tab_pinned(tab, false),
            Action::CreateGroup { name, color, tabs } => self.create_group(name, color, &tabs),
            Action::RenameGroup { group, name } => group_mut(&mut self.workspaces, group)
                .is_some_and(|group| replace(&mut group.name, name)),
            Action::RecolorGroup { group, color } => group_mut(&mut self.workspaces, group)
                .is_some_and(|group| replace(&mut group.color, color)),
            Action::ToggleGroupCollapsed { group } => group_mut(&mut self.workspaces, group)
                .is_some_and(|group| {
                    group.is_collapsed = !group.is_collapsed;
                    true
                }),
            Action::MoveGroupToWorkspace { group, workspace } => {
                self.move_group_to_workspace(group, workspace)
            }
            Action::PinGroup { group } => self.set_group_pinned(group, true),
            Action::UnpinGroup { group } => self.set_group_pinned(group, false),
            Action::CopyGroupLinks { group } => {
                effects.extend(self.group(group).map(copy_links));
                false
            }
            Action::Ungroup { group } => self.ungroup(group),
            Action::CloseGroup { group } => self.close_group(group, effects),
            Action::SwitchWorkspace { workspace } => {
                self.workspace(workspace).is_some()
                    && replace(&mut self.active_workspace, workspace)
            }
            Action::CreateWorkspace { name, color } => self.create_workspace(name, color),
            Action::RenameWorkspace { workspace, name } => self
                .workspaces
                .iter_mut()
                .find(|candidate| candidate.id == workspace)
                .is_some_and(|workspace| replace(&mut workspace.name, name)),
            Action::DeleteWorkspace { workspace } => self.delete_workspace(workspace, effects),
            Action::SubmitAddress { url } => {
                self.submit_address(address::without_sign_in(&url), effects)
            }
            Action::Navigate(navigation) => {
                effects.extend(self.active_tab().and_then(|tab| navigate(tab, navigation)));
                false
            }
            Action::PageChanged { tab, change } => tab_mut(&mut self.workspaces, tab)
                .is_some_and(|tab| change_page(tab, &mut self.history, change)),
        }
    }

    fn open_tab(&mut self, url: Url) -> bool {
        let tab = new_tab(&mut self.next_id, url);
        let workspace = self.active_workspace_mut();
        workspace.active_tab = Some(tab.id);
        place(workspace, Entry::Tab(tab), false);
        true
    }

    fn open_tab_in_group(&mut self, url: Url, group: GroupId) -> bool {
        let Some(group) = group_mut(&mut self.workspaces, group) else {
            return false;
        };
        let tab = new_tab(&mut self.next_id, url);
        let tab_id = tab.id;
        group.tabs.push(tab);
        self.activate_tab(tab_id);
        true
    }

    fn close_tab(&mut self, tab: TabId, effects: &mut Vec<Effect>) -> bool {
        let Some(workspace) = self.workspace_of_tab_mut(tab) else {
            return false;
        };
        let closed = extract_tabs_of_workspace(workspace, |candidate| candidate.id == tab);
        effects.extend(close_views(&closed));
        true
    }

    fn activate_tab(&mut self, tab: TabId) -> bool {
        let Some(workspace) = self
            .workspaces
            .iter_mut()
            .find(|workspace| has_tab(workspace, tab))
        else {
            return false;
        };
        let mut is_changed = replace(&mut workspace.active_tab, Some(tab));
        is_changed |= replace(&mut self.active_workspace, workspace.id);
        for group in groups_mut(workspace) {
            if group.tabs.iter().any(|candidate| candidate.id == tab) {
                is_changed |= replace(&mut group.is_collapsed, false);
            }
        }
        is_changed
    }

    fn set_tab_pinned(&mut self, tab: TabId, should_be_pinned: bool) -> bool {
        let Some(workspace) = self.workspace_of_tab_mut(tab) else {
            return false;
        };
        // Looking only in the other section leaves a tab that is already there untouched.
        let moved = extract_tabs(section_mut(workspace, !should_be_pinned), |candidate| {
            candidate.id == tab
        });
        let is_moved = !moved.is_empty();
        for tab in moved {
            place(workspace, Entry::Tab(tab), should_be_pinned);
        }
        is_moved
    }

    fn create_group(&mut self, name: String, color: GroupColor, tabs: &[TabId]) -> bool {
        let is_listed = |tab: &Tab| tabs.contains(&tab.id);
        let has_listed_tab = |entry: &Entry| entry.tabs().iter().any(is_listed);
        let workspace = self.active_workspace();
        // Entries above the first listed tab stay, so this position survives taking the tabs out.
        let (is_pinned, entry) = match workspace.pinned.iter().position(has_listed_tab) {
            Some(entry) => (true, entry),
            None => match workspace.tabs.iter().position(has_listed_tab) {
                Some(entry) => (false, entry),
                None => return false,
            },
        };
        let group = TabGroup {
            id: GroupId(take_id(&mut self.next_id)),
            name,
            color,
            is_collapsed: false,
            tabs: extract_tabs_of_workspace(self.active_workspace_mut(), is_listed),
        };
        section_mut(self.active_workspace_mut(), is_pinned).insert(entry, Entry::Group(group));
        true
    }

    fn move_group_to_workspace(&mut self, group: GroupId, workspace: WorkspaceId) -> bool {
        let (Some(position), Some(target)) = (
            self.group_position(group),
            self.workspaces
                .iter()
                .position(|candidate| candidate.id == workspace),
        ) else {
            return false;
        };
        if target == position.workspace {
            return false;
        }
        let entry = self.remove_entry(position);
        place(&mut self.workspaces[target], entry, position.is_pinned);
        true
    }

    fn set_group_pinned(&mut self, group: GroupId, should_be_pinned: bool) -> bool {
        let Some(position) = self.group_position(group) else {
            return false;
        };
        if position.is_pinned == should_be_pinned {
            return false;
        }
        let entry = self.remove_entry(position);
        place(
            &mut self.workspaces[position.workspace],
            entry,
            should_be_pinned,
        );
        true
    }

    fn ungroup(&mut self, group: GroupId) -> bool {
        let Some(position) = self.group_position(group) else {
            return false;
        };
        let tabs = into_tabs(self.remove_entry(position));
        section_mut(&mut self.workspaces[position.workspace], position.is_pinned).splice(
            position.entry..position.entry,
            tabs.into_iter().map(Entry::Tab),
        );
        true
    }

    fn close_group(&mut self, group: GroupId, effects: &mut Vec<Effect>) -> bool {
        let Some(position) = self.group_position(group) else {
            return false;
        };
        let closed = self.remove_entry(position);
        effects.extend(close_views(closed.tabs()));
        true
    }

    fn create_workspace(&mut self, name: String, color: WorkspaceColor) -> bool {
        let workspace = Workspace {
            id: WorkspaceId(take_id(&mut self.next_id)),
            name,
            color,
            active_tab: None,
            pinned: Vec::new(),
            tabs: Vec::new(),
        };
        self.active_workspace = workspace.id;
        self.workspaces.push(workspace);
        true
    }

    fn delete_workspace(&mut self, workspace: WorkspaceId, effects: &mut Vec<Effect>) -> bool {
        if self.workspaces.len() == 1 {
            return false;
        }
        let Some(position) = self
            .workspaces
            .iter()
            .position(|candidate| candidate.id == workspace)
        else {
            return false;
        };
        let deleted = self.workspaces.remove(position);
        for entry in deleted.entries() {
            effects.extend(close_views(entry.tabs()));
        }
        if self.active_workspace == deleted.id {
            let neighbour = position.min(self.workspaces.len() - 1);
            self.active_workspace = self.workspaces[neighbour].id;
        }
        true
    }

    fn submit_address(&mut self, url: Url, effects: &mut Vec<Effect>) -> bool {
        let active_tab = self.active_workspace().active_tab;
        let Some(tab) = active_tab.and_then(|tab| tab_mut(&mut self.workspaces, tab)) else {
            return self.open_tab(url);
        };
        // A tab without a view gets one from `show_active_tab`, which loads the new URL.
        if tab.has_view {
            effects.push(Effect::LoadUrl {
                tab: tab.id,
                url: url.clone(),
            });
        }
        replace(&mut tab.url, url)
    }

    /// Opens the view of the tab on screen if it has none, and tells the shell when another tab
    /// came on screen.
    fn show_active_tab(&mut self, shown_before: Option<TabId>, effects: &mut Vec<Effect>) {
        let shown = self.active_workspace().active_tab;
        let mut is_view_new = false;
        if let Some(tab) = shown.and_then(|tab| tab_mut(&mut self.workspaces, tab))
            && !tab.has_view
        {
            tab.has_view = true;
            is_view_new = true;
            effects.push(Effect::OpenView {
                tab: tab.id,
                url: tab.url.clone(),
            });
        }
        if is_view_new || shown != shown_before {
            effects.push(Effect::ShowView { tab: shown });
        }
    }

    fn active_workspace_mut(&mut self) -> &mut Workspace {
        let active_workspace = self.active_workspace;
        self.workspaces
            .iter_mut()
            .find(|workspace| workspace.id == active_workspace)
            .expect("the active workspace exists")
    }

    fn workspace_of_tab_mut(&mut self, tab: TabId) -> Option<&mut Workspace> {
        self.workspaces
            .iter_mut()
            .find(|workspace| has_tab(workspace, tab))
    }

    fn group_position(&self, id: GroupId) -> Option<EntryPosition> {
        let is_the_group = |entry: &Entry| entry.group().is_some_and(|group| group.id == id);
        self.workspaces
            .iter()
            .enumerate()
            .find_map(|(workspace, candidate)| {
                [true, false].into_iter().find_map(|is_pinned| {
                    let entry = section(candidate, is_pinned)
                        .iter()
                        .position(is_the_group)?;
                    Some(EntryPosition {
                        workspace,
                        is_pinned,
                        entry,
                    })
                })
            })
    }

    fn remove_entry(&mut self, position: EntryPosition) -> Entry {
        section_mut(&mut self.workspaces[position.workspace], position.is_pinned)
            .remove(position.entry)
    }
}

/// Where an entry sits: indexes into the workspaces and into the pinned or ordinary entries.
#[derive(Clone, Copy)]
struct EntryPosition {
    workspace: usize,
    is_pinned: bool,
    entry: usize,
}

/// Stores the value and returns whether it differs from the one it replaces.
fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let is_different = *slot != value;
    *slot = value;
    is_different
}

fn take_id(next_id: &mut u64) -> u64 {
    let id = *next_id;
    *next_id += 1;
    id
}

fn new_tab(next_id: &mut u64, url: Url) -> Tab {
    Tab {
        id: TabId(take_id(next_id)),
        url,
        title: String::new(),
        is_loading: false,
        can_go_back: false,
        can_go_forward: false,
        has_view: false,
    }
}

fn section(workspace: &Workspace, is_pinned: bool) -> &[Entry] {
    if is_pinned {
        &workspace.pinned
    } else {
        &workspace.tabs
    }
}

fn section_mut(workspace: &mut Workspace, is_pinned: bool) -> &mut Vec<Entry> {
    if is_pinned {
        &mut workspace.pinned
    } else {
        &mut workspace.tabs
    }
}

/// Adds an entry where new ones go: at the end of the pinned entries, or at the top of the
/// ordinary ones, right under the sidebar's New Tab row.
fn place(workspace: &mut Workspace, entry: Entry, is_pinned: bool) {
    if is_pinned {
        workspace.pinned.push(entry);
    } else {
        workspace.tabs.insert(0, entry);
    }
}

fn has_tab(workspace: &Workspace, tab: TabId) -> bool {
    workspace.all_tabs().any(|candidate| candidate.id == tab)
}

fn tabs_mut(workspace: &mut Workspace) -> impl Iterator<Item = &mut Tab> {
    workspace
        .pinned
        .iter_mut()
        .chain(&mut workspace.tabs)
        .flat_map(|entry| match entry {
            Entry::Tab(tab) => std::slice::from_mut(tab),
            Entry::Group(group) => group.tabs.as_mut_slice(),
        })
}

fn groups_mut(workspace: &mut Workspace) -> impl Iterator<Item = &mut TabGroup> {
    workspace
        .pinned
        .iter_mut()
        .chain(&mut workspace.tabs)
        .filter_map(|entry| match entry {
            Entry::Tab(_) => None,
            Entry::Group(group) => Some(group),
        })
}

fn tab_mut(workspaces: &mut [Workspace], id: TabId) -> Option<&mut Tab> {
    workspaces
        .iter_mut()
        .flat_map(tabs_mut)
        .find(|tab| tab.id == id)
}

fn group_mut(workspaces: &mut [Workspace], id: GroupId) -> Option<&mut TabGroup> {
    workspaces
        .iter_mut()
        .flat_map(groups_mut)
        .find(|group| group.id == id)
}

fn into_tabs(entry: Entry) -> Vec<Tab> {
    match entry {
        Entry::Tab(tab) => vec![tab],
        Entry::Group(group) => group.tabs,
    }
}

fn visible_tab_ids(workspace: &Workspace) -> Vec<TabId> {
    workspace.visible_tabs().map(|tab| tab.id).collect()
}

/// Takes the wanted tabs out of the entries, in order, dropping any group that ends up empty.
fn extract_tabs(entries: &mut Vec<Entry>, is_wanted: impl Fn(&Tab) -> bool) -> Vec<Tab> {
    let mut extracted = Vec::new();
    let mut kept = Vec::with_capacity(entries.len());
    for entry in entries.drain(..) {
        match entry {
            Entry::Tab(tab) if is_wanted(&tab) => extracted.push(tab),
            Entry::Tab(tab) => kept.push(Entry::Tab(tab)),
            Entry::Group(mut group) => {
                let (wanted, rest): (Vec<Tab>, Vec<Tab>) =
                    group.tabs.into_iter().partition(&is_wanted);
                extracted.extend(wanted);
                group.tabs = rest;
                if !group.tabs.is_empty() {
                    kept.push(Entry::Group(group));
                }
            }
        }
    }
    *entries = kept;
    extracted
}

fn extract_tabs_of_workspace(
    workspace: &mut Workspace,
    is_wanted: impl Fn(&Tab) -> bool,
) -> Vec<Tab> {
    let mut extracted = extract_tabs(&mut workspace.pinned, &is_wanted);
    extracted.extend(extract_tabs(&mut workspace.tabs, &is_wanted));
    extracted
}

/// Keeps the active tab among the visible ones. When it was closed, moved away or hidden by a
/// collapsed group, the nearest tab that is still visible takes over: the next one down the
/// sidebar as it was, else the nearest one above.
fn settle_active_tab(workspace: &mut Workspace, visible_before: &[TabId]) {
    let visible = visible_tab_ids(workspace);
    let is_visible = |tab: &TabId| visible.contains(tab);
    if workspace.active_tab.as_ref().is_some_and(is_visible) {
        return;
    }
    let (above, below) = workspace
        .active_tab
        .and_then(|active_tab| visible_before.iter().position(|tab| *tab == active_tab))
        .map_or((&[][..], &[][..]), |position| {
            (&visible_before[..position], &visible_before[position + 1..])
        });
    workspace.active_tab = below
        .iter()
        .chain(above.iter().rev())
        .chain(&visible)
        .copied()
        .find(is_visible);
}

/// The address an action asks to load, when it names a user or a password. The state keeps such
/// an address without them, so that they never reach the session file.
fn address_with_sign_in(action: &Action) -> Option<Url> {
    match action {
        Action::OpenTab { url, .. } | Action::SubmitAddress { url }
            if *url != address::without_sign_in(url) =>
        {
            Some(url.clone())
        }
        _ => None,
    }
}

/// Gives the engine the sign-in part for the one load the action asked for.
fn load_with_sign_in(effect: &mut Effect, address: &Url) {
    if let Effect::OpenView { url, .. } | Effect::LoadUrl { url, .. } = effect
        && *url == address::without_sign_in(address)
    {
        *url = address.clone();
    }
}

/// Leaves the tab's own URL as it is: only what the engine is asked to load changes.
fn blank_unloadable_url(effect: &mut Effect) {
    if let Effect::OpenView { url, .. } | Effect::LoadUrl { url, .. } = effect
        && !address::is_loadable(url)
    {
        *url = Url::parse(BLANK_PAGE).expect("the blank page's address is a URL");
    }
}

fn close_views(closed: &[Tab]) -> impl Iterator<Item = Effect> {
    closed
        .iter()
        .filter(|tab| tab.has_view)
        .map(|tab| Effect::CloseView { tab: tab.id })
}

fn copy_links(group: &TabGroup) -> Effect {
    let links: Vec<&str> = group.tabs.iter().map(|tab| tab.url.as_str()).collect();
    Effect::CopyText(links.join("\n"))
}

fn navigate(tab: &Tab, navigation: Navigation) -> Option<Effect> {
    let is_possible = match navigation {
        Navigation::Back => tab.can_go_back,
        Navigation::Forward => tab.can_go_forward,
        Navigation::Reload => true,
    };
    (tab.has_view && is_possible).then_some(Effect::Navigate {
        tab: tab.id,
        navigation,
    })
}

/// Returns whether the saved part of the tab or the history changed.
fn change_page(tab: &mut Tab, history: &mut History, change: PageChange) -> bool {
    match change {
        PageChange::Title(title) => {
            let is_history_changed = history.set_title(&tab.url, &title);
            replace(&mut tab.title, title) || is_history_changed
        }
        PageChange::Url(url) => {
            let url = address::without_sign_in(&url);
            let is_history_changed = history.record_visit(&url);
            replace(&mut tab.url, url) || is_history_changed
        }
        PageChange::Loading(is_loading) => {
            tab.is_loading = is_loading;
            false
        }
        PageChange::History {
            can_go_back,
            can_go_forward,
        } => {
            tab.can_go_back = can_go_back;
            tab.can_go_forward = can_go_forward;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::mem::discriminant;

    use super::*;

    const PERSIST: Effect = Effect::PersistSession;
    const HOME: WorkspaceId = WorkspaceId(0);

    fn page(name: &str) -> Url {
        Url::parse(&format!("https://{name}.test/")).unwrap()
    }

    /// A first-start state with `count` tabs opened one after the other. Tab `n` has id `n` and
    /// shows `page("t<n>")`; the last one opened is on top and active.
    fn state_with_tabs(count: u64) -> BrowserState {
        let mut state = BrowserState::default();
        for number in 1..=count {
            state.apply(Action::OpenTab {
                url: page(&format!("t{number}")),
                group: None,
            });
        }
        state
    }

    /// Groups the tabs under `name` and returns the new group's id.
    fn group(state: &mut BrowserState, name: &str, tabs: &[u64]) -> GroupId {
        state.apply(Action::CreateGroup {
            name: name.to_owned(),
            color: GroupColor::Teal,
            tabs: tabs.iter().copied().map(TabId).collect(),
        });
        let created = state
            .active_workspace()
            .groups()
            .find(|group| group.name == name);
        created.unwrap().id
    }

    fn create_workspace(state: &mut BrowserState, name: &str) -> WorkspaceId {
        state.apply(Action::CreateWorkspace {
            name: name.to_owned(),
            color: WorkspaceColor::Teal,
        });
        state.active_workspace
    }

    /// The state as the next start reads it: tabs have no views and no page flags.
    fn restored(state: &BrowserState) -> BrowserState {
        serde_json::from_str(&saved(state)).unwrap()
    }

    fn saved(state: &BrowserState) -> String {
        serde_json::to_string(state).unwrap()
    }

    /// The active workspace's sidebar on one line: pinned entries, a bar, ordinary entries. Tabs
    /// are their ids with `*` on the active one; a group is `[name: tabs]`, `-name` if collapsed.
    fn sidebar(state: &BrowserState) -> String {
        let workspace = state.active_workspace();
        let tab = |tab: &Tab| {
            let mark = if workspace.active_tab == Some(tab.id) {
                "*"
            } else {
                ""
            };
            format!("{}{mark}", tab.id.0)
        };
        let entry = |entry: &Entry| match entry {
            Entry::Tab(loose) => tab(loose),
            Entry::Group(group) => {
                let fold = if group.is_collapsed { "-" } else { "" };
                let tabs: Vec<String> = group.tabs.iter().map(tab).collect();
                format!("[{fold}{}: {}]", group.name, tabs.join(" "))
            }
        };
        let section = |entries: &[Entry]| entries.iter().map(entry).collect::<Vec<_>>().join(" ");
        format!(
            "{} | {}",
            section(&workspace.pinned),
            section(&workspace.tabs)
        )
    }

    fn show(tab: u64) -> Effect {
        Effect::ShowView {
            tab: Some(TabId(tab)),
        }
    }

    fn close_view(tab: u64) -> Effect {
        Effect::CloseView { tab: TabId(tab) }
    }

    fn open_view(tab: u64, url: Url) -> Effect {
        Effect::OpenView {
            tab: TabId(tab),
            url,
        }
    }

    /// Asserts that the action is refused: no effects and no change.
    fn assert_ignored(state: &mut BrowserState, action: Action) {
        let before = state.clone();
        assert_eq!(state.apply(action.clone()), [], "{action:?}");
        assert_eq!(*state, before, "{action:?}");
    }

    #[test]
    fn start_opens_the_view_of_the_restored_active_tab_only() {
        let mut state = restored(&state_with_tabs(2));

        assert_eq!(
            state.apply(Action::Start),
            [open_view(2, page("t2")), show(2)]
        );
        assert!(!state.tab(TabId(1)).unwrap().has_view);
        assert_eq!(state.apply(Action::Start), []);
        assert_eq!(BrowserState::default().apply(Action::Start), []);
    }

    #[test]
    fn open_tab_shows_the_new_tab_on_top() {
        let mut state = BrowserState::default();

        let effects = state.apply(Action::OpenTab {
            url: page("a"),
            group: None,
        });
        assert_eq!(effects, [open_view(1, page("a")), show(1), PERSIST]);
        state.apply(Action::OpenTab {
            url: page("b"),
            group: None,
        });
        assert_eq!(sidebar(&state), " | 2* 1");
    }

    #[test]
    fn open_tab_in_group_appends_and_expands() {
        let mut state = state_with_tabs(2);
        let reading = group(&mut state, "G", &[1]);
        state.apply(Action::ToggleGroupCollapsed { group: reading });
        assert_eq!(sidebar(&state), " | 2* [-G: 1]");

        let effects = state.apply(Action::OpenTab {
            url: page("a"),
            group: Some(reading),
        });
        assert_eq!(effects, [open_view(4, page("a")), show(4), PERSIST]);
        assert_eq!(sidebar(&state), " | 2 [G: 1 4*]");
        assert_ignored(
            &mut state,
            Action::OpenTab {
                url: page("a"),
                group: Some(GroupId(99)),
            },
        );
    }

    #[test]
    fn open_tab_in_group_of_another_workspace_switches_to_it() {
        let mut state = state_with_tabs(1);
        let reading = group(&mut state, "G", &[1]);
        create_workspace(&mut state, "Work");

        state.apply(Action::OpenTab {
            url: page("a"),
            group: Some(reading),
        });
        assert_eq!(state.active_workspace, HOME);
        assert_eq!(sidebar(&state), " | [G: 1 4*]");
    }

    #[test]
    fn closing_the_active_tab_activates_a_neighbour() {
        let mut state = state_with_tabs(3);
        state.apply(Action::ActivateTab { tab: TabId(2) });
        assert_eq!(sidebar(&state), " | 3 2* 1");

        let effects = state.apply(Action::CloseTab { tab: TabId(2) });
        assert_eq!(effects, [close_view(2), show(1), PERSIST]);
        assert_eq!(sidebar(&state), " | 3 1*");

        state.apply(Action::CloseTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), " | 3*");

        let effects = state.apply(Action::CloseTab { tab: TabId(3) });
        assert_eq!(
            effects,
            [close_view(3), Effect::ShowView { tab: None }, PERSIST]
        );
        assert_eq!(sidebar(&state), " | ");
    }

    #[test]
    fn closing_a_background_tab_keeps_the_active_one() {
        let mut state = state_with_tabs(2);

        assert_eq!(
            state.apply(Action::CloseTab { tab: TabId(1) }),
            [close_view(1), PERSIST]
        );
        assert_eq!(sidebar(&state), " | 2*");
        assert_ignored(&mut state, Action::CloseTab { tab: TabId(1) });
    }

    #[test]
    fn closing_a_tab_that_never_had_a_view_closes_none() {
        let mut state = restored(&state_with_tabs(2));
        state.apply(Action::Start);

        assert_eq!(state.apply(Action::CloseTab { tab: TabId(1) }), [PERSIST]);
    }

    #[test]
    fn closing_the_last_tab_of_a_group_removes_the_group() {
        let mut state = state_with_tabs(2);
        group(&mut state, "G", &[1]);

        state.apply(Action::CloseTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), " | 2*");
    }

    #[test]
    fn activate_tab_shows_it() {
        let mut state = state_with_tabs(2);

        assert_eq!(
            state.apply(Action::ActivateTab { tab: TabId(1) }),
            [show(1), PERSIST]
        );
        assert_eq!(sidebar(&state), " | 2 1*");
        assert_ignored(&mut state, Action::ActivateTab { tab: TabId(1) });
        assert_ignored(&mut state, Action::ActivateTab { tab: TabId(99) });
    }

    #[test]
    fn activate_tab_opens_the_view_of_a_restored_tab() {
        let mut state = restored(&state_with_tabs(2));
        state.apply(Action::Start);

        let effects = state.apply(Action::ActivateTab { tab: TabId(1) });
        assert_eq!(effects, [open_view(1, page("t1")), show(1), PERSIST]);
    }

    #[test]
    fn activate_tab_switches_workspace_and_expands_its_group() {
        let mut state = state_with_tabs(2);
        let reading = group(&mut state, "G", &[1]);
        state.apply(Action::ToggleGroupCollapsed { group: reading });
        create_workspace(&mut state, "Work");

        assert_eq!(
            state.apply(Action::ActivateTab { tab: TabId(1) }),
            [show(1), PERSIST]
        );
        assert_eq!(state.active_workspace, HOME);
        assert_eq!(sidebar(&state), " | 2 [G: 1*]");
    }

    #[test]
    fn pin_and_unpin_move_a_tab_between_the_sections() {
        let mut state = state_with_tabs(3);

        assert_eq!(state.apply(Action::PinTab { tab: TabId(2) }), [PERSIST]);
        state.apply(Action::PinTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), "2 1 | 3*");
        assert_ignored(&mut state, Action::PinTab { tab: TabId(1) });

        assert_eq!(state.apply(Action::UnpinTab { tab: TabId(2) }), [PERSIST]);
        assert_eq!(sidebar(&state), "1 | 2 3*");
        assert_ignored(&mut state, Action::UnpinTab { tab: TabId(2) });
        assert_ignored(&mut state, Action::PinTab { tab: TabId(99) });
    }

    #[test]
    fn pinning_a_grouped_tab_takes_it_out_of_the_group() {
        let mut state = state_with_tabs(2);
        group(&mut state, "G", &[1, 2]);
        assert_eq!(sidebar(&state), " | [G: 2* 1]");

        state.apply(Action::PinTab { tab: TabId(2) });
        assert_eq!(sidebar(&state), "2* | [G: 1]");
        state.apply(Action::PinTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), "2* 1 | ");
    }

    #[test]
    fn create_group_gathers_tabs_where_the_first_one_sits() {
        let mut state = state_with_tabs(4);
        state.apply(Action::PinTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), "1 | 4* 3 2");

        let effects = state.apply(Action::CreateGroup {
            name: "G".to_owned(),
            color: GroupColor::Rose,
            tabs: vec![TabId(2), TabId(4), TabId(99)],
        });
        assert_eq!(effects, [PERSIST]);
        assert_eq!(sidebar(&state), "1 | [G: 4* 2] 3");
        assert_eq!(
            state.active_workspace().groups().next().unwrap().color,
            GroupColor::Rose
        );

        group(&mut state, "H", &[3, 1]);
        assert_eq!(sidebar(&state), "[H: 1 3] | [G: 4* 2]");

        group(&mut state, "J", &[2]);
        assert_eq!(sidebar(&state), "[H: 1 3] | [J: 2] [G: 4*]");
    }

    #[test]
    fn create_group_needs_a_tab_of_the_active_workspace() {
        let mut state = state_with_tabs(1);
        create_workspace(&mut state, "Work");
        let create = |tabs| Action::CreateGroup {
            name: "G".to_owned(),
            color: GroupColor::Teal,
            tabs,
        };

        assert_ignored(&mut state, create(vec![]));
        assert_ignored(&mut state, create(vec![TabId(1)]));
        assert_ignored(&mut state, create(vec![TabId(99)]));
    }

    #[test]
    fn rename_and_recolor_group() {
        let mut state = state_with_tabs(1);
        let id = group(&mut state, "G", &[1]);
        let rename = Action::RenameGroup {
            group: id,
            name: "Reading".to_owned(),
        };
        let recolor = Action::RecolorGroup {
            group: id,
            color: GroupColor::Amber,
        };

        assert_eq!(state.apply(rename.clone()), [PERSIST]);
        assert_eq!(state.apply(recolor.clone()), [PERSIST]);
        let renamed = state.group(id).unwrap();
        assert_eq!(
            (renamed.name.as_str(), renamed.color),
            ("Reading", GroupColor::Amber)
        );
        assert_ignored(&mut state, rename);
        assert_ignored(&mut state, recolor);
        assert_ignored(
            &mut state,
            Action::RenameGroup {
                group: GroupId(99),
                name: "X".to_owned(),
            },
        );
        assert_ignored(
            &mut state,
            Action::RecolorGroup {
                group: GroupId(99),
                color: GroupColor::Blue,
            },
        );
    }

    #[test]
    fn collapsing_the_active_tabs_group_activates_a_tab_outside() {
        let mut state = state_with_tabs(3);
        let id = group(&mut state, "G", &[3, 2]);
        assert_eq!(sidebar(&state), " | [G: 3* 2] 1");

        let effects = state.apply(Action::ToggleGroupCollapsed { group: id });
        assert_eq!(effects, [show(1), PERSIST]);
        assert_eq!(sidebar(&state), " | [-G: 3 2] 1*");

        assert_eq!(
            state.apply(Action::ToggleGroupCollapsed { group: id }),
            [PERSIST]
        );
        assert_eq!(sidebar(&state), " | [G: 3 2] 1*");
        assert_ignored(
            &mut state,
            Action::ToggleGroupCollapsed { group: GroupId(99) },
        );
    }

    #[test]
    fn collapsing_picks_the_tab_above_when_none_is_below() {
        let mut state = state_with_tabs(2);
        let id = group(&mut state, "G", &[1]);
        state.apply(Action::ActivateTab { tab: TabId(1) });

        state.apply(Action::ToggleGroupCollapsed { group: id });
        assert_eq!(sidebar(&state), " | 2* [-G: 1]");
    }

    #[test]
    fn collapsing_the_only_tabs_shows_none_until_expanded() {
        let mut state = state_with_tabs(2);
        let id = group(&mut state, "G", &[1, 2]);

        let effects = state.apply(Action::ToggleGroupCollapsed { group: id });
        assert_eq!(effects, [Effect::ShowView { tab: None }, PERSIST]);
        assert_eq!(sidebar(&state), " | [-G: 2 1]");

        assert_eq!(
            state.apply(Action::ToggleGroupCollapsed { group: id }),
            [show(2), PERSIST]
        );
        assert_eq!(sidebar(&state), " | [G: 2* 1]");
    }

    #[test]
    fn move_group_to_workspace_keeps_views_and_section() {
        let mut state = state_with_tabs(3);
        let id = group(&mut state, "G", &[3, 2]);
        let work = create_workspace(&mut state, "Work");
        state.apply(Action::SwitchWorkspace { workspace: HOME });
        assert_eq!(sidebar(&state), " | [G: 3* 2] 1");

        let effects = state.apply(Action::MoveGroupToWorkspace {
            group: id,
            workspace: work,
        });
        assert_eq!(effects, [show(1), PERSIST]);
        assert_eq!(sidebar(&state), " | 1*");
        assert_ignored(
            &mut state,
            Action::MoveGroupToWorkspace {
                group: id,
                workspace: work,
            },
        );
        assert_ignored(
            &mut state,
            Action::MoveGroupToWorkspace {
                group: id,
                workspace: WorkspaceId(99),
            },
        );
        assert_ignored(
            &mut state,
            Action::MoveGroupToWorkspace {
                group: GroupId(99),
                workspace: HOME,
            },
        );

        let effects = state.apply(Action::SwitchWorkspace { workspace: work });
        assert_eq!(effects, [show(3), PERSIST]);
        assert_eq!(sidebar(&state), " | [G: 3* 2]");

        state.apply(Action::PinGroup { group: id });
        state.apply(Action::MoveGroupToWorkspace {
            group: id,
            workspace: HOME,
        });
        state.apply(Action::SwitchWorkspace { workspace: HOME });
        assert_eq!(sidebar(&state), "[G: 3 2] | 1*");
    }

    #[test]
    fn pin_and_unpin_group() {
        let mut state = state_with_tabs(2);
        let id = group(&mut state, "G", &[2]);
        state.apply(Action::PinTab { tab: TabId(1) });
        assert_eq!(sidebar(&state), "1 | [G: 2*]");

        assert_eq!(state.apply(Action::PinGroup { group: id }), [PERSIST]);
        assert_eq!(sidebar(&state), "1 [G: 2*] | ");
        assert_ignored(&mut state, Action::PinGroup { group: id });

        assert_eq!(state.apply(Action::UnpinGroup { group: id }), [PERSIST]);
        assert_eq!(sidebar(&state), "1 | [G: 2*]");
        assert_ignored(&mut state, Action::UnpinGroup { group: id });
        assert_ignored(&mut state, Action::PinGroup { group: GroupId(99) });
    }

    #[test]
    fn copy_group_links_lists_one_url_per_line() {
        let mut state = state_with_tabs(3);
        let id = group(&mut state, "G", &[1, 2]);
        let before = state.clone();

        let effects = state.apply(Action::CopyGroupLinks { group: id });
        assert_eq!(
            effects,
            [Effect::CopyText(
                "https://t2.test/\nhttps://t1.test/".to_owned()
            )]
        );
        assert_eq!(state, before);
        assert_ignored(&mut state, Action::CopyGroupLinks { group: GroupId(99) });
    }

    #[test]
    fn ungroup_leaves_the_tabs_in_place() {
        let mut state = state_with_tabs(4);
        let id = group(&mut state, "G", &[3, 2]);
        assert_eq!(sidebar(&state), " | 4* [G: 3 2] 1");

        assert_eq!(state.apply(Action::Ungroup { group: id }), [PERSIST]);
        assert_eq!(sidebar(&state), " | 4* 3 2 1");
        assert_ignored(&mut state, Action::Ungroup { group: id });
    }

    #[test]
    fn close_group_closes_its_tabs() {
        let mut state = state_with_tabs(4);
        let id = group(&mut state, "G", &[3, 2]);
        state.apply(Action::ActivateTab { tab: TabId(3) });

        let effects = state.apply(Action::CloseGroup { group: id });
        assert_eq!(effects, [close_view(3), close_view(2), show(1), PERSIST]);
        assert_eq!(sidebar(&state), " | 4 1*");
        assert_ignored(&mut state, Action::CloseGroup { group: id });
    }

    #[test]
    fn switching_workspace_keeps_each_workspaces_active_tab() {
        let mut state = state_with_tabs(2);
        state.apply(Action::ActivateTab { tab: TabId(1) });
        let work = create_workspace(&mut state, "Work");
        state.apply(Action::OpenTab {
            url: page("a"),
            group: None,
        });

        assert_eq!(
            state.apply(Action::SwitchWorkspace { workspace: HOME }),
            [show(1), PERSIST]
        );
        assert_eq!(sidebar(&state), " | 2 1*");
        assert_eq!(
            state.apply(Action::SwitchWorkspace { workspace: work }),
            [show(4), PERSIST]
        );
        assert_eq!(sidebar(&state), " | 4*");
        assert_ignored(&mut state, Action::SwitchWorkspace { workspace: work });
        assert_ignored(
            &mut state,
            Action::SwitchWorkspace {
                workspace: WorkspaceId(99),
            },
        );
    }

    #[test]
    fn create_workspace_adds_an_empty_one_and_switches_to_it() {
        let mut state = state_with_tabs(1);

        let effects = state.apply(Action::CreateWorkspace {
            name: "Work".to_owned(),
            color: WorkspaceColor::Teal,
        });
        assert_eq!(effects, [Effect::ShowView { tab: None }, PERSIST]);
        let created = state.active_workspace();
        assert_eq!(
            (created.id, created.name.as_str()),
            (WorkspaceId(2), "Work")
        );
        assert_eq!(
            (created.color, created.active_tab),
            (WorkspaceColor::Teal, None)
        );
        assert_eq!(state.workspaces.len(), 2);
    }

    #[test]
    fn rename_workspace() {
        let mut state = BrowserState::default();
        let rename = Action::RenameWorkspace {
            workspace: HOME,
            name: "Home".to_owned(),
        };

        assert_eq!(state.apply(rename.clone()), [PERSIST]);
        assert_eq!(state.active_workspace().name, "Home");
        assert_ignored(&mut state, rename);
        assert_ignored(
            &mut state,
            Action::RenameWorkspace {
                workspace: WorkspaceId(99),
                name: "X".to_owned(),
            },
        );
    }

    #[test]
    fn deleting_the_last_workspace_is_refused() {
        let mut state = state_with_tabs(1);

        assert_ignored(&mut state, Action::DeleteWorkspace { workspace: HOME });
    }

    #[test]
    fn deleting_the_active_workspace_closes_its_tabs_and_shows_a_neighbour() {
        let mut state = state_with_tabs(2);
        let work = create_workspace(&mut state, "Work");
        state.apply(Action::OpenTab {
            url: page("a"),
            group: None,
        });

        let effects = state.apply(Action::DeleteWorkspace { workspace: work });
        assert_eq!(effects, [close_view(4), show(2), PERSIST]);
        assert_eq!(state.active_workspace, HOME);
        assert_eq!(state.workspaces.len(), 1);
        assert_ignored(&mut state, Action::DeleteWorkspace { workspace: work });
    }

    #[test]
    fn deleting_another_workspace_keeps_the_page_on_screen() {
        let mut state = state_with_tabs(1);
        let work = create_workspace(&mut state, "Work");

        let effects = state.apply(Action::DeleteWorkspace { workspace: HOME });
        assert_eq!(effects, [close_view(1), PERSIST]);
        assert_eq!(state.active_workspace, work);
    }

    #[test]
    fn submit_address_loads_in_the_active_tab() {
        let mut state = state_with_tabs(1);
        let load = Effect::LoadUrl {
            tab: TabId(1),
            url: page("a"),
        };

        assert_eq!(
            state.apply(Action::SubmitAddress { url: page("a") }),
            [load.clone(), PERSIST]
        );
        assert_eq!(state.active_tab().unwrap().url, page("a"));
        assert_eq!(
            state.apply(Action::SubmitAddress { url: page("a") }),
            [load]
        );
    }

    #[test]
    fn submit_address_without_a_tab_opens_one() {
        let mut state = BrowserState::default();

        let effects = state.apply(Action::SubmitAddress { url: page("a") });
        assert_eq!(effects, [open_view(1, page("a")), show(1), PERSIST]);
    }

    #[test]
    fn submit_address_in_a_tab_without_a_view_opens_the_view_on_the_new_url() {
        let mut state = restored(&state_with_tabs(1));

        let effects = state.apply(Action::SubmitAddress { url: page("a") });
        assert_eq!(effects, [open_view(1, page("a")), show(1), PERSIST]);
    }

    /// An address typed with a user name and a password, and what the browser keeps of it.
    fn signed_in() -> (Url, Url) {
        let typed = Url::parse("https://alice:hunter2@intranet.test/wiki").unwrap();
        let kept = Url::parse("https://intranet.test/wiki").unwrap();
        (typed, kept)
    }

    fn assert_no_sign_in_is_saved(state: &BrowserState) {
        let saved = crate::session::encode(state);
        assert!(!saved.contains("alice"), "{saved}");
        assert!(!saved.contains("hunter2"), "{saved}");
    }

    #[test]
    fn a_new_tab_loads_with_the_sign_in_part_and_keeps_the_address_without_it() {
        let (typed, kept) = signed_in();
        let mut state = BrowserState::default();

        let effects = state.apply(Action::OpenTab {
            url: typed.clone(),
            group: None,
        });
        assert_eq!(effects, [open_view(1, typed), show(1), PERSIST]);
        assert_eq!(state.active_tab().unwrap().url, kept);
        assert_no_sign_in_is_saved(&state);
    }

    #[test]
    fn a_submitted_address_loads_with_the_sign_in_part_and_is_kept_without_it() {
        let (typed, kept) = signed_in();
        let mut state = state_with_tabs(1);

        let effects = state.apply(Action::SubmitAddress { url: typed.clone() });
        let load = Effect::LoadUrl {
            tab: TabId(1),
            url: typed,
        };
        assert_eq!(effects, [load, PERSIST]);
        assert_eq!(state.active_tab().unwrap().url, kept);
        assert_no_sign_in_is_saved(&state);
    }

    #[test]
    fn an_address_the_engine_reports_is_kept_and_visited_without_its_sign_in_part() {
        let (reported, kept) = signed_in();
        let mut state = state_with_tabs(1);

        state.apply(Action::PageChanged {
            tab: TabId(1),
            change: PageChange::Url(reported),
        });
        assert_eq!(state.active_tab().unwrap().url, kept);
        assert_eq!(state.history.visits()[0].url, kept);
        assert_no_sign_in_is_saved(&state);
    }

    /// URLs the engine may not be asked to load, though each parses and may stand in a session.
    fn unloadable_urls() -> Vec<Url> {
        [
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "blob:https://example.org/0b1e",
            "mailto:chris@example.org",
            "ftp://example.org/",
            "view-source:https://example.org/",
            "chrome://settings/",
            "ws://example.org/",
        ]
        .map(|url| Url::parse(url).unwrap())
        .to_vec()
    }

    fn blank() -> Url {
        Url::parse(BLANK_PAGE).unwrap()
    }

    #[test]
    fn a_restored_tab_with_an_unloadable_url_opens_blank_and_keeps_its_url() {
        for url in unloadable_urls() {
            let mut saved_state = state_with_tabs(1);
            let open = Action::OpenTab {
                url: url.clone(),
                group: None,
            };
            saved_state.apply(open);
            let mut state = restored(&saved_state);

            assert_eq!(
                state.apply(Action::Start),
                [open_view(2, blank()), show(2)],
                "{url}"
            );
            assert_eq!(state.tab(TabId(2)).unwrap().url, url);
            assert_eq!(saved(&state), saved(&saved_state), "{url}");
        }
    }

    #[test]
    fn activating_a_restored_tab_with_an_unloadable_url_opens_it_blank() {
        for url in unloadable_urls() {
            let mut saved_state = BrowserState::default();
            let open = |url| Action::OpenTab { url, group: None };
            saved_state.apply(open(url.clone()));
            saved_state.apply(open(page("t2")));
            let mut state = restored(&saved_state);
            state.apply(Action::Start);

            let effects = state.apply(Action::ActivateTab { tab: TabId(1) });
            assert_eq!(effects, [open_view(1, blank()), show(1), PERSIST], "{url}");
            assert_eq!(state.tab(TabId(1)).unwrap().url, url);
        }
    }

    #[test]
    fn a_new_tab_with_an_unloadable_url_opens_blank_and_keeps_its_url() {
        for url in unloadable_urls() {
            let mut state = state_with_tabs(2);
            let reading = group(&mut state, "Reading", &[1]);

            let loose = state.apply(Action::OpenTab {
                url: url.clone(),
                group: None,
            });
            assert_eq!(loose, [open_view(4, blank()), show(4), PERSIST], "{url}");
            let grouped = state.apply(Action::OpenTab {
                url: url.clone(),
                group: Some(reading),
            });
            assert_eq!(grouped, [open_view(5, blank()), show(5), PERSIST], "{url}");
            assert_eq!(state.tab(TabId(4)).unwrap().url, url);
            assert_eq!(state.tab(TabId(5)).unwrap().url, url);
        }
    }

    #[test]
    fn submitting_an_unloadable_url_loads_the_blank_page_and_keeps_the_url() {
        for url in unloadable_urls() {
            let submit = Action::SubmitAddress { url: url.clone() };
            let load_blank = Effect::LoadUrl {
                tab: TabId(1),
                url: blank(),
            };

            let mut state = state_with_tabs(1);
            assert_eq!(state.apply(submit.clone()), [load_blank, PERSIST], "{url}");
            assert_eq!(state.active_tab().unwrap().url, url);

            let mut state = BrowserState::default();
            let effects = state.apply(submit.clone());
            assert_eq!(effects, [open_view(1, blank()), show(1), PERSIST], "{url}");
            assert_eq!(state.active_tab().unwrap().url, url);

            let mut state = restored(&state_with_tabs(1));
            let effects = state.apply(submit);
            assert_eq!(effects, [open_view(1, blank()), show(1), PERSIST], "{url}");
            assert_eq!(state.active_tab().unwrap().url, url);
        }
    }

    #[test]
    fn every_loadable_scheme_is_loaded_as_it_is() {
        for url in [
            "http://example.org/",
            "https://example.org/",
            "file:///etc/hosts",
            "about:blank",
            "about:newtab",
        ] {
            let url = Url::parse(url).unwrap();
            let mut state = BrowserState::default();

            let opened = state.apply(Action::OpenTab {
                url: url.clone(),
                group: None,
            });
            assert_eq!(opened, [open_view(1, url.clone()), show(1), PERSIST]);
            let load = Effect::LoadUrl {
                tab: TabId(1),
                url: url.clone(),
            };
            assert_eq!(state.apply(Action::SubmitAddress { url }), [load]);
        }
    }

    #[test]
    fn a_url_the_engine_reports_is_stored_whatever_its_scheme() {
        for url in unloadable_urls() {
            let mut state = state_with_tabs(1);

            state.apply(Action::PageChanged {
                tab: TabId(1),
                change: PageChange::Url(url.clone()),
            });
            assert_eq!(state.tab(TabId(1)).unwrap().url, url);
        }
    }

    #[test]
    fn navigate_goes_only_where_the_page_can() {
        let mut state = state_with_tabs(1);
        let tab = TabId(1);
        let history = PageChange::History {
            can_go_back: true,
            can_go_forward: false,
        };
        let back = Action::Navigate(Navigation::Back);

        assert_ignored(&mut state, back.clone());
        assert_eq!(
            state.apply(Action::PageChanged {
                tab,
                change: history
            }),
            []
        );
        assert_eq!(
            state.apply(back),
            [Effect::Navigate {
                tab,
                navigation: Navigation::Back
            }]
        );
        assert_ignored(&mut state, Action::Navigate(Navigation::Forward));
        assert_eq!(
            state.apply(Action::Navigate(Navigation::Reload)),
            [Effect::Navigate {
                tab,
                navigation: Navigation::Reload
            }]
        );
        assert_ignored(
            &mut BrowserState::default(),
            Action::Navigate(Navigation::Reload),
        );
    }

    #[test]
    fn page_changes_persist_only_what_is_saved() {
        let mut state = state_with_tabs(1);
        let tab = TabId(1);
        let changed = |change| Action::PageChanged { tab, change };
        let history = PageChange::History {
            can_go_back: true,
            can_go_forward: true,
        };

        assert_eq!(state.apply(changed(PageChange::Url(page("a")))), [PERSIST]);
        assert_eq!(
            state.apply(changed(PageChange::Title("A".to_owned()))),
            [PERSIST]
        );
        assert_eq!(state.apply(changed(PageChange::Loading(true))), []);
        assert_eq!(state.apply(changed(history)), []);
        let page_tab = state.tab(tab).unwrap();
        assert_eq!((page_tab.title.as_str(), &page_tab.url), ("A", &page("a")));
        assert!(page_tab.is_loading && page_tab.can_go_back && page_tab.can_go_forward);

        assert_ignored(&mut state, changed(PageChange::Title("A".to_owned())));
        assert_ignored(&mut state, changed(PageChange::Url(page("a"))));
        let stale = Action::PageChanged {
            tab: TabId(99),
            change: PageChange::Loading(true),
        };
        assert_ignored(&mut state, stale);
    }

    #[test]
    fn page_changes_record_the_visit_and_its_title() {
        let mut state = state_with_tabs(2);
        let changed = |tab, change| Action::PageChanged {
            tab: TabId(tab),
            change,
        };
        let visits = |state: &BrowserState| -> Vec<(Url, String)> {
            let visits = state.history.visits().iter();
            visits
                .map(|visit| (visit.url.clone(), visit.title.clone()))
                .collect()
        };
        assert_eq!(visits(&state), []);

        // The engine confirms the URL the tab was opened with: the tab is as it was, the visit new.
        assert_eq!(
            state.apply(changed(1, PageChange::Url(page("t1")))),
            [PERSIST]
        );
        state.apply(changed(1, PageChange::Title("One".to_owned())));
        state.apply(changed(2, PageChange::Url(page("t2"))));
        assert_eq!(
            visits(&state),
            [(page("t2"), String::new()), (page("t1"), "One".to_owned())]
        );

        // A second tab reaches the same page: one entry, moved to the front, title kept.
        assert_eq!(
            state.apply(changed(2, PageChange::Url(page("t1")))),
            [PERSIST]
        );
        assert_eq!(
            visits(&state),
            [(page("t1"), "One".to_owned()), (page("t2"), String::new())]
        );

        // The tab already shows this title, but the history has yet to learn it.
        let mut state = state_with_tabs(1);
        state.apply(changed(1, PageChange::Title("One".to_owned())));
        state.apply(changed(1, PageChange::Url(page("next"))));
        assert_eq!(
            state.apply(changed(1, PageChange::Title("One".to_owned()))),
            [PERSIST]
        );
        assert_eq!(visits(&state), [(page("next"), "One".to_owned())]);
        assert_ignored(&mut state, changed(1, PageChange::Title("One".to_owned())));
        assert_ignored(&mut state, changed(1, PageChange::Url(page("next"))));
    }

    /// A fixed stream of numbers that looks arbitrary, so the long scripts below need no
    /// random-number crate and fail the same way every run.
    struct Script(u64);

    impl Script {
        fn below(&mut self, bound: usize) -> usize {
            // Knuth's MMIX linear congruential generator; the high bits are the good ones.
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % bound
        }

        /// One of the items, or now and then `missing`, to cover actions naming what is gone.
        fn pick<T: Copy>(&mut self, items: &[T], missing: T) -> T {
            if items.is_empty() || self.below(8) == 0 {
                return missing;
            }
            items[self.below(items.len())]
        }

        fn action(&mut self, state: &BrowserState) -> Action {
            let tabs: Vec<TabId> = state
                .workspaces
                .iter()
                .flat_map(Workspace::all_tabs)
                .map(|tab| tab.id)
                .collect();
            let groups: Vec<GroupId> = state
                .workspaces
                .iter()
                .flat_map(Workspace::groups)
                .map(|group| group.id)
                .collect();
            let workspaces: Vec<WorkspaceId> = state
                .workspaces
                .iter()
                .map(|workspace| workspace.id)
                .collect();
            let tab = self.pick(&tabs, TabId(u64::MAX));
            let group = self.pick(&groups, GroupId(u64::MAX));
            let workspace = self.pick(&workspaces, WorkspaceId(u64::MAX));
            let url = match self.below(4) {
                0 => Url::parse("javascript:alert(1)").unwrap(),
                number => page(&format!("s{number}")),
            };
            let name = format!("n{}", self.below(3));
            let is_set = self.below(2) == 0;
            match self.below(32) {
                0 => Action::Start,
                1..=3 => Action::OpenTab { url, group: None },
                4 => Action::OpenTab {
                    url,
                    group: Some(group),
                },
                5..=6 => Action::CloseTab { tab },
                7..=8 => Action::ActivateTab { tab },
                9 => Action::PinTab { tab },
                10 => Action::UnpinTab { tab },
                11..=12 => Action::CreateGroup {
                    name,
                    color: GroupColor::ALL[self.below(GroupColor::ALL.len())],
                    tabs: (0..self.below(4))
                        .map(|_| self.pick(&tabs, TabId(u64::MAX)))
                        .collect(),
                },
                13 => Action::RenameGroup { group, name },
                14 => Action::RecolorGroup {
                    group,
                    color: GroupColor::ALL[self.below(GroupColor::ALL.len())],
                },
                15..=17 => Action::ToggleGroupCollapsed { group },
                18 => Action::MoveGroupToWorkspace { group, workspace },
                19 => Action::PinGroup { group },
                20 => Action::UnpinGroup { group },
                21 => Action::CopyGroupLinks { group },
                22 => Action::Ungroup { group },
                23 => Action::CloseGroup { group },
                24 => Action::SwitchWorkspace { workspace },
                25 => Action::CreateWorkspace {
                    name,
                    color: WorkspaceColor::ALL[self.below(WorkspaceColor::ALL.len())],
                },
                26 => Action::RenameWorkspace { workspace, name },
                27 => Action::DeleteWorkspace { workspace },
                28 => Action::SubmitAddress { url },
                29 => Action::Navigate(
                    [Navigation::Back, Navigation::Forward, Navigation::Reload][self.below(3)],
                ),
                30 => Action::PageChanged {
                    tab,
                    change: PageChange::History {
                        can_go_back: is_set,
                        can_go_forward: self.below(2) == 0,
                    },
                },
                _ => Action::PageChanged {
                    tab,
                    change: [
                        PageChange::Title(name),
                        PageChange::Url(url),
                        PageChange::Loading(is_set),
                    ][self.below(3)]
                    .clone(),
                },
            }
        }
    }

    /// The web views a shell would hold after carrying out every effect so far.
    #[derive(Default)]
    struct Views {
        open: HashSet<TabId>,
        shown: Option<TabId>,
    }

    impl Views {
        /// Carries out the effects, or says which one a shell could not or may not carry out.
        fn carry_out(&mut self, effects: &[Effect]) -> Result<(), String> {
            for effect in effects {
                let is_possible = match effect {
                    Effect::OpenView { tab, url } => {
                        address::is_loadable(url) && self.open.insert(*tab)
                    }
                    Effect::CloseView { tab } => self.open.remove(tab),
                    Effect::LoadUrl { tab, url } => {
                        address::is_loadable(url) && self.open.contains(tab)
                    }
                    Effect::Navigate { tab, .. } => self.open.contains(tab),
                    Effect::ShowView { tab } => {
                        self.shown = *tab;
                        tab.is_none_or(|tab| self.open.contains(&tab))
                    }
                    Effect::CopyText(_) | Effect::PersistSession => true,
                };
                if !is_possible {
                    return Err(format!(
                        "{effect:?} does not fit open views {:?}",
                        self.open
                    ));
                }
            }
            Ok(())
        }

        /// Whether the state's idea of the views is what the shell holds.
        fn matches(&self, state: &BrowserState) -> bool {
            let tabs = state.workspaces.iter().flat_map(Workspace::all_tabs);
            let with_view: HashSet<TabId> =
                tabs.filter(|tab| tab.has_view).map(|tab| tab.id).collect();
            self.open == with_view && self.shown == state.active_workspace().active_tab
        }
    }

    #[test]
    fn long_scripts_keep_the_invariants_after_every_action() {
        const SEEDS: u64 = 8;
        const STEPS: usize = 2500;
        const RESTART_EVERY: usize = 600;
        let mut effect_kinds_seen = HashSet::new();
        let mut most_tabs = 0;

        for seed in 1..=SEEDS {
            let mut script = Script(seed);
            let mut state = BrowserState::default();
            let mut views = Views::default();
            let mut saved_state = saved(&state);
            for step in 0..STEPS {
                if step % RESTART_EVERY == RESTART_EVERY - 1 {
                    state = restored(&state);
                    views = Views::default();
                    assert_eq!(views.carry_out(&state.apply(Action::Start)), Ok(()));
                }
                let action = script.action(&state);
                let effects = state.apply(action.clone());

                let saved_before = std::mem::replace(&mut saved_state, saved(&state));
                let is_saved_state_changed = saved_state != saved_before;
                let persists = effects.iter().filter(|effect| **effect == PERSIST).count();
                let is_persist_last = effects.last() == Some(&PERSIST);
                let failure = || format!("seed {seed}, step {step}, after {action:?}");
                assert_eq!(state.validate(), Ok(()), "{}", failure());
                assert_eq!(
                    persists,
                    usize::from(is_saved_state_changed),
                    "{}",
                    failure()
                );
                assert!(persists == 0 || is_persist_last, "{}", failure());
                assert_eq!(views.carry_out(&effects), Ok(()), "{}", failure());
                assert!(views.matches(&state), "{}", failure());

                effect_kinds_seen.extend(effects.iter().map(discriminant));
                most_tabs = most_tabs.max(tab_count(&state));
            }
        }

        // The scripts are only worth their time if they reach every effect and a crowded sidebar.
        assert_eq!(effect_kinds_seen.len(), 7);
        assert!(
            most_tabs >= 10,
            "at most {most_tabs} tabs were open at once"
        );
    }

    fn tab_count(state: &BrowserState) -> usize {
        state
            .workspaces
            .iter()
            .flat_map(Workspace::all_tabs)
            .count()
    }
}
