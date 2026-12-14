//! The window's own frame on Linux, where the browser draws it instead of the system: the strip
//! above the page with minimise, maximise and close, which also moves the window, and the edges
//! that resize it. While the sidebar is hidden the strip runs over its place and holds the
//! button that brings it back. Sizes are the generator's `linux_controls`.
//!
//! On macOS the system draws the frame and the traffic lights, which sit in the sidebar's
//! toolbar as the generator's `window_controls_macos` puts them. A strip is only drawn while the
//! sidebar is hidden, to hold the traffic lights and the toggle.

use gpui::{
    App, Bounds, CursorStyle, Decorations, Div, MouseButton, MouseDownEvent, Pixels, ResizeEdge,
    Size, Tiling, Window, div, point, prelude::*, px, size,
};
#[cfg(not(target_os = "macos"))]
use gpui::{ClickEvent, Stateful};

#[cfg(not(target_os = "macos"))]
use crate::assets::Icon;
use crate::sidebar_toggle::sidebar_toggle;
use crate::theme::{self, Theme};

#[cfg(not(target_os = "macos"))]
const BUTTON_SIZE: Pixels = px(22.);
const BUTTON_GAP: Pixels = px(8.);
#[cfg(not(target_os = "macos"))]
const STRIP_PADDING_RIGHT: Pixels = px(12.);
/// As far from the window's left edge as the sidebar's toolbar has the toggle.
const TOGGLE_LEFT: Pixels = px(16.);
#[cfg(not(target_os = "macos"))]
const ICON_SIZE: Pixels = px(12.);
#[cfg(not(target_os = "macos"))]
const ICON_OPACITY: f32 = 0.8;
const CLICKS_TO_MAXIMISE: usize = 2;

/// Where the system puts the close button's frame, from the window's top left corner: its 12
/// point circle then sits where the design draws it, at the sidebar's padding (12) plus the
/// toolbar's (4) from the left, centred in the 28 point toolbar 12 points from the top.
#[cfg(target_os = "macos")]
pub const TRAFFIC_LIGHT_POSITION: gpui::Point<Pixels> = point(px(15.), px(18.));
/// The width the three traffic lights take: three 12 point circles, 8 points apart.
#[cfg(target_os = "macos")]
pub const TRAFFIC_LIGHTS_WIDTH: Pixels = px(52.);

/// How far into the window an edge takes hold of the pointer. The design draws no frame, so the
/// zone lies over the window's own margins.
const EDGE_THICKNESS: Pixels = px(4.);
/// How far along both edges a corner reaches.
const CORNER_REACH: Pixels = px(12.);

const EDGES: [ResizeEdge; 8] = [
    ResizeEdge::Top,
    ResizeEdge::Right,
    ResizeEdge::Bottom,
    ResizeEdge::Left,
    ResizeEdge::TopLeft,
    ResizeEdge::TopRight,
    ResizeEdge::BottomRight,
    ResizeEdge::BottomLeft,
];

#[cfg(not(target_os = "macos"))]
type ButtonAction = fn(&ClickEvent, &mut Window, &mut App);

/// The strip above the page: pressing it moves the window, pressing it twice maximises or
/// restores, and its three buttons do what their icons say.
#[cfg(not(target_os = "macos"))]
pub fn strip(theme: &Theme, is_sidebar_shown: bool) -> Option<Div> {
    // The design has one icon for maximise and restore alike.
    let buttons: [(&str, Icon, ButtonAction); 3] = [
        ("minimise", Icon::Minus, |_, window, _| {
            window.minimize_window()
        }),
        ("maximise", Icon::Square, |_, window, _| {
            window.zoom_window()
        }),
        ("close", Icon::Close, |_, window, _| window.remove_window()),
    ];
    let strip = div()
        .absolute()
        .top_0()
        .right_0()
        .h(theme::STRIP_HEIGHT)
        .flex()
        .items_center()
        .gap(BUTTON_GAP)
        .pr(STRIP_PADDING_RIGHT)
        .on_mouse_down(MouseButton::Left, move_or_maximise);
    let strip = if is_sidebar_shown {
        strip.left(theme::SIDEBAR_WIDTH)
    } else {
        strip.left_0().pl(TOGGLE_LEFT).child(sidebar_toggle(theme))
    };
    let strip = strip
        .child(div().flex_1())
        .children(buttons.map(|(name, icon, action)| button(name, icon, action, theme)));
    Some(strip)
}

