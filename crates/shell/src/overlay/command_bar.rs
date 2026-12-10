//! The command bar: a text input over a list of what the core finds for the typed text. Sizes
//! are the generator's `command_bar`.
//!
//! The bar never reads the typed text itself: the core says what the text lists, what each row
//! does and where a row goes.

use browser_core::address::{Destination, SearchTemplate};
use browser_core::commands::{
    self, Choice, CommandBarResult, Completion as PageCompletion, ResultKind,
};
use browser_core::model::{BrowserState, GroupId};
use browser_core::state::Action;
use gpui::{
    AnyElement, App, AppContext, Div, Entity, Focusable, Pixels, ScrollHandle, Size, Stateful,
    Window, div, prelude::*, px,
};
use url::Url;

use super::frame::{self, MARGIN, pointable, popover, section_label};
use super::selection::stepped;
use super::{Key, Outcome, PageIcons, Scene, Target};
use crate::assets::Icon;
use crate::favicon::favicon;
use crate::parts::hairline;
use crate::text_input::{Completion, TextInput};
use crate::theme::{self, Theme};

const WIDTH: Pixels = px(680.);
/// How far down the design's window the bar starts.
const TOP: Pixels = px(170.);
const PADDING: Pixels = px(8.);
const CORNER_RADIUS: Pixels = px(16.);
const INPUT_HEIGHT: Pixels = px(48.);
const INPUT_PADDING_X: Pixels = px(12.);
const INPUT_GAP: Pixels = px(12.);
const INPUT_TEXT_SIZE: Pixels = px(18.);
/// As high as the caret the design draws.
const INPUT_LINE_HEIGHT: Pixels = px(22.);
const SEARCH_ICON_SIZE: Pixels = px(18.);
const SEARCH_ICON_OPACITY: f32 = 0.6;
const HAIRLINE_HEIGHT: Pixels = px(9.);
const ROW_HEIGHT: Pixels = px(40.);
const ROW_PADDING_X: Pixels = px(12.);
const ROW_GAP: Pixels = px(12.);
const ROW_CORNER_RADIUS: Pixels = px(9.);
const ROW_TEXT_SIZE: Pixels = px(14.);
const ROW_ICON_OPACITY: f32 = 0.7;
const HINT_TEXT_SIZE: Pixels = px(12.);
const ENTER_ICON_OPACITY: f32 = 0.6;
const HEADING_PADDING_X: Pixels = px(12.);
const HEADING_PADDING_TOP: Pixels = px(10.);
const HEADING_PADDING_BOTTOM: Pixels = px(4.);
const COMMANDS_HEADING: &str = "COMMANDS";
/// Shown until something is typed. The design has no text for it.
const PLACEHOLDER: &str = "Search, enter an address or run a command";
/// What the design puts between a completed address and the title of its page.
const TITLE_SEPARATOR: &str = " — ";

pub struct CommandBar {
    input: Entity<TextInput>,
    search_template: SearchTemplate,
    /// What the core lists for the text in the input.
    results: Vec<CommandBarResult>,
    /// The row Enter runs, counted from the top.
    selected: Option<usize>,
    /// The group a page chosen here opens in, when the bar was asked for from a group's menu.
    group: Option<GroupId>,
    list_scroll: ScrollHandle,
}

