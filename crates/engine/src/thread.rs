//! The engine thread: it owns every WebKit object and runs every WebKit call.
//!
//! Commands hop onto the thread through its GLib main context. The WebKit objects sit in a
//! thread-local, so code that reached for them from any other thread would find nothing and
//! panic instead of touching WebKit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::frames::LatestFrames;
use crate::session::Session;
use crate::view::{EventSink, View};
use crate::{Bitmap, EngineCommand, EngineEvent, ViewId, ViewSize};

/// Where the engine keeps what outlives a run. All views share one network session, which
/// keeps cookies and site data under `data_directory` and its caches (HTTP cache, page icons)
/// under `cache_directory`.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub data_directory: PathBuf,
    pub cache_directory: PathBuf,
}

pub struct Engine {
    context: glib::MainContext,
    frames: LatestFrames,
    thread: Option<JoinHandle<()>>,
}

static HAS_STARTED: AtomicBool = AtomicBool::new(false);

/// Measured on the build machine: after the last view closes WebKit is busy for 5 to 15 ms,
/// with pauses of up to 9 ms.
const SHUTDOWN_QUIET_TIME: Duration = Duration::from_millis(200);
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(2);
const SHUTDOWN_POLL_INTERVAL: Duration = Duration::from_millis(1);

impl Engine {
    /// Starts the engine thread and returns once that thread owns its main context: until
    /// then GLib would run a command on the thread that sent it.
    ///
    /// `on_event` is called on the engine thread. It must hand the event over and return, and
    /// must not call the engine.
    pub fn start(config: EngineConfig, on_event: impl Fn(EngineEvent) + Send + 'static) -> Engine {
        assert!(
            !HAS_STARTED.swap(true, Ordering::SeqCst),
            "a process can start one engine: WebKit stays bound to the thread that first ran it"
        );
        let context = glib::MainContext::new();
        let frames = LatestFrames::default();
        let (ready_sender, ready_receiver) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn({
                let (context, frames) = (context.clone(), frames.clone());
                move || run(context, config, frames, on_event, ready_sender)
            })
            .expect("the engine thread can be spawned");
        ready_receiver.recv().expect("the engine thread starts");
        Engine {
            context,
            frames,
            thread: Some(thread),
        }
    }

    /// Queues a command for the engine thread and returns at once. Commands run in the order
    /// they were sent.
    pub fn send(&self, command: EngineCommand) {
        self.on_engine_thread(move |engine_thread| engine_thread.apply(command));
    }

    /// Hands over the newest frame the view has drawn since the last call, if there is one.
    /// The next frame after this call announces itself with `EngineEvent::FrameReady`.
    pub fn take_frame(&self, view: ViewId) -> Option<Bitmap> {
        self.frames.take(view)
    }

    fn on_engine_thread(&self, job: impl FnOnce(&mut EngineThread) + Send + 'static) {
        // Called on the engine thread, GLib would run the job at once, in the middle of
        // whatever WebKit call is reporting an event.
        assert!(
            !self.context.is_owner(),
            "the engine was called from its own event callback"
        );
        self.context
            .invoke_with_priority(glib::Priority::DEFAULT, || {
                ENGINE_THREAD.with_borrow_mut(|engine_thread| {
                    job(engine_thread
                        .as_mut()
                        .expect("engine jobs run on the engine thread while it lives"))
                })
            });
    }
}

impl Drop for Engine {
    /// Closes every view, stops WebKit's processes and waits for the engine thread to end.
    fn drop(&mut self) {
        self.on_engine_thread(|engine_thread| engine_thread.main_loop.quit());
        let thread = self.thread.take().expect("the thread is joined once, here");
        thread
            .join()
            .expect("the engine thread ends without a panic");
    }
}

thread_local! {
    static ENGINE_THREAD: RefCell<Option<EngineThread>> = const { RefCell::new(None) };
}

