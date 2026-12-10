// Adapted from examples/input.rs of gpui 0.3.0 (Zed Industries, Apache-2.0).

//! Answers the platform's text input protocol for a text input: typed characters arrive here,
//! and an input method reads and edits the text through it. The platform counts in UTF-16
//! units, the line in bytes.

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};

use super::TextInput;

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        utf16_range: Range<usize>,
        adjusted_utf16_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.line.range_from_utf16(&utf16_range);
        adjusted_utf16_range.replace(self.line.range_to_utf16(&range));
        Some(self.line.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.line.range_to_utf16(&self.line.selection()),
            reversed: self.line.is_selection_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        utf16_range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.select(self.line.range_from_utf16(&utf16_range));
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.line.offset_to_utf16(self.line.text().len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.line.marked()?;
        Some(self.line.range_to_utf16(&marked))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.line.unmark();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        utf16_range: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = utf16_range.map(|utf16_range| self.line.range_from_utf16(&utf16_range));
        self.line.replace(range, new_text);
        self.text_changed(window, cx);
    }

    /// `new_utf16_selection` counts from the start of `new_text`.
    fn replace_and_mark_text_in_range(
        &mut self,
        utf16_range: Option<Range<usize>>,
        new_text: &str,
        new_utf16_selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = utf16_range.map(|utf16_range| self.line.range_from_utf16(&utf16_range));
        let composing = self.line.replace(range, new_text);
        self.line.mark(composing.clone());
        if let Some(selection) = new_utf16_selection {
            let utf16_composing = self.line.range_to_utf16(&composing);
            let start = (utf16_composing.start + selection.start).min(utf16_composing.end);
            let end = (utf16_composing.start + selection.end).min(utf16_composing.end);
            self.line.select(self.line.range_from_utf16(&(start..end)));
        }
        self.text_changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        utf16_range: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.line.range_from_utf16(&utf16_range);
        Some(self.painted.as_ref()?.bounds_of(&range))
    }

    fn selection_bounds_for_range(
        &mut self,
        utf16_range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let bounds = self.bounds_for_range(utf16_range, element_bounds, window, cx);
        bounds.into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.painted.as_ref()?.offset_at(position);
        Some(self.line.offset_to_utf16(offset))
    }
}
