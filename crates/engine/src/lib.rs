//! The web engine behind plain data: commands in, events out, pixels on request.
//!
//! On Linux the engine is WPE WebKit drawing off-screen; on macOS it is Apple's WKWebView, as
//! views the shell's window shows itself. Nothing of WebKit or GLib shows in the
//! public types, so that another engine can offer the same commands and events later.
//!
//! One process can start one [`Engine`]: WebKit binds its main run loop to the first thread
//! that uses it.

#[cfg(target_os = "macos")]
mod apple;
mod command;
mod event;
#[cfg(target_os = "linux")]
mod wpe;

use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub use apple::Engine;
pub use command::{EngineCommand, InputEvent, Modifiers, PointerButton, ViewId, ViewSize};
pub use event::{Bitmap, EngineEvent};
#[cfg(target_os = "linux")]
pub use wpe::Engine;

/// Where the engine keeps what outlives a run. All views share one network session, which
/// keeps cookies and site data under `data_directory` and its caches (HTTP cache, page icons)
/// under `cache_directory`.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub data_directory: PathBuf,
    pub cache_directory: PathBuf,
}
