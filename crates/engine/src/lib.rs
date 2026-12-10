//! The web engine behind plain data: commands in, events out, pixels on request.
//!
//! Today the engine is WPE WebKit drawing off-screen. Nothing of WebKit or GLib shows in the
//! public types, so that another engine can offer the same commands and events later.
//!
//! One process can start one [`Engine`]: WebKit binds its main run loop to the first thread
//! that uses it.

mod command;
mod event;
mod ffi;
mod frames;
mod input;
mod session;
mod thread;
mod view;

pub use command::{EngineCommand, InputEvent, Modifiers, PointerButton, ViewId, ViewSize};
pub use event::{Bitmap, EngineEvent};
pub use thread::{Engine, EngineConfig};
