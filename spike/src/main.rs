//! Step 4: the GPUI window of step 2 showing the WPE view of step 3.
//! Frames go engine thread -> std channel -> GPUI timer poll -> RenderImage -> canvas.
//! GPUI mouse, scroll and key listeners forward to the engine.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Corners, FocusHandle, Keystroke, MouseButton, Pixels, Point, RenderImage,
    ScrollDelta, Window, WindowBounds, WindowOptions, canvas, div, prelude::*, px, rgb, size,
};
use image::{Frame, RgbaImage};
use spike::engine::{Command, Engine, Event};

const SIDEBAR_WIDTH: f32 = 264.;
const INITIAL_PAGE_SIZE: (i32, i32) = (1176, 900);
const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(4);
const STATS_INTERVAL: Duration = Duration::from_secs(2);

/// Where the page was last painted, shared with the input listeners and the resize check.
#[derive(Clone, Copy, Default, PartialEq)]
struct PageGeometry {
    origin: Point<Pixels>,
    width: i32,
    height: i32,
    scale: f32,
}

/// Forwards GPUI input to the engine in page coordinates (logical pixels from the page origin).
#[derive(Clone)]
struct PageInput {
    engine: Rc<Engine>,
    geometry: Rc<Cell<PageGeometry>>,
}

impl PageInput {
    fn page_position(&self, window_position: Point<Pixels>) -> (f64, f64) {
        let origin = self.geometry.get().origin;
        ((window_position.x - origin.x).to_f64(), (window_position.y - origin.y).to_f64())
    }

    fn pointer_move(&self, window_position: Point<Pixels>) {
        let (x, y) = self.page_position(window_position);
        self.engine.send(Command::PointerMove { x, y });
    }

    fn pointer_button(&self, window_position: Point<Pixels>, pressed: bool) {
        let (x, y) = self.page_position(window_position);
        self.engine.send(Command::PointerButton { x, y, pressed });
    }

    /// GPUI and WPE both negate Wayland's axis value, so the delta passes through unchanged.
    fn scroll(&self, window_position: Point<Pixels>, delta: ScrollDelta) {
        let (x, y) = self.page_position(window_position);
        let (delta_x, delta_y, precise) = match delta {
            ScrollDelta::Pixels(pixels) => (pixels.x.to_f64(), pixels.y.to_f64(), true),
            ScrollDelta::Lines(lines) => (f64::from(lines.x), f64::from(lines.y), false),
        };
        eprintln!("shell: scroll delta_y {delta_y} precise {precise}");
        self.engine.send(Command::Scroll { x, y, delta_x, delta_y, precise });
    }

    fn key(&self, keystroke: &Keystroke, pressed: bool) {
        match keysym_for(keystroke) {
            Some(keysym) => self.engine.send(Command::Key { keysym, pressed }),
            None => eprintln!("shell: no keysym for {keystroke:?}"),
        }
    }

    /// Tells the engine when the painted size or the window scale changed.
    fn painted_at(&self, bounds: Bounds<Pixels>, scale: f32) {
        let painted = PageGeometry {
            origin: bounds.origin,
            width: bounds.size.width.as_f32().round() as i32,
            height: bounds.size.height.as_f32().round() as i32,
            scale,
        };
        let previous = self.geometry.replace(painted);
        if (painted.width, painted.height) != (previous.width, previous.height) {
            eprintln!("shell: page area {}x{} at {:?}", painted.width, painted.height, painted.origin);
            self.engine.send(Command::Resize { width: painted.width, height: painted.height });
        }
        if painted.scale != previous.scale {
            eprintln!("shell: window scale {}", painted.scale);
            self.engine.send(Command::SetScale(f64::from(painted.scale)));
        }
    }
}

