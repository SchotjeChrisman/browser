//! Which tab Ctrl+Tab and Ctrl+Shift+Tab go to.

use browser_core::model::{TabId, Workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

/// The tab one row below or above the active one in the sidebar, going round at the ends. Tabs
/// in collapsed groups are not in the sidebar and are passed over.
pub fn neighbour(workspace: &Workspace, direction: Direction) -> Option<TabId> {
    let tabs: Vec<TabId> = workspace.visible_tabs().map(|tab| tab.id).collect();
    let active = tabs
        .iter()
        .position(|tab| Some(*tab) == workspace.active_tab)?;
    let step = match direction {
        Direction::Next => 1,
        Direction::Previous => tabs.len() - 1,
    };
    Some(tabs[(active + step) % tabs.len()])
}

#[cfg(test)]
mod tests {
    use browser_core::model::BrowserState;
    use browser_core::state::Action;
    use url::Url;

    use super::*;

    /// Tabs 1 to `count`, opened one after the other, so the sidebar lists the last one first.
    fn workspace_with_tabs(count: u64) -> BrowserState {
        let mut state = BrowserState::default();
        for number in 1..=count {
            let url = Url::parse(&format!("https://t{number}.test/")).unwrap();
            state.apply(Action::OpenTab { url, group: None });
        }
        state
    }

    fn neighbour_of(state: &mut BrowserState, active: u64, direction: Direction) -> Option<TabId> {
        state.apply(Action::ActivateTab { tab: TabId(active) });
        neighbour(state.active_workspace(), direction)
    }

    #[test]
    fn next_is_the_row_below_and_previous_the_row_above() {
        let mut state = workspace_with_tabs(3);

        assert_eq!(neighbour_of(&mut state, 2, Direction::Next), Some(TabId(1)));
        assert_eq!(
            neighbour_of(&mut state, 2, Direction::Previous),
            Some(TabId(3))
        );
    }

    #[test]
    fn the_ends_go_round() {
        let mut state = workspace_with_tabs(3);

        assert_eq!(neighbour_of(&mut state, 1, Direction::Next), Some(TabId(3)));
        assert_eq!(
            neighbour_of(&mut state, 3, Direction::Previous),
            Some(TabId(1))
        );
    }

    #[test]
    fn a_single_tab_is_its_own_neighbour() {
        let mut state = workspace_with_tabs(1);

        assert_eq!(neighbour_of(&mut state, 1, Direction::Next), Some(TabId(1)));
    }

    #[test]
    fn a_workspace_without_tabs_has_no_neighbour() {
        let state = BrowserState::default();

        assert_eq!(neighbour(state.active_workspace(), Direction::Next), None);
    }
}
