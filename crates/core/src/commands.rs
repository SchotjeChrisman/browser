//! What the command bar lists for the text typed into it, and the completion it shows after the
//! caret.
//!
//! [`command_bar_content`] lists results in this order, at most [`MAX_RESULTS_PER_KIND`] of each
//! kind:
//!
//! 1. Open tabs whose title or URL contains the text, in every workspace: the active workspace's
//!    tabs in sidebar order, then the other workspaces' in the order of the workspace list. The
//!    tab on screen is left out, since switching to it does nothing.
//! 2. The typed text as a page to open, when [`address::resolve`] reads it as a URL.
//! 3. A web search for the typed text, unless the text holds a password
//!    (`chris:secret@example.org`), which no search engine is to see.
//! 4. Visited pages whose title or URL contains the text, the latest visit first. A page that is
//!    open in a tab, or that is the typed URL itself, is not repeated here.
//! 5. Commands whose name contains the text: switching to another workspace, grouping the open
//!    tabs, what applies to the tab on screen, then a new workspace. A command that would do
//!    nothing in the current state is not offered.
//!
//! Matching ignores case and looks for the whole trimmed text as one piece; there is no fuzzy
//! matching. With nothing typed, the list is the active workspace's tabs and the commands.
//!
//! The completion is separate from the list. It comes from the open tabs and visited pages, in the
//! order above, whose host starts with the typed text: a site's front page if one is among them,
//! otherwise the first of them.

use std::collections::HashSet;

use url::{Position, Url};

use crate::address::{self, Destination, SearchTemplate};
use crate::model::{BrowserState, Entry, GroupColor, Tab, TabId, Workspace, WorkspaceColor};
use crate::state::{Action, Navigation};

/// How many results of one [`ResultKind`] the command bar lists.
pub const MAX_RESULTS_PER_KIND: usize = 5;

/// The workspaces that have a number key, as the design's workspace switcher shows them.
pub const WORKSPACES_WITH_A_SHORTCUT: usize = 9;

/// The name of a group made by a command, until the user renames it.
const NEW_GROUP_NAME: &str = "New group";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBarContent {
    /// The rows, grouped by kind in the order of [`ResultKind`].
    pub results: Vec<CommandBarResult>,
    /// What to show after the caret, if a known site starts with the typed text.
    pub completion: Option<Completion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBarResult {
    pub kind: ResultKind,
    pub title: String,
    /// The keys that do the same, such as `Ctrl 2`.
    pub shortcut: Option<String>,
    pub choice: Choice,
}

/// The kinds of result, in the order the command bar lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    OpenTab,
    Url,
    Search,
    History,
    Command,
}

impl ResultKind {
    /// The words at the end of the row that say what choosing it does. A command's name says it
    /// already.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            ResultKind::OpenTab => Some("Switch to tab"),
            ResultKind::Url => Some("Open"),
            ResultKind::Search => Some("Search"),
            ResultKind::History => Some("History"),
            ResultKind::Command => None,
        }
    }
}

/// What choosing a result does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Hand the action to [`BrowserState::apply`].
    Run(Action),
    /// Go to the page, in the tab on screen or a new one as the shell sees fit. Never
    /// [`Destination::Empty`].
    Go(Destination),
}

/// The page the typed text is the start of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The rest of the page's address, to show after the typed text.
    pub rest: String,
    /// Empty if the page never reported one.
    pub title: String,
    pub url: Url,
}

/// The command bar's content for the typed text. Pure: the same state and text give the same
/// content.
pub fn command_bar_content(
    state: &BrowserState,
    query: &str,
    search_template: &SearchTemplate,
) -> CommandBarContent {
    let typed = query.trim();
    let needle = typed.to_lowercase();
    let destination = address::resolve(typed, search_template);
    let typed_url = match &destination {
        Destination::Url(url) => Some(url),
        Destination::Search(_) | Destination::Empty => None,
    };

    let mut results = tab_results(state, &needle);
    results.extend(typed_text_results(typed, &destination, search_template));
    results.extend(history_results(state, &needle, typed_url));
    results.extend(command_results(state, &needle));

    CommandBarContent {
        results,
        completion: completion(state, query),
    }
}

fn tab_results(state: &BrowserState, needle: &str) -> Vec<CommandBarResult> {
    let tab_on_screen = state.active_workspace().active_tab;
    let searched_workspace_count = if needle.is_empty() {
        1
    } else {
        state.workspaces.len()
    };
    workspaces_active_first(state)
        .take(searched_workspace_count)
        .flat_map(Workspace::all_tabs)
        .filter(|tab| Some(tab.id) != tab_on_screen)
        .filter(|tab| is_match(&tab.title, &tab.url, needle))
        .take(MAX_RESULTS_PER_KIND)
        .map(|tab| CommandBarResult {
            kind: ResultKind::OpenTab,
            title: page_title(&tab.title, &tab.url),
            shortcut: None,
            choice: Choice::Run(Action::ActivateTab { tab: tab.id }),
        })
        .collect()
}

