//! Step 2: GPUI alone. A coloured sidebar and a canvas whose image is replaced every 500 ms.
//!
//! `gpui_only redraw` and `gpui_only upload` are measurements instead: both redraw on every
//! compositor frame with a page-sized image, and `upload` also replaces the image each time.
//! The gap between their rates is what a new texture per frame costs.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Corners, MouseButton, RenderImage, Window, WindowBounds, WindowOptions,
    canvas, div, prelude::*, px, rgb, size,
};
use image::{Frame, RgbaImage};

const FRAME_INTERVAL: Duration = Duration::from_millis(500);
const DEMO_IMAGE_SIZE: (u32, u32) = (256, 256);
const PAGE_IMAGE_SIZE: (u32, u32) = (1176, 900);
const REPORT_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Demo,
    MeasureRedraw,
    MeasureUpload,
}

struct Shell {
    mode: Mode,
    tick: u32,
    frame: Arc<RenderImage>,
    previous_frame: Option<Arc<RenderImage>>,
    renders: u32,
    renders_since: Instant,
}

/// A gradient whose third channel steps with `tick`, so two screenshots differ.
fn generated_frame(tick: u32, (width, height): (u32, u32)) -> Arc<RenderImage> {
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            bgra.extend_from_slice(&[x as u8, y as u8, (tick * 60) as u8, 255]);
        }
    }
    let buffer = RgbaImage::from_raw(width, height, bgra).expect("buffer matches size");
    Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
}

impl Shell {
    fn new(mode: Mode, cx: &mut Context<Self>) -> Self {
        if mode == Mode::Demo {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(FRAME_INTERVAL).await;
                    let updated = this.update(cx, |this, cx| {
                        this.replace_frame(DEMO_IMAGE_SIZE);
                        eprintln!("gpui_only: frame {}", this.tick);
                        cx.notify();
                    });
                    if updated.is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        let image_size = if mode == Mode::Demo { DEMO_IMAGE_SIZE } else { PAGE_IMAGE_SIZE };
        Self {
            mode,
            tick: 0,
            frame: generated_frame(0, image_size),
            previous_frame: None,
            renders: 0,
            renders_since: Instant::now(),
        }
    }

    fn replace_frame(&mut self, image_size: (u32, u32)) {
        self.tick += 1;
        self.previous_frame = Some(std::mem::replace(&mut self.frame, generated_frame(self.tick, image_size)));
    }

    fn measure(&mut self, window: &mut Window) {
        window.request_animation_frame();
        if self.mode == Mode::MeasureUpload {
            self.replace_frame(PAGE_IMAGE_SIZE);
        }
        self.renders += 1;
        let elapsed = self.renders_since.elapsed();
        if elapsed >= REPORT_INTERVAL {
            eprintln!("gpui_only: {:.1} redraws per second", f64::from(self.renders) / elapsed.as_secs_f64());
            self.renders = 0;
            self.renders_since = Instant::now();
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if self.mode != Mode::Demo {
            self.measure(window);
        }
        if let Some(stale) = self.previous_frame.take() {
            window.drop_image(stale).expect("drop_image");
        }
        let frame = self.frame.clone();
        div()
            .flex()
            .size_full()
            .bg(rgb(0x1e1e2e))
            .child(
                div()
                    .w(px(264.))
                    .h_full()
                    .bg(rgb(0x3b5bdb))
                    .text_color(rgb(0xffffff))
                    .p_4()
                    .child(format!("Sidebar tick {}", self.tick)),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |event, _, _| {
                        eprintln!("gpui_only: mouse down at {:?}", event.position);
                    })
                    .on_scroll(|event, _, _| {
                        eprintln!("gpui_only: scroll delta {:?}", event.delta);
                    })
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                window
                                    .paint_image(bounds, bounds, Corners::default(), frame, 0, false)
                                    .expect("paint_image");
                            },
                        )
                        .size_full(),
                    ),
            )
    }
}

fn main() {
    let mode = match std::env::args().nth(1).as_deref() {
        None => Mode::Demo,
        Some("redraw") => Mode::MeasureRedraw,
        Some("upload") => Mode::MeasureUpload,
        Some(other) => panic!("usage: gpui_only [redraw|upload], got {other}"),
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.), px(760.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            move |_, cx| cx.new(|cx| Shell::new(mode, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