/// The strip while the sidebar is hidden: room for the traffic lights, then the toggle, and
/// the rest moves the window. While the sidebar is shown its toolbar holds both.
#[cfg(target_os = "macos")]
pub fn strip(theme: &Theme, is_sidebar_shown: bool) -> Option<Div> {
    if is_sidebar_shown {
        return None;
    }
    let strip = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(theme::STRIP_HEIGHT)
        .flex()
        .items_center()
        .gap(BUTTON_GAP)
        .pl(TOGGLE_LEFT)
        .on_mouse_down(MouseButton::Left, move_or_maximise)
        .child(div().flex_none().w(TRAFFIC_LIGHTS_WIDTH))
        .child(sidebar_toggle(theme));
    Some(strip)
}

/// Pressing moves the window; pressing twice maximises or restores it, on macOS as the user's
/// setting for the title bar asks.
pub fn move_or_maximise(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if event.click_count != CLICKS_TO_MAXIMISE {
        window.start_window_move();
    } else if cfg!(target_os = "macos") {
        window.titlebar_double_click();
    } else {
        window.zoom_window();
    }
}

#[cfg(not(target_os = "macos"))]
fn button(name: &'static str, icon: Icon, action: ButtonAction, theme: &Theme) -> Stateful<Div> {
    div()
        .id(name)
        .flex()
        .items_center()
        .justify_center()
        .size(BUTTON_SIZE)
        .rounded_full()
        .bg(theme.surface)
        .cursor_pointer()
        // A press on a button is not a press on the strip: it must not move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(action)
        .child(icon.element(ICON_SIZE, theme).opacity(ICON_OPACITY))
}

/// How round the window's corners are: as the design draws them while the window stands free
/// in a frame of the browser's own, and square otherwise.
pub fn corner_radius(window: &Window) -> Pixels {
    let fills_the_screen = window.is_maximized() || window.is_fullscreen();
    if stands_free(window.window_decorations(), fills_the_screen) {
        theme::WINDOW_CORNER_RADIUS
    } else {
        px(0.)
    }
}

/// A window stands free when the browser draws its frame and no edge of it lies against the
/// screen or another window.
fn stands_free(decorations: Decorations, fills_the_screen: bool) -> bool {
    match decorations {
        Decorations::Client { tiling } => !tiling.is_tiled() && !fills_the_screen,
        Decorations::Server => false,
    }
}

/// The zones along the window's border that resize it. There are none where the system draws
/// the frame, and none along an edge that is tiled against the screen or another window.
pub fn resize_edges(window: &Window) -> Vec<Div> {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return Vec::new();
    };
    if window.is_maximized() || window.is_fullscreen() {
        return Vec::new();
    }
    let window_size = window.viewport_size();
    let free_edges = EDGES.into_iter().filter(|edge| !is_tiled(*edge, tiling));
    free_edges
        .map(|edge| resize_zone(edge, edge_bounds(edge, window_size)))
        .collect()
}

fn resize_zone(edge: ResizeEdge, bounds: Bounds<Pixels>) -> Div {
    div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .occlude()
        .cursor(cursor_of(edge))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
}

/// Where the zone of an edge lies in a window of this size: a band along a side between the
/// corners, or a square in a corner.
fn edge_bounds(edge: ResizeEdge, window: Size<Pixels>) -> Bounds<Pixels> {
    let far_x = window.width - EDGE_THICKNESS;
    let far_y = window.height - EDGE_THICKNESS;
    let corner_x = window.width - CORNER_REACH;
    let corner_y = window.height - CORNER_REACH;
    let side_width = window.width - CORNER_REACH * 2.;
    let side_height = window.height - CORNER_REACH * 2.;
    let corner = size(CORNER_REACH, CORNER_REACH);
    let zero = px(0.);
    let (origin, size) = match edge {
        ResizeEdge::Top => (point(CORNER_REACH, zero), size(side_width, EDGE_THICKNESS)),
        ResizeEdge::Bottom => (point(CORNER_REACH, far_y), size(side_width, EDGE_THICKNESS)),
        ResizeEdge::Left => (point(zero, CORNER_REACH), size(EDGE_THICKNESS, side_height)),
        ResizeEdge::Right => (
            point(far_x, CORNER_REACH),
            size(EDGE_THICKNESS, side_height),
        ),
        ResizeEdge::TopLeft => (point(zero, zero), corner),
        ResizeEdge::TopRight => (point(corner_x, zero), corner),
        ResizeEdge::BottomLeft => (point(zero, corner_y), corner),
        ResizeEdge::BottomRight => (point(corner_x, corner_y), corner),
    };
    Bounds::new(origin, size)
}

