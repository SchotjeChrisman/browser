//! What the card says in place of a page that is not there: one that did not load, or one whose
//! process died. Both read the same way: what happened, to which address, why if the engine
//! says, and how to try again. There is no way past a failure but loading again.

use gpui::{Div, Pixels, div, prelude::*, px};

use crate::theme::Theme;

const LOAD_FAILED: &str = "This page did not load.";
const CRASHED: &str = "This page stopped working.";
const RELOAD_HINT: &str = "Press Ctrl+R to load it again.";

const GAP: Pixels = px(8.);
const PADDING: Pixels = px(24.);
const HEADLINE_SIZE: Pixels = px(16.);

pub enum Notice {
    /// With the reason in the engine's words.
    LoadFailed(String),
    Crashed,
}

/// `address` is the short form of the address the notice is about.
pub fn notice(notice: Notice, address: String, theme: &Theme) -> Div {
    let (headline, reason) = match notice {
        Notice::LoadFailed(reason) => (LOAD_FAILED, Some(reason)),
        Notice::Crashed => (CRASHED, None),
    };
    let headline = div()
        .text_size(HEADLINE_SIZE)
        .text_color(theme.strong)
        .child(headline);
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(GAP)
        .p(PADDING)
        .child(headline)
        .child(address)
        .children(reason.map(|reason| div().text_color(theme.text_muted).child(reason)))
        .child(div().text_color(theme.text_faint).child(RELOAD_HINT))
}
