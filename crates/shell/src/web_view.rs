//! The engine's web views, one for each tab that has been on screen, and the page area that
//! shows one of them.
//!
//! Everything the engine is asked goes through [`WebViews`]. It keeps the view on screen at the
//! size and scale of the page area, gives it the keyboard while the page area has it, hides the
//! others, and holds each view's latest frame and icon as images gpui can draw.

mod card;
mod held_inputs;
mod images;
mod layout;
mod load_failure;
mod notice;
mod page_icon;
mod page_input;

use std::collections::HashMap;
use std::sync::Arc;

use browser_core::address;
use browser_core::model::TabId;
use browser_core::state::Navigation;
use browser_engine::{Bitmap, Engine, EngineCommand, InputEvent, ViewId};
use gpui::{Bounds, Div, FocusHandle, Pixels, RenderImage, Window};
use url::Url;

use card::CardContent;
pub use card::InputSink;
use held_inputs::HeldInputs;
pub use layout::{PageArea, card_bounds, page_area};
use load_failure::LoadFailure;
use notice::Notice;
use page_icon::PageIcon;

use crate::theme::Theme;

pub struct WebViews {
    engine: Engine,
    pages: HashMap<TabId, Page>,
    /// The tab whose view is on screen.
    shown: Option<TabId>,
    /// The size and scale of the page area now.
    area: PageArea,
    has_keyboard_focus: bool,
    held_inputs: HeldInputs,
}

/// What the shell keeps of one web view.
struct Page {
    // ponytail: a tab that is not on screen keeps its last frame, about 4 MB at 1440x900, so
    // that it shows at once when it comes back: a page that stands still draws no new one. Drop
    // the frames of hidden tabs once the engine can be asked to draw a view again.
    frame: Option<Arc<RenderImage>>,
    icon: Option<PageIcon>,
    /// The size and scale the engine was last told for this view.
    area: PageArea,
    /// The address the view was opened with, or the one it has named since.
    address: Url,
    has_crashed: bool,
    failure: Option<LoadFailure>,
    /// The engine's own view, which the window draws itself on macOS.
    #[cfg(target_os = "macos")]
    native_view: Option<gpui::NativeView>,
}

impl Page {
    /// What the card says in place of the page, if it is not there to show.
    fn notice(&self) -> Option<Notice> {
        if self.has_crashed {
            return Some(Notice::Crashed);
        }
        let failure = self.failure.as_ref()?;
        Some(Notice::LoadFailed(failure.reason.clone()))
    }
}

impl WebViews {
    pub fn new(engine: Engine, area: PageArea, is_dark: bool) -> Self {
        let web_views = Self {
            engine,
            pages: HashMap::new(),
            shown: None,
            area,
            has_keyboard_focus: false,
            held_inputs: HeldInputs::default(),
        };
        web_views.set_dark_mode(is_dark);
        web_views
    }

    pub fn open(&mut self, tab: TabId, url: &Url) {
        self.engine.send(EngineCommand::Open {
            view: view_of(tab),
            size: self.area.size,
            scale: f64::from(self.area.scale),
            url: url.to_string(),
        });
        let page = Page {
            frame: None,
            icon: None,
            area: self.area,
            address: url.clone(),
            has_crashed: false,
            failure: None,
            #[cfg(target_os = "macos")]
            native_view: None,
        };
        self.pages.insert(tab, page);
    }

    /// Puts the tab's view in the window, to be shown where its card is. `background` is the
    /// window's colour: gpui opens a square hole for the view, and it shows in the hole's
    /// corners outside the card's round ones, and where the view lags behind a resize.
    #[cfg(target_os = "macos")]
    pub fn attach_native_view(
        &mut self,
        tab: TabId,
        background: gpui::Rgba,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let Some(page) = self.pages.get_mut(&tab) else {
            return;
        };
        let radius = f64::from(layout::CARD_RADIUS.as_f32());
        let Some(view) = self.engine.native_view(view_of(tab), radius) else {
            return eprintln!("browser: the engine has no view for {tab:?}");
        };
        // SAFETY: the engine hands out a live WKWebView of its own, and each one only once,
        // here, so it is in no other view hierarchy.
        match unsafe { gpui::NativeView::new(view, window, cx) } {
            Ok(native_view) => {
                crate::keymap::reserve_keys(&native_view);
                native_view.set_background(background, cx);
                page.native_view = Some(native_view);
            }
            Err(error) => eprintln!("browser: the page of {tab:?} cannot be shown: {error:#}"),
        }
    }

