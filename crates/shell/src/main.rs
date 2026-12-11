//! The browser's entry point, the edges only: it reads the environment, loads the session,
//! starts the engine and opens the window.

mod app;
mod assets;
mod favicon;
mod key_translation;
mod keymap;
mod overlay;
mod parts;
mod profile;
mod sidebar;
mod sidebar_toggle;
mod tab_cycle;
mod text_input;
mod theme;
mod web_view;
mod window_controls;

use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc;

use browser_core::model::BrowserState;
use browser_core::session::{self, LoadError};
use browser_core::state::Action;
use browser_engine::{Engine, EngineConfig};
use gpui::{
    App, AppContext, Bounds, TextRenderingMode, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, size,
};

use crate::app::{BrowserWindow, Start};
use crate::profile::Profile;
use crate::theme::Theme;

/// Matches the name of the desktop file the packages install, so the desktop shows its icon.
const APP_ID: &str = "io.github.SchotjeChrisman.Browser";

/// Set to `dark` or `light` to keep that theme whatever the system asks for.
const THEME_VARIABLE: &str = "BROWSER_THEME";

/// How gpui thickens the edges of letters and icons: it reads these variables once, when it
/// makes its renderer, and has no other way to be told. The design draws the edges as they
/// are, which is what these values ask for. Left alone, light text on dark comes out a third
/// heavier than the design's.
const EDGES_AS_DRAWN: [(&str, &str); 2] = [
    ("GPUI_FONTS_GAMMA", "1.0"),
    ("GPUI_FONTS_GRAYSCALE_ENHANCED_CONTRAST", "0"),
];

fn main() -> ExitCode {
    ask_for_edges_as_drawn();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("browser: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Sets what [`EDGES_AS_DRAWN`] names, except where the user has set a value of their own.
fn ask_for_edges_as_drawn() {
    for (variable, value) in EDGES_AS_DRAWN {
        if std::env::var_os(variable).is_none() {
            // SAFETY: the environment may only be changed while no other thread reads it. This
            // is the first thing `main` does: neither the engine nor gpui has started a thread.
            unsafe { std::env::set_var(variable, value) };
        }
    }
}

/// Runs the browser until it quits. An error is why it could not start.
fn run() -> Result<(), String> {
    let forced_theme = forced_theme()?;
    let profile = Profile::from_environment(|variable| std::env::var_os(variable))?;
    let state = load_session(&profile.session_file)?;

    let (event_sender, engine_events) = mpsc::channel();
    let engine_config = EngineConfig {
        data_directory: profile.data_directory,
        cache_directory: profile.cache_directory,
    };
    let engine = Engine::start(engine_config, move |event| {
        // Nobody receives once the window is gone, and what a page does then matters to nobody.
        let _ = event_sender.send(event);
    });
    let start = Start {
        state,
        engine,
        engine_events,
        session_file: profile.session_file,
    };

    let application = gpui_platform::application().with_assets(assets::Assets);
    application.run(move |cx| {
        if let Some(theme) = forced_theme {
            theme::force(theme, cx);
        }
        // The design draws text in greys. gpui's own choice on Linux tints the edges of letters
        // for the stripes of an LCD.
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        text_input::bind_keys(cx);
        keymap::bind_keys(cx);
        quit_when_the_last_window_closes(cx);
        open_browser_window(start, cx);
        cx.activate(true);
    });
    Ok(())
}

/// The theme [`THEME_VARIABLE`] names, or none when the variable is not set.
fn forced_theme() -> Result<Option<&'static Theme>, String> {
    let Some(name) = std::env::var_os(THEME_VARIABLE) else {
        return Ok(None);
    };
    let theme = name.to_str().and_then(theme::named);
    let complaint = || format!("{THEME_VARIABLE} is {name:?}, but can only be dark or light");
    theme.map(Some).ok_or_else(complaint)
}

/// The state to start with. A session file the core refuses is set aside, because the next save
/// would replace it, and the browser starts empty. One that cannot be read may be fine, so the
/// browser does not start and cannot write over it.
fn load_session(session_file: &Path) -> Result<BrowserState, String> {
    let refusal = match session::load(session_file) {
        Ok(state) => return Ok(state),
        Err(LoadError::Rejected(refusal)) => refusal,
        Err(unreadable @ LoadError::Unreadable(_)) => {
            return Err(format!("{unreadable} ({})", session_file.display()));
        }
    };
    let kept_at = session::set_aside(session_file).map_err(|error| {
        let session_file = session_file.display();
        format!("the session file {session_file} was refused ({refusal}) and could not be set aside: {error}")
    })?;
    eprintln!(
        "browser: the session file was refused: {refusal}. It is kept as {} and the browser starts without tabs.",
        kept_at.display()
    );
    Ok(BrowserState::default())
}

fn quit_when_the_last_window_closes(cx: &mut App) {
    let on_closed = cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    });
    on_closed.detach();
}

fn open_browser_window(start: Start, cx: &mut App) {
    let bounds = Bounds::centered(None, size(theme::WINDOW_WIDTH, theme::WINDOW_HEIGHT), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_decorations: Some(WindowDecorations::Client),
        // What is outside the window's round corners shows what is behind the window.
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opening = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let mut browser = BrowserWindow::new(start, window, cx);
            browser.dispatch(Action::Start, window, cx);
            browser
        })
    });
    cx.spawn(async move |_| {
        if let Err(error) = opening.await {
            eprintln!("browser: could not open the window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
}
