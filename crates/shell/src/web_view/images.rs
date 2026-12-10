//! The engine's bitmaps as images gpui can draw.

use std::sync::Arc;

use browser_engine::Bitmap;
use gpui::{RenderImage, Window};
use image::{Frame, RgbaImage};

const BYTES_PER_PIXEL: usize = 4;
const OPAQUE: u8 = u8::MAX;

/// A page's frame. A web view draws on an opaque background, so the bytes go to gpui as they
/// are: both sides order them blue, green, red, alpha.
pub fn frame_image(frame: Bitmap) -> Arc<RenderImage> {
    render_image(frame)
}

/// A page's icon, which may be see-through. The engine multiplies colours by their alpha and
/// gpui does so again when it draws, so the engine's share is taken out first.
pub fn icon_image(mut icon: Bitmap) -> Arc<RenderImage> {
    let (pixels, _) = icon.pixels.as_chunks_mut::<BYTES_PER_PIXEL>();
    pixels.iter_mut().for_each(divide_color_by_alpha);
    render_image(icon)
}

/// Lets gpui free the texture of an image that will not be drawn again.
pub fn release(image: Option<Arc<RenderImage>>, window: &mut Window) {
    if let Some(image) = image
        && let Err(error) = window.drop_image(image)
    {
        eprintln!("browser: an image that is no longer shown could not be freed: {error:#}");
    }
}

fn render_image(bitmap: Bitmap) -> Arc<RenderImage> {
    let buffer = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.pixels)
        .expect("a bitmap of the engine holds four bytes for each of its pixels");
    Arc::new(RenderImage::new([Frame::new(buffer)]))
}

fn divide_color_by_alpha(pixel: &mut [u8; BYTES_PER_PIXEL]) {
    let [blue, green, red, alpha] = pixel;
    if *alpha == 0 || *alpha == OPAQUE {
        return;
    }
    for channel in [blue, green, red] {
        let straight = u32::from(*channel) * u32::from(OPAQUE) / u32::from(*alpha);
        *channel = straight.min(u32::from(OPAQUE)) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(mut pixel: [u8; 4]) -> [u8; 4] {
        divide_color_by_alpha(&mut pixel);
        pixel
    }

    #[test]
    fn opaque_and_clear_pixels_stay_as_they_are() {
        assert_eq!(straight([10, 20, 30, 255]), [10, 20, 30, 255]);
        assert_eq!(straight([0, 0, 0, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_see_through_pixel_gets_its_full_colour_back() {
        let half_clear_white = [128, 128, 128, 128];
        let half_clear_red = [0, 0, 100, 128];

        assert_eq!(straight(half_clear_white), [255, 255, 255, 128]);
        assert_eq!(straight(half_clear_red), [0, 0, 199, 128]);
    }

    #[test]
    fn a_colour_above_its_alpha_stops_at_full() {
        assert_eq!(straight([200, 0, 0, 100]), [255, 0, 0, 100]);
    }

    #[test]
    fn an_icon_keeps_its_size() {
        let icon = Bitmap {
            width: 2,
            height: 1,
            pixels: vec![128, 128, 128, 128, 1, 2, 3, 255],
        };

        let image = icon_image(icon);

        assert_eq!(image.size(0).width.0, 2);
        assert_eq!(
            image.as_bytes(0),
            Some(&[255, 255, 255, 128, 1, 2, 3, 255][..])
        );
    }
}