/// The typed URL to open, if the text is one, and the search for the text, if the text may be
/// searched for.
fn typed_text_results(
    typed: &str,
    destination: &Destination,
    search_template: &SearchTemplate,
) -> Vec<CommandBarResult> {
    let typed_url = match destination {
        // Nothing was typed, or text with a password that is not loaded.
        Destination::Empty => return Vec::new(),
        Destination::Url(url) => Some(url),
        Destination::Search(_) => None,
    };
    // Neither a password in a word of the text nor one the parser reads from it goes to a search
    // engine.
    let is_search_offered =
        !address::holds_password(typed) && typed_url.is_none_or(|url| url.password().is_none());
    let open = typed_url.map(|url| CommandBarResult {
        kind: ResultKind::Url,
        title: page_address(url),
        shortcut: None,
        choice: Choice::Go(Destination::Url(url.clone())),
    });
    let search = is_search_offered.then(|| CommandBarResult {
        kind: ResultKind::Search,
        title: format!("{typed} — search the web"),
        shortcut: None,
        choice: Choice::Go(Destination::Search(search_template.search_url(typed))),
    });
    open.into_iter().chain(search).collect()
}

fn history_results(
    state: &BrowserState,
    needle: &str,
    typed_url: Option<&Url>,
) -> Vec<CommandBarResult> {
    if needle.is_empty() {
        return Vec::new();
    }
    let open_urls: HashSet<&Url> = state
        .workspaces
        .iter()
        .flat_map(Workspace::all_tabs)
        .map(|tab| &tab.url)
        .collect();
    // ponytail: lowercases every title and URL on every keystroke, fine at history::MAX_VISITS
    // = 1000. Keep lowercased copies beside the history if the cap grows by orders of magnitude.
    state
        .history
        .visits()
        .iter()
        .filter(|visit| !open_urls.contains(&visit.url) && Some(&visit.url) != typed_url)
        .filter(|visit| is_match(&visit.title, &visit.url, needle))
        .take(MAX_RESULTS_PER_KIND)
        .map(|visit| CommandBarResult {
            kind: ResultKind::History,
            title: page_title(&visit.title, &visit.url),
            shortcut: None,
            choice: Choice::Go(Destination::Url(visit.url.clone())),
        })
        .collect()
}

fn command_results(state: &BrowserState, needle: &str) -> Vec<CommandBarResult> {
    commands(state)
        .into_iter()
        .filter(|command| contains_ignoring_case(&command.title, needle))
        .take(MAX_RESULTS_PER_KIND)
        .collect()
}

/// Every command that would do something in this state: switching workspace, grouping the open
/// tabs, what applies to the tab on screen, then a new workspace.
///
/// Left out on purpose: deleting a workspace, which closes its tabs without asking; renaming,
/// which needs a text field; and the tab group menu's items, which need a group to be pointed at.
fn commands(state: &BrowserState) -> Vec<CommandBarResult> {
    let workspace = state.active_workspace();
    let mut commands = workspace_switch_commands(state);
    commands.extend(new_group_command(workspace));
    if let Some(tab) = state.active_tab() {
        commands.extend(tab_commands(workspace, tab));
    }
    commands.push(new_workspace_command(state));
    commands
}

fn command(title: impl Into<String>, action: Action) -> CommandBarResult {
    CommandBarResult {
        kind: ResultKind::Command,
        title: title.into(),
        shortcut: None,
        choice: Choice::Run(action),
    }
}

fn workspace_switch_commands(state: &BrowserState) -> Vec<CommandBarResult> {
    let switch = |(index, workspace): (usize, &Workspace)| CommandBarResult {
        shortcut: workspace_shortcut(index),
        // Without the word "workspace", so that typing "work" finds the workspace named Work
        // and not every one of them.
        ..command(
            format!("Switch to {}", workspace.name),
            Action::SwitchWorkspace {
                workspace: workspace.id,
            },
        )
    };
    state
        .workspaces
        .iter()
        .enumerate()
        .filter(|(_, workspace)| workspace.id != state.active_workspace)
        .map(switch)
        .collect()
}

/// The keys that switch to the workspace at this place of the workspace list, counted from 0,
/// as a row shows them. The shell binds the keys and shows the same words in its switcher.
pub fn workspace_shortcut(index: usize) -> Option<String> {
    (index < WORKSPACES_WITH_A_SHORTCUT).then(|| format!("Ctrl {}", index + 1))
}

/// Groups the active workspace's ordinary tabs that are in no group yet. Pinned tabs stay out, or
/// the new group would land among the pinned entries and take them with it.
fn new_group_command(workspace: &Workspace) -> Option<CommandBarResult> {
    let ungrouped_tabs: Vec<TabId> = workspace
        .tabs
        .iter()
        .filter_map(|entry| match entry {
            Entry::Tab(tab) => Some(tab.id),
            Entry::Group(_) => None,
        })
        .collect();
    if ungrouped_tabs.is_empty() {
        return None;
    }
    let color = GroupColor::ALL[workspace.groups().count() % GroupColor::ALL.len()];
    Some(command(
        "New tab group from open tabs",
        Action::CreateGroup {
            name: NEW_GROUP_NAME.to_owned(),
            color,
            tabs: ungrouped_tabs,
        },
    ))
}

/// The commands for the tab on screen.
fn tab_commands(workspace: &Workspace, tab: &Tab) -> Vec<CommandBarResult> {
    let is_pinned = workspace
        .pinned
        .iter()
        .flat_map(Entry::tabs)
        .any(|pinned| pinned.id == tab.id);
    let pin_or_unpin = if is_pinned {
        command("Unpin tab", Action::UnpinTab { tab: tab.id })
    } else {
        command("Pin tab", Action::PinTab { tab: tab.id })
    };
    let mut commands = vec![
        command("Close tab", Action::CloseTab { tab: tab.id }),
        pin_or_unpin,
        command("Reload page", Action::Navigate(Navigation::Reload)),
    ];
    if tab.can_go_back {
        commands.push(command("Go back", Action::Navigate(Navigation::Back)));
    }
    if tab.can_go_forward {
        commands.push(command("Go forward", Action::Navigate(Navigation::Forward)));
    }
    commands
}

