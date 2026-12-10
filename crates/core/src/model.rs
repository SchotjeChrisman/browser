//! What the browser remembers: workspaces, their pinned and ordinary entries, tabs and tab groups.
//!
//! The types are plain data that a shell reads to draw itself. They change only through
//! [`BrowserState::apply`](crate::state).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::history::History;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorkspaceId(pub u64);

/// The colours a tab group can have, in the order the group menu offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupColor {
    Teal,
    Amber,
    Rose,
    Blue,
    Violet,
    Green,
}

impl GroupColor {
    pub const ALL: [GroupColor; 6] = [
        GroupColor::Teal,
        GroupColor::Amber,
        GroupColor::Rose,
        GroupColor::Blue,
        GroupColor::Violet,
        GroupColor::Green,
    ];
}

/// The colours of a workspace's dot, in the order the design uses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceColor {
    Violet,
    Teal,
    Orange,
}

impl WorkspaceColor {
    pub const ALL: [WorkspaceColor; 3] = [
        WorkspaceColor::Violet,
        WorkspaceColor::Teal,
        WorkspaceColor::Orange,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub id: TabId,
    pub url: Url,
    /// Empty until the page reports one.
    pub title: String,
    #[serde(skip)]
    pub is_loading: bool,
    #[serde(skip)]
    pub can_go_back: bool,
    #[serde(skip)]
    pub can_go_forward: bool,
    /// Whether the shell has been told to open a web view for this tab. A restored tab has none
    /// until it is first shown.
    #[serde(skip)]
    pub has_view: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabGroup {
    pub id: GroupId,
    pub name: String,
    pub color: GroupColor,
    pub is_collapsed: bool,
    pub tabs: Vec<Tab>,
}

/// One row of the sidebar's tab list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    Tab(Tab),
    Group(TabGroup),
}

impl Entry {
    /// The tab itself, or the tabs of the group.
    pub fn tabs(&self) -> &[Tab] {
        match self {
            Entry::Tab(tab) => std::slice::from_ref(tab),
            Entry::Group(group) => &group.tabs,
        }
    }

    pub fn group(&self) -> Option<&TabGroup> {
        match self {
            Entry::Tab(_) => None,
            Entry::Group(group) => Some(group),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub color: WorkspaceColor,
    /// The tab whose page this workspace shows. `None` only while no tab is visible in the
    /// sidebar: the workspace is empty, or every tab sits in a collapsed group.
    pub active_tab: Option<TabId>,
    pub pinned: Vec<Entry>,
    /// The ordinary entries, below the pinned ones.
    pub tabs: Vec<Entry>,
}

impl Workspace {
    /// Pinned entries, then ordinary ones: the order the sidebar lists them in.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.pinned.iter().chain(&self.tabs)
    }

    /// Every tab in sidebar order, including those inside groups.
    pub fn all_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.entries().flat_map(Entry::tabs)
    }

    /// The tabs the sidebar draws a row for: all but those inside collapsed groups.
    pub fn visible_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.entries()
            .filter(|entry| !entry.group().is_some_and(|group| group.is_collapsed))
            .flat_map(Entry::tabs)
    }

