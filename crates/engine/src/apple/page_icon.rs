//! Page icons. WebKit on macOS has no icon API: the page names its icon's address, which is
//! fetched here without cookies, at most a megabyte and ten seconds of it, and drawn into the
//! engine's pixel format.

use std::ptr;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread as _, MainThreadMarker};
use objc2_app_kit::{NSBitmapFormat, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext};
use objc2_foundation::{
    NSData, NSError, NSOperationQueue, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::WKWebView;

use super::page_watcher::EventSink;
use crate::{Bitmap, EngineEvent, ViewId};

const ICON_ADDRESS_SCRIPT: &str = include_str!("icon_address.js");
const LARGEST_ICON_BYTES: usize = 1024 * 1024;
const FETCH_TIMEOUT_SECONDS: f64 = 10.0;
/// The shell shows icons at 16 points; a larger one is drawn at most this many pixels a side.
const LARGEST_SIDE: isize = 256;
const BITS_PER_SAMPLE: isize = 8;
const SAMPLES_PER_PIXEL: isize = 4;
const BYTES_PER_PIXEL: isize = 4;
const WEB_SCHEMES: [&str; 2] = ["http", "https"];

pub(super) struct IconFetcher {
    session: Retained<NSURLSession>,
}

impl IconFetcher {
    pub(super) fn new(_mtm: MainThreadMarker) -> Rc<Self> {
        let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        configuration.setTimeoutIntervalForResource(FETCH_TIMEOUT_SECONDS);
        // An icon is no reason to send the site's cookies or keep new ones.
        configuration.setHTTPCookieStorage(None);
        configuration.setHTTPShouldSetCookies(false);
        // SAFETY: no delegate; answers come on the main queue, where the views and the event
        // sink live.
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &configuration,
                None,
                Some(&NSOperationQueue::mainQueue()),
            )
        };
        Rc::new(Self { session })
    }

    /// Asks the page in `web_view` for its icon, and reports the icon once it has it.
    pub(super) fn fetch(self: &Rc<Self>, view: ViewId, web_view: &WKWebView, emit: EventSink) {
        let fetcher = Rc::clone(self);
        let on_address = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit hands over the script's value, a string, or nil when it failed.
            let value = unsafe { value.as_ref() };
            let address = value.and_then(|value| value.downcast_ref::<NSString>());
            if let Some(address) = address {
                fetcher.download(view, &address.to_string(), emit.clone());
            }
        });
        // SAFETY: WebKit calls the block on the main thread, once.
        unsafe {
            web_view.evaluateJavaScript_completionHandler(
                &NSString::from_str(ICON_ADDRESS_SCRIPT),
                Some(&on_address),
            );
        }
    }

    fn download(&self, view: ViewId, address: &str, emit: EventSink) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            return;
        };
        let scheme = url
            .scheme()
            .map(|scheme| scheme.to_string().to_ascii_lowercase());
        if !scheme.is_some_and(|scheme| WEB_SCHEMES.contains(&scheme.as_str())) {
            return;
        }
        let on_data = RcBlock::new(
            move |data: *mut NSData, _response: *mut NSURLResponse, _error: *mut NSError| {
                // SAFETY: the session hands over the body it got, or nil.
                let Some(data) = (unsafe { data.as_ref() }) else {
                    return;
                };
                if data.length() > LARGEST_ICON_BYTES {
                    return;
                }
                if let Some(icon) = decode(data) {
                    emit(EngineEvent::Favicon { view, icon });
                }
            },
        );
        // SAFETY: the session calls the block once, on the main queue it was given.
        let task = unsafe {
            self.session
                .dataTaskWithURL_completionHandler(&url, &on_data)
        };
        task.resume();
    }
}

impl Drop for IconFetcher {
    fn drop(&mut self) {
        self.session.invalidateAndCancel();
    }
}

/// The largest picture in the file, drawn as premultiplied BGRA; `None` for anything that is
/// not a picture AppKit reads, such as an error page.
fn decode(data: &NSData) -> Option<Bitmap> {
    let pictures = NSBitmapImageRep::imageRepsWithData(data);
    let largest = pictures.iter().max_by_key(|picture| picture.pixelsWide())?;
    if largest.pixelsWide() <= 0 || largest.pixelsHigh() <= 0 {
        return None;
    }
    let width = largest.pixelsWide().min(LARGEST_SIDE);
    let height = largest.pixelsHigh().min(LARGEST_SIDE);
    let row_length = width * BYTES_PER_PIXEL;
    // SAFETY: AppKit allocates the pixels itself (no planes are passed), as 8-bit RGBA with
    // premultiplied alpha last, rows of exactly `row_length` bytes.
    let canvas = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            width,
            height,
            BITS_PER_SAMPLE,
            SAMPLES_PER_PIXEL,
            true,
            false,
            NSDeviceRGBColorSpace,
            NSBitmapFormat::empty(),
            row_length,
            BITS_PER_SAMPLE * SAMPLES_PER_PIXEL,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&canvas)?;
    let previous = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let area = NSRect::new(
        NSPoint::new(0., 0.),
        NSSize::new(width as f64, height as f64),
    );
    largest.drawInRect(area);
    context.flushGraphics();
    NSGraphicsContext::setCurrentContext(previous.as_deref());

    let byte_count = (row_length * height) as usize;
    // SAFETY: the canvas owns `byte_count` bytes of pixels and outlives this copy.
    let rgba = unsafe { std::slice::from_raw_parts(canvas.bitmapData(), byte_count) };
    let (rgba_pixels, _) = rgba.as_chunks::<{ BYTES_PER_PIXEL as usize }>();
    let pixels = rgba_pixels
        .iter()
        .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
        .collect();
    Some(Bitmap {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}
