//! Moving the selection through the rows of an overlay with the up and down keys.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
}

/// The row one step from the selected one among `row_count` rows. The ends meet: a step past
/// the last row goes to the first, and back. With nothing selected the first step goes to the
/// first row, or to the last when it goes up.
pub fn stepped(selected: Option<usize>, row_count: usize, step: Step) -> Option<usize> {
    let last = row_count.checked_sub(1)?;
    Some(match (selected, step) {
        (None, Step::Next) => 0,
        (None, Step::Previous) => last,
        (Some(selected), Step::Next) if selected >= last => 0,
        (Some(selected), Step::Next) => selected + 1,
        (Some(0), Step::Previous) => last,
        (Some(selected), Step::Previous) => (selected - 1).min(last),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_moves_to_the_neighbouring_row() {
        assert_eq!(stepped(Some(1), 3, Step::Next), Some(2));
        assert_eq!(stepped(Some(1), 3, Step::Previous), Some(0));
    }

    #[test]
    fn the_ends_of_the_list_meet() {
        assert_eq!(stepped(Some(2), 3, Step::Next), Some(0));
        assert_eq!(stepped(Some(0), 3, Step::Previous), Some(2));
    }

    #[test]
    fn the_first_step_selects_the_row_at_the_end_it_comes_from() {
        assert_eq!(stepped(None, 3, Step::Next), Some(0));
        assert_eq!(stepped(None, 3, Step::Previous), Some(2));
    }

    #[test]
    fn a_list_without_rows_has_no_selection() {
        assert_eq!(stepped(None, 0, Step::Next), None);
        assert_eq!(stepped(Some(4), 0, Step::Previous), None);
    }

    #[test]
    fn a_selection_past_the_end_comes_back_into_the_list() {
        assert_eq!(stepped(Some(7), 3, Step::Next), Some(0));
        assert_eq!(stepped(Some(7), 3, Step::Previous), Some(2));
    }
}
