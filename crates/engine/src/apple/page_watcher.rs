//! One object per view that hears what WebKit says about it, as the view's navigation and UI
//! delegate and as the observer of its properties, and turns it into engine events.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr;
use std::rc::Rc;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    NSDictionary, NSError, NSKeyValueChangeKey, NSKeyValueObservingOptions,
    NSObjectNSKeyValueObserverRegistration, NSString, NSURLErrorCancelled, NSURLErrorDomain,
    ns_string,
};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKPermissionDecision, WKSecurityOrigin, WKUIDelegate, WKWebView,
    WKWebViewConfiguration, WKWindowFeatures,
};

use crate::{EngineEvent, ViewId};

pub(super) type EventSink = Rc<dyn Fn(EngineEvent)>;

/// WebKit's error domain and its code for a load stopped because another took its place, which
/// is not a failure. Foundation's `NSURLErrorCancelled` covers a load the user stopped.
const WEBKIT_ERROR_DOMAIN: &str = "WebKitErrorDomain";
const FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE: isize = 102;

/// The properties whose changes become events.
const TITLE: &str = "title";
const URL: &str = "URL";
const IS_LOADING: &str = "loading";
const CAN_GO_BACK: &str = "canGoBack";
const CAN_GO_FORWARD: &str = "canGoForward";
const OBSERVED_PROPERTIES: [&str; 5] = [TITLE, URL, IS_LOADING, CAN_GO_BACK, CAN_GO_FORWARD];

/// The only addresses a page may go to. Others, `file:` and the schemes of other apps such as
/// `mailto:`, are refused instead of being handed to the system.
const ALLOWED_SCHEMES: [&str; 5] = ["http", "https", "about", "blob", "data"];

pub(super) struct WatcherState {
    view: ViewId,
    emit: EventSink,
    last_history: Cell<Option<(bool, bool)>>,
    /// The address of the newest load, while it has failed and nothing has been committed since.
    failed_address: RefCell<Option<String>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class implements no `dealloc`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BrowserPageWatcher"]
    #[ivars = WatcherState]
    pub(super) struct PageWatcher;

    unsafe impl NSObjectProtocol for PageWatcher {}

    // TLS: the delegate leaves out `webView:didReceiveAuthenticationChallenge:completionHandler:`
    // on purpose. WebKit's own handling then refuses a certificate that does not check out, and
    // nothing here can ever answer a challenge with a credential.
    unsafe impl WKNavigationDelegate for PageWatcher {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            _web_view: &WKWebView,
            navigation_action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: a navigation action always carries its request.
            let request = unsafe { navigation_action.request() };
            let scheme = request.URL().and_then(|url| url.scheme());
            let is_allowed = scheme.is_some_and(|scheme| {
                let scheme = scheme.to_string().to_ascii_lowercase();
                ALLOWED_SCHEMES.contains(&scheme.as_str())
            });
            decision_handler.call((match is_allowed {
                true => WKNavigationActionPolicy::Allow,
                false => WKNavigationActionPolicy::Cancel,
            },));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.ivars().failed_address.take();
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.report_failure(web_view, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.report_failure(web_view, error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, _web_view: &WKWebView) {
            self.emit(EngineEvent::Crashed(self.ivars().view));
        }
    }

    unsafe impl WKUIDelegate for PageWatcher {
        /// A page asks for a new window. None tells WebKit that nothing was opened; the shell
        /// decides what to do with the address.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            navigation_action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            // SAFETY: a navigation action always carries its request.
            let request = unsafe { navigation_action.request() };
            if let Some(url) = request.URL().and_then(|url| url.absoluteString()) {
                let view = self.ivars().view;
                self.emit(EngineEvent::OpenRequested { view, url: url.to_string() });
            }
            None
        }

        /// Without an answer WebKit would ask the user; pages get no camera or microphone.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media_capture_permission(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _capture_type: WKMediaCaptureType,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            decision_handler.call((WKPermissionDecision::Deny,));
        }
    }

    impl PageWatcher {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            let (Some(key_path), Some(web_view)) =
                (key_path, object.and_then(|object| object.downcast_ref::<WKWebView>()))
            else {
                return;
            };
            self.report_property(&key_path.to_string(), web_view);
        }

        /// Location has no public delegate method on macOS: WebKit asks this one of its private
        /// UI delegate (WKUIDelegatePrivate.h, macOS 12 and newer), and without an answer the
        /// page waits for good. Pages get no location.
        #[unsafe(method(_webView:requestGeolocationPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn request_geolocation_permission(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            decision_handler.call((WKPermissionDecision::Deny,));
        }
    }
);

