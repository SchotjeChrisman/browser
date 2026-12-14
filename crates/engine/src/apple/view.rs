//! One WKWebView and the watcher that reports on it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly as _, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
};
use objc2_foundation::{NSRect, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

use super::page_icon::IconFetcher;
use super::page_watcher::{EventSink, PageWatcher};
use crate::{EngineEvent, ViewId};

/// Makes pages' location requests fail as denied; the file says why.
const DENY_LOCATION_SCRIPT: &str = include_str!("deny_location.js");

/// What a load of an address `NSURL` cannot read reports, in place of WebKit's own words.
const UNREADABLE_ADDRESS: &str = "The address cannot be read";

pub(super) struct View {
    id: ViewId,
    web_view: Retained<WKWebView>,
    watcher: Retained<PageWatcher>,
    emit: EventSink,
}

impl View {
    pub(super) fn open(
        id: ViewId,
        data_store: &WKWebsiteDataStore,
        icons: Rc<IconFetcher>,
        emit: EventSink,
        mtm: MainThreadMarker,
    ) -> View {
        // SAFETY: a new configuration, given the profile's store and the script before any view
        // uses it.
        let web_view = unsafe {
            let configuration = WKWebViewConfiguration::new(mtm);
            configuration.setWebsiteDataStore(data_store);
            let deny_location = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                WKUserScript::alloc(mtm),
                &NSString::from_str(DENY_LOCATION_SCRIPT),
                WKUserScriptInjectionTime::AtDocumentStart,
                false,
            );
            configuration
                .userContentController()
                .addUserScript(&deny_location);
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::ZERO,
                &configuration,
            )
        };
        let watcher = PageWatcher::watch(id, &web_view, icons, emit.clone(), mtm);
        View {
            id,
            web_view,
            watcher,
            emit,
        }
    }

    pub(super) fn load(&self, url: &str) {
        let Some(address) = NSURL::URLWithString(&NSString::from_str(url)) else {
            let (view, url, reason) = (self.id, url.to_owned(), UNREADABLE_ADDRESS.to_owned());
            return (self.emit)(EngineEvent::LoadFailed { view, url, reason });
        };
        // SAFETY: a request for an address NSURL accepted; WebKit decides whether to follow it.
        unsafe {
            self.web_view
                .loadRequest(&NSURLRequest::requestWithURL(&address))
        };
    }

    pub(super) fn go_back(&self) {
        // SAFETY: does nothing where there is no page to go back to.
        unsafe { self.web_view.goBack() };
    }

    pub(super) fn go_forward(&self) {
        // SAFETY: does nothing where there is no page to go forward to.
        unsafe { self.web_view.goForward() };
    }

    /// After a failed load WebKit would reload the page before it, or nothing at all when the
    /// failed load was the first; the address that failed is what the user means to try again.
    pub(super) fn reload(&self) {
        match self.watcher.failed_address() {
            Some(failed) => self.load(&failed),
            // SAFETY: reloads whatever the view has committed.
            None => unsafe { drop(self.web_view.reload()) },
        }
    }

    pub(super) fn set_dark_mode(&self, is_dark: bool) {
        // SAFETY: framework constants, read on the main thread.
        let name = unsafe {
            match is_dark {
                true => NSAppearanceNameDarkAqua,
                false => NSAppearanceNameAqua,
            }
        };
        self.web_view
            .setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }

    pub(super) fn round_corners(&self, radius: f64) {
        self.web_view.setWantsLayer(true);
        // SAFETY: a layer-backed view has a CALayer, which takes these two properties; the
        // window that shows the view sets its frame and order, not its layer's corners.
        unsafe {
            let layer: Option<Retained<AnyObject>> = msg_send![&*self.web_view, layer];
            if let Some(layer) = layer {
                let _: () = msg_send![&*layer, setCornerRadius: radius];
                let _: () = msg_send![&*layer, setMasksToBounds: true];
            }
        }
    }

    pub(super) fn as_ns_view(&self) -> NonNull<c_void> {
        NonNull::from(&*self.web_view).cast()
    }
}

impl Drop for View {
    /// The window can hold the web view a while longer; from now on it loads nothing and
    /// reports to nobody.
    fn drop(&mut self) {
        self.watcher.stop(&self.web_view);
        // SAFETY: stopping a view that may or may not be loading.
        unsafe { self.web_view.stopLoading() };
    }
}
