// Adapted from examples/input.rs of gpui 0.3.0 (Zed Industries, Apache-2.0).

//! Draws a text input's line: the text, the selection, the caret, and greyed after it either
//! the placeholder or the completion. Keeps the caret in view when the text is wider than the
//! input.

use std::ops::Range;

use gpui::{
    App, Bounds, ContentMask, Edges, Element, ElementId, ElementInputHandler, Entity, Font,
    GlobalElementId, Hsla, InspectorElementId, LayoutId, PaintQuad, Pixels, Point, Rgba,
    ShapedLine, SharedString, Style, TextAlign, TextRun, UnderlineStyle, Window, fill, point, px,
    relative, size,
};

use super::TextInput;
use super::edited_line::single_line;
use crate::theme;

/// The command bar of the design draws its caret 2 wide after the text's end, with 1 free
/// before it and 1 free between it and the completion.
const CARET_WIDTH: Pixels = px(2.);
const CARET_GAP: Pixels = px(1.);
/// Between two characters the caret stands on their boundary, this much of it on either side,
/// so that it covers neither. Before the first character it reaches as far out of the input.
const CARET_OVERHANG: Pixels = px(1.);
/// The design shows no selected text, so the selection is the accent colour, thinned until
/// the text on it stays readable in both themes.
const SELECTION_OPACITY: f32 = 0.35;
const COMPOSING_UNDERLINE_THICKNESS: Pixels = px(1.);

/// Where the text was drawn.
pub(super) struct PaintedLine {
    line: ShapedLine,
    bounds: Bounds<Pixels>,
    /// How far the text is moved left to keep the caret in view.
    scroll_offset: Pixels,
}

impl PaintedLine {
    /// The offset of the character boundary nearest to `position`.
    pub(super) fn offset_at(&self, position: Point<Pixels>) -> usize {
        self.line.closest_index_for_x(position.x - self.text_left())
    }

    /// The area the characters of `range` cover, as high as the line.
    pub(super) fn bounds_of(&self, range: &Range<usize>) -> Bounds<Pixels> {
        let left = self.text_left() + self.line.x_for_index(range.start);
        let right = self.text_left() + self.line.x_for_index(range.end);
        Bounds::from_corners(
            point(left, self.bounds.top()),
            point(right, self.bounds.bottom()),
        )
    }

    fn caret_bounds(&self, caret: usize) -> Bounds<Pixels> {
        let boundary = self.text_left() + self.line.x_for_index(caret);
        let is_after_text = caret == self.line.len();
        let left = if is_after_text {
            boundary + CARET_GAP
        } else {
            boundary - CARET_OVERHANG
        };
        Bounds::new(
            point(left, self.bounds.top()),
            size(CARET_WIDTH, self.bounds.size.height),
        )
    }

    fn text_origin(&self) -> Point<Pixels> {
        point(self.text_left(), self.bounds.top())
    }

    /// Where the greyed text starts: after the caret at the text's end.
    fn greyed_origin(&self) -> Point<Pixels> {
        let after_caret = self.line.width() + CARET_GAP + CARET_WIDTH + CARET_GAP;
        point(self.text_left() + after_caret, self.bounds.top())
    }

    fn text_left(&self) -> Pixels {
        self.bounds.left() - self.scroll_offset
    }

    /// What may be drawn on: the input, and left of it the half of a caret that stands before
    /// the first character.
    fn drawn_area(&self) -> Bounds<Pixels> {
        let left_overhang = Edges {
            left: CARET_OVERHANG,
            ..Edges::default()
        };
        self.bounds.extend(left_overhang)
    }
}

pub(super) struct LineElement {
    input: Entity<TextInput>,
}

impl LineElement {
    pub(super) fn new(input: Entity<TextInput>) -> Self {
        Self { input }
    }
}

pub(super) struct PreparedLine {
    painted: PaintedLine,
    selection: Option<PaintQuad>,
    caret: PaintQuad,
    /// The placeholder or the completion.
    greyed: Option<ShapedLine>,
}