impl PageWatcher {
    /// Makes the watcher and has it hear `web_view`; [`PageWatcher::stop`] must be called
    /// before either is released.
    pub(super) fn watch(
        view: ViewId,
        web_view: &WKWebView,
        emit: EventSink,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let state = WatcherState {
            view,
            emit,
            last_history: Cell::new(None),
            failed_address: RefCell::new(None),
        };
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: NSObject's init, on a freshly allocated object.
        let watcher: Retained<Self> = unsafe { msg_send![super(this), init] };
        // SAFETY: WebKit holds its delegates weakly; the view keeps the watcher alive and
        // `stop` clears them before the watcher goes.
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*watcher)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(&*watcher)));
        }
        for property in OBSERVED_PROPERTIES {
            // SAFETY: the properties are WKWebView's documented observable ones, and `stop`
            // removes each observation before the watcher is released.
            unsafe {
                web_view.addObserver_forKeyPath_options_context(
                    &watcher,
                    &NSString::from_str(property),
                    NSKeyValueObservingOptions::empty(),
                    ptr::null_mut(),
                );
            }
        }
        watcher
    }

    /// Stops hearing `web_view`, which can outlive the watcher: the shell's window holds it
    /// too until it is done drawing it.
    pub(super) fn stop(&self, web_view: &WKWebView) {
        for property in OBSERVED_PROPERTIES {
            // SAFETY: `watch` added exactly these observations.
            unsafe { web_view.removeObserver_forKeyPath(self, &NSString::from_str(property)) };
        }
        // SAFETY: clearing a delegate is always allowed.
        unsafe {
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
    }

    /// The address whose load failed last, unless a page has been committed since.
    pub(super) fn failed_address(&self) -> Option<String> {
        self.ivars().failed_address.borrow().clone()
    }

    fn emit(&self, event: EngineEvent) {
        (self.ivars().emit)(event);
    }

    fn report_property(&self, property: &str, web_view: &WKWebView) {
        let view = self.ivars().view;
        // SAFETY: plain property reads on the main thread, where the watcher runs.
        unsafe {
            match property {
                TITLE => {
                    let title = web_view
                        .title()
                        .map(|title| title.to_string())
                        .unwrap_or_default();
                    self.emit(EngineEvent::Title { view, title });
                }
                URL => {
                    let url = web_view.URL().and_then(|url| url.absoluteString());
                    let url = url.map(|url| url.to_string()).unwrap_or_default();
                    self.emit(EngineEvent::Url { view, url });
                }
                IS_LOADING => self.emit(match web_view.isLoading() {
                    true => EngineEvent::LoadStarted(view),
                    false => EngineEvent::LoadFinished(view),
                }),
                CAN_GO_BACK | CAN_GO_FORWARD => {
                    self.report_history(web_view.canGoBack(), web_view.canGoForward())
                }
                _ => {}
            }
        }
    }

    /// Both properties change for one step through history; the shell hears of each state once.
    fn report_history(&self, can_go_back: bool, can_go_forward: bool) {
        let state = (can_go_back, can_go_forward);
        if self.ivars().last_history.replace(Some(state)) != Some(state) {
            let view = self.ivars().view;
            self.emit(EngineEvent::History {
                view,
                can_go_back,
                can_go_forward,
            });
        }
    }

    fn report_failure(&self, web_view: &WKWebView, error: &NSError) {
        if was_interrupted(error) {
            return;
        }
        let url = failing_url(error)
            .or_else(|| unsafe { web_view.URL() }.and_then(|url| url.absoluteString()))
            .map(|url| url.to_string())
            .unwrap_or_default();
        let reason = error.localizedDescription().to_string();
        self.ivars().failed_address.replace(Some(url.clone()));
        let view = self.ivars().view;
        self.emit(EngineEvent::LoadFailed { view, url, reason });
    }
}

/// A load that stopped because the user or another load took its place is not a failure.
fn was_interrupted(error: &NSError) -> bool {
    let domain = error.domain();
    let code = error.code();
    // SAFETY: a framework constant, read on the main thread.
    let foundation_domain = unsafe { NSURLErrorDomain };
    (*domain == *foundation_domain && code == NSURLErrorCancelled)
        || (domain.to_string() == WEBKIT_ERROR_DOMAIN
            && code == FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE)
}

/// The address the error names, which is the one that failed even when the view still shows
/// the page before it.
fn failing_url(error: &NSError) -> Option<Retained<NSString>> {
    let info = error.userInfo();
    let value = info.objectForKey(ns_string!("NSErrorFailingURLStringKey"))?;
    value.downcast::<NSString>().ok()
}
