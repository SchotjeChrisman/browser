//! What the engine reports, applied to the window: what a page changed goes to the core as an
//! action, frames, icons, crashes and failed loads go to the web views.

use std::sync::mpsc::Receiver;

use browser_core::model::TabId;
use browser_core::state::{Action, PageChange};
use browser_engine::{Bitmap, EngineEvent};
use gpui::{Context, Window};
use url::Url;

use super::BrowserWindow;
use crate::web_view;

/// Applies the engine's events as they come, until the engine stops or the window is gone.
pub(super) fn listen(
    events: Receiver<EngineEvent>,
    window: &Window,
    cx: &mut Context<BrowserWindow>,
) {
    let listening = cx.spawn_in(window, async move |browser, cx| {
        let mut events = events;
        loop {
            // Waiting blocks a thread, so a background thread does it and hands the receiver
            // back with what it got.
            let waiting = cx.background_executor().spawn(async move {
                let batch = next_batch(&events);
                (batch, events)
            });
            let (batch, returned_events) = waiting.await;
            events = returned_events;
            let Some(batch) = batch else {
                return;
            };
            let applied = browser.update_in(cx, |browser, window, cx| {
                browser.apply_engine_events(batch, window, cx)
            });
            if applied.is_err() {
                return;
            }
        }
    });
    listening.detach();
}

/// Waits for the next event and takes those that came with it, so that one redraw shows them
/// all. `None` once the engine has stopped.
fn next_batch(events: &Receiver<EngineEvent>) -> Option<Vec<EngineEvent>> {
    let first = events.recv().ok()?;
    Some(std::iter::once(first).chain(events.try_iter()).collect())
}

impl BrowserWindow {
    fn apply_engine_events(
        &mut self,
        events: Vec<EngineEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for event in events {
            self.apply_engine_event(event, window, cx);
        }
        cx.notify();
    }

    fn apply_engine_event(
        &mut self,
        event: EngineEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = web_view::tab_of(event.view());
        let mut page_changed = |change| {
            let action = Action::PageChanged { tab, change };
            self.dispatch(action, window, cx);
        };
        match event {
            EngineEvent::FrameReady(_) => self.web_views.take_frame(tab, window),
            EngineEvent::Favicon { icon, .. } => self.set_icon(tab, icon, window),
            EngineEvent::Crashed(_) => self.web_views.set_crashed(tab, true),
            EngineEvent::Url { url, .. } => self.address_changed(tab, &url, window, cx),
            EngineEvent::Title { title, .. } => page_changed(PageChange::Title(title)),
            EngineEvent::LoadStarted(_) => {
                page_changed(PageChange::Loading(true));
                // A crashed view only loads again when it is restarted.
                self.web_views.set_crashed(tab, false);
            }
            EngineEvent::LoadFinished(_) => {
                page_changed(PageChange::Loading(false));
                self.web_views.load_finished(tab);
            }
            EngineEvent::History {
                can_go_back,
                can_go_forward,
                ..
            } => page_changed(PageChange::History {
                can_go_back,
                can_go_forward,
            }),
            // WebKit goes on to show its own page with the reason, under the address that
            // failed and without a title, and reports both as it does for any page. The card
            // shows the browser's notice in its place.
            EngineEvent::LoadFailed { url, reason, .. } => {
                if let Some(address) = parsed(&url) {
                    self.web_views.load_failed(tab, address, reason);
                }
            }
            EngineEvent::OpenRequested { url, .. } => {
                if let Some(url) = parsed(&url) {
                    self.dispatch(Action::OpenTab { url, group: None }, window, cx);
                }
            }
        }
    }

    fn address_changed(
        &mut self,
        tab: TabId,
        address: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A view whose page crashed names no address. The tab keeps the one it had, which is
        // what loading it again goes back to.
        if address.is_empty() {
            return;
        }
        let Some(url) = parsed(address) else {
            return;
        };
        self.web_views.address_changed(tab, &url, window);
        let change = PageChange::Url(url);
        self.dispatch(Action::PageChanged { tab, change }, window, cx);
    }

    fn set_icon(&mut self, tab: TabId, icon: Bitmap, window: &mut Window) {
        // Without a tab the icon is of a page that was closed while it was on the way.
        if let Some(address) = self.state.tab(tab).map(|tab| tab.url.clone()) {
            self.web_views.set_icon(tab, icon, address, window);
        }
    }
}

/// The engine names an address as text. One that is no URL is reported and then left out:
/// there is nothing the window could show for it.
fn parsed(address: &str) -> Option<Url> {
    match Url::parse(address) {
        Ok(url) => Some(url),
        Err(error) => {
            eprintln!("browser: the engine named {address:?}, which is no address: {error}");
            None
        }
    }
}
