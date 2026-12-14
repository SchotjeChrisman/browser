// Adapted from examples/input.rs of gpui 0.3.0 (Zed Industries, Apache-2.0).

//! A single-line text input: the address bar, the command bar and a group's name field.
//!
//! The owner places the entity like any element, inside an element that sets the text's size,
//! colour and line height, and subscribes to [`TextInputEvent`]. [`bind_keys`] has to run once
//! at start.

mod edited_line;
mod line_element;
mod platform_input;

use edited_line::{EditedLine, Movement};
use gpui::{
    Action, App, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    SharedString, Window, actions, div, prelude::*,
};
use line_element::{LineElement, PaintedLine};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        WordLeft,
        WordRight,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectToStart,
        SelectToEnd,
        SelectAll,
        Cut,
        Copy,
        Paste,
        AcceptCompletion,
        Submit,
        Cancel,
    ]
);

const KEY_CONTEXT: &str = "TextInput";

/// Binds the editing keys for every text input.
pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-home", SelectToStart, context),
        KeyBinding::new("shift-end", SelectToEnd, context),
        KeyBinding::new("tab", AcceptCompletion, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new("escape", Cancel, context),
    ]);
    cx.bind_keys(platform_keys(context));
}

/// macOS moves by word with Option and to the ends of the line with Command, as its own text
/// fields do; Control and an arrow belong to the system there.
#[cfg(target_os = "macos")]
fn platform_keys(context: Option<&str>) -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("alt-left", WordLeft, context),
        KeyBinding::new("alt-right", WordRight, context),
        KeyBinding::new("alt-shift-left", SelectWordLeft, context),
        KeyBinding::new("alt-shift-right", SelectWordRight, context),
        KeyBinding::new("cmd-left", Home, context),
        KeyBinding::new("cmd-right", End, context),
        KeyBinding::new("cmd-shift-left", SelectToStart, context),
        KeyBinding::new("cmd-shift-right", SelectToEnd, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("cmd-x", Cut, context),
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("cmd-v", Paste, context),
    ]
}

#[cfg(not(target_os = "macos"))]
fn platform_keys(context: Option<&str>) -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-left", WordLeft, context),
        KeyBinding::new("ctrl-right", WordRight, context),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, context),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, context),
        KeyBinding::new("ctrl-a", SelectAll, context),
        KeyBinding::new("ctrl-x", Cut, context),
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("ctrl-v", Paste, context),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputEvent {
    /// The user changed the text. [`TextInput::set_text`] does not report itself.
    Changed,
    /// Enter was pressed.
    Submitted,
    /// Escape was pressed.
    Cancelled,
}

/// What an input offers to add to its text, shown greyed after the caret.
pub struct Completion {
    /// What Tab, or Right at the end of the text, adds to the text.
    pub rest: String,
    /// Shown after the rest and never added: what the completed text names.
    pub note: String,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    line: EditedLine,
    placeholder: SharedString,
    completion: Option<Completion>,
    is_selecting_by_mouse: bool,
    /// Where the text was last drawn, to find the character under the pointer.
    painted: Option<PaintedLine>,
}

type MovementHandler = fn(&mut TextInput, Movement, &Window, &mut Context<TextInput>);