    /// The native view of the tab on screen, which takes the keyboard for the page.
    #[cfg(target_os = "macos")]
    pub fn shown_native_view(&self) -> Option<&gpui::NativeView> {
        self.pages.get(&self.shown?)?.native_view.as_ref()
    }

    #[cfg(target_os = "macos")]
    pub fn set_native_background(&self, background: gpui::Rgba, cx: &mut gpui::App) {
        let views = self
            .pages
            .values()
            .filter_map(|page| page.native_view.as_ref());
        views.for_each(|view| view.set_background(background, cx));
    }

    pub fn load(&self, tab: TabId, url: &Url) {
        self.engine.send(EngineCommand::Load {
            view: view_of(tab),
            url: url.to_string(),
        });
    }

    pub fn navigate(&self, tab: TabId, navigation: Navigation) {
        let view = view_of(tab);
        self.engine.send(match navigation {
            Navigation::Back => EngineCommand::GoBack(view),
            Navigation::Forward => EngineCommand::GoForward(view),
            Navigation::Reload => EngineCommand::Reload(view),
        });
    }

    pub fn close(&mut self, tab: TabId, window: &mut Window) {
        self.engine.send(EngineCommand::Close(view_of(tab)));
        if let Some(page) = self.pages.remove(&tab) {
            images::release(page.frame, window);
            images::release(page.icon.map(|icon| icon.image), window);
        }
        if self.shown == Some(tab) {
            self.shown = None;
        }
    }

    /// Puts the tab's view on screen instead of the one that is there; `None` leaves the page
    /// area empty.
    pub fn show(&mut self, tab: Option<TabId>) {
        if let Some(hidden) = self.shown.filter(|shown| Some(*shown) != tab) {
            self.set_on_screen(hidden, false);
        }
        self.shown = tab;
        // A key or button still down belongs to the view that left; the new one never saw it.
        self.held_inputs = HeldInputs::default();
        if let Some(shown) = tab {
            self.fit_to_area(shown);
            self.set_on_screen(shown, true);
        }
    }

    pub fn set_area(&mut self, area: PageArea) {
        self.area = area;
        if let Some(shown) = self.shown {
            self.fit_to_area(shown);
        }
    }

    /// Whether keys go to the page: the page area has the focus in a window that is active.
    pub fn set_keyboard_focus(&mut self, has_keyboard_focus: bool) {
        if self.has_keyboard_focus == has_keyboard_focus {
            return;
        }
        self.has_keyboard_focus = has_keyboard_focus;
        if let Some(shown) = self.shown {
            self.engine.send(EngineCommand::SetFocused {
                view: view_of(shown),
                focused: has_keyboard_focus,
            });
        }
    }

    /// What pages see as `prefers-color-scheme`.
    pub fn set_dark_mode(&self, is_dark: bool) {
        self.engine.send(EngineCommand::SetDarkMode(is_dark));
    }

    /// Hands pointer, wheel and key input to the view on screen.
    pub fn forward_input(&mut self, event: InputEvent) {
        let Some(shown) = self.shown else {
            return;
        };
        if self.held_inputs.admits(&event) {
            let view = view_of(shown);
            self.engine.send(EngineCommand::Input { view, event });
        }
    }

    /// Replaces the tab's image by the frame its view has drawn since.
    pub fn take_frame(&mut self, tab: TabId, window: &mut Window) {
        // Without a page the view was closed while word of its frame was on the way.
        let Some(page) = self.pages.get_mut(&tab) else {
            return;
        };
        if let Some(frame) = self.engine.take_frame(view_of(tab)) {
            let replaced = page.frame.replace(images::frame_image(frame));
            images::release(replaced, window);
        }
    }

    /// Sets the icon the tab's page has sent while the tab was at `address`.
    pub fn set_icon(&mut self, tab: TabId, icon: Bitmap, address: Url, window: &mut Window) {
        if let Some(page) = self.pages.get_mut(&tab) {
            let image = images::icon_image(icon);
            let replaced = page.icon.replace(PageIcon { image, address });
            images::release(replaced.map(|icon| icon.image), window);
        }
    }

    /// The tab's view has gone on to `address`: an icon that does not stand for it goes, and
    /// so does the notice of a load that failed at another address.
    pub fn address_changed(&mut self, tab: TabId, address: &Url, window: &mut Window) {
        let Some(page) = self.pages.get_mut(&tab) else {
            return;
        };
        page.address = address.clone();
        page.failure.take_if(|failure| !failure.is_of(address));
        if let Some(outdated) = page.icon.take_if(|icon| !icon.stands_for(address)) {
            images::release(Some(outdated.image), window);
        }
    }

