//! Test tool: reads a session file the way the browser does.
//!
//! `decode <file>` prints `accepted` and the session written out again, or `rejected: <reason>`.
//! `start <folder>` does what the browser does at start with `<folder>/session.json` and prints
//! what happened to the file, then `load <URL>` for every URL the engine would be asked to load
//! when every tab is shown once.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use browser_core::model::{BrowserState, TabId, Workspace};
use browser_core::session::{self, LoadError};
use browser_core::state::{Action, Effect};

const USAGE: &str = "usage: session_probe decode <file> | session_probe start <folder>";
const SESSION_FILE_NAME: &str = "session.json";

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
    let arguments: Vec<String> = env::args().skip(1).collect();
    let report = match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["decode", file] => decode(Path::new(file))?,
        ["start", folder] => start(&Path::new(folder).join(SESSION_FILE_NAME))?,
        _ => return Err(USAGE.to_owned()),
    };
    writeln!(output, "{report}")
        .map_err(|error| format!("standard output could not be written: {error}"))
}

fn decode(file: &Path) -> Result<String, String> {
    let json = fs::read(file).map_err(|error| format!("unreadable: {error}"))?;
    Ok(match session::decode(&json) {
        Ok(state) => format!("accepted\n{}", session::encode(&state)),
        Err(error) => format!("rejected: {error}"),
    })
}

fn start(session_path: &Path) -> Result<String, String> {
    let is_missing = !session_path.exists();
    let (mut state, mut report) = match session::load(session_path) {
        Ok(state) if is_missing => (state, vec!["missing".to_owned()]),
        Ok(state) => (state, vec!["loaded".to_owned()]),
        Err(LoadError::Rejected(error)) => {
            let bad_path = session::set_aside(session_path)
                .map_err(|error| format!("the rejected file could not be set aside: {error}"))?;
            let outcome = format!("rejected: {error}; kept as {}", bad_path.display());
            (BrowserState::default(), vec![outcome])
        }
        // The file may be fine, so the browser does not save over it.
        Err(LoadError::Unreadable(error)) => return Err(format!("unreadable: {error}")),
    };
    let loaded_urls = show_every_tab_once(&mut state);
    report.extend(loaded_urls.iter().map(|url| format!("load {url}")));
    session::save(session_path, &state)
        .map_err(|error| format!("the session could not be saved: {error}"))?;
    Ok(report.join("\n"))
}

/// Starts the browser and activates each tab of each workspace in turn. Returns every URL the
/// engine is asked to load on the way.
fn show_every_tab_once(state: &mut BrowserState) -> Vec<String> {
    let tabs: Vec<TabId> = state
        .workspaces
        .iter()
        .flat_map(Workspace::all_tabs)
        .map(|tab| tab.id)
        .collect();
    let activations = tabs.into_iter().map(|tab| Action::ActivateTab { tab });
    let mut loaded_urls = Vec::new();
    for action in [Action::Start].into_iter().chain(activations) {
        for effect in state.apply(action) {
            if let Effect::OpenView { url, .. } | Effect::LoadUrl { url, .. } = effect {
                loaded_urls.push(url.to_string());
            }
        }
    }
    loaded_urls
}
