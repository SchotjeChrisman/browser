//! Drives the engine for a scenario and remembers what each view last reported, so a scenario
//! can wait for a state instead of for one event in a stream.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use browser_engine::{
    Bitmap, Engine, EngineCommand, EngineConfig, EngineEvent, InputEvent, Modifiers, PointerButton,
    ViewId, ViewSize,
};

use crate::fixture_server::FixtureServer;

/// Software rendering on a busy machine is slow; a wait that passes returns at once.
const TIMEOUT: Duration = Duration::from_secs(20);
const SHIFT: Modifiers = Modifiers {
    shift: true,
    control: false,
    alt: false,
    meta: false,
};
/// Keysyms of characters outside Latin-1 are the code point plus this.
const UNICODE_KEYSYM_BASE: u32 = 0x0100_0000;
const LAST_LATIN_1: u32 = 0xff;

#[derive(Default)]
pub struct ViewState {
    pub title: String,
    pub url: String,
    pub is_loading: bool,
    pub loads_finished: u32,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The newest frame taken from the engine.
    pub frame: Option<Bitmap>,
    pub frames_taken: u32,
    pub favicon: Option<Bitmap>,
    /// Address and reason of each failed load.
    pub load_failures: Vec<(String, String)>,
    /// How many loads had finished when each failure came in.
    pub loads_finished_at_failures: Vec<u32>,
    pub open_requests: Vec<String>,
    pub crashes: u32,
}

impl ViewState {
    pub fn frame_size(&self) -> Option<(u32, u32)> {
        self.frame.as_ref().map(|frame| (frame.width, frame.height))
    }

    /// The BGRA bytes at a position of the newest frame, in frame pixels.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        pixel(self.frame.as_ref()?, x, y)
    }
}

pub fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> Option<[u8; 4]> {
    let offset = ((y * bitmap.width + x) * 4) as usize;
    bitmap.pixels.get(offset..offset + 4)?.try_into().ok()
}

pub struct Probe {
    engine: Option<Engine>,
    events: Receiver<EngineEvent>,
    views: HashMap<ViewId, ViewState>,
    next_view: u64,
    pub server: FixtureServer,
    pub data_directory: PathBuf,
    /// For files a scenario makes itself.
    pub scratch_directory: PathBuf,
}

impl Probe {
    pub fn start(fixtures: &Path, work_directory: &Path) -> Probe {
        let data_directory = work_directory.join("data");
        let config = EngineConfig {
            data_directory: data_directory.clone(),
            cache_directory: work_directory.join("cache"),
        };
        let (sender, events) = mpsc::channel();
        let engine = Engine::start(config, move |event| {
            // The probe outlives the engine, so its receiver is there for every event.
            sender
                .send(event)
                .expect("the probe listens until the engine is dropped");
        });
        Probe {
            engine: Some(engine),
            events,
            views: HashMap::new(),
            next_view: 1,
            server: FixtureServer::start(fixtures.to_owned()),
            data_directory,
            scratch_directory: work_directory.join("scratch"),
        }
    }

    pub fn open(&mut self, size: ViewSize, scale: f64, url: String) -> ViewId {
        let view = ViewId(self.next_view);
        self.next_view += 1;
        self.views.insert(view, ViewState::default());
        self.send(EngineCommand::Open {
            view,
            size,
            scale,
            url,
        });
        view
    }

    pub fn close_all(&mut self) {
        let open_views: Vec<ViewId> = self.views.drain().map(|(view, _)| view).collect();
        open_views
            .into_iter()
            .for_each(|view| self.send(EngineCommand::Close(view)));
    }

    pub fn send(&self, command: EngineCommand) {
        self.engine.as_ref().expect("the engine runs").send(command);
    }

    /// The views go with the engine.
    pub fn drop_engine(&mut self) {
        self.views.clear();
        self.engine = None;
    }

    pub fn view(&self, view: ViewId) -> &ViewState {
        &self.views[&view]
    }

    /// Takes in events until the views are in the wanted state.
    pub fn wait_until(
        &mut self,
        what: &str,
        is_reached: impl Fn(&Probe) -> bool,
    ) -> Result<(), String> {
        let deadline = Instant::now() + TIMEOUT;
        while !is_reached(self) {
            let time_left = deadline.saturating_duration_since(Instant::now());
            match next_event(&self.events, time_left) {
                Some(event) => self.record(event),
                None => return Err(format!("timed out waiting for {what}; {}", self.summary())),
            }
        }
        Ok(())
    }

    pub fn wait_for_title(&mut self, view: ViewId, title: &str) -> Result<(), String> {
        self.wait_until(&format!("title {title:?}"), |probe| {
            probe.view(view).title == title
        })
    }