    pub fn groups(&self) -> impl Iterator<Item = &TabGroup> {
        self.entries().filter_map(Entry::group)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserState {
    pub active_workspace: WorkspaceId,
    /// The next unused id. Tabs, groups and workspaces draw from the same counter.
    pub next_id: u64,
    pub workspaces: Vec<Workspace>,
    /// The pages visited lately, in any workspace.
    pub history: History,
}

impl Default for BrowserState {
    /// The state of a first start: one empty workspace.
    fn default() -> Self {
        let workspace = Workspace {
            id: WorkspaceId(0),
            name: "Personal".to_owned(),
            color: WorkspaceColor::ALL[0],
            active_tab: None,
            pinned: Vec::new(),
            tabs: Vec::new(),
        };
        BrowserState {
            active_workspace: workspace.id,
            next_id: workspace.id.0 + 1,
            workspaces: vec![workspace],
            history: History::default(),
        }
    }
}

impl BrowserState {
    pub fn workspace(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.iter().find(|workspace| workspace.id == id)
    }

    /// The workspace on screen.
    ///
    /// # Panics
    /// If the active workspace does not exist, which [`BrowserState::validate`] rules out.
    pub fn active_workspace(&self) -> &Workspace {
        self.workspace(self.active_workspace)
            .expect("the active workspace exists")
    }

    /// The tab whose page is on screen.
    pub fn active_tab(&self) -> Option<&Tab> {
        let workspace = self.active_workspace();
        let active_tab = workspace.active_tab?;
        workspace.all_tabs().find(|tab| tab.id == active_tab)
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.workspaces
            .iter()
            .flat_map(Workspace::all_tabs)
            .find(|tab| tab.id == id)
    }

    pub fn group(&self, id: GroupId) -> Option<&TabGroup> {
        self.workspaces
            .iter()
            .flat_map(Workspace::groups)
            .find(|group| group.id == id)
    }

    /// Checks what every action relies on and keeps true. A state read from a file must pass
    /// before it is used; the error says which rule the state breaks.
    pub fn validate(&self) -> Result<(), String> {
        if self.workspace(self.active_workspace).is_none() {
            return Err(format!(
                "active workspace {} does not exist",
                self.active_workspace.0
            ));
        }
        let mut seen_ids = HashSet::new();
        let mut claim_id = |id: u64| {
            if id >= self.next_id {
                return Err(format!("id {id} is not below next_id {}", self.next_id));
            }
            if !seen_ids.insert(id) {
                return Err(format!("id {id} is used twice"));
            }
            Ok(())
        };
        for workspace in &self.workspaces {
            claim_id(workspace.id.0)?;
            for group in workspace.groups() {
                claim_id(group.id.0)?;
                if group.tabs.is_empty() {
                    return Err(format!("group {} has no tabs", group.id.0));
                }
            }
            for tab in workspace.all_tabs() {
                claim_id(tab.id.0)?;
            }
            validate_active_tab(workspace)?;
        }
        self.history.validate()
    }
}

fn validate_active_tab(workspace: &Workspace) -> Result<(), String> {
    let Some(active_tab) = workspace.active_tab else {
        if workspace.visible_tabs().next().is_some() {
            return Err(format!(
                "workspace {} has visible tabs but no active tab",
                workspace.id.0
            ));
        }
        return Ok(());
    };
    if !workspace.visible_tabs().any(|tab| tab.id == active_tab) {
        return Err(format!(
            "active tab {} of workspace {} is not one of its visible tabs",
            active_tab.0, workspace.id.0
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tab(id: u64) -> Tab {
        Tab {
            id: TabId(id),
            url: Url::parse("https://example.test/").unwrap(),
            title: "Example".to_owned(),
            is_loading: true,
            can_go_back: true,
            can_go_forward: true,
            has_view: true,
        }
    }

    fn reading_group() -> TabGroup {
        TabGroup {
            id: GroupId(2),
            name: "Reading".to_owned(),
            color: GroupColor::Amber,
            is_collapsed: false,
            tabs: vec![tab(3)],
        }
    }

    /// One workspace: tab 1 pinned and active, then the reading group holding tab 3.
    fn state() -> BrowserState {
        let workspace = Workspace {
            id: WorkspaceId(0),
            name: "Personal".to_owned(),
            color: WorkspaceColor::Violet,
            active_tab: Some(TabId(1)),
            pinned: vec![Entry::Tab(tab(1))],
            tabs: vec![Entry::Group(reading_group())],
        };
        BrowserState {
            active_workspace: workspace.id,
            next_id: 4,
            workspaces: vec![workspace],
            history: History::default(),
        }
    }

    #[test]
    fn saved_shape_leaves_out_what_the_engine_knows() {
        let expected = json!({
            "active_workspace": 0,
            "next_id": 4,
            "workspaces": [{
                "id": 0,
                "name": "Personal",
                "color": "violet",
                "active_tab": 1,
                "pinned": [
                    {"kind": "tab", "id": 1, "url": "https://example.test/", "title": "Example"},
                ],
                "tabs": [{
                    "kind": "group",
                    "id": 2,
                    "name": "Reading",
                    "color": "amber",
                    "is_collapsed": false,
                    "tabs": [{"id": 3, "url": "https://example.test/", "title": "Example"}],
                }],
            }],
            "history": [],
        });

        assert_eq!(serde_json::to_value(state()).unwrap(), expected);
    }

    #[test]
    fn restored_tabs_have_no_view_and_no_page_flags() {
        let restored: BrowserState = serde_json::from_value(json!(state())).unwrap();

        let restored_tab = restored.tab(TabId(3)).unwrap();
        assert_eq!(restored_tab.title, "Example");
        assert!(!restored_tab.is_loading && !restored_tab.can_go_back);
        assert!(!restored_tab.can_go_forward && !restored_tab.has_view);
        assert_eq!(restored.validate(), Ok(()));
    }

    #[test]
    fn lookups_find_tabs_and_groups_in_any_section() {
        let state = state();

        assert_eq!(state.active_tab().map(|tab| tab.id), Some(TabId(1)));
        assert_eq!(state.tab(TabId(3)).map(|tab| tab.id), Some(TabId(3)));
        assert_eq!(
            state.group(GroupId(2)).map(|group| group.name.as_str()),
            Some("Reading")
        );
        assert!(state.tab(TabId(9)).is_none() && state.group(GroupId(9)).is_none());
    }

    #[test]
    fn validate_names_the_broken_rule() {
        type Break = fn(&mut BrowserState);
        let cases: [(Break, &str); 7] = [
            (
                |state| state.active_workspace = WorkspaceId(9),
                "active workspace 9 does not exist",
            ),
            (|state| state.next_id = 3, "id 3 is not below next_id 3"),
            (
                |state| state.workspaces[0].pinned.push(Entry::Tab(tab(3))),
                "id 3 is used twice",
            ),
            (
                |state| state.workspaces[0].tabs.push(Entry::Tab(tab(0))),
                "id 0 is used twice",
            ),
            (
                |state| {
                    state.workspaces[0].tabs = vec![Entry::Group(TabGroup {
                        tabs: vec![],
                        ..reading_group()
                    })]
                },
                "group 2 has no tabs",
            ),
            (
                |state| state.workspaces[0].active_tab = None,
                "has visible tabs but no active tab",
            ),
            (
                |state| {
                    state.workspaces[0].active_tab = Some(TabId(3));
                    state.workspaces[0].tabs = vec![Entry::Group(TabGroup {
                        is_collapsed: true,
                        ..reading_group()
                    })];
                },
                "active tab 3 of workspace 0 is not one of its visible tabs",
            ),
        ];

        assert_eq!(state().validate(), Ok(()));
        for (break_rule, message) in cases {
            let mut broken = state();
            break_rule(&mut broken);
            let error = broken.validate().unwrap_err();
            assert!(error.contains(message), "{error:?} lacks {message:?}");
        }
    }
}