/// XKB keysym for a GPUI keystroke: a table for named keys, the Unicode rule for characters.
fn keysym_for(keystroke: &Keystroke) -> Option<u32> {
    let named = match keystroke.key.as_str() {
        "enter" => Some(0xff0d),
        "backspace" => Some(0xff08),
        "tab" => Some(0xff09),
        "escape" => Some(0xff1b),
        "delete" => Some(0xffff),
        "space" => Some(0x20),
        "left" => Some(0xff51),
        "up" => Some(0xff52),
        "right" => Some(0xff53),
        "down" => Some(0xff54),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let mut characters = keystroke.key_char.as_deref().unwrap_or(&keystroke.key).chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    Some(match u32::from(character) {
        latin1 @ (0x20..=0x7e | 0xa0..=0xff) => latin1,
        other => 0x0100_0000 | other,
    })
}

#[derive(Default)]
struct Stats {
    frames_received: u32,
    frames_painted: Rc<Cell<u32>>,
    wrap_time: Duration,
    paint_time: Rc<Cell<Duration>>,
    /// The longest the GPUI thread went without polling: an upper bound on one whole draw.
    longest_poll_gap: Duration,
    summary: String,
}

struct Shell {
    input: PageInput,
    focus: FocusHandle,
    frame: Option<Arc<RenderImage>>,
    previous_frame: Option<Arc<RenderImage>>,
    title: String,
    stats: Stats,
    stats_since: Instant,
    last_poll: Instant,
}

impl Shell {
    fn new(engine: Engine, events: Receiver<Event>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVENT_POLL_INTERVAL).await;
                if this.update(cx, |this, cx| this.take_events(&events, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        engine.send(Command::SetFocused(true));
        Self {
            input: PageInput { engine: Rc::new(engine), geometry: Rc::default() },
            focus,
            frame: None,
            previous_frame: None,
            title: String::new(),
            stats: Stats::default(),
            stats_since: Instant::now(),
            last_poll: Instant::now(),
        }
    }

    fn take_events(&mut self, events: &Receiver<Event>, cx: &mut Context<Self>) {
        let poll_gap = std::mem::replace(&mut self.last_poll, Instant::now()).elapsed();
        self.stats.longest_poll_gap = self.stats.longest_poll_gap.max(poll_gap);
        let mut latest_frame = None;
        for event in events.try_iter() {
            match event {
                Event::Frame { width, height, bgra } => {
                    self.stats.frames_received += 1;
                    latest_frame = Some((width, height, bgra));
                }
                Event::Title(title) => {
                    eprintln!("shell: title {title:?}");
                    self.title = title;
                    cx.notify();
                }
                Event::LoadFailed(reason) => eprintln!("shell: load failed: {reason}"),
            }
        }
        if let Some((width, height, bgra)) = latest_frame {
            let started = Instant::now();
            let buffer = RgbaImage::from_raw(width, height, bgra).expect("frame is tightly packed BGRA");
            let frame = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
            self.stats.wrap_time += started.elapsed();
            self.previous_frame = self.frame.replace(frame);
            cx.notify();
        }
        if self.stats_since.elapsed() >= STATS_INTERVAL {
            self.report_stats();
            cx.notify();
        }
    }

    fn report_stats(&mut self) {
        let seconds = self.stats_since.elapsed().as_secs_f64();
        let painted = f64::from(self.stats.frames_painted.get());
        self.stats.summary = format!(
            "received {:.1} fps, painted {:.1} fps, wrap {:.3} ms, paint_image {:.2} ms, longest poll gap {:.1} ms",
            f64::from(self.stats.frames_received) / seconds,
            painted / seconds,
            self.stats.wrap_time.as_secs_f64() * 1000. / f64::from(self.stats.frames_received.max(1)),
            self.stats.paint_time.get().as_secs_f64() * 1000. / painted.max(1.),
            self.stats.longest_poll_gap.as_secs_f64() * 1000.,
        );
        eprintln!("shell: stats {}", self.stats.summary);
        self.stats = Stats { summary: std::mem::take(&mut self.stats.summary), ..Stats::default() };
        self.stats_since = Instant::now();
    }

    fn page_element(&self) -> impl IntoElement + use<> {
        let frame = self.frame.clone();
        let input = self.input.clone();
        let paint_time = self.stats.paint_time.clone();
        let frames_painted = self.stats.frames_painted.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                input.painted_at(bounds, window.scale_factor());
                let Some(frame) = frame else { return };
                let started = Instant::now();
                window.paint_image(bounds, bounds, Corners::default(), frame, 0, false).expect("paint_image");
                paint_time.set(paint_time.get() + started.elapsed());
                frames_painted.set(frames_painted.get() + 1);
            },
        )
        .size_full()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(stale) = self.previous_frame.take() {
            window.drop_image(stale).expect("drop_image");
        }
        let sidebar = div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(rgb(0x3b5bdb))
            .text_color(rgb(0xffffff))
            .child("GPUI sidebar")
            .child(format!("title: {}", self.title))
            .child(self.stats.summary.clone());
        let focus = self.focus.clone();
        let (on_down, on_up, on_move, on_scroll, on_key_down, on_key_up) = (
            self.input.clone(),
            self.input.clone(),
            self.input.clone(),
            self.input.clone(),
            self.input.clone(),
            self.input.clone(),
        );
        let page = div()
            .flex_1()
            .h_full()
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                eprintln!("shell: mouse down at {:?}", event.position);
                focus.focus(window, cx);
                on_down.pointer_button(event.position, true);
            })
            .on_mouse_up(MouseButton::Left, move |event, _, _| on_up.pointer_button(event.position, false))
            .on_mouse_move(move |event, _, _| on_move.pointer_move(event.position))
            .on_scroll(move |event, _, _| on_scroll.scroll(event.position, event.delta))
            .on_key_down(move |event, _, _| on_key_down.key(&event.keystroke, true))
            .on_key_up(move |event, _, _| on_key_up.key(&event.keystroke, false))
            .child(self.page_element());
        div().flex().size_full().bg(rgb(0x1e1e2e)).child(sidebar).child(page)
    }
}

fn main() {
    let page = std::env::args().nth(1).expect("usage: spike <url>");
    let (sender, events) = mpsc::channel();
    let (width, height) = INITIAL_PAGE_SIZE;
    let engine = Engine::start(page, width, height, move |event| {
        let _ = sender.send(event);
    });
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| cx.new(|cx| Shell::new(engine, events, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