    /// Takes in events for a fixed time, for checking that something does not happen.
    pub fn watch_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while let Some(event) = next_event(
            &self.events,
            deadline.saturating_duration_since(Instant::now()),
        ) {
            self.record(event);
        }
    }

    pub fn click(&self, view: ViewId, x: f64, y: f64) {
        self.click_with(view, x, y, PointerButton::Primary, Modifiers::default());
    }

    pub fn click_with(
        &self,
        view: ViewId,
        x: f64,
        y: f64,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        self.input(view, InputEvent::PointerMove { x, y, modifiers });
        self.input(
            view,
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed: true,
                modifiers,
            },
        );
        self.input(
            view,
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed: false,
                modifiers,
            },
        );
    }

    pub fn type_text(&self, view: ViewId, text: &str) {
        for character in text.chars() {
            let code_point = u32::from(character);
            let keysym = match code_point {
                ..=LAST_LATIN_1 => code_point,
                _ => UNICODE_KEYSYM_BASE + code_point,
            };
            let modifiers = match character.is_uppercase() {
                true => SHIFT,
                false => Modifiers::default(),
            };
            self.press_key(view, keysym, modifiers);
        }
    }

    pub fn press_key(&self, view: ViewId, keysym: u32, modifiers: Modifiers) {
        for pressed in [true, false] {
            let key = InputEvent::Key {
                keysym,
                pressed,
                modifiers,
            };
            self.input(view, key);
        }
    }

    pub fn input(&self, view: ViewId, event: InputEvent) {
        self.send(EngineCommand::Input { view, event });
    }

    fn record(&mut self, event: EngineEvent) {
        // A view the scenario closed can still have events on the way.
        let Some(state) = self.views.get_mut(&event.view()) else {
            return;
        };
        match event {
            EngineEvent::FrameReady(view) => {
                let engine = self.engine.as_ref().expect("the engine runs");
                // Nothing to take means the frame went with an earlier notice.
                if let Some(frame) = engine.take_frame(view) {
                    state.frame = Some(frame);
                    state.frames_taken += 1;
                }
            }
            EngineEvent::Title { title, .. } => state.title = title,
            EngineEvent::Url { url, .. } => state.url = url,
            EngineEvent::LoadStarted(_) => state.is_loading = true,
            EngineEvent::LoadFinished(_) => {
                state.is_loading = false;
                state.loads_finished += 1;
            }
            EngineEvent::History {
                can_go_back,
                can_go_forward,
                ..
            } => {
                (state.can_go_back, state.can_go_forward) = (can_go_back, can_go_forward);
            }
            EngineEvent::LoadFailed { url, reason, .. } => {
                state.load_failures.push((url, reason));
                state.loads_finished_at_failures.push(state.loads_finished);
            }
            EngineEvent::Favicon { icon, .. } => state.favicon = Some(icon),
            EngineEvent::OpenRequested { url, .. } => state.open_requests.push(url),
            EngineEvent::Crashed(_) => state.crashes += 1,
        }
    }

    fn summary(&self) -> String {
        let describe = |(view, state): (&ViewId, &ViewState)| {
            format!(
                "{view:?}: title {:?}, url {:?}, loading {}, back {}, forward {}, frame {:?} ({} taken), \
                 failures {:?}, open requests {:?}, crashes {}",
                state.title,
                state.url,
                state.is_loading,
                state.can_go_back,
                state.can_go_forward,
                state.frame_size(),
                state.frames_taken,
                state.load_failures,
                state.open_requests,
                state.crashes,
            )
        };
        self.views
            .iter()
            .map(describe)
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// The next event within `time_left`. The engine thread sends them on Linux.
#[cfg(target_os = "linux")]
pub fn next_event(events: &Receiver<EngineEvent>, time_left: Duration) -> Option<EngineEvent> {
    events.recv_timeout(time_left).ok()
}

/// The next event within `time_left`. On macOS WebKit reports from the main run loop, which is
/// this thread's, so the loop is turned while waiting.
#[cfg(target_os = "macos")]
pub fn next_event(events: &Receiver<EngineEvent>, time_left: Duration) -> Option<EngineEvent> {
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};

    const TURN: f64 = 0.01;
    let deadline = Instant::now() + time_left;
    loop {
        if let Ok(event) = events.try_recv() {
            return Some(event);
        }
        if Instant::now() >= deadline {
            return None;
        }
        // SAFETY: the default mode of the current thread's run loop, from the main thread.
        unsafe {
            NSRunLoop::currentRunLoop().runMode_beforeDate(
                NSDefaultRunLoopMode,
                &NSDate::dateWithTimeIntervalSinceNow(TURN),
            );
        }
    }
}