fn new_workspace_command(state: &BrowserState) -> CommandBarResult {
    command("New workspace", new_workspace(state))
}

/// The action that adds a workspace, named by its place in the list and given the next colour
/// in turn. The shell's own controls for a new workspace use it, so that they make the same
/// workspace as the command.
pub fn new_workspace(state: &BrowserState) -> Action {
    let workspace_count = state.workspaces.len();
    Action::CreateWorkspace {
        name: format!("Workspace {}", workspace_count + 1),
        color: WorkspaceColor::ALL[workspace_count % WorkspaceColor::ALL.len()],
    }
}

fn completion(state: &BrowserState, query: &str) -> Option<Completion> {
    // Only the start is trimmed: after "serv " the caret no longer sits in a host.
    let host_start = query.trim_start().to_lowercase();
    if host_start.is_empty() {
        return None;
    }
    let tabs = workspaces_active_first(state)
        .flat_map(Workspace::all_tabs)
        .map(|tab| (&tab.url, &tab.title));
    let visits = state
        .history
        .visits()
        .iter()
        .map(|visit| (&visit.url, &visit.title));
    let candidates: Vec<(&Url, &String)> = tabs
        .chain(visits)
        .filter(|(url, _)| url.has_host() && address::short_form(url).starts_with(&host_start))
        .collect();
    // The front page first: the shortest address, and the page the typed host itself names.
    let &(url, title) = candidates
        .iter()
        .find(|(url, _)| after_host(url).is_empty())
        .or(candidates.first())?;
    Some(Completion {
        // The lowercased text is the start of the address, so its length is where the rest
        // begins even if lowercasing changed the length of what was typed.
        rest: page_address(url)[host_start.len()..].to_owned(),
        title: title.clone(),
        url: url.clone(),
    })
}

/// The workspace on screen, then the others in the order of the workspace list.
fn workspaces_active_first(state: &BrowserState) -> impl Iterator<Item = &Workspace> {
    let active = state.active_workspace();
    let others = state
        .workspaces
        .iter()
        .filter(move |workspace| workspace.id != active.id);
    std::iter::once(active).chain(others)
}

/// Whether the page's title or URL contains the lowercased typed text. Nothing typed matches
/// every page.
fn is_match(title: &str, url: &Url, lowercased_needle: &str) -> bool {
    contains_ignoring_case(title, lowercased_needle)
        || contains_ignoring_case(url.as_str(), lowercased_needle)
}

fn contains_ignoring_case(text: &str, lowercased_needle: &str) -> bool {
    text.to_lowercase().contains(lowercased_needle)
}

/// The page's title, or its address while it has reported none.
fn page_title(title: &str, url: &Url) -> String {
    if title.is_empty() {
        page_address(url)
    } else {
        title.to_owned()
    }
}

/// The address in the form a user types it: [`address::short_form`], then the path, query and
/// fragment. A URL without a host is given whole.
fn page_address(url: &Url) -> String {
    if !url.has_host() {
        return url.to_string();
    }
    format!("{}{}", address::short_form(url), after_host(url))
}