impl TextInput {
    /// An empty input that shows `placeholder` until something is typed.
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            line: EditedLine::default(),
            placeholder: placeholder.into(),
            completion: None,
            is_selecting_by_mouse: false,
            painted: None,
        }
    }

    pub fn text(&self) -> &str {
        self.line.text()
    }

    /// Replaces the text and puts the caret after it.
    pub fn set_text(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        self.line.set_text(text);
        self.completion = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    /// Sets what is offered while the caret is at the end of the text. Every edit removes it,
    /// because it belonged to the text before the edit.
    pub fn set_completion(&mut self, completion: Option<Completion>, cx: &mut Context<Self>) {
        self.completion = completion;
        cx.notify();
    }

    /// The completion while it is on show: the caret is at the end and nothing is selected.
    fn shown_completion(&self) -> Option<&Completion> {
        let is_caret_at_end =
            self.line.selection().is_empty() && self.line.caret() == self.line.text().len();
        self.completion.as_ref().filter(|_| is_caret_at_end)
    }

    /// Adds the rest the completion offers to the text, and tells whether there was any.
    fn accept_completion(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let rest = self.shown_completion().map(|completion| &completion.rest);
        let Some(rest) = rest.filter(|rest| !rest.is_empty()).cloned() else {
            return false;
        };
        self.line.replace(None, &rest);
        self.text_changed(window, cx);
        true
    }

    /// Right at the end of the text takes the completion; anywhere else it moves the caret.
    fn move_right(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.accept_completion(window, cx) {
            self.move_caret(Movement::Right, window, cx);
        }
    }

    pub fn select_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.line.select_all();
        self.selection_changed(window, cx);
    }

    fn move_caret(&mut self, movement: Movement, window: &Window, cx: &mut Context<Self>) {
        self.line.move_by(movement);
        self.selection_changed(window, cx);
    }

    fn extend_selection(&mut self, movement: Movement, window: &Window, cx: &mut Context<Self>) {
        self.line.select_by(movement);
        self.selection_changed(window, cx);
    }

    fn delete(&mut self, movement: Movement, window: &Window, cx: &mut Context<Self>) {
        if self.line.delete(movement) {
            self.text_changed(window, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let selected_text = self.line.selected_text();
        if !selected_text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected_text.to_owned()));
        }
    }

    fn cut(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.copy(cx);
        if !self.line.selection().is_empty() {
            self.line.replace(None, "");
            self.text_changed(window, cx);
        }
    }

    fn paste(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        self.line.replace(None, &text);
        self.text_changed(window, cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting_by_mouse = true;
        let offset = self.offset_at(event.position);
        if event.modifiers.shift {
            self.line.select_to(offset);
        } else {
            self.line.move_to(offset);
        }
        self.selection_changed(window, cx);
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting_by_mouse {
            self.line.select_to(self.offset_at(event.position));
            self.selection_changed(window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting_by_mouse = false;
    }

    /// The offset of the character boundary nearest to the pointer.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let painted = self.painted.as_ref();
        painted.map_or(0, |painted| painted.offset_at(position))
    }

    fn selection_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.completion = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(TextInputEvent::Changed);
        cx.notify();
    }

    /// A listener that applies `movement` through `handler` when the action `A` arrives.
    fn on<A: Action>(
        handler: MovementHandler,
        movement: Movement,
        cx: &Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |input, _: &A, window, cx| handler(input, movement, window, cx))
    }
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(Self::on::<Left>(Self::move_caret, Movement::Left, cx))
            .on_action(cx.listener(|input, _: &Right, window, cx| input.move_right(window, cx)))
            .on_action(Self::on::<WordLeft>(
                Self::move_caret,
                Movement::WordLeft,
                cx,
            ))
            .on_action(Self::on::<WordRight>(
                Self::move_caret,
                Movement::WordRight,
                cx,
            ))
            .on_action(Self::on::<Home>(Self::move_caret, Movement::Start, cx))
            .on_action(Self::on::<End>(Self::move_caret, Movement::End, cx))
            .on_action(Self::on::<SelectLeft>(
                Self::extend_selection,
                Movement::Left,
                cx,
            ))
            .on_action(Self::on::<SelectRight>(
                Self::extend_selection,
                Movement::Right,
                cx,
            ))
            .on_action(Self::on::<SelectWordLeft>(
                Self::extend_selection,
                Movement::WordLeft,
                cx,
            ))
            .on_action(Self::on::<SelectWordRight>(
                Self::extend_selection,
                Movement::WordRight,
                cx,
            ))
            .on_action(Self::on::<SelectToStart>(
                Self::extend_selection,
                Movement::Start,
                cx,
            ))
            .on_action(Self::on::<SelectToEnd>(
                Self::extend_selection,
                Movement::End,
                cx,
            ))
            .on_action(Self::on::<Backspace>(Self::delete, Movement::Left, cx))
            .on_action(Self::on::<Delete>(Self::delete, Movement::Right, cx))
            .on_action(cx.listener(|input, _: &SelectAll, window, cx| input.select_all(window, cx)))
            .on_action(cx.listener(|input, _: &Copy, _, cx| input.copy(cx)))
            .on_action(cx.listener(|input, _: &Cut, window, cx| input.cut(window, cx)))
            .on_action(cx.listener(|input, _: &Paste, window, cx| input.paste(window, cx)))
            .on_action(cx.listener(|input, _: &AcceptCompletion, window, cx| {
                if !input.accept_completion(window, cx) {
                    // Tab is for whoever else has a use for it.
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|_, _: &Submit, _, cx| cx.emit(TextInputEvent::Submitted)))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(TextInputEvent::Cancelled)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(LineElement::new(cx.entity()))
    }
}
