//! The picture that stands for a page in a row: the icon the page has sent, or a tile with a
//! letter while it has sent none. Sizes are the generator's tab component.

use std::sync::Arc;

use browser_core::address;
use gpui::{AnyElement, Div, FontWeight, Pixels, RenderImage, div, img, prelude::*, px};
use url::Url;

use crate::theme::{self, Theme};

const CORNER_RADIUS: Pixels = px(4.);
const LETTER_SIZE: Pixels = px(10.);

/// `label` is what the row calls the page: its title, or its address while it has none.
pub fn favicon(
    address: &Url,
    label: &str,
    icon: Option<Arc<RenderImage>>,
    theme: &Theme,
) -> AnyElement {
    let Some(icon) = icon else {
        return letter_tile(tile_letter(address, label), theme).into_any_element();
    };
    img(icon)
        .size(theme::ICON_SIZE)
        .flex_none()
        .rounded(CORNER_RADIUS)
        .into_any_element()
}

/// What stands in for the icon of a page that has sent none. The design gives each site a tile
/// in the site's own colour, which the browser cannot know, so the tile is neutral.
fn letter_tile(letter: Option<char>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(theme::ICON_SIZE)
        .rounded(CORNER_RADIUS)
        .bg(theme.surface_active)
        .text_size(LETTER_SIZE)
        .font_weight(FontWeight::BOLD)
        .text_color(theme.text)
        .children(letter.map(String::from))
}

/// The first letter or digit of the host, in upper case; of what the row calls the page when
/// its address has no host.
fn tile_letter(address: &Url, label: &str) -> Option<char> {
    let host;
    let name = if address.has_host() {
        host = address::short_form(address);
        &host
    } else {
        label
    };
    let first = name.chars().find(|character| character.is_alphanumeric())?;
    first.to_uppercase().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(address: &str, label: &str) -> Option<char> {
        tile_letter(&Url::parse(address).unwrap(), label)
    }

    #[test]
    fn the_tile_shows_the_first_letter_of_the_host() {
        assert_eq!(letter("https://example.org/", "Docs"), Some('E'));
        assert_eq!(
            letter("https://www.wiki.example/", "wiki.example"),
            Some('W')
        );
    }

    #[test]
    fn a_host_that_is_a_number_gives_its_first_digit() {
        assert_eq!(
            letter("http://127.0.0.1:8080/", "127.0.0.1:8080"),
            Some('1')
        );
        assert_eq!(letter("http://[::1]/", "Local"), Some('1'));
    }

    #[test]
    fn an_address_without_a_host_gives_the_first_letter_of_the_label() {
        assert_eq!(letter("file:///pages/one.html", "one page"), Some('O'));
        assert_eq!(letter("file:///pages/one.html", "file"), Some('F'));
        assert_eq!(letter("about:blank", "about:blank"), Some('A'));
    }

    #[test]
    fn a_label_without_letter_or_digit_leaves_the_tile_empty() {
        assert_eq!(letter("file:///pages/one.html", "—"), None);
    }
}