impl CommandBar {
    /// The bar with nothing typed, listing what the core lists for that.
    pub fn new(
        group: Option<GroupId>,
        state: &BrowserState,
        search_template: &SearchTemplate,
        cx: &mut App,
    ) -> Self {
        let mut bar = Self {
            input: cx.new(|cx| TextInput::new(PLACEHOLDER, cx)),
            search_template: search_template.clone(),
            results: Vec::new(),
            selected: None,
            group,
            list_scroll: ScrollHandle::new(),
        };
        bar.on_text_changed(state, cx);
        bar
    }

    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.input.focus_handle(cx), cx);
    }

    /// Asks the core again, selects the first row and offers the core's completion.
    pub fn on_text_changed(&mut self, state: &BrowserState, cx: &mut App) -> Outcome {
        let typed_text = self.input.read(cx).text().to_owned();
        let content = commands::command_bar_content(state, &typed_text, &self.search_template);
        self.results = content.results;
        self.select(first_row(&self.results));
        let completion = content.completion.map(offered);
        self.input
            .update(cx, |input, cx| input.set_completion(completion, cx));
        Outcome::Redraw
    }

    pub fn on_key(&mut self, key: Key) -> Outcome {
        match key {
            Key::Step(step) => {
                self.select(stepped(self.selected, self.results.len(), step));
                Outcome::Redraw
            }
            Key::Enter => self.choose(self.selected),
        }
    }

    pub fn on_pointer_over(&mut self, row: usize) -> Outcome {
        if self.selected == Some(row) {
            return Outcome::Unchanged;
        }
        // No scrolling here: the row is under the pointer, so it is in view.
        self.selected = Some(row);
        Outcome::Redraw
    }

    pub fn on_click(&mut self, row: usize) -> Outcome {
        self.choose(Some(row))
    }

    /// Selects the row and brings it into view.
    fn select(&mut self, row: Option<usize>) {
        self.selected = row;
        if let Some(row) = row {
            self.list_scroll
                .scroll_to_item(list_position(&self.results, row));
        }
    }

    fn choose(&self, row: Option<usize>) -> Outcome {
        let Some(result) = row.and_then(|row| self.results.get(row)) else {
            return Outcome::Unchanged;
        };
        match &result.choice {
            Choice::Run(action) => Outcome::Run(action.clone()),
            // There is nowhere to go, so the bar stays open for another try.
            Choice::Go(Destination::Empty) => Outcome::Unchanged,
            Choice::Go(Destination::Url(url) | Destination::Search(url)) => Outcome::OpenTab {
                url: url.clone(),
                group: self.group,
            },
        }
    }

    pub fn element(&self, layer: Div, scene: &Scene) -> Div {
        let Scene {
            theme, viewport, ..
        } = *scene;
        let place = BarPlace::in_window(viewport);
        let input = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(INPUT_GAP)
            .h(INPUT_HEIGHT)
            .px(INPUT_PADDING_X)
            .text_size(INPUT_TEXT_SIZE)
            .text_color(theme.strong)
            .line_height(INPUT_LINE_HEIGHT)
            .child(
                Icon::Search
                    .element(SEARCH_ICON_SIZE, theme)
                    .opacity(SEARCH_ICON_OPACITY),
            )
            .child(self.input.clone());
        let bar = popover(PADDING, CORNER_RADIUS, viewport, theme)
            .w(place.width)
            .max_h(place.max_height)
            .child(input)
            .when(!self.results.is_empty(), |bar| {
                bar.child(hairline(HAIRLINE_HEIGHT, theme))
                    .child(self.list(scene))
            });
        layer
            .bg(theme::SCRIM)
            .flex()
            .flex_col()
            .items_center()
            .pt(place.top)
            .child(bar)
    }

    /// The rows, with the heading before the first command. It scrolls inside the bar.
    fn list(&self, scene: &Scene) -> Stateful<Div> {
        let heading_position = first_command(&self.results);
        let mut children: Vec<AnyElement> = Vec::new();
        for (row, result) in self.results.iter().enumerate() {
            if heading_position == Some(row) {
                children.push(commands_heading(scene.theme).into_any_element());
            }
            let is_selected = self.selected == Some(row);
            children.push(result_row(row, result, is_selected, scene).into_any_element());
        }
        div()
            .id("command-bar-results")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(frame::ROW_GAP)
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .children(children)
    }
}

/// Where the bar goes in the window. In a window lower than the design's it starts as far down
/// in proportion, and it ends at least as far above the bottom edge as it starts below the top.
#[derive(Debug, PartialEq)]
struct BarPlace {
    top: Pixels,
    width: Pixels,
    max_height: Pixels,
}

impl BarPlace {
    fn in_window(viewport: Size<Pixels>) -> Self {
        let top_in_proportion = viewport.height * (TOP / theme::WINDOW_HEIGHT);
        let top = TOP.min(top_in_proportion);
        Self {
            top,
            width: WIDTH.min(viewport.width - MARGIN * 2.).max(px(0.)),
            max_height: (viewport.height - top * 2.).max(px(0.)),
        }
    }
}

fn first_row(results: &[CommandBarResult]) -> Option<usize> {
    (!results.is_empty()).then_some(0)
}

/// The row of the first command, which the heading stands before.
fn first_command(results: &[CommandBarResult]) -> Option<usize> {
    results
        .iter()
        .position(|result| result.kind == ResultKind::Command)
}

/// The place of a row among the list's children, where the heading is one too.
fn list_position(results: &[CommandBarResult], row: usize) -> usize {
    let is_after_heading = first_command(results).is_some_and(|heading| heading <= row);
    row + usize::from(is_after_heading)
}

/// The core's completion as the input shows it: the rest of the address, then the page's title.
fn offered(completion: PageCompletion) -> Completion {
    let note = if completion.title.is_empty() {
        String::new()
    } else {
        format!("{TITLE_SEPARATOR}{}", completion.title)
    };
    Completion {
        rest: completion.rest,
        note,
    }
}

/// The address of the page a row stands for, if it stands for one.
fn page_of<'a>(result: &'a CommandBarResult, state: &'a BrowserState) -> Option<&'a Url> {
    match (&result.kind, &result.choice) {
        (ResultKind::OpenTab, Choice::Run(Action::ActivateTab { tab })) => {
            Some(&state.tab(*tab)?.url)
        }
        (ResultKind::Url | ResultKind::History, Choice::Go(Destination::Url(url))) => Some(url),
        _ => None,
    }
}

/// What stands before a row's title: the page's icon, the search icon, or for a command
/// nothing.
fn picture(
    result: &CommandBarResult,
    state: &BrowserState,
    page_icons: PageIcons,
    theme: &Theme,
) -> Option<AnyElement> {
    if result.kind == ResultKind::Search {
        let icon = Icon::Search
            .element(theme::ICON_SIZE, theme)
            .opacity(ROW_ICON_OPACITY);
        return Some(icon.into_any_element());
    }
    let address = page_of(result, state)?;
    Some(favicon(address, &result.title, page_icons(address), theme))
}

