//! One WPE WebKit web view on its own thread, behind plain-data commands and events.
//!
//! Every WebKit and WPE call happens on the engine thread. `Engine::send` hops there with
//! `MainContext::invoke`; the view lives in a thread-local, so a call that ran on any other
//! thread would find no view and panic instead of touching WebKit.

use std::cell::RefCell;
use std::sync::mpsc;
use std::time::Instant;

use glib::translate::{ToGlibPtr, from_glib_full};
use wpe_platform::{
    BufferExt, DisplayExt, EventType, InputSource, Modifiers, SettingsSource, ToplevelExt, ViewExt,
};
use wpe_webkit::WebViewExt;

// The crates are generated without the headless platform header; the symbol itself is in
// libWPEWebKit-2.0.so, which wpe-webkit-sys already links (checked with nm -D).
unsafe extern "C" {
    fn wpe_display_headless_new() -> *mut wpe_platform::ffi::WPEDisplay;
}

const DARK_MODE_SETTING: &str = "/wpe-platform/dark-mode";
const PRIMARY_BUTTON: u32 = wpe_platform::ffi::WPE_BUTTON_PRIMARY as u32;
const SHIFT_LEVEL: i32 = 1;

#[derive(Debug, Clone)]
pub enum Command {
    Load(String),
    Resize { width: i32, height: i32 },
    SetScale(f64),
    SetFocused(bool),
    SetDarkMode(bool),
    PointerMove { x: f64, y: f64 },
    PointerButton { x: f64, y: f64, pressed: bool },
    /// Deltas use WPE's sign: negative `delta_y` moves the page down (scrollY grows).
    Scroll { x: f64, y: f64, delta_x: f64, delta_y: f64, precise: bool },
    Key { keysym: u32, pressed: bool },
}

#[derive(Debug)]
pub enum Event {
    /// BGRA8888 premultiplied, tightly packed, `width * 4` bytes per row.
    Frame { width: u32, height: u32, bgra: Vec<u8> },
    Title(String),
    LoadFailed(String),
}

pub struct Engine {
    context: glib::MainContext,
}

impl Engine {
    /// Starts the engine thread and returns once its view exists and that thread owns the
    /// context: `invoke` runs a command inline on the caller's thread while nobody owns it.
    pub fn start(
        url: String,
        width: i32,
        height: i32,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Engine {
        let context = glib::MainContext::new();
        let engine_context = context.clone();
        let (ready_sender, ready_receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                engine_context
                    .with_thread_default(|| {
                        VIEW.set(Some(EngineView::new(&url, width, height, on_event)));
                        ready_sender.send(()).expect("starter waits");
                        glib::MainLoop::new(Some(&engine_context), false).run();
                    })
                    .expect("fresh context has no other owner");
            })
            .expect("spawn engine thread");
        ready_receiver.recv().expect("engine thread started");
        Engine { context }
    }

    pub fn send(&self, command: Command) {
        self.context.invoke(move || {
            VIEW.with_borrow(|view| {
                view.as_ref().expect("engine command ran off the engine thread").apply(command)
            })
        });
    }
}

thread_local! {
    static VIEW: RefCell<Option<EngineView>> = const { RefCell::new(None) };
}

struct EngineView {
    web_view: wpe_webkit::WebView,
    view: wpe_platform::View,
    display: wpe_platform::Display,
    started: Instant,
}

