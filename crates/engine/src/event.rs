//! What the engine tells the shell.

use crate::ViewId;

/// Pixels as BGRA with premultiplied alpha, four bytes per pixel, rows from the top with no
/// padding: `pixels.len() == width * height * 4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// The view has drawn a frame that nobody has taken yet: `Engine::take_frame` hands it
    /// over. Sent once per taken frame, not once per drawn frame.
    FrameReady(ViewId),
    Title {
        view: ViewId,
        title: String,
    },
    Url {
        view: ViewId,
        url: String,
    },
    LoadStarted(ViewId),
    /// The load is over, whether it worked or failed.
    LoadFinished(ViewId),
    History {
        view: ViewId,
        can_go_back: bool,
        can_go_forward: bool,
    },
    /// `url` could not be loaded and `reason` says why in WebKit's words, for instance
    /// "Unacceptable TLS certificate". A load the user or a new load interrupted is not a
    /// failure and is not reported.
    LoadFailed {
        view: ViewId,
        url: String,
        reason: String,
    },
    /// The page's icon, the largest one it offers. A page without an icon sends nothing, so
    /// the icon of the page before is the shell's to drop when the address changes.
    Favicon {
        view: ViewId,
        icon: Bitmap,
    },
    /// The page asked for `url` in a new window, for instance through a `target=_blank` link.
    /// The engine opened nothing; the shell decides.
    OpenRequested {
        view: ViewId,
        url: String,
    },
    /// The process drawing this view died. The view stays open and `Reload` restarts it.
    Crashed(ViewId),
}

impl EngineEvent {
    pub fn view(&self) -> ViewId {
        match self {
            EngineEvent::FrameReady(view) | EngineEvent::LoadStarted(view) => *view,
            EngineEvent::LoadFinished(view) | EngineEvent::Crashed(view) => *view,
            EngineEvent::Title { view, .. } | EngineEvent::Url { view, .. } => *view,
            EngineEvent::History { view, .. } | EngineEvent::LoadFailed { view, .. } => *view,
            EngineEvent::Favicon { view, .. } | EngineEvent::OpenRequested { view, .. } => *view,
        }
    }
}