    pub fn icon(&self, tab: TabId) -> Option<Arc<RenderImage>> {
        let icon = self.pages.get(&tab)?.icon.as_ref()?;
        Some(icon.image.clone())
    }

    /// The icon a page at `address` goes by: the one a tab's page of that site has sent. Of
    /// several, the oldest tab's, so that the answer is the same from one frame to the next.
    pub fn icon_for(&self, address: &Url) -> Option<Arc<RenderImage>> {
        let icons = self.pages.iter().filter_map(|(tab, page)| {
            let icon = page.icon.as_ref()?;
            icon.stands_for(address).then_some((tab.0, &icon.image))
        });
        let (_, image) = icons.min_by_key(|(tab, _)| *tab)?;
        Some(image.clone())
    }

    /// A crashed view keeps its last frame, which shows a page that no longer answers, so the
    /// card shows a notice instead until the view loads again.
    pub fn set_crashed(&mut self, tab: TabId, has_crashed: bool) {
        if let Some(page) = self.pages.get_mut(&tab) {
            page.has_crashed = has_crashed;
        }
    }

    /// The view draws WebKit's own page for a load that failed, so the card shows a notice
    /// instead until another address or a new try that works takes its place.
    pub fn load_failed(&mut self, tab: TabId, address: Url, reason: String) {
        if let Some(page) = self.pages.get_mut(&tab) {
            page.failure = Some(LoadFailure::new(address, reason));
        }
    }

    pub fn load_finished(&mut self, tab: TabId) {
        if let Some(page) = self.pages.get_mut(&tab) {
            page.failure
                .take_if(|failure| !failure.outlasts_a_finished_load());
        }
    }

    /// Whether the tab has a page to show: its view is open, has not crashed, and its last load
    /// did not fail.
    pub fn shows_page(&self, tab: TabId) -> bool {
        let page = self.pages.get(&tab);
        page.is_some_and(|page| page.notice().is_none())
    }

    /// The card that shows the view on screen. `focus` is the page area's focus, and `on_input`
    /// gets what is clicked, scrolled and typed on the card.
    pub fn card(
        &self,
        bounds: Bounds<Pixels>,
        focus: &FocusHandle,
        theme: &Theme,
        on_input: InputSink,
    ) -> Div {
        card::card(self.card_content(), bounds, focus, theme, on_input)
    }

    fn card_content(&self) -> CardContent {
        let Some(page) = self.shown.and_then(|shown| self.pages.get(&shown)) else {
            return CardContent::Nothing;
        };
        if let Some(notice) = page.notice() {
            let address = address::short_form(&page.address);
            return CardContent::Notice { notice, address };
        }
        #[cfg(target_os = "macos")]
        if let Some(native_view) = &page.native_view {
            return CardContent::NativeView(native_view.clone());
        }
        match &page.frame {
            Some(frame) => CardContent::Frame(frame.clone()),
            None => CardContent::Nothing,
        }
    }

    /// A view on screen draws and, while the page area has the keyboard, hears keys. One off
    /// screen does neither.
    fn set_on_screen(&self, tab: TabId, is_on_screen: bool) {
        let view = view_of(tab);
        self.engine.send(EngineCommand::SetVisible {
            view,
            visible: is_on_screen,
        });
        if self.has_keyboard_focus {
            self.engine.send(EngineCommand::SetFocused {
                view,
                focused: is_on_screen,
            });
        }
    }

    /// Tells the engine the page area's size and scale where the view has another. Views off
    /// screen are left as they are until they are shown.
    fn fit_to_area(&mut self, tab: TabId) {
        let Some(page) = self.pages.get_mut(&tab) else {
            return;
        };
        let view = view_of(tab);
        if page.area.size != self.area.size {
            let size = self.area.size;
            self.engine.send(EngineCommand::Resize { view, size });
        }
        if page.area.scale != self.area.scale {
            let scale = f64::from(self.area.scale);
            self.engine.send(EngineCommand::SetScale { view, scale });
        }
        page.area = self.area;
    }
}

/// A tab's view carries the tab's number.
pub fn view_of(tab: TabId) -> ViewId {
    ViewId(tab.0)
}

pub fn tab_of(view: ViewId) -> TabId {
    TabId(view.0)
}