impl EngineView {
    fn new(url: &str, width: i32, height: i32, on_event: impl Fn(Event) + 'static) -> Self {
        let on_event = std::rc::Rc::new(on_event);
        let display: wpe_platform::Display = unsafe { from_glib_full(wpe_display_headless_new()) };
        let web_view = wpe_webkit::WebView::builder().display(&display).build();
        let view = web_view.wpe_view().expect("web view has a WPE view");

        let toplevel = view.toplevel();
        eprintln!(
            "engine: toplevel before first resize: {:?}, mapped={}, visible={}, view {}x{} scale {}",
            toplevel.as_ref().map(|toplevel| toplevel.size()),
            view.is_mapped(),
            view.is_visible(),
            view.width(),
            view.height(),
            view.scale(),
        );
        let resized = toplevel.expect("headless view has a toplevel").resize(width, height);
        eprintln!("engine: resize({width}, {height}) -> {resized}, view {}x{}", view.width(), view.height());

        let frame_events = on_event.clone();
        view.connect_buffer_rendered(move |_, buffer| match buffer.import_to_pixels() {
            Ok(pixels) => frame_events(Event::Frame {
                width: buffer.width() as u32,
                height: buffer.height() as u32,
                bgra: pixels.to_vec(),
            }),
            Err(error) => eprintln!("engine: import_to_pixels failed: {error}"),
        });
        let title_events = on_event.clone();
        web_view.connect_title_notify(move |web_view| {
            title_events(Event::Title(web_view.title().map(Into::into).unwrap_or_default()));
        });
        web_view.connect_load_failed(move |_, _, uri, error| {
            on_event(Event::LoadFailed(format!("{uri}: {error}")));
            false
        });
        web_view.connect_web_process_terminated(|_, reason| eprintln!("engine: web process terminated: {reason:?}"));

        web_view.load_uri(url);
        Self { web_view, view, display, started: Instant::now() }
    }

    fn apply(&self, command: Command) {
        let view = &self.view;
        let time = self.started.elapsed().as_millis() as u32;
        let mouse = InputSource::Mouse;
        let none = Modifiers::empty();
        match command {
            Command::Load(url) => self.web_view.load_uri(&url),
            Command::Resize { width, height } => {
                self.toplevel().resize(width, height);
            }
            Command::SetScale(scale) => self.toplevel().scale_changed(scale),
            Command::SetFocused(true) => view.focus_in(),
            Command::SetFocused(false) => view.focus_out(),
            Command::SetDarkMode(is_dark) => {
                let settings = self.display.settings().expect("display has settings");
                let result = settings.set_boolean(DARK_MODE_SETTING, is_dark, SettingsSource::Application);
                eprintln!("engine: set {DARK_MODE_SETTING}={is_dark} -> {result:?}");
            }
            Command::PointerMove { x, y } => {
                view.event(&wpe_platform::Event::pointer_move_new(EventType::PointerMove, view, mouse, time, none, x, y, 0., 0.));
            }
            Command::PointerButton { x, y, pressed } => {
                let (kind, modifiers) = match pressed {
                    true => (EventType::PointerDown, Modifiers::POINTER_BUTTON1),
                    false => (EventType::PointerUp, none),
                };
                let press_count = if pressed { view.compute_press_count(x, y, PRIMARY_BUTTON, time) } else { 0 };
                view.event(&wpe_platform::Event::pointer_button_new(kind, view, mouse, time, modifiers, PRIMARY_BUTTON, x, y, press_count));
            }
            Command::Scroll { x, y, delta_x, delta_y, precise } => {
                view.event(&wpe_platform::Event::scroll_new(view, mouse, time, none, delta_x, delta_y, precise, false, x, y));
            }
            Command::Key { keysym, pressed } => {
                let Some(entry) = self.keymap_entry(keysym) else {
                    eprintln!("engine: no keycode for keysym {keysym:#x}");
                    return;
                };
                let kind = if pressed { EventType::KeyboardKeyDown } else { EventType::KeyboardKeyUp };
                let modifiers = if entry.level == SHIFT_LEVEL { Modifiers::KEYBOARD_SHIFT } else { none };
                view.event(&wpe_platform::Event::keyboard_new(kind, view, InputSource::Keyboard, time, modifiers, entry.keycode, keysym));
            }
        }
    }

    fn toplevel(&self) -> wpe_platform::Toplevel {
        self.view.toplevel().expect("headless view has a toplevel")
    }

    /// The crate leaves `wpe_keymap_get_entries_for_keyval` unbound, so this calls it raw.
    fn keymap_entry(&self, keysym: u32) -> Option<wpe_platform::ffi::WPEKeymapEntry> {
        let keymap = self.display.keymap()?;
        let mut entries = std::ptr::null_mut();
        let mut entry_count = 0;
        unsafe {
            let found = wpe_platform::ffi::wpe_keymap_get_entries_for_keyval(
                keymap.to_glib_none().0,
                keysym,
                &mut entries,
                &mut entry_count,
            );
            if found == glib::ffi::GFALSE || entry_count == 0 {
                return None;
            }
            let first = *entries;
            glib::ffi::g_free(entries.cast());
            Some(first)
        }
    }
}
