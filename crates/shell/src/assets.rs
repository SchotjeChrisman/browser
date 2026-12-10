//! The icons, built into the binary and handed to gpui as its asset source, and the text font.
//!
//! The SVG files under `assets/icons` were written once from the `ICONS` table of the design
//! generator. They stroke in `currentColor`: gpui uses an SVG as a mask and fills it with the
//! element's text colour.

use std::borrow::Cow;

use gpui::{AssetSource, Pixels, Result, SharedString, Styled, Svg, svg};

use crate::theme::Theme;

/// Inter comes from the system. Where it is missing gpui falls back to the common desktop sans
/// fonts by itself (Noto Sans, DejaVu Sans and others), and to any font that has a glyph Inter
/// lacks.
pub const FONT_FAMILY: &str = "Inter";

/// Lists each icon once: its name here and its file under `assets/icons`.
macro_rules! icons {
    ($($icon:ident => $file:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($icon,)*
        }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$icon,)*];

            /// The path that gpui's `svg().path(..)` takes.
            pub const fn path(self) -> &'static str {
                match self {
                    $(Icon::$icon => concat!("icons/", $file, ".svg"),)*
                }
            }

            const fn file(self) -> &'static [u8] {
                match self {
                    $(Icon::$icon => include_bytes!(concat!(
                        env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/", $file, ".svg"
                    )),)*
                }
            }
        }
    };
}

icons! {
    PanelLeft => "panel-left",
    ArrowLeft => "arrow-left",
    ArrowRight => "arrow-right",
    RotateClockwise => "rotate-cw",
    Lock => "lock",
    Close => "x",
    ChevronDown => "chevron-down",
    ChevronRight => "chevron-right",
    Plus => "plus",
    Bot => "bot",
    Calendar => "calendar",
    Inbox => "inbox",
    Minus => "minus",
    Square => "square",
    Search => "search",
    Enter => "enter",
}

impl Icon {
    /// The icon as a square element in the theme's icon colour. The design draws every icon
    /// dimmed, each place by its own amount, so the caller sets the opacity.
    pub fn element(self, size: Pixels, theme: &Theme) -> Svg {
        svg()
            .path(self.path())
            .size(size)
            .flex_none()
            .text_color(theme.icon)
    }
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let icon = Icon::ALL.iter().find(|icon| icon.path() == path);
        Ok(icon.map(|icon| Cow::Borrowed(icon.file())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let paths = Icon::ALL.iter().map(|icon| icon.path());
        Ok(paths
            .filter(|icon_path| icon_path.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_as_an_svg_that_takes_the_text_colour() {
        for icon in Icon::ALL {
            let file = Assets.load(icon.path()).unwrap();
            let file = file.unwrap_or_else(|| panic!("{icon:?} has no file"));
            let svg = std::str::from_utf8(&file).unwrap();
            assert!(svg.starts_with("<svg "), "{icon:?}");
            assert!(svg.contains(r#"stroke="currentColor""#), "{icon:?}");
        }
    }

    #[test]
    fn a_path_that_is_no_icon_loads_nothing() {
        assert_eq!(Assets.load("icons/missing.svg").unwrap(), None);
    }

    #[test]
    fn the_icon_folder_lists_every_icon() {
        assert_eq!(Assets.list("icons/").unwrap().len(), Icon::ALL.len());
        assert_eq!(Assets.list("fonts/").unwrap(), Vec::<SharedString>::new());
    }
}