struct EngineThread {
    main_loop: glib::MainLoop,
    session: Session,
    views: HashMap<ViewId, View>,
    frames: LatestFrames,
    emit: EventSink,
}

fn run(
    context: glib::MainContext,
    config: EngineConfig,
    frames: LatestFrames,
    on_event: impl Fn(EngineEvent) + 'static,
    ready: mpsc::Sender<()>,
) {
    context
        .with_thread_default(|| {
            let main_loop = glib::MainLoop::new(Some(&context), false);
            ENGINE_THREAD.set(Some(EngineThread {
                main_loop: main_loop.clone(),
                session: Session::new(&config),
                views: HashMap::new(),
                frames,
                emit: Rc::new(on_event),
            }));
            ready
                .send(())
                .expect("Engine::start waits for the engine thread");
            main_loop.run();

            let engine_thread = ENGINE_THREAD.take().expect("set above, taken only here");
            // Views go before the session they load through.
            drop(engine_thread.views);
            drop(engine_thread.session);
            let_webkit_stop_its_processes(&context);
        })
        .expect("a new main context has no other owner");
}

/// WebKit stops its processes over the next turns of the loop, not when its objects are
/// released: a closed page first waits for one more answer from its web process. WebKit does
/// not say when it is done, so the loop runs on until it has had nothing to do for a while.
// ponytail: a web process that takes longer than the quiet time to answer outlives the engine,
// until this process exits and its end of the connection closes. Wait for the processes
// themselves once WebKit offers a way to know them.
fn let_webkit_stop_its_processes(context: &glib::MainContext) {
    let started = Instant::now();
    let mut last_activity = started;
    while last_activity.elapsed() < SHUTDOWN_QUIET_TIME && started.elapsed() < SHUTDOWN_LIMIT {
        if context.iteration(false) {
            last_activity = Instant::now();
        } else {
            std::thread::sleep(SHUTDOWN_POLL_INTERVAL);
        }
    }
}

impl EngineThread {
    fn apply(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Open {
                view,
                size,
                scale,
                url,
            } => self.open(view, size, scale, &url),
            EngineCommand::Close(view) => self.close(view),
            EngineCommand::SetDarkMode(is_dark) => self.session.set_dark_mode(is_dark),
            EngineCommand::Load { view, url } => self.on_view(view, |view| view.load(&url)),
            EngineCommand::GoBack(view) => self.on_view(view, View::go_back),
            EngineCommand::GoForward(view) => self.on_view(view, View::go_forward),
            EngineCommand::Reload(view) => self.on_view(view, View::reload),
            EngineCommand::Resize { view, size } => self.on_view(view, |view| view.resize(size)),
            EngineCommand::SetScale { view, scale } => {
                self.on_view(view, |view| view.set_scale(scale))
            }
            EngineCommand::SetVisible { view, visible } => {
                self.on_view(view, |view| view.set_visible(visible))
            }
            EngineCommand::SetFocused { view, focused } => {
                self.on_view(view, |view| view.set_focused(focused))
            }
            EngineCommand::Input { view, event } => self.on_view(view, |view| view.input(event)),
        }
    }

    fn open(&mut self, id: ViewId, size: ViewSize, scale: f64, url: &str) {
        if self.views.contains_key(&id) {
            return eprintln!("engine: {id:?} is already open, not opened again");
        }
        let view = View::open(
            id,
            size,
            scale,
            url,
            &self.session,
            self.frames.clone(),
            self.emit.clone(),
        );
        self.views.insert(id, view);
    }

    fn close(&mut self, id: ViewId) {
        if self.views.remove(&id).is_none() {
            return eprintln!("engine: {id:?} is not open, nothing to close");
        }
        // A frame the shell never took would otherwise stay for good.
        self.frames.take(id);
    }

    fn on_view(&self, id: ViewId, action: impl FnOnce(&View)) {
        match self.views.get(&id) {
            Some(view) => action(view),
            None => eprintln!("engine: command for {id:?}, which is not open"),
        }
    }
}
