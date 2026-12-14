//! Where the page's card sits in the window and where a frame is drawn in it.

use browser_engine::ViewSize;
use gpui::{Bounds, Corners, DevicePixels, Pixels, Size, point, px, size};

use crate::theme;

/// The generator's `cornerRadius` of the "Web content" frame.
pub const CARD_RADIUS: Pixels = px(8.);

/// A frame this much short of an edge of the card still counts as reaching it: at a fractional
/// scale the frame's whole device pixels do not divide back into the card's size exactly.
const REACH_TOLERANCE: Pixels = px(1.);

/// The size and scale a web view is asked to draw at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageArea {
    pub size: ViewSize,
    /// Device pixels per logical pixel.
    pub scale: f32,
}

/// The card of a window of this size, placed as the generator's `build_content` places it: right
/// of the sidebar, below the strip on Linux and a margin below the top on macOS, a margin away
/// from the right and bottom edges. While the sidebar is hidden the card takes its width, a
/// margin away from the left edge too, and on macOS goes below the strip that then holds the
/// traffic lights and the toggle. Its size is in whole pixels, because that is what a web view
/// can be.
pub fn card_bounds(window: Size<Pixels>, is_sidebar_shown: bool) -> Bounds<Pixels> {
    let left = if is_sidebar_shown {
        theme::SIDEBAR_WIDTH
    } else {
        theme::CARD_MARGIN
    };
    let top = if cfg!(target_os = "macos") && is_sidebar_shown {
        theme::CARD_MARGIN
    } else {
        theme::STRIP_HEIGHT
    };
    let origin = point(left, top);
    let width = window.width - origin.x - theme::CARD_MARGIN;
    let height = window.height - origin.y - theme::CARD_MARGIN;
    Bounds::new(
        origin,
        size(width.max(px(0.)).floor(), height.max(px(0.)).floor()),
    )
}

pub fn page_area(card: Bounds<Pixels>, scale: f32) -> PageArea {
    PageArea {
        size: ViewSize {
            width: card.size.width.as_f32() as u32,
            height: card.size.height.as_f32() as u32,
        },
        scale,
    }
}

/// Where a frame goes: from the card's top left corner at the frame's own size, so a frame drawn
/// for another size of the card during a resize is cut off or leaves a gap instead of being
/// stretched.
pub fn frame_bounds(card: Bounds<Pixels>, frame: Size<DevicePixels>, scale: f32) -> Bounds<Pixels> {
    let logical = |device_pixels: DevicePixels| px(device_pixels.0 as f32 / scale);
    Bounds::new(
        card.origin,
        size(logical(frame.width), logical(frame.height)),
    )
}

/// The corners of a frame that are corners of the card and so are rounded like it. A frame
/// narrower or lower than the card ends in a straight edge inside it.
pub fn frame_corners(card: Size<Pixels>, frame: Size<Pixels>) -> Corners<Pixels> {
    let reaches_right = frame.width >= card.width - REACH_TOLERANCE;
    let reaches_bottom = frame.height >= card.height - REACH_TOLERANCE;
    let radius_if = |is_card_corner: bool| if is_card_corner { CARD_RADIUS } else { px(0.) };
    Corners {
        top_left: CARD_RADIUS,
        top_right: radius_if(reaches_right),
        bottom_right: radius_if(reaches_right && reaches_bottom),
        bottom_left: radius_if(reaches_bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_of_the_design() -> Bounds<Pixels> {
        card_bounds(size(theme::WINDOW_WIDTH, theme::WINDOW_HEIGHT), true)
    }

    #[test]
    fn the_card_of_the_design_window_is_where_the_design_draws_it() {
        let card = card_of_the_design();

        if cfg!(target_os = "macos") {
            assert_eq!(card.origin, point(px(264.), px(8.)));
            assert_eq!(card.size, size(px(1168.), px(884.)));
        } else {
            assert_eq!(card.origin, point(px(264.), px(34.)));
            assert_eq!(card.size, size(px(1168.), px(858.)));
        }
    }

    #[test]
    fn the_card_takes_the_width_of_a_hidden_sidebar() {
        let card = card_bounds(size(theme::WINDOW_WIDTH, theme::WINDOW_HEIGHT), false);

        assert_eq!(card.origin, point(px(8.), px(34.)));
        assert_eq!(card.size, size(px(1424.), px(858.)));
    }

    #[test]
    fn a_window_too_small_for_a_card_has_an_empty_one() {
        let card = card_bounds(size(px(200.), px(20.)), true);

        assert_eq!(card.size, size(px(0.), px(0.)));
    }

    #[test]
    fn the_page_area_is_the_card_in_whole_pixels() {
        let card = card_bounds(size(px(1000.5), px(700.75)), true);

        let area = page_area(card, 1.5);

        let height = if cfg!(target_os = "macos") { 684 } else { 658 };
        assert_eq!(area.size, ViewSize { width: 728, height });
        assert_eq!(area.scale, 1.5);
    }

    #[test]
    fn a_frame_is_drawn_at_its_own_size_from_the_top_left_corner() {
        let card = card_of_the_design();
        let frame_at_scale_two = size(DevicePixels(2000), DevicePixels(1000));

        let bounds = frame_bounds(card, frame_at_scale_two, 2.);

        assert_eq!(bounds.origin, card.origin);
        assert_eq!(bounds.size, size(px(1000.), px(500.)));
    }

    #[test]
    fn a_frame_that_fills_the_card_has_all_its_corners_rounded() {
        let card = card_of_the_design().size;

        assert_eq!(frame_corners(card, card), Corners::all(CARD_RADIUS));
    }

    #[test]
    fn a_frame_larger_than_the_card_is_rounded_where_the_card_cuts_it() {
        let card = card_of_the_design().size;
        let frame = size(card.width + px(100.), card.height + px(100.));

        assert_eq!(frame_corners(card, frame), Corners::all(CARD_RADIUS));
    }

    #[test]
    fn a_frame_narrower_than_the_card_keeps_its_right_corners_square() {
        let card = card_of_the_design().size;
        let frame = size(card.width - px(100.), card.height);

        let corners = frame_corners(card, frame);

        assert_eq!(
            (corners.top_left, corners.bottom_left),
            (CARD_RADIUS, CARD_RADIUS)
        );
        assert_eq!((corners.top_right, corners.bottom_right), (px(0.), px(0.)));
    }

    #[test]
    fn a_frame_lower_than_the_card_keeps_its_bottom_corners_square() {
        let card = card_of_the_design().size;
        let frame = size(card.width, card.height - px(100.));

        let corners = frame_corners(card, frame);

        assert_eq!(
            (corners.top_left, corners.top_right),
            (CARD_RADIUS, CARD_RADIUS)
        );
        assert_eq!(
            (corners.bottom_left, corners.bottom_right),
            (px(0.), px(0.))
        );
    }

    #[test]
    fn a_frame_a_fraction_of_a_pixel_short_still_reaches_the_edge() {
        let card = card_of_the_design().size;
        let frame = size(card.width - px(0.4), card.height - px(0.4));

        assert_eq!(frame_corners(card, frame), Corners::all(CARD_RADIUS));
    }
}