/// A corner is tiled when either of its sides is.
fn is_tiled(edge: ResizeEdge, tiling: Tiling) -> bool {
    match edge {
        ResizeEdge::Top => tiling.top,
        ResizeEdge::Right => tiling.right,
        ResizeEdge::Bottom => tiling.bottom,
        ResizeEdge::Left => tiling.left,
        ResizeEdge::TopLeft => tiling.top || tiling.left,
        ResizeEdge::TopRight => tiling.top || tiling.right,
        ResizeEdge::BottomRight => tiling.bottom || tiling.right,
        ResizeEdge::BottomLeft => tiling.bottom || tiling.left,
    }
}

fn cursor_of(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size<Pixels> = Size {
        width: theme::WINDOW_WIDTH,
        height: theme::WINDOW_HEIGHT,
    };

    fn zone_at(x: f32, y: f32) -> Vec<ResizeEdge> {
        let position = point(px(x), px(y));
        let holds_position = |edge: &ResizeEdge| edge_bounds(*edge, WINDOW).contains(&position);
        EDGES.into_iter().filter(holds_position).collect()
    }

    #[test]
    fn each_side_has_a_band_between_the_corners() {
        assert_eq!(zone_at(700., 1.), [ResizeEdge::Top]);
        assert_eq!(zone_at(700., 898.), [ResizeEdge::Bottom]);
        assert_eq!(zone_at(1., 450.), [ResizeEdge::Left]);
        assert_eq!(zone_at(1438., 450.), [ResizeEdge::Right]);
    }

    #[test]
    fn each_corner_has_a_square_that_no_band_shares() {
        assert_eq!(zone_at(2., 2.), [ResizeEdge::TopLeft]);
        assert_eq!(zone_at(1437., 2.), [ResizeEdge::TopRight]);
        assert_eq!(zone_at(1437., 897.), [ResizeEdge::BottomRight]);
        assert_eq!(zone_at(2., 897.), [ResizeEdge::BottomLeft]);
        assert_eq!(zone_at(10., 2.), [ResizeEdge::TopLeft]);
    }

    #[test]
    fn the_inside_of_the_window_resizes_nothing() {
        assert_eq!(zone_at(700., 5.), []);
        assert_eq!(zone_at(1434., 450.), []);
        assert_eq!(zone_at(700., 450.), []);
    }

    #[test]
    fn a_tiled_side_takes_its_corners_with_it() {
        let tiled_left = Tiling {
            left: true,
            ..Tiling::default()
        };
        let free: Vec<ResizeEdge> = EDGES
            .into_iter()
            .filter(|edge| !is_tiled(*edge, tiled_left))
            .collect();

        assert_eq!(
            free,
            [
                ResizeEdge::Top,
                ResizeEdge::Right,
                ResizeEdge::Bottom,
                ResizeEdge::TopRight,
                ResizeEdge::BottomRight,
            ]
        );
    }

    #[test]
    fn only_a_window_in_the_browsers_own_frame_with_no_edge_tiled_stands_free() {
        let untiled = Decorations::Client {
            tiling: Tiling::default(),
        };
        let tiled_left = Decorations::Client {
            tiling: Tiling {
                left: true,
                ..Tiling::default()
            },
        };

        assert!(stands_free(untiled, false));
        assert!(!stands_free(untiled, true));
        assert!(!stands_free(tiled_left, false));
        assert!(!stands_free(Decorations::Server, false));
    }

    #[test]
    fn a_window_tiled_all_round_has_no_free_edge() {
        assert!(
            EDGES
                .into_iter()
                .all(|edge| is_tiled(edge, Tiling::tiled()))
        );
    }
}
