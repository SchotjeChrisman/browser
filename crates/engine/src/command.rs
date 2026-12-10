//! What the shell can ask of the engine.

/// Names one web view. The caller picks the value; the engine only compares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewId(pub u64);

/// The size of a view in logical pixels. Its frames are this size times the view's scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    /// Creates a view and starts loading `url` in it. A view starts visible and unfocused.
    Open {
        view: ViewId,
        size: ViewSize,
        scale: f64,
        url: String,
    },
    Close(ViewId),
    Load {
        view: ViewId,
        url: String,
    },
    GoBack(ViewId),
    GoForward(ViewId),
    Reload(ViewId),
    Resize {
        view: ViewId,
        size: ViewSize,
    },
    /// Device pixels per logical pixel. Frames grow with it; input positions stay logical.
    SetScale {
        view: ViewId,
        scale: f64,
    },
    /// A hidden view stops drawing frames and its page is told it is in the background.
    SetVisible {
        view: ViewId,
        visible: bool,
    },
    /// Keys only reach a focused view.
    SetFocused {
        view: ViewId,
        focused: bool,
    },
    Input {
        view: ViewId,
        event: InputEvent,
    },
    /// What pages see as `prefers-color-scheme`, for every view at once.
    SetDarkMode(bool),
}

/// Positions are in logical pixels from the view's top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    PointerMove {
        x: f64,
        y: f64,
        modifiers: Modifiers,
    },
    PointerButton {
        x: f64,
        y: f64,
        button: PointerButton,
        pressed: bool,
        modifiers: Modifiers,
    },
    /// One unit of a delta is one wheel step, which WebKit turns into about 90 logical pixels;
    /// `precise` marks deltas that are in pixels already, as a touchpad gives them. The sign is
    /// WPE's: a negative `delta_y` moves the page down (its `scrollY` grows).
    Scroll {
        x: f64,
        y: f64,
        delta_x: f64,
        delta_y: f64,
        precise: bool,
        modifiers: Modifiers,
    },
    /// `keysym` is an X11 keysym, the value xkbcommon gives a key: Latin-1 characters are
    /// their code point, other characters `0x0100_0000` plus the code point, and named keys
    /// have their own values (Return is `0xff0d`).
    Key {
        keysym: u32,
        pressed: bool,
        modifiers: Modifiers,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Middle,
    Secondary,
}

/// The keyboard modifiers held while an input event happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}