fn result_row(
    row: usize,
    result: &CommandBarResult,
    is_selected: bool,
    scene: &Scene,
) -> Stateful<Div> {
    let theme = scene.theme;
    let hint = result.shortcut.as_deref().or(result.kind.hint());
    let hint = hint.map(|hint| {
        let color = if is_selected {
            theme.text_muted
        } else {
            theme.text_faint
        };
        div()
            .flex_none()
            .text_size(HINT_TEXT_SIZE)
            .text_color(color)
            .child(hint.to_owned())
    });
    let enter_icon = is_selected.then(|| {
        Icon::Enter
            .element(theme::ICON_SIZE, theme)
            .opacity(ENTER_ICON_OPACITY)
    });
    let element = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(ROW_GAP)
        .h(ROW_HEIGHT)
        .px(ROW_PADDING_X)
        .rounded(ROW_CORNER_RADIUS)
        .text_size(ROW_TEXT_SIZE)
        .when(is_selected, |row| {
            row.bg(theme.surface_active).text_color(theme.strong)
        })
        .children(picture(result, scene.state, scene.page_icons, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(result.title.clone()),
        )
        .children(hint)
        .children(enter_icon);
    pointable(
        element,
        ("command-bar-result", row),
        Target::Result(row),
        scene.on_pointed,
    )
}

fn commands_heading(theme: &Theme) -> Div {
    section_label(COMMANDS_HEADING, theme)
        .px(HEADING_PADDING_X)
        .pt(HEADING_PADDING_TOP)
        .pb(HEADING_PADDING_BOTTOM)
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    /// A state with a tab on screen and one behind it, and the bar's content for `typed_text`.
    fn listed(typed_text: &str) -> (BrowserState, Vec<CommandBarResult>) {
        let mut state = BrowserState::default();
        for address in ["https://example.org/docs", "https://example.com/"] {
            state.apply(Action::OpenTab {
                url: url(address),
                group: None,
            });
        }
        let template = SearchTemplate::default();
        let results = commands::command_bar_content(&state, typed_text, &template).results;
        (state, results)
    }

    #[test]
    fn the_bar_of_the_design_window_is_where_the_design_draws_it() {
        let place = BarPlace::in_window(size(theme::WINDOW_WIDTH, theme::WINDOW_HEIGHT));

        assert_eq!(
            place,
            BarPlace {
                top: px(170.),
                width: px(680.),
                max_height: px(560.)
            }
        );
    }

    #[test]
    fn the_bar_stays_inside_a_window_of_any_size() {
        for (width, height) in [
            (1440., 900.),
            (700., 400.),
            (300., 120.),
            (10., 10.),
            (0., 0.),
        ] {
            let place = BarPlace::in_window(size(px(width), px(height)));

            assert!(place.width <= px(width), "{width}x{height}: {place:?}");
            assert!(place.width >= px(0.), "{width}x{height}: {place:?}");
            assert!(
                place.top + place.max_height <= px(height),
                "{width}x{height}: {place:?}"
            );
        }
    }

    #[test]
    fn the_heading_stands_before_the_first_command_and_counts_as_a_place_in_the_list() {
        let (_, results) = listed("");
        let heading = first_command(&results).unwrap();

        assert!(heading > 0, "a tab is listed before the commands");
        assert_eq!(list_position(&results, heading - 1), heading - 1);
        assert_eq!(list_position(&results, heading), heading + 1);
    }

    #[test]
    fn a_list_without_commands_has_no_heading() {
        let (_, results) = listed("example.org/docs");

        assert_eq!(first_command(&results), None);
        assert_eq!(list_position(&results, 1), 1);
    }

    #[test]
    fn a_row_for_a_tab_or_a_typed_address_stands_for_a_page() {
        let (state, results) = listed("example.org/docs");
        let page = |kind| {
            let result = results.iter().find(|result| result.kind == kind).unwrap();
            page_of(result, &state).cloned()
        };

        assert_eq!(
            page(ResultKind::OpenTab),
            Some(url("https://example.org/docs"))
        );
        assert_eq!(page(ResultKind::Url), Some(url("https://example.org/docs")));
        assert_eq!(page(ResultKind::Search), None);
    }

    #[test]
    fn a_command_stands_for_no_page() {
        let (state, results) = listed("close tab");
        let command = results.last().unwrap();

        assert_eq!(command.kind, ResultKind::Command);
        assert_eq!(page_of(command, &state), None);
    }

    #[test]
    fn a_completion_shows_the_title_after_the_rest_of_the_address() {
        let completion = |title: &str| {
            offered(PageCompletion {
                rest: "mple.org".to_owned(),
                title: title.to_owned(),
                url: url("https://example.org/"),
            })
        };

        assert_eq!(completion("Example").rest, "mple.org");
        assert_eq!(completion("Example").note, " — Example");
        assert_eq!(completion("").note, "");
    }
}