impl Element for LineElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<PreparedLine>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let theme = theme::active(window, cx);
        let text_style = window.text_style();
        let font = text_style.font();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let shape = |text: SharedString, runs: &[TextRun]| {
            window.text_system().shape_line(text, font_size, runs, None)
        };

        let text = SharedString::new(input.line.text());
        let runs = text_runs(text.len(), input.line.marked(), &font, text_style.color);
        let line = shape(text, &runs);
        let greyed = input.greyed_text().map(|greyed_text| {
            let run = run(greyed_text.len(), &font, theme.text_faint.into(), false);
            shape(greyed_text, &[run])
        });

        let previous_scroll_offset = input.painted.as_ref().map(|painted| painted.scroll_offset);
        let scroll_offset = scroll_offset_showing(
            line.x_for_index(input.line.caret()),
            line.width(),
            bounds.size.width - CARET_GAP - CARET_WIDTH,
            previous_scroll_offset.unwrap_or_default(),
        );
        let painted = PaintedLine {
            line,
            bounds,
            scroll_offset,
        };
        let selection = input.line.selection();
        let selection_color = Rgba {
            a: SELECTION_OPACITY,
            ..theme.accent
        };
        Some(PreparedLine {
            selection: (!selection.is_empty())
                .then(|| fill(painted.bounds_of(&selection), selection_color)),
            caret: fill(painted.caret_bounds(input.line.caret()), theme.strong),
            greyed,
            painted,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepared: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(prepared) = prepared.take() else {
            return;
        };
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let painted = prepared.painted;
        let drawn_area = painted.drawn_area();
        window.with_content_mask(Some(ContentMask { bounds: drawn_area }), |window| {
            if let Some(selection) = prepared.selection {
                window.paint_quad(selection);
            }
            paint_line(&painted.line, painted.text_origin(), window, cx);
            if let Some(greyed) = &prepared.greyed {
                paint_line(greyed, painted.greyed_origin(), window, cx);
            }
            if focus_handle.is_focused(window) {
                window.paint_quad(prepared.caret);
            }
        });
        self.input.update(cx, |input, _| {
            input.painted = Some(painted);
        });
    }
}

impl TextInput {
    /// The text to draw greyed after the caret: the placeholder while nothing is typed, the
    /// completion while the caret is at the end with nothing selected.
    fn greyed_text(&self) -> Option<SharedString> {
        if self.line.text().is_empty() {
            return Some(self.placeholder.clone());
        }
        let completion = self.shown_completion()?;
        Some(single_line(&format!("{}{}", completion.rest, completion.note)).into())
    }
}

/// The runs of the input's own text: one, or three when an input method is composing a part,
/// which is underlined.
fn text_runs(
    text_length: usize,
    composing: Option<Range<usize>>,
    font: &Font,
    color: Hsla,
) -> Vec<TextRun> {
    let Some(composing) = composing else {
        return vec![run(text_length, font, color, false)];
    };
    let runs = [
        run(composing.start, font, color, false),
        run(composing.len(), font, color, true),
        run(text_length - composing.end, font, color, false),
    ];
    runs.into_iter().filter(|run| run.len > 0).collect()
}

fn run(length: usize, font: &Font, color: Hsla, is_underlined: bool) -> TextRun {
    let underline = UnderlineStyle {
        color: Some(color),
        thickness: COMPOSING_UNDERLINE_THICKNESS,
        wavy: false,
    };
    TextRun {
        len: length,
        font: font.clone(),
        color,
        background_color: None,
        underline: is_underlined.then_some(underline),
        strikethrough: None,
    }
}

/// Painting has nobody to return a failure to, and a line that cannot be drawn must not take
/// the window down.
fn paint_line(line: &ShapedLine, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let line_height = window.line_height();
    if let Err(error) = line.paint(origin, line_height, TextAlign::Left, None, window, cx) {
        eprintln!("browser: could not draw the text of an input: {error:#}");
    }
}

/// The scroll offset nearest to `previous` that shows the caret and leaves no room after the
/// text's end while a part of it is hidden at the start.
fn scroll_offset_showing(
    caret_x: Pixels,
    line_width: Pixels,
    visible_width: Pixels,
    previous: Pixels,
) -> Pixels {
    let largest_useful = (line_width - visible_width).max(Pixels::ZERO);
    previous
        .min(caret_x)
        .max(caret_x - visible_width)
        .min(largest_useful)
        .max(Pixels::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrolled(caret_x: f32, line_width: f32, previous: f32) -> Pixels {
        let visible_width = px(100.);
        scroll_offset_showing(px(caret_x), px(line_width), visible_width, px(previous))
    }

    #[test]
    fn a_line_that_fits_is_not_scrolled() {
        assert_eq!(scrolled(0., 0., 0.), px(0.));
        assert_eq!(scrolled(80., 80., 0.), px(0.));
        assert_eq!(scrolled(100., 100., 0.), px(0.));
        assert_eq!(scrolled(40., 80., 30.), px(0.));
    }

    #[test]
    fn typing_past_the_right_edge_keeps_the_caret_on_it() {
        assert_eq!(scrolled(130., 130., 0.), px(30.));
        assert_eq!(scrolled(140., 140., 30.), px(40.));
    }

    #[test]
    fn the_caret_moves_inside_the_visible_part_without_scrolling() {
        assert_eq!(scrolled(200., 300., 150.), px(150.));
        assert_eq!(scrolled(150., 300., 150.), px(150.));
        assert_eq!(scrolled(250., 300., 150.), px(150.));
    }

    #[test]
    fn the_caret_pulls_the_text_along_when_it_leaves_the_visible_part() {
        assert_eq!(scrolled(120., 300., 150.), px(120.));
        assert_eq!(scrolled(0., 300., 150.), px(0.));
        assert_eq!(scrolled(260., 300., 150.), px(160.));
    }

    #[test]
    fn deleting_at_the_end_brings_hidden_text_back_instead_of_leaving_a_gap() {
        assert_eq!(scrolled(180., 180., 150.), px(80.));
        assert_eq!(scrolled(90., 90., 150.), px(0.));
    }
}
