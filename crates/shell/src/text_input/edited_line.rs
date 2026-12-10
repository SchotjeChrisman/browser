//! The text of a single-line input with its selection, as plain data: every edit and caret
//! movement happens here, without a window.
//!
//! Offsets count bytes and always sit between two characters. An offset given from outside is
//! moved back to the nearest such place, so that a wrong one cannot split a character.

use std::ops::Range;

/// Where a key takes the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditedLine {
    text: String,
    selection: Range<usize>,
    /// The caret is at the selection's start instead of its end.
    is_selection_reversed: bool,
    /// The text an input method is still composing.
    marked: Option<Range<usize>>,
}

impl EditedLine {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    pub fn is_selection_reversed(&self) -> bool {
        self.is_selection_reversed
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn caret(&self) -> usize {
        if self.is_selection_reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// Puts `text` in place of everything, with the caret after it.
    pub fn set_text(&mut self, text: &str) {
        self.replace(Some(0..self.text.len()), text);
    }

    pub fn move_to(&mut self, offset: usize) {
        let offset = self.on_character_boundary(offset);
        self.selection = offset..offset;
        self.is_selection_reversed = false;
    }

    /// Moves the caret and leaves the selection's other end where it is.
    pub fn select_to(&mut self, offset: usize) {
        let caret = self.on_character_boundary(offset);
        let anchor = if self.is_selection_reversed {
            self.selection.end
        } else {
            self.selection.start
        };
        self.selection = caret.min(anchor)..caret.max(anchor);
        self.is_selection_reversed = caret < anchor;
    }

    /// Selects `range` with the caret at its end.
    pub fn select(&mut self, range: Range<usize>) {
        self.move_to(range.start);
        self.select_to(range.end);
    }

    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Moves the caret and drops the selection. With text selected, Left and Right go to the
    /// selection's edge instead of one character further.
    pub fn move_by(&mut self, movement: Movement) {
        let target = match movement {
            Movement::Left if !self.selection.is_empty() => self.selection.start,
            Movement::Right if !self.selection.is_empty() => self.selection.end,
            _ => self.target_of(movement),
        };
        self.move_to(target);
    }

    pub fn select_by(&mut self, movement: Movement) {
        self.select_to(self.target_of(movement));
    }

    /// Deletes the selection, or with nothing selected what `movement` would pass over. Says
    /// whether the text changed.
    pub fn delete(&mut self, movement: Movement) -> bool {
        if self.selection.is_empty() {
            self.select_by(movement);
        }
        let has_something_to_delete = !self.selection.is_empty();
        self.replace(None, "");
        has_something_to_delete
    }

    /// Puts `new_text` in place of `range`, or else of the text being composed, or else of the
    /// selection, with the caret after it. Line breaks become spaces, since the input has one
    /// line. Returns where the new text is.
    pub fn replace(&mut self, range: Option<Range<usize>>, new_text: &str) -> Range<usize> {
        let range = range
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        let end = self.on_character_boundary(range.end);
        let range = self.on_character_boundary(range.start).min(end)..end;
        let new_text = single_line(new_text);
        self.text.replace_range(range.clone(), &new_text);
        self.marked = None;
        let inserted = range.start..range.start + new_text.len();
        self.move_to(inserted.end);
        inserted
    }

    /// Marks `range` as the text an input method is composing; an empty range marks nothing.
    pub fn mark(&mut self, range: Range<usize>) {
        self.marked = (!range.is_empty()).then_some(range);
    }

    pub fn unmark(&mut self) {
        self.marked = None;
    }

    pub fn offset_to_utf16(&self, offset: usize) -> usize {
        self.text[..self.on_character_boundary(offset)]
            .encode_utf16()
            .count()
    }

    /// The offset of the character that starts at `utf16_offset`, or of the text's end when
    /// there are fewer UTF-16 units than that.
    pub fn offset_from_utf16(&self, utf16_offset: usize) -> usize {
        let mut utf16_units_before = 0;
        for (offset, character) in self.text.char_indices() {
            if utf16_units_before >= utf16_offset {
                return offset;
            }
            utf16_units_before += character.len_utf16();
        }
        self.text.len()
    }

    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    pub fn range_from_utf16(&self, utf16_range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(utf16_range.start)..self.offset_from_utf16(utf16_range.end)
    }

    fn target_of(&self, movement: Movement) -> usize {
        let caret = self.caret();
        match movement {
            Movement::Left => self.previous_character(caret),
            Movement::Right => self.next_character(caret),
            Movement::WordLeft => self.previous_word_start(caret),
            Movement::WordRight => self.next_word_end(caret),
            Movement::Start => 0,
            Movement::End => self.text.len(),
        }
    }

    // ponytail: steps by code point, so an accent typed as a combining mark or a family emoji
    // takes several key presses. The unicode-segmentation crate gives grapheme clusters when
    // that matters.
    fn previous_character(&self, offset: usize) -> usize {
        let before = self.text[..offset].char_indices().next_back();
        before.map_or(0, |(start, _)| start)
    }

    fn next_character(&self, offset: usize) -> usize {
        let character = self.text[offset..].chars().next();
        offset + character.map_or(0, char::len_utf8)
    }

    /// The start of the word the caret is in or after: back over what separates words, then
    /// over the word.
    fn previous_word_start(&self, offset: usize) -> usize {
        let before = &self.text[..offset];
        let word_end = before.trim_end_matches(is_word_separator).len();
        let word_start = before[..word_end].rfind(is_word_separator);
        word_start.map_or(0, |separator| self.next_character(separator))
    }

    /// The end of the word the caret is in or before, mirroring [`Self::previous_word_start`].
    fn next_word_end(&self, offset: usize) -> usize {
        let after = &self.text[offset..];
        let word = after.trim_start_matches(is_word_separator);
        let word_start = self.text.len() - word.len();
        let word_length = word.find(is_word_separator).unwrap_or(word.len());
        word_start + word_length
    }

    fn on_character_boundary(&self, offset: usize) -> usize {
        self.text.floor_char_boundary(offset.min(self.text.len()))
    }
}

/// `text` with a space for every line break, as an input of one line can show it.
pub fn single_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// Letters and digits make words; the dots, slashes and dashes of an address separate them.
fn is_word_separator(character: char) -> bool {
    !character.is_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> EditedLine {
        let mut line = EditedLine::default();
        line.set_text(text);
        line
    }

    /// The line with `[` and `]` around the selection and `|` for the caret.
    fn shown(line: &EditedLine) -> String {
        let mut shown = line.text().to_owned();
        let selection = line.selection();
        if selection.is_empty() {
            shown.insert(selection.start, '|');
            return shown;
        }
        let (start, end) = if line.is_selection_reversed() {
            ("|[", "]")
        } else {
            ("[", "]|")
        };
        shown.insert_str(selection.end, end);
        shown.insert_str(selection.start, start);
        shown
    }

    fn moved(text: &str, from: usize, movement: Movement) -> String {
        let mut line = line(text);
        line.move_to(from);
        line.move_by(movement);
        shown(&line)
    }

    #[test]
    fn setting_the_text_puts_the_caret_after_it() {
        assert_eq!(shown(&line("servo.org")), "servo.org|");
        assert_eq!(shown(&line("")), "|");
    }

    #[test]
    fn setting_the_text_replaces_what_was_there_and_drops_the_selection() {
        let mut line = line("servo.org");
        line.select_all();
        line.set_text("nix");
        assert_eq!(shown(&line), "nix|");
    }

    #[test]
    fn left_and_right_step_over_whole_characters() {
        assert_eq!(moved("aé🙂z", 1, Movement::Right), "aé|🙂z");
        assert_eq!(moved("aé🙂z", 3, Movement::Right), "aé🙂|z");
        assert_eq!(moved("aé🙂z", 7, Movement::Left), "aé|🙂z");
        assert_eq!(moved("aé🙂z", 3, Movement::Left), "a|é🙂z");
    }

    #[test]
    fn the_caret_stops_at_both_ends() {
        assert_eq!(moved("ab", 0, Movement::Left), "|ab");
        assert_eq!(moved("ab", 2, Movement::Right), "ab|");
        assert_eq!(moved("ab", 0, Movement::WordLeft), "|ab");
        assert_eq!(moved("ab", 2, Movement::WordRight), "ab|");
        assert_eq!(moved("", 0, Movement::Left), "|");
        assert_eq!(moved("", 0, Movement::WordRight), "|");
    }

    #[test]
    fn start_and_end_go_to_the_ends() {
        assert_eq!(moved("servo.org", 4, Movement::Start), "|servo.org");
        assert_eq!(moved("servo.org", 4, Movement::End), "servo.org|");
    }

    #[test]
    fn word_movement_stops_at_the_parts_of_an_address() {
        let address = "docs.servo.org/book";
        assert_eq!(
            moved(address, 19, Movement::WordLeft),
            "docs.servo.org/|book"
        );
        assert_eq!(
            moved(address, 15, Movement::WordLeft),
            "docs.servo.|org/book"
        );
        assert_eq!(
            moved(address, 8, Movement::WordLeft),
            "docs.|servo.org/book"
        );
        assert_eq!(
            moved(address, 0, Movement::WordRight),
            "docs|.servo.org/book"
        );
        assert_eq!(
            moved(address, 4, Movement::WordRight),
            "docs.servo|.org/book"
        );
        assert_eq!(
            moved(address, 7, Movement::WordRight),
            "docs.servo|.org/book"
        );
    }

    #[test]
    fn word_movement_passes_several_separators_and_other_scripts() {
        assert_eq!(
            moved("über  uns — 漢字", 0, Movement::WordRight),
            "über|  uns — 漢字"
        );
        assert_eq!(
            moved("über  uns — 漢字", 5, Movement::WordRight),
            "über  uns| — 漢字"
        );
        assert_eq!(
            moved("über  uns — 漢字", 10, Movement::WordRight),
            "über  uns — 漢字|"
        );
        assert_eq!(
            moved("über  uns — 漢字", 21, Movement::WordLeft),
            "über  uns — |漢字"
        );
        assert_eq!(
            moved("über  uns — 漢字", 15, Movement::WordLeft),
            "über  |uns — 漢字"
        );
        assert_eq!(moved("a  ", 3, Movement::WordLeft), "|a  ");
        assert_eq!(moved("  a", 0, Movement::WordRight), "  a|");
        assert_eq!(moved("...", 3, Movement::WordLeft), "|...");
        assert_eq!(moved("...", 0, Movement::WordRight), "...|");
    }

    #[test]
    fn selecting_keeps_the_other_end_in_place() {
        let mut line = line("servo");
        line.move_to(2);
        line.select_by(Movement::Right);
        line.select_by(Movement::Right);
        assert_eq!(shown(&line), "se[rv]|o");
        assert_eq!(line.selected_text(), "rv");
        line.select_by(Movement::Left);
        assert_eq!(shown(&line), "se[r]|vo");
    }

    #[test]
    fn a_selection_turns_round_when_the_caret_crosses_its_other_end() {
        let mut line = line("servo");
        line.move_to(2);
        line.select_by(Movement::Right);
        line.select_by(Movement::Left);
        assert_eq!(shown(&line), "se|rvo");
        line.select_by(Movement::Left);
        assert_eq!(shown(&line), "s|[e]rvo");
        assert_eq!(line.caret(), 1);
        line.select_by(Movement::End);
        assert_eq!(shown(&line), "se[rvo]|");
        line.select_by(Movement::Start);
        assert_eq!(shown(&line), "|[se]rvo");
    }

    #[test]
    fn selecting_by_word_and_to_the_ends() {
        let mut line = line("docs.servo.org");
        line.move_to(7);
        line.select_by(Movement::WordLeft);
        assert_eq!(shown(&line), "docs.|[se]rvo.org");
        line.select_by(Movement::WordRight);
        assert_eq!(shown(&line), "docs.se[rvo]|.org");
        line.select_by(Movement::End);
        assert_eq!(shown(&line), "docs.se[rvo.org]|");
    }

    #[test]
    fn left_and_right_leave_a_selection_at_its_edge() {
        let mut line = line("servo");
        line.select(1..4);
        line.move_by(Movement::Left);
        assert_eq!(shown(&line), "s|ervo");
        line.select(1..4);
        line.move_by(Movement::Right);
        assert_eq!(shown(&line), "serv|o");
    }

    #[test]
    fn other_movements_leave_a_selection_from_the_caret() {
        let mut line = line("docs.servo.org");
        line.select(5..7);
        line.move_by(Movement::WordRight);
        assert_eq!(shown(&line), "docs.servo|.org");
        line.select(5..7);
        line.move_by(Movement::Start);
        assert_eq!(shown(&line), "|docs.servo.org");
    }

    #[test]
    fn select_all_selects_everything_with_the_caret_at_the_end() {
        let mut line = line("servo");
        line.move_to(2);
        line.select_all();
        assert_eq!(shown(&line), "[servo]|");
        let mut empty = EditedLine::default();
        empty.select_all();
        assert_eq!(shown(&empty), "|");
    }

    #[test]
    fn selecting_by_mouse_goes_either_way_from_where_it_started() {
        let mut line = line("servo");
        line.move_to(3);
        line.select_to(5);
        assert_eq!(shown(&line), "ser[vo]|");
        line.select_to(1);
        assert_eq!(shown(&line), "s|[er]vo");
        line.select_to(3);
        assert_eq!(shown(&line), "ser|vo");
    }

    #[test]
    fn typing_goes_in_at_the_caret() {
        let mut line = line("sero");
        line.move_to(3);
        assert_eq!(line.replace(None, "v"), 3..4);
        assert_eq!(shown(&line), "serv|o");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut line = line("servo.org");
        line.select(0..5);
        line.replace(None, "nix");
        assert_eq!(shown(&line), "nix|.org");
    }

    #[test]
    fn replacing_a_given_range_ignores_the_selection() {
        let mut line = line("servo.org");
        line.select(0..5);
        assert_eq!(line.replace(Some(6..9), "dev"), 6..9);
        assert_eq!(shown(&line), "servo.dev|");
    }

    #[test]
    fn pasted_line_breaks_become_spaces() {
        let mut line = line("");
        line.replace(None, "one\ntwo\r\nthree");
        assert_eq!(line.text(), "one two  three");
        line.set_text("a\nb");
        assert_eq!(line.text(), "a b");
    }

    #[test]
    fn backspace_and_delete_take_one_character() {
        let mut line = line("aé🙂z");
        line.move_to(7);
        assert!(line.delete(Movement::Left));
        assert_eq!(shown(&line), "aé|z");
        assert!(line.delete(Movement::Left));
        assert_eq!(shown(&line), "a|z");
        assert!(line.delete(Movement::Right));
        assert_eq!(shown(&line), "a|");
    }

    #[test]
    fn deleting_at_an_end_changes_nothing() {
        let mut line = line("ab");
        assert!(!line.delete(Movement::Right));
        line.move_to(0);
        assert!(!line.delete(Movement::Left));
        assert_eq!(shown(&line), "|ab");
        assert!(!EditedLine::default().delete(Movement::Left));
    }

    #[test]
    fn deleting_with_a_selection_takes_the_selection_only() {
        let mut line = line("servo.org");
        line.select(5..9);
        assert!(line.delete(Movement::Left));
        assert_eq!(shown(&line), "servo|");
        line.select(1..3);
        assert!(line.delete(Movement::Right));
        assert_eq!(shown(&line), "s|vo");
    }

    #[test]
    fn deleting_can_take_a_word() {
        let mut line = line("docs.servo.org");
        assert!(line.delete(Movement::WordLeft));
        assert_eq!(shown(&line), "docs.servo.|");
    }

    #[test]
    fn an_offset_past_the_end_or_inside_a_character_is_moved_back() {
        let mut line = line("aé🙂");
        line.move_to(99);
        assert_eq!(shown(&line), "aé🙂|");
        line.move_to(2);
        assert_eq!(shown(&line), "a|é🙂");
        line.select_to(5);
        assert_eq!(shown(&line), "a[é]|🙂");
        line.replace(Some(4..50), "z");
        assert_eq!(shown(&line), "aéz|");
    }

    #[test]
    fn a_range_given_back_to_front_replaces_nothing_and_inserts_at_its_end() {
        let mut line = line("servo");
        #[expect(clippy::reversed_empty_ranges, reason = "an input method may send one")]
        line.replace(Some(4..2), "-");
        assert_eq!(shown(&line), "se-|rvo");
    }

    #[test]
    fn composed_text_is_marked_and_replaced_by_the_next_edit() {
        let mut line = line("ab");
        line.move_to(1);
        let composing = line.replace(None, "ka");
        line.mark(composing);
        assert_eq!(line.marked(), Some(1..3));
        let composing = line.replace(None, "か");
        line.mark(composing);
        assert_eq!(line.text(), "aかb");
        assert_eq!(line.marked(), Some(1..4));
        line.replace(None, "蚊");
        assert_eq!(shown(&line), "a蚊|b");
        assert_eq!(line.marked(), None);
    }

    #[test]
    fn marking_nothing_and_unmarking_leave_no_mark() {
        let mut line = line("ab");
        line.mark(1..1);
        assert_eq!(line.marked(), None);
        line.mark(0..2);
        line.unmark();
        assert_eq!(line.marked(), None);
        assert_eq!(line.text(), "ab");
    }

    #[test]
    fn utf16_offsets_count_two_for_characters_outside_the_basic_plane() {
        let line = line("e🙂漢");
        assert_eq!(line.offset_to_utf16(0), 0);
        assert_eq!(line.offset_to_utf16(1), 1);
        assert_eq!(line.offset_to_utf16(5), 3);
        assert_eq!(line.offset_to_utf16(8), 4);
        assert_eq!(line.range_to_utf16(&(1..8)), 1..4);
        assert_eq!(line.offset_from_utf16(0), 0);
        assert_eq!(line.offset_from_utf16(1), 1);
        assert_eq!(line.offset_from_utf16(3), 5);
        assert_eq!(line.offset_from_utf16(4), 8);
        assert_eq!(line.range_from_utf16(&(1..3)), 1..5);
    }

    #[test]
    fn a_utf16_offset_inside_a_character_or_past_the_end_goes_to_the_next_boundary() {
        let line = line("e🙂漢");
        assert_eq!(line.offset_from_utf16(2), 5);
        assert_eq!(line.offset_from_utf16(99), 8);
        assert_eq!(line.range_from_utf16(&(3..99)), 5..8);
        assert_eq!(line.offset_to_utf16(99), 4);
    }
}