/// The path, query and fragment; nothing for a site's front page.
fn after_host(url: &Url) -> &str {
    match &url[Position::BeforePath..] {
        "/" => "",
        after_host => after_host,
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{GroupId, TabGroup, WorkspaceId};
    use crate::state::PageChange;

    use super::*;

    const PERSONAL: WorkspaceId = WorkspaceId(0);
    const WORK: WorkspaceId = WorkspaceId(20);
    const RESEARCH: WorkspaceId = WorkspaceId(30);
    const SERVO_EMBEDDING: TabId = TabId(7);
    const PULL_REQUESTS: TabId = TabId(10);

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn tab(id: u64, title: &str, address: &str) -> Tab {
        Tab {
            id: TabId(id),
            url: url(address),
            title: title.to_owned(),
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            has_view: false,
        }
    }

    fn loose(id: u64, title: &str, address: &str) -> Entry {
        Entry::Tab(tab(id, title, address))
    }

    fn group(id: u64, name: &str, is_collapsed: bool, tabs: Vec<Tab>) -> Entry {
        Entry::Group(TabGroup {
            id: GroupId(id),
            name: name.to_owned(),
            color: GroupColor::Teal,
            is_collapsed,
            tabs,
        })
    }

    fn visit(state: &mut BrowserState, address: &str, title: &str) {
        let visited = url(address);
        state.history.record_visit(&visited);
        state.history.set_title(&visited, title);
    }

    /// The design's screens as a state: Personal on screen showing the pull requests, Work behind
    /// it, Research empty. The history holds three pages no tab shows, and two that are open.
    fn design_state() -> BrowserState {
        let personal = Workspace {
            id: PERSONAL,
            name: "Personal".to_owned(),
            color: WorkspaceColor::Violet,
            active_tab: Some(PULL_REQUESTS),
            pinned: vec![
                group(
                    1,
                    "Homelab",
                    false,
                    vec![
                        tab(2, "Proxmox — pve01", "https://pve01.lan:8006/"),
                        tab(3, "NetBird — Peers", "https://app.netbird.io/peers"),
                    ],
                ),
                loose(
                    4,
                    "NixOS Search — Packages",
                    "https://search.nixos.org/packages",
                ),
                loose(5, "Fonoteca", "https://fonoteca.example/"),
            ],
            tabs: vec![
                group(
                    6,
                    "Browser research",
                    false,
                    vec![
                        tab(
                            7,
                            "Servo — Embedding",
                            "https://servo.org/book/embedding.html",
                        ),
                        tab(
                            8,
                            "CEF — General Usage",
                            "https://cef.example/general-usage",
                        ),
                        tab(
                            9,
                            "WebKitGTK — API reference",
                            "https://webkitgtk.org/reference/",
                        ),
                    ],
                ),
                loose(
                    10,
                    "Pull requests · chris/browser",
                    "https://github.com/chris/browser/pulls",
                ),
                loose(11, "Hacker News", "https://news.ycombinator.com/"),
                loose(
                    12,
                    "Anchor positioning — MDN",
                    "https://developer.mozilla.org/anchor-positioning",
                ),
                group(
                    13,
                    "Reading",
                    true,
                    vec![tab(
                        14,
                        "Browser engine — Wikipedia",
                        "https://en.wikipedia.org/wiki/Browser_engine",
                    )],
                ),
            ],
        };
        let work = Workspace {
            id: WORK,
            name: "Work".to_owned(),
            color: WorkspaceColor::Teal,
            active_tab: Some(TabId(23)),
            pinned: vec![
                loose(21, "Sprint board — Tracker", "https://linear.app/board"),
                loose(
                    22,
                    "Design system — FigCraft",
                    "https://figcraft.example/design-system",
                ),
            ],
            tabs: vec![
                loose(
                    23,
                    "BRW-128 Sidebar tab groups",
                    "https://linear.app/issue/BRW-128",
                ),
                group(
                    24,
                    "Release 2.4",
                    false,
                    vec![
                        tab(
                            25,
                            "Changelog draft — Docs",
                            "https://docs.example/changelog",
                        ),
                        tab(
                            26,
                            "Deploy pipeline #812",
                            "https://github.com/chris/browser/actions/runs/812",
                        ),
                    ],
                ),
            ],
        };
        let research = Workspace {
            id: RESEARCH,
            name: "Research".to_owned(),
            color: WorkspaceColor::Orange,
            active_tab: None,
            pinned: Vec::new(),
            tabs: Vec::new(),
        };
        let mut state = BrowserState {
            active_workspace: PERSONAL,
            next_id: 31,
            workspaces: vec![personal, work, research],
            ..BrowserState::default()
        };
        // Oldest first: the last one recorded is the latest visit.
        visit(
            &mut state,
            "https://github.com/chris/browser/pulls",
            "Pull requests · chris/browser",
        );
        visit(&mut state, "https://servo.org/blog", "");
        visit(
            &mut state,
            "https://servo.org/book/embedding.html",
            "Servo — Embedding",
        );
        visit(
            &mut state,
            "https://servo.org/",
            "Servo, the embeddable web engine",
        );
        visit(
            &mut state,
            "https://search.nixos.org/options?query=services.xserver",
            "services.xserver — NixOS Search",
        );
        assert_eq!(state.validate(), Ok(()));
        state
    }

    /// A first-start state with `count` ungrouped tabs, `Page 1` on top and on screen, and as many
    /// visited pages that no tab shows, `Visited page 1` the latest.
    fn state_with_pages(count: u64) -> BrowserState {
        let mut state = BrowserState::default();
        state.workspaces[0].tabs = (1..=count)
            .map(|number| {
                loose(
                    number,
                    &format!("Page {number}"),
                    &format!("https://t{number}.test/"),
                )
            })
            .collect();
        state.workspaces[0].active_tab = Some(TabId(1));
        state.next_id = count + 1;
        for number in (1..=count).rev() {
            visit(
                &mut state,
                &format!("https://v{number}.test/"),
                &format!("Visited page {number}"),
            );
        }
        assert_eq!(state.validate(), Ok(()));
        state
    }

    fn content(state: &BrowserState, query: &str) -> CommandBarContent {
        command_bar_content(state, query, &SearchTemplate::default())
    }

    /// The results as the command bar shows them: `hint | title`, with ` | shortcut` if any.
    fn listed(state: &BrowserState, query: &str) -> Vec<String> {
        let row = |result: &CommandBarResult| {
            let hint = result.kind.hint().unwrap_or("Command");
            match &result.shortcut {
                Some(shortcut) => format!("{hint} | {} | {shortcut}", result.title),
                None => format!("{hint} | {}", result.title),
            }
        };
        content(state, query).results.iter().map(row).collect()
    }

    fn titles(state: &BrowserState, query: &str, kind: ResultKind) -> Vec<String> {
        let results = content(state, query).results;
        let of_kind = results.into_iter().filter(|result| result.kind == kind);
        of_kind.map(|result| result.title).collect()
    }

    fn choice(state: &BrowserState, query: &str, title: &str) -> Choice {
        let results = content(state, query).results;
        let chosen = results.into_iter().find(|result| result.title == title);
        chosen
            .unwrap_or_else(|| panic!("no result {title:?} for {query:?}"))
            .choice
    }

    /// The typed text with the completion's rest and title behind a bar, as the design draws it.
    fn completed(state: &BrowserState, query: &str) -> Option<String> {
        let completion = content(state, query).completion?;
        Some(format!(
            "{query}|{} — {}",
            completion.rest, completion.title
        ))
    }

    fn command_titles(state: &BrowserState) -> Vec<String> {
        let commands = commands(state).into_iter();
        commands.map(|command| command.title).collect()
    }

    /// The state after choosing the result, which must be an action.
    fn run(state: &BrowserState, query: &str, title: &str) -> BrowserState {
        let Choice::Run(action) = choice(state, query, title) else {
            panic!("{title:?} is not an action");
        };
        let mut state = state.clone();
        state.apply(action);
        assert_eq!(state.validate(), Ok(()));
        state
    }

    #[test]
    fn the_designs_query_lists_the_tab_the_search_and_the_history() {
        let state = design_state();

        assert_eq!(
            listed(&state, "serv"),
            [
                "Switch to tab | Servo — Embedding",
                "Search | serv — search the web",
                "History | services.xserver — NixOS Search",
                "History | Servo, the embeddable web engine",
                "History | servo.org/blog",
            ]
        );
        assert_eq!(
            completed(&state, "serv").as_deref(),
            Some("serv|o.org — Servo, the embeddable web engine")
        );
    }

    #[test]
    fn the_five_kinds_come_in_order() {
        let mut state = design_state();
        state.apply(Action::RenameWorkspace {
            workspace: RESEARCH,
            name: "docs.example".to_owned(),
        });
        visit(&mut state, "https://docs.example/guide", "Guide");

        assert_eq!(
            listed(&state, "docs.example"),
            [
                "Switch to tab | Changelog draft — Docs",
                "Open | docs.example",
                "Search | docs.example — search the web",
                "History | Guide",
                "Command | Switch to docs.example | Ctrl 3",
            ]
        );
    }

    #[test]
    fn commands_match_by_name() {
        let state = design_state();

        // Not every workspace: the switch commands leave the word "workspace" out.
        assert_eq!(
            titles(&state, "WORK", ResultKind::Command),
            ["Switch to Work", "New workspace"]
        );
        assert_eq!(
            titles(&state, "switch to", ResultKind::Command),
            ["Switch to Work", "Switch to Research"]
        );
        assert!(titles(&state, "serv", ResultKind::Command).is_empty());
    }

    #[test]
    fn open_tabs_of_every_workspace_match_with_the_active_workspace_first() {
        let mut state = design_state();

        // The pull requests tab is on screen, so only the Work tab on the same site is listed.
        assert_eq!(
            titles(&state, "github.com", ResultKind::OpenTab),
            ["Deploy pipeline #812"]
        );
        // Sidebar order within a workspace: pinned entries, then ordinary ones; a collapsed
        // group's tabs count too.
        assert_eq!(
            titles(&state, "e", ResultKind::OpenTab),
            [
                "Proxmox — pve01",
                "NetBird — Peers",
                "NixOS Search — Packages",
                "Fonoteca",
                "Servo — Embedding",
            ]
        );
        assert_eq!(
            titles(&state, "engine", ResultKind::OpenTab),
            ["Browser engine — Wikipedia"]
        );

        state.apply(Action::SwitchWorkspace { workspace: WORK });
        assert_eq!(
            titles(&state, "s", ResultKind::OpenTab),
            [
                "Sprint board — Tracker",
                "Design system — FigCraft",
                "Changelog draft — Docs",
                "Deploy pipeline #812",
                "Proxmox — pve01",
            ]
        );
    }

    #[test]
    fn matching_ignores_case_and_reads_title_and_url() {
        let state = design_state();

        assert_eq!(
            titles(&state, "hAcKeR nEwS", ResultKind::OpenTab),
            ["Hacker News"]
        );
        assert_eq!(
            titles(&state, "YCOMBINATOR", ResultKind::OpenTab),
            ["Hacker News"]
        );
        assert_eq!(
            titles(&state, "  hacker news ", ResultKind::OpenTab),
            ["Hacker News"]
        );
        assert_eq!(
            titles(&state, "QUERY=SERVICES", ResultKind::History),
            ["services.xserver — NixOS Search"]
        );
        // The whole text as one piece, in the order typed, with no letters skipped.
        assert!(titles(&state, "news hacker", ResultKind::OpenTab).is_empty());
        assert!(titles(&state, "hcker", ResultKind::OpenTab).is_empty());
    }

    #[test]
    fn typed_text_that_is_a_url_can_be_opened_or_searched() {
        let state = design_state();

        assert_eq!(
            listed(&state, "localhost:8080/admin"),
            [
                "Open | localhost:8080/admin",
                "Search | localhost:8080/admin — search the web",
            ]
        );
        assert_eq!(
            choice(&state, "localhost:8080/admin", "localhost:8080/admin"),
            Choice::Go(Destination::Url(url("http://localhost:8080/admin")))
        );
        assert_eq!(listed(&state, "about:blank")[0], "Open | about:blank");
        assert!(titles(&state, "javascript:alert(1)", ResultKind::Url).is_empty());
    }

    #[test]
    fn typed_text_with_a_password_is_never_offered_as_a_search() {
        let state = design_state();

        for typed in [
            "chris:secret@example.org",
            "https://chris:secret@example.org",
        ] {
            assert_eq!(listed(&state, typed), ["Open | example.org"], "{typed}");
            assert_eq!(
                choice(&state, typed, "example.org"),
                Choice::Go(Destination::Url(url("https://chris:secret@example.org/")))
            );
        }
        assert_eq!(listed(&state, "chris:secret@nas"), ["Open | nas"]);
        for typed in [
            "chris:secret@",
            "chris:secret@example.org is down",
            "https://chris:secret@example.org:x",
            "chris:secret@127.1",
            "ftp://chris:secret@example.org",
            "mailto:chris:secret@example.org",
        ] {
            assert!(listed(&state, typed).is_empty(), "{typed}");
        }
        for typed in [
            "https://example.org/login as chris:secret@example.org",
            "https://chris:sec\tret@example.org",
        ] {
            assert_eq!(titles(&state, typed, ResultKind::Url).len(), 1, "{typed:?}");
            assert!(
                titles(&state, typed, ResultKind::Search).is_empty(),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn typed_text_with_whitespace_and_no_word_with_a_password_is_offered_as_a_search() {
        let state = design_state();

        for typed in [
            "fatal: could not read from git@github.com",
            "Re: mail me at bob@example.com",
        ] {
            assert_eq!(
                listed(&state, typed),
                [format!("Search | {typed} — search the web")]
            );
        }
    }

    #[test]
    fn nothing_typed_lists_the_active_workspaces_tabs_and_the_commands() {
        let state = design_state();
        let expected = [
            "Switch to tab | Proxmox — pve01",
            "Switch to tab | NetBird — Peers",
            "Switch to tab | NixOS Search — Packages",
            "Switch to tab | Fonoteca",
            "Switch to tab | Servo — Embedding",
            "Command | Switch to Work | Ctrl 2",
            "Command | Switch to Research | Ctrl 3",
            "Command | New tab group from open tabs",
            "Command | Close tab",
            "Command | Pin tab",
        ];

        assert_eq!(listed(&state, ""), expected);
        assert_eq!(listed(&state, " \t "), expected);
        assert_eq!(content(&state, "").completion, None);
    }

    #[test]
    fn nothing_typed_in_an_empty_workspace_lists_only_commands() {
        let mut state = design_state();
        state.apply(Action::SwitchWorkspace {
            workspace: RESEARCH,
        });

        assert_eq!(
            listed(&state, ""),
            [
                "Command | Switch to Personal | Ctrl 1",
                "Command | Switch to Work | Ctrl 2",
                "Command | New workspace",
            ]
        );
    }

    #[test]
    fn each_kind_is_capped() {
        let state = state_with_pages(MAX_RESULTS_PER_KIND as u64 + 3);

        // Page 1 is on screen, so the tabs start at Page 2.
        assert_eq!(
            listed(&state, "page"),
            [
                "Switch to tab | Page 2",
                "Switch to tab | Page 3",
                "Switch to tab | Page 4",
                "Switch to tab | Page 5",
                "Switch to tab | Page 6",
                "Search | page — search the web",
                "History | Visited page 1",
                "History | Visited page 2",
                "History | Visited page 3",
                "History | Visited page 4",
                "History | Visited page 5",
                "Command | Reload page",
            ]
        );
        assert_eq!(
            titles(&state, "", ResultKind::OpenTab).len(),
            MAX_RESULTS_PER_KIND
        );
        // Ten more workspaces give more switch commands than the cap.
        let mut crowded = state.clone();
        for _ in 0..10 {
            crowded = run(&crowded, "new workspace", "New workspace");
        }
        assert_eq!(
            titles(&crowded, "", ResultKind::Command).len(),
            MAX_RESULTS_PER_KIND
        );
        assert_eq!(
            titles(&crowded, "switch", ResultKind::Command).len(),
            MAX_RESULTS_PER_KIND
        );
    }

    #[test]
    fn history_leaves_out_open_pages_and_the_typed_url() {
        let state = design_state();

        // Visited and still open: the embedding page is a tab result only.
        assert_eq!(
            titles(&state, "embedding", ResultKind::OpenTab),
            ["Servo — Embedding"]
        );
        assert!(titles(&state, "embedding", ResultKind::History).is_empty());
        // The page on screen is neither: only the search is left.
        assert_eq!(
            listed(&state, "pull requests"),
            ["Search | pull requests — search the web"]
        );
        assert_eq!(
            listed(&state, "servo.org/blog"),
            [
                "Open | servo.org/blog",
                "Search | servo.org/blog — search the web",
            ]
        );
        assert_eq!(
            titles(&state, "servo", ResultKind::History),
            ["Servo, the embeddable web engine", "servo.org/blog"]
        );
    }

    #[test]
    fn a_page_without_a_title_is_listed_by_its_address() {
        let mut state = design_state();
        state.workspaces[1]
            .tabs
            .push(loose(27, "", "https://www.example.org/docs?page=2#intro"));
        state.workspaces[1].tabs.push(loose(28, "", "about:blank"));

        assert_eq!(
            titles(&state, "example.org/docs", ResultKind::OpenTab),
            ["example.org/docs?page=2#intro"]
        );
        assert_eq!(
            titles(&state, "about:bl", ResultKind::OpenTab),
            ["about:blank"]
        );
    }

    #[test]
    fn choosing_a_page_result_switches_tab_or_goes_to_its_url() {
        let state = design_state();

        assert_eq!(
            choice(&state, "serv", "Servo — Embedding"),
            Choice::Run(Action::ActivateTab {
                tab: SERVO_EMBEDDING
            })
        );
        assert_eq!(
            choice(&state, "serv", "serv — search the web"),
            Choice::Go(Destination::Search(url("https://duckduckgo.com/?q=serv")))
        );
        assert_eq!(
            choice(&state, " Two Words ", "Two Words — search the web"),
            Choice::Go(Destination::Search(url(
                "https://duckduckgo.com/?q=Two%20Words"
            )))
        );
        assert_eq!(
            choice(&state, "serv", "servo.org/blog"),
            Choice::Go(Destination::Url(url("https://servo.org/blog")))
        );
        // A tab of another workspace: the action brings its workspace on screen.
        let switched = run(&state, "deploy", "Deploy pipeline #812");
        assert_eq!(switched.active_workspace, WORK);
        assert_eq!(switched.active_tab().map(|tab| tab.id), Some(TabId(26)));
    }

    #[test]
    fn workspace_commands_switch_and_create() {
        let state = design_state();

        assert_eq!(
            run(&state, "switch", "Switch to Research").active_workspace,
            RESEARCH
        );
        let created = run(&state, "new w", "New workspace");
        let fourth = created.active_workspace();
        assert_eq!(created.workspaces.len(), 4);
        assert_eq!(fourth.name, "Workspace 4");
        // The colours go round: the fourth workspace gets the first again.
        assert_eq!(fourth.color, WorkspaceColor::Violet);
        let created_again = run(&created, "new w", "New workspace");
        let fifth = created_again.active_workspace();
        assert_eq!(fifth.name, "Workspace 5");
        assert_eq!(fifth.color, WorkspaceColor::Teal);
    }

    #[test]
    fn the_new_workspace_action_is_what_the_command_runs() {
        let state = design_state();

        assert_eq!(
            choice(&state, "new w", "New workspace"),
            Choice::Run(new_workspace(&state))
        );
    }

    #[test]
    fn a_workspace_has_a_shortcut_by_its_place_in_the_list() {
        assert_eq!(workspace_shortcut(0).as_deref(), Some("Ctrl 1"));
        assert_eq!(workspace_shortcut(8).as_deref(), Some("Ctrl 9"));
        assert_eq!(workspace_shortcut(WORKSPACES_WITH_A_SHORTCUT), None);
    }

    #[test]
    fn only_the_first_nine_workspaces_have_a_shortcut() {
        let mut state = design_state();
        for _ in 0..8 {
            state = run(&state, "new w", "New workspace");
        }
        state.apply(Action::SwitchWorkspace {
            workspace: PERSONAL,
        });
        let shortcut = |title: &str| {
            let results = content(&state, title).results;
            let command = results.into_iter().find(|result| result.title == title);
            command.unwrap().shortcut
        };

        assert_eq!(shortcut("Switch to Work").as_deref(), Some("Ctrl 2"));
        assert_eq!(shortcut("Switch to Workspace 9").as_deref(), Some("Ctrl 9"));
        assert_eq!(shortcut("Switch to Workspace 10"), None);
        assert_eq!(shortcut("Switch to Workspace 11"), None);
        assert_eq!(shortcut("New workspace"), None);
    }

    #[test]
    fn new_tab_group_gathers_the_ungrouped_ordinary_tabs() {
        let state = design_state();
        let title = "New tab group from open tabs";

        assert_eq!(
            choice(&state, "group", title),
            Choice::Run(Action::CreateGroup {
                name: "New group".to_owned(),
                // Three groups are there, so the fourth colour is next.
                color: GroupColor::Blue,
                tabs: vec![TabId(10), TabId(11), TabId(12)],
            })
        );
        let grouped = run(&state, "group", title);
        let entries: Vec<&str> = grouped
            .active_workspace()
            .tabs
            .iter()
            .map(|entry| entry.group().map_or("tab", |group| group.name.as_str()))
            .collect();
        assert_eq!(entries, ["Browser research", "New group", "Reading"]);
        assert_eq!(grouped.active_workspace().pinned.len(), 3);
        // Nothing is left to group, so the command is gone.
        assert!(titles(&grouped, "group", ResultKind::Command).is_empty());
    }

    #[test]
    fn tab_commands_follow_the_tab_on_screen() {
        let mut state = design_state();
        let report_history = |state: &mut BrowserState, can_go_back, can_go_forward| {
            state.apply(Action::PageChanged {
                tab: PULL_REQUESTS,
                change: PageChange::History {
                    can_go_back,
                    can_go_forward,
                },
            });
        };

        assert_eq!(
            command_titles(&state),
            [
                "Switch to Work",
                "Switch to Research",
                "New tab group from open tabs",
                "Close tab",
                "Pin tab",
                "Reload page",
                "New workspace",
            ]
        );
        assert_eq!(
            choice(&state, "close", "Close tab"),
            Choice::Run(Action::CloseTab { tab: PULL_REQUESTS })
        );
        assert_eq!(
            choice(&state, "reload", "Reload page"),
            Choice::Run(Action::Navigate(Navigation::Reload))
        );

        report_history(&mut state, true, false);
        assert_eq!(
            command_titles(&state)[5..],
            ["Reload page", "Go back", "New workspace"]
        );
        assert_eq!(
            choice(&state, "go ", "Go back"),
            Choice::Run(Action::Navigate(Navigation::Back))
        );
        report_history(&mut state, false, true);
        assert_eq!(
            command_titles(&state)[5..],
            ["Reload page", "Go forward", "New workspace"]
        );
        assert_eq!(
            choice(&state, "go ", "Go forward"),
            Choice::Run(Action::Navigate(Navigation::Forward))
        );

        let pinned = run(&state, "pin", "Pin tab");
        assert_eq!(command_titles(&pinned)[3..5], ["Close tab", "Unpin tab"]);
        assert_eq!(
            choice(&pinned, "pin", "Unpin tab"),
            Choice::Run(Action::UnpinTab { tab: PULL_REQUESTS })
        );
        assert_eq!(
            command_titles(&run(&pinned, "pin", "Unpin tab"))[4],
            "Pin tab"
        );
        // A tab inside a pinned group counts as pinned.
        let in_pinned_group = run(&state, "proxmox", "Proxmox — pve01");
        assert_eq!(command_titles(&in_pinned_group)[4], "Unpin tab");

        // No tab on screen: only what needs none.
        state.apply(Action::SwitchWorkspace {
            workspace: RESEARCH,
        });
        assert_eq!(
            command_titles(&state),
            ["Switch to Personal", "Switch to Work", "New workspace"]
        );
    }

    #[test]
    fn the_completion_prefers_a_front_page_then_tabs_then_history() {
        let mut state = design_state();

        // The embedding tab ranks first, but servo.org itself was visited.
        assert_eq!(
            content(&state, "serv").completion,
            Some(Completion {
                rest: "o.org".to_owned(),
                title: "Servo, the embeddable web engine".to_owned(),
                url: url("https://servo.org/"),
            })
        );
        // No front page known: the first open tab on the site, before any visited page.
        visit(&mut state, "https://github.com/explore", "Explore");
        assert_eq!(
            completed(&state, "git").as_deref(),
            Some("git|hub.com/chris/browser/pulls — Pull requests · chris/browser")
        );
        // A tab of a workspace that is not on screen still comes before a later visit.
        visit(&mut state, "https://linear.app/settings", "Settings");
        assert_eq!(
            completed(&state, "lin").as_deref(),
            Some("lin|ear.app/board — Sprint board — Tracker")
        );
        // Only visited: the latest visit, title or not.
        visit(&mut state, "https://old.example/b", "Older");
        visit(&mut state, "https://old.example/a", "");
        assert_eq!(
            completed(&state, "old").as_deref(),
            Some("old|.example/a — ")
        );
    }

    #[test]
    fn the_completion_reads_the_host_as_the_address_bar_shows_it() {
        let mut state = design_state();
        visit(&mut state, "https://www.example.org/", "Example");
        visit(&mut state, "http://nas.lan:5000/", "NAS");

        assert_eq!(
            completed(&state, "exa").as_deref(),
            Some("exa|mple.org — Example")
        );
        assert_eq!(content(&state, "www.exa").completion, None);
        assert_eq!(
            completed(&state, "nas").as_deref(),
            Some("nas|.lan:5000 — NAS")
        );
        // The scheme the page was visited with is kept, where typing the host would guess https.
        let nas = content(&state, "nas.lan:5").completion.unwrap();
        assert_eq!(nas.url, url("http://nas.lan:5000/"));
        assert_eq!(
            completed(&state, "pve01.lan:8006").as_deref(),
            Some("pve01.lan:8006| — Proxmox — pve01")
        );
    }

    #[test]
    fn the_completion_ignores_case_and_leading_space() {
        let state = design_state();

        assert_eq!(
            completed(&state, "SeRv").as_deref(),
            Some("SeRv|o.org — Servo, the embeddable web engine")
        );
        assert_eq!(
            completed(&state, "  serv").as_deref(),
            Some("  serv|o.org — Servo, the embeddable web engine")
        );
        // The Kelvin sign lowercases to a shorter "k": the rest is still cut where the host
        // continues.
        let mut state = state;
        visit(&mut state, "https://kiwi.example/", "Kiwi");
        assert_eq!(
            completed(&state, "\u{212A}iw").as_deref(),
            Some("\u{212A}iw|i.example — Kiwi")
        );
    }

    #[test]
    fn there_is_no_completion_unless_a_host_starts_with_the_text() {
        let mut state = design_state();
        state.workspaces[1]
            .tabs
            .push(loose(27, "Blank", "about:blank"));
        state.workspaces[1]
            .tabs
            .push(loose(28, "Notes", "file:///home/chris/notes.txt"));

        for query in [
            "",
            "   ",
            "ervo",
            "org",
            "serv ",
            "servo.org/",
            "servo.org/bl",
            "https://serv",
            "embed",
            "about",
            "file",
            "home",
            "servox",
        ] {
            assert_eq!(content(&state, query).completion, None, "{query:?}");
        }
    }

    #[test]
    fn every_start_of_every_title_and_address_gives_sound_content() {
        let mut state = design_state();
        state.apply(Action::Start);
        let pages = state
            .workspaces
            .iter()
            .flat_map(Workspace::all_tabs)
            .map(|tab| (&tab.url, &tab.title));
        let visits = state.history.visits().iter();
        let texts: Vec<String> = pages
            .chain(visits.map(|visit| (&visit.url, &visit.title)))
            .flat_map(|(url, title)| [url.to_string(), page_address(url), title.to_uppercase()])
            .collect();
        let queries = texts.iter().flat_map(|text| {
            text.char_indices()
                .map(move |(end, character)| &text[..end + character.len_utf8()])
        });

        for query in queries {
            let content = content(&state, query);
            let kinds: Vec<u8> = content.results.iter().map(|r| r.kind as u8).collect();
            assert!(kinds.is_sorted(), "{query:?}: {kinds:?}");
            for kind in 0..=ResultKind::Command as u8 {
                let count = kinds.iter().filter(|listed| **listed == kind).count();
                assert!(count <= MAX_RESULTS_PER_KIND, "{query:?}: {kinds:?}");
            }
            assert_eq!(
                kinds
                    .iter()
                    .filter(|kind| **kind == ResultKind::Search as u8)
                    .count(),
                1,
                "{query:?}"
            );
            for result in &content.results {
                assert!(!result.title.is_empty(), "{query:?}");
                assert_ne!(result.choice, Choice::Go(Destination::Empty), "{query:?}");
                if let Choice::Run(action) = &result.choice {
                    let mut after = state.clone();
                    assert_ne!(after.apply(action.clone()), [], "{query:?}: {action:?}");
                    assert_eq!(after.validate(), Ok(()), "{query:?}: {action:?}");
                }
            }
            if let Some(completion) = content.completion {
                let completed = format!("{}{}", query.to_lowercase(), completion.rest);
                assert_eq!(completed, page_address(&completion.url), "{query:?}");
            }
        }
    }
}
