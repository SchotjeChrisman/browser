//! Apple's WKWebView on macOS.
//!
//! WebKit's objects belong to the main thread, where the shell runs too, so a command runs at
//! once instead of hopping to an engine thread. Each view is an `NSView` that the shell places
//! in its window: drawing, size, scale, visibility, focus and input are the window's there, so
//! the commands for them do nothing here and no frame is ever ready.

mod data_store;
mod page_icon;
mod page_watcher;
mod view;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_web_kit::WKWebsiteDataStore;

use crate::{Bitmap, EngineCommand, EngineConfig, EngineEvent, ViewId};
use page_icon::IconFetcher;
use page_watcher::EventSink;
use view::View;

pub struct Engine {
    config: EngineConfig,
    emit: EventSink,
    /// Made with the first view: the engine is started before the application exists.
    data_store: OnceCell<Retained<WKWebsiteDataStore>>,
    icons: OnceCell<Rc<IconFetcher>>,
    views: RefCell<HashMap<ViewId, View>>,
    is_dark: Cell<bool>,
    mtm: MainThreadMarker,
}

impl Engine {
    /// `on_event` is called on the main thread, from inside WebKit's callbacks. It must hand
    /// the event over and return, and must not call the engine.
    pub fn start(config: EngineConfig, on_event: impl Fn(EngineEvent) + Send + 'static) -> Engine {
        let mtm = MainThreadMarker::new()
            .expect("the engine is started on the main thread, which is WebKit's on macOS");
        Engine {
            config,
            emit: Rc::new(on_event),
            data_store: OnceCell::new(),
            icons: OnceCell::new(),
            views: RefCell::new(HashMap::new()),
            is_dark: Cell::new(false),
            mtm,
        }
    }

    /// Runs the command before it returns.
    pub fn send(&self, command: EngineCommand) {
        match command {
            EngineCommand::Open { view, url, .. } => self.open(view, &url),
            EngineCommand::Close(view) => self.close(view),
            EngineCommand::Load { view, url } => self.on_view(view, |view| view.load(&url)),
            EngineCommand::GoBack(view) => self.on_view(view, View::go_back),
            EngineCommand::GoForward(view) => self.on_view(view, View::go_forward),
            EngineCommand::Reload(view) => self.on_view(view, View::reload),
            EngineCommand::SetDarkMode(is_dark) => self.set_dark_mode(is_dark),
            EngineCommand::Resize { .. }
            | EngineCommand::SetScale { .. }
            | EngineCommand::SetVisible { .. }
            | EngineCommand::SetFocused { .. }
            | EngineCommand::Input { .. } => {}
        }
    }

    /// Always `None`: the window draws the views itself.
    pub fn take_frame(&self, _view: ViewId) -> Option<Bitmap> {
        None
    }

    /// The view as an `NSView` for the window to show, with its corners rounded by
    /// `corner_radius` points. The engine keeps its own reference until the view is closed;
    /// whoever shows it retains it for as long as they do.
    pub fn native_view(&self, view: ViewId, corner_radius: f64) -> Option<NonNull<c_void>> {
        let views = self.views.borrow();
        let view = views.get(&view)?;
        view.round_corners(corner_radius);
        Some(view.as_ns_view())
    }

    fn open(&self, id: ViewId, url: &str) {
        if self.views.borrow().contains_key(&id) {
            return eprintln!("engine: {id:?} is already open, not opened again");
        }
        let data_store = self
            .data_store
            .get_or_init(|| data_store::for_profile(&self.config.data_directory, self.mtm));
        let icons = self.icons.get_or_init(|| IconFetcher::new(self.mtm));
        let view = View::open(id, data_store, icons.clone(), self.emit.clone(), self.mtm);
        view.set_dark_mode(self.is_dark.get());
        self.views.borrow_mut().insert(id, view);
        // Loaded once the view is in the map: WebKit reports the start of the load at once.
        self.on_view(id, |view| view.load(url));
    }

    fn close(&self, id: ViewId) {
        let closed = self.views.borrow_mut().remove(&id);
        if closed.is_none() {
            eprintln!("engine: {id:?} is not open, nothing to close");
        }
        // Dropped here, outside the borrow of the map.
    }

    fn set_dark_mode(&self, is_dark: bool) {
        self.is_dark.set(is_dark);
        for view in self.views.borrow().values() {
            view.set_dark_mode(is_dark);
        }
    }

    fn on_view(&self, id: ViewId, action: impl FnOnce(&View)) {
        match self.views.borrow().get(&id) {
            Some(view) => action(view),
            None => eprintln!("engine: command for {id:?}, which is not open"),
        }
    }
}
