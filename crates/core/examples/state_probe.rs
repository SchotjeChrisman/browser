//! Test tool: does to a fresh browser state what each line of standard input says, and prints
//! what the engine would be asked to load and, at the end, the session as it would be saved.
//!
//! `address <text>` types the text into the address bar, `newtab <text>` into the command bar,
//! `reported <URL>` and `title <text>` are what the engine reports for the tab on screen. Each
//! line answers with `load <URL>` per load, `nothing` when the typed text goes nowhere, or
//! `not a url`. The last lines are `session` and the session file's content.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use browser_core::address::{self, Destination, SearchTemplate};
use browser_core::model::BrowserState;
use browser_core::session;
use browser_core::state::{Action, Effect, PageChange};
use url::Url;

fn main() -> ExitCode {
    let mut output = io::stdout().lock();
    let Err(message) = run(&mut output) else {
        return ExitCode::SUCCESS;
    };
    // If the write fails too, the reader is gone and there is no one left to tell.
    let _ = writeln!(output, "{message}");
    ExitCode::FAILURE
}

fn run(output: &mut impl Write) -> Result<(), String> {
    let mut state = BrowserState::default();
    let mut report = Vec::new();
    for line in io::stdin().lock().split(b'\n') {
        let line = line.map_err(|error| format!("standard input could not be read: {error}"))?;
        // Typed text is always UTF-8, so bad bytes are read as U+FFFD.
        let line = String::from_utf8_lossy(&line);
        report.push(answer(&mut state, &line)?);
    }
    report.push(format!("session\n{}", session::encode(&state)));
    writeln!(output, "{}", report.join("\n"))
        .map_err(|error| format!("standard output could not be written: {error}"))
}

fn answer(state: &mut BrowserState, line: &str) -> Result<String, String> {
    let (command, text) = line.split_once(' ').unwrap_or((line, ""));
    let action = match command {
        "address" => typed(text).map(|url| Action::SubmitAddress { url }),
        "newtab" => typed(text).map(|url| Action::OpenTab { url, group: None }),
        "reported" => match Url::parse(text) {
            Ok(url) => page_changed(state, PageChange::Url(url)),
            Err(_) => return Ok("not a url".to_owned()),
        },
        "title" => page_changed(state, PageChange::Title(text.to_owned())),
        _ => return Err(format!("unknown line: {line}")),
    };
    let loads: Vec<String> = action
        .map(|action| state.apply(action))
        .unwrap_or_default()
        .into_iter()
        .filter_map(loaded_url)
        .collect();
    Ok(match loads.is_empty() {
        true => "nothing".to_owned(),
        false => loads.join("\n"),
    })
}

/// Where typed text goes, as the address bar and the command bar decide it.
fn typed(text: &str) -> Option<Url> {
    match address::resolve(text, &SearchTemplate::default()) {
        Destination::Url(url) | Destination::Search(url) => Some(url),
        Destination::Empty => None,
    }
}

fn page_changed(state: &BrowserState, change: PageChange) -> Option<Action> {
    let tab = state.active_tab()?.id;
    Some(Action::PageChanged { tab, change })
}

fn loaded_url(effect: Effect) -> Option<String> {
    match effect {
        Effect::OpenView { url, .. } | Effect::LoadUrl { url, .. } => Some(format!("load {url}")),
        _ => None,
    }
}
