//! One web view: the shell's commands go in, WebKit's signals come out as events.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glib::object::ObjectExt;
use glib::value::ToValue;
use wpe_platform::{BufferExt, ToplevelExt, ViewExt};
use wpe_webkit::{
    Image, ImageList, LoadEvent, NavigationAction, NetworkError, PermissionRequestExt, PolicyError,
    WebView, WebViewExt,
};

use super::frames::LatestFrames;
use super::input::InputTranslator;
use super::session::Session;
use crate::{Bitmap, EngineEvent, InputEvent, ViewId, ViewSize};

pub(crate) type EventSink = Rc<dyn Fn(EngineEvent)>;

const BYTES_PER_PIXEL: usize = 4;
const SMALLEST_SIDE: u32 = 1;

pub(crate) struct View {
    web_view: WebView,
    wpe_view: wpe_platform::View,
    input: InputTranslator,
    /// The address of the newest load, while it has failed and no other load has committed.
    failed_address: Rc<RefCell<Option<String>>>,
}

impl View {
    pub(crate) fn open(
        id: ViewId,
        size: ViewSize,
        scale: f64,
        url: &str,
        session: &Session,
        frames: LatestFrames,
        emit: EventSink,
    ) -> Self {
        let web_view = WebView::builder()
            .display(&session.display)
            .network_session(&session.network_session)
            .web_context(&session.web_context)
            .build();
        let wpe_view = web_view
            .wpe_view()
            .expect("a web view on a WPE display has a WPE view");
        let view = Self {
            web_view,
            wpe_view,
            input: InputTranslator::new(),
            failed_address: Rc::default(),
        };
        view.resize(size);
        view.set_scale(scale);

        report_frames(id, &view.wpe_view, frames, emit.clone());
        report_page_state(id, &view.web_view, emit.clone());
        report_history(id, &view.web_view, emit.clone());
        report_favicon(id, &view.web_view, emit.clone());
        report_failures(
            id,
            &view.web_view,
            view.failed_address.clone(),
            emit.clone(),
        );
        report_window_requests(id, &view.web_view, emit);
        deny_permissions(&view.web_view);

        view.load(url);
        view
    }

    pub(crate) fn load(&self, url: &str) {
        self.web_view.load_uri(url);
    }

    pub(crate) fn go_back(&self) {
        self.web_view.go_back();
    }

    pub(crate) fn go_forward(&self) {
        self.web_view.go_forward();
    }

    /// After a failed load WebKit would reload its own error page; the address that failed is
    /// what the user means to try again.
    pub(crate) fn reload(&self) {
        let failed_address = self.failed_address.borrow().clone();
        match failed_address {
            Some(address) => self.load(&address),
            None => self.web_view.reload(),
        }
    }

    pub(crate) fn resize(&self, size: ViewSize) {
        // A view that was given no area sometimes never draws again, so it keeps one pixel.
        let width = size.width.max(SMALLEST_SIDE) as i32;
        let height = size.height.max(SMALLEST_SIDE) as i32;
        // False only says the size is the one it already has.
        self.toplevel().resize(width, height);
    }

    pub(crate) fn set_scale(&self, scale: f64) {
        // WPE means this call for platform code, which on the headless display is nobody: the
        // display has no screen to take a scale from.
        self.toplevel().scale_changed(scale);
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        self.wpe_view.set_visible(visible);
    }

    pub(crate) fn set_focused(&self, focused: bool) {
        // As with the scale: no compositor hands out focus on the headless display.
        match focused {
            true => self.wpe_view.focus_in(),
            false => self.wpe_view.focus_out(),
        }
    }

    pub(crate) fn input(&self, event: InputEvent) {
        self.wpe_view
            .event(&self.input.translate(&self.wpe_view, event));
    }

    fn toplevel(&self) -> wpe_platform::Toplevel {
        self.wpe_view
            .toplevel()
            .expect("a headless view has its own toplevel")
    }
}

fn report_frames(id: ViewId, wpe_view: &wpe_platform::View, frames: LatestFrames, emit: EventSink) {
    wpe_view.connect_buffer_rendered(move |_, buffer| {
        let pixels = match buffer.import_to_pixels() {
            Ok(pixels) => pixels,
            Err(error) => return eprintln!("engine: frame of {id:?} cannot be read: {error}"),
        };
        let (width, height) = (buffer.width() as u32, buffer.height() as u32);
        if pixels.len() != width as usize * height as usize * BYTES_PER_PIXEL {
            let byte_count = pixels.len();
            return eprintln!("engine: frame of {id:?} is {width}x{height} in {byte_count} bytes");
        }
        // WebKit draws into this buffer again once the handler returns, so the copy is needed.
        let frame = Bitmap {
            width,
            height,
            pixels: pixels.to_vec(),
        };
        if frames.put(id, frame) {
            emit(EngineEvent::FrameReady(id));
        }
    });
}

