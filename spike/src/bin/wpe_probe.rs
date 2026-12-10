//! Step 3: WPE alone, no GPUI and no compositor. Loads the test page on the headless display,
//! checks a known pixel, injects a click, keys and a scroll, and reports what the page saw.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use spike::engine::{Command, Engine, Event};

const VIEW_WIDTH: i32 = 1168;
const VIEW_HEIGHT: i32 = 858;
const RED_BLOCK_CENTRE: (u32, u32) = (90, 90);
const RED_BGRA: [u8; 4] = [0, 0, 255, 255];
const BUTTON_CENTRE: (f64, f64) = (280., 60.);
const TIMEOUT: Duration = Duration::from_secs(20);
const HIDPI_SCALE: f64 = 2.0;
const SCROLL_SETTLE_TIME: Duration = Duration::from_millis(1500);

struct Probe {
    engine: Engine,
    events: Receiver<Event>,
    failures: u32,
}

impl Probe {
    /// Waits for the first event `wanted` accepts; frames and titles passing by are not logged.
    fn wait_for<T>(&self, what: &str, wanted: impl Fn(&Event) -> Option<T>) -> Option<T> {
        let deadline = Instant::now() + TIMEOUT;
        while let Ok(event) = self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            if let Event::LoadFailed(reason) = &event {
                println!("probe: load failed: {reason}");
            }
            if let Some(found) = wanted(&event) {
                return Some(found);
            }
        }
        println!("probe: timed out waiting for {what}");
        None
    }

    fn wait_for_title(&self, wanted: impl Fn(&str) -> bool) -> Option<String> {
        self.wait_for("title", |event| match event {
            Event::Title(title) if wanted(title) => Some(title.clone()),
            _ => None,
        })
    }

    /// Smooth scrolling sets the title many times; this returns where it came to rest.
    fn last_title_within(&self, window: Duration) -> Option<String> {
        let deadline = Instant::now() + window;
        let mut last = None;
        while let Ok(event) = self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            if let Event::Title(title) = event {
                last = Some(title);
            }
        }
        last
    }

    fn check(&mut self, name: &str, passed: bool, detail: String) {
        println!("{} {name}: {detail}", if passed { "PASS" } else { "FAIL" });
        self.failures += u32::from(!passed);
    }

    fn frames_per_second(&self, window: Duration) -> f64 {
        while self.events.try_recv().is_ok() {}
        let started = Instant::now();
        let mut frames = 0;
        while let Ok(event) = self.events.recv_timeout(window.saturating_sub(started.elapsed())) {
            frames += u32::from(matches!(event, Event::Frame { .. }));
        }
        f64::from(frames) / started.elapsed().as_secs_f64()
    }
}

fn pixel_at(width: u32, bgra: &[u8], (x, y): (u32, u32)) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    bgra[offset..offset + 4].try_into().expect("four bytes")
}

fn main() {
    let page = std::env::args().nth(1).expect("usage: wpe_probe <file-url> [https-url]");
    let https_page = std::env::args().nth(2);
    let (sender, events) = mpsc::channel();
    let engine = Engine::start(page, VIEW_WIDTH, VIEW_HEIGHT, move |event| {
        let _ = sender.send(event);
    });
    let mut probe = Probe { engine, events, failures: 0 };

    let first = probe.wait_for("first frame", |event| match event {
        Event::Frame { width, height, bgra } => Some((*width, *height, bgra.len())),
        _ => None,
    });
    let first_ok = first == Some((VIEW_WIDTH as u32, VIEW_HEIGHT as u32, (VIEW_WIDTH * VIEW_HEIGHT * 4) as usize));
    probe.check("first frame size and tight packing", first_ok, format!("(width, height, bytes) = {first:?}"));

    let red = probe.wait_for("red block", |event| match event {
        Event::Frame { width, bgra, .. } => {
            Some(pixel_at(*width, bgra, RED_BLOCK_CENTRE)).filter(|pixel| *pixel == RED_BGRA)
        }
        _ => None,
    });
    probe.check("red block bytes", red.is_some(), format!("BGRA at {RED_BLOCK_CENTRE:?} = {red:?}, expected {RED_BGRA:?}"));

    let (x, y) = BUTTON_CENTRE;
    probe.engine.send(Command::SetFocused(true));
    probe.engine.send(Command::PointerMove { x, y });
    probe.engine.send(Command::PointerButton { x, y, pressed: true });
    probe.engine.send(Command::PointerButton { x, y, pressed: false });
    let clicked = probe.wait_for_title(|title| title == "clicked");
    probe.check("click", clicked.is_some(), format!("title = {clicked:?}"));

    // The click moved focus to the button; a click on the input puts it back.
    let (x, y) = (350., 115.);
    probe.engine.send(Command::PointerButton { x, y, pressed: true });
    probe.engine.send(Command::PointerButton { x, y, pressed: false });
    for letter in "hello".chars() {
        probe.engine.send(Command::Key { keysym: letter as u32, pressed: true });
        probe.engine.send(Command::Key { keysym: letter as u32, pressed: false });
    }
    let typed = probe.wait_for_title(|title| title == "typed:hello");
    probe.check("typed keys", typed.is_some(), format!("title = {typed:?}"));

    probe.engine.send(Command::Scroll { x: 600., y: 400., delta_x: 0., delta_y: -5., precise: false });
    probe.wait_for_title(|title| title.starts_with("scrolled:"));
    let scrolled = probe.last_title_within(SCROLL_SETTLE_TIME);
    let scrolled_down = scrolled.as_deref().is_some_and(|title| title.starts_with("scrolled:") && title != "scrolled:0");
    probe.check("scroll (delta_y -5 lines moves the page down)", scrolled_down, format!("title = {scrolled:?}"));

    probe.engine.send(Command::SetDarkMode(true));
    let dark = probe.wait_for_title(|title| title == "dark:true");
    probe.check("dark mode setting reaches the page", dark.is_some(), format!("title = {dark:?}"));

    println!("INFO frames per second received at {VIEW_WIDTH}x{VIEW_HEIGHT}: {:.1}", probe.frames_per_second(Duration::from_secs(3)));

    probe.engine.send(Command::SetScale(HIDPI_SCALE));
    let wanted = ((f64::from(VIEW_WIDTH) * HIDPI_SCALE) as u32, (f64::from(VIEW_HEIGHT) * HIDPI_SCALE) as u32);
    let scaled = probe.wait_for("frame at scale 2", |event| match event {
        Event::Frame { width, height, .. } if (*width, *height) == wanted => Some((*width, *height)),
        _ => None,
    });
    probe.check("frame size after scale_changed(2.0)", scaled.is_some(), format!("frame = {scaled:?}, expected {wanted:?}"));
    println!("INFO frames per second received at scale 2: {:.1}", probe.frames_per_second(Duration::from_secs(3)));
    probe.engine.send(Command::SetScale(1.0));

    if let Some(https_page) = https_page {
        probe.engine.send(Command::Load(https_page.clone()));
        let title = probe.wait_for_title(|title| !title.is_empty() && !title.starts_with("scrolled:") && !title.starts_with("dark:"));
        probe.check("https page", title.is_some(), format!("{https_page} title = {title:?}"));
    }

    println!("probe: {} failure(s)", probe.failures);
    std::process::exit(i32::from(probe.failures > 0));
}