fn report_page_state(id: ViewId, web_view: &WebView, emit: EventSink) {
    let title_sink = emit.clone();
    web_view.connect_title_notify(move |web_view| {
        let title = web_view.title().unwrap_or_default().into();
        title_sink(EngineEvent::Title { view: id, title });
    });
    let url_sink = emit.clone();
    web_view.connect_uri_notify(move |web_view| {
        let url = web_view.uri().unwrap_or_default().into();
        url_sink(EngineEvent::Url { view: id, url });
    });
    web_view.connect_is_loading_notify(move |web_view| {
        emit(match web_view.is_loading() {
            true => EngineEvent::LoadStarted(id),
            false => EngineEvent::LoadFinished(id),
        });
    });
}

fn report_history(id: ViewId, web_view: &WebView, emit: EventSink) {
    let last_reported = Cell::new(None);
    let report = Rc::new(move |web_view: &WebView| {
        let (can_go_back, can_go_forward) = (web_view.can_go_back(), web_view.can_go_forward());
        if last_reported.replace(Some((can_go_back, can_go_forward)))
            != Some((can_go_back, can_go_forward))
        {
            emit(EngineEvent::History {
                view: id,
                can_go_back,
                can_go_forward,
            });
        }
    });

    // No single signal covers it: a load commits, a script moves within the page (the address
    // changes), or a script adds an entry without changing the address (the list changes).
    let on_load = report.clone();
    web_view.connect_load_changed(move |web_view, _| on_load(web_view));
    let on_address = report.clone();
    web_view.connect_uri_notify(move |web_view| on_address(web_view));
    // The list belongs to the web view, so its handler must not keep the web view alive.
    let list_owner = web_view.downgrade();
    let list = web_view
        .back_forward_list()
        .expect("a web view has a back and forward list");
    list.connect_local("changed", false, move |_| {
        if let Some(web_view) = list_owner.upgrade() {
            report(&web_view);
        }
        None
    });
}

fn report_favicon(id: ViewId, web_view: &WebView, emit: EventSink) {
    web_view.connect_page_icons_notify(move |web_view| {
        if let Some(icon) = web_view.page_icons().and_then(largest_icon) {
            emit(EngineEvent::Favicon { view: id, icon });
        }
    });
}

fn largest_icon(icons: ImageList) -> Option<Bitmap> {
    let largest = (0..icons.length())
        .filter_map(|index| icons.get(index))
        .max_by_key(Image::width);
    largest.and_then(|icon| bitmap(&icon))
}

fn bitmap(image: &Image) -> Option<Bitmap> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let row_length = width * BYTES_PER_PIXEL;
    let stride = image.stride() as usize;
    let bytes = image.as_bytes()?;
    if width == 0 || stride < row_length || bytes.len() < stride * height {
        return None;
    }
    // A row can be longer than its pixels; the padding is dropped.
    let pixels = bytes
        .chunks(stride)
        .take(height)
        .flat_map(|row| &row[..row_length])
        .copied();
    Some(Bitmap {
        width: width as u32,
        height: height as u32,
        pixels: pixels.collect(),
    })
}

fn report_failures(
    id: ViewId,
    web_view: &WebView,
    failed_address: Rc<RefCell<Option<String>>>,
    emit: EventSink,
) {
    let failure_sink = emit.clone();
    let failed = failed_address.clone();
    web_view.connect_load_failed(move |_, _, url, error| {
        if !was_interrupted(error) {
            failed.replace(Some(url.to_owned()));
            let (url, reason) = (url.to_owned(), error.message().to_owned());
            failure_sink(EngineEvent::LoadFailed {
                view: id,
                url,
                reason,
            });
        }
        // False lets WebKit go on and show its own error page in the view.
        false
    });
    // A page of another address ends the failure. WebKit's error page, and a later load of the
    // same address, keep it, which makes Reload a load of that address: the same thing.
    web_view.connect_load_changed(move |web_view, event| {
        let is_the_failed_address = web_view
            .uri()
            .is_some_and(|uri| failed_address.borrow().as_deref() == Some(uri.as_str()));
        if event == LoadEvent::Committed && !is_the_failed_address {
            failed_address.take();
        }
    });
    web_view.connect_web_process_terminated(move |_, _| emit(EngineEvent::Crashed(id)));
}

/// A load that stopped because another one took its place is not a failure.
fn was_interrupted(error: &glib::Error) -> bool {
    error.matches(NetworkError::Cancelled)
        || error.matches(PolicyError::FrameLoadInterruptedByPolicyChange)
}

fn report_window_requests(id: ViewId, web_view: &WebView, emit: EventSink) {
    // The crate's connect_create cannot answer "no view", so the signal is connected by name.
    web_view.connect_local("create", false, move |arguments| {
        let mut action: NavigationAction = arguments[1]
            .get()
            .expect("create carries a navigation action");
        if let Some(url) = action.request().and_then(|request| request.uri()) {
            emit(EngineEvent::OpenRequested {
                view: id,
                url: url.into(),
            });
        }
        // No view is how WebKit is told that nothing was opened.
        Some(None::<WebView>.to_value())
    });
}

fn deny_permissions(web_view: &WebView) {
    web_view.connect_permission_request(|_, request| {
        request.deny();
        // True says the request was handled here.
        true
    });
}
