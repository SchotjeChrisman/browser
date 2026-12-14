//! The design's colours and shared sizes, copied once from the design generator
//! (`browser_design.py`: the two `Theme` blocks, `WORKSPACES`, `GROUP_COLORS`, `SCRIM`, the
//! shadow of `popover` and the module-level sizes), and the choice between the dark and the
//! light theme.

use browser_core::model::{GroupColor, WorkspaceColor};
use gpui::{App, Global, Pixels, Rgba, Window, WindowAppearance, px};

pub const WINDOW_WIDTH: Pixels = px(1440.);
pub const WINDOW_HEIGHT: Pixels = px(900.);
pub const SIDEBAR_WIDTH: Pixels = px(264.);
pub const CARD_MARGIN: Pixels = px(8.);
/// The generator's `LINUX_STRIP_H`: the strip above the page on Linux, and on macOS while the
/// sidebar is hidden, when the strip holds the traffic lights and the toggle.
pub const STRIP_HEIGHT: Pixels = px(34.);
/// How round the design draws the corners of the window.
pub const WINDOW_CORNER_RADIUS: Pixels = px(12.);
/// The size the generator draws an icon at unless it names another.
pub const ICON_SIZE: Pixels = px(16.);
/// How high a line of text is in the rows of the sidebar and of the overlays, whatever the
/// size of its letters. The design centres each text in its row; an even height does too. An
/// odd one starts half a pixel off, and gpui then draws the text a pixel too high.
pub const LINE_HEIGHT: Pixels = px(20.);

/// What dims the window behind the command bar.
pub const SCRIM: Rgba = color(0x0000_004D);
/// The colour of the shadow under a popover.
pub const POPOVER_SHADOW: Rgba = color(0x0000_0059);

#[derive(Debug, PartialEq)]
pub struct Theme {
    /// What web pages are told through `prefers-color-scheme`.
    pub is_dark: bool,
    pub background: Rgba,
    pub popover: Rgba,
    pub strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_faint: Rgba,
    pub surface: Rgba,
    pub surface_active: Rgba,
    pub hairline: Rgba,
    pub icon: Rgba,
    pub accent: Rgba,
    pub danger: Rgba,
}

pub static DARK: Theme = Theme {
    is_dark: true,
    background: color(0x1E1E_21FF),
    popover: color(0x2A2A_2EFF),
    strong: color(0xFFFF_FFFF),
    text: color(0xFFFF_FFE6),
    text_muted: color(0xFFFF_FF99),
    text_faint: color(0xFFFF_FF66),
    surface: color(0xFFFF_FF0F),
    surface_active: color(0xFFFF_FF24),
    hairline: color(0xFFFF_FF1F),
    icon: color(0xFFFF_FFFF),
    accent: color(0xA99B_FFFF),
    danger: color(0xFF8F_8FFF),
};

pub static LIGHT: Theme = Theme {
    is_dark: false,
    background: color(0xEDED_F0FF),
    popover: color(0xFFFF_FFFF),
    strong: color(0x1111_13FF),
    text: color(0x1111_13E6),
    text_muted: color(0x1111_1399),
    text_faint: color(0x1111_1366),
    surface: color(0x0000_000D),
    surface_active: color(0x0000_001F),
    hairline: color(0x0000_001F),
    icon: color(0x1111_13FF),
    accent: color(0x6E56_CFFF),
    danger: color(0xD124_2FFF),
};

pub const fn workspace_color(workspace_color: WorkspaceColor) -> Rgba {
    match workspace_color {
        WorkspaceColor::Violet => color(0xA99B_FFFF),
        WorkspaceColor::Teal => color(0x5FD4_C4FF),
        WorkspaceColor::Orange => color(0xF0A2_7EFF),
    }
}

pub const fn group_color(group_color: GroupColor) -> Rgba {
    match group_color {
        GroupColor::Teal => color(0x5FD4_C4FF),
        GroupColor::Amber => color(0xF2C2_61FF),
        GroupColor::Rose => color(0xF28B_A8FF),
        GroupColor::Blue => color(0x7FB2_FFFF),
        GroupColor::Violet => color(0xB9A6_FFFF),
        GroupColor::Green => color(0x8FD9_8AFF),
    }
}

/// The theme named by `BROWSER_THEME`, kept for the whole run.
struct ForcedTheme(&'static Theme);

impl Global for ForcedTheme {}

/// The theme a value of `BROWSER_THEME` names.
pub fn named(name: &str) -> Option<&'static Theme> {
    match name {
        "dark" => Some(&DARK),
        "light" => Some(&LIGHT),
        _ => None,
    }
}

/// Makes every window use `theme`, whatever the system asks for.
pub fn force(theme: &'static Theme, cx: &mut App) {
    cx.set_global(ForcedTheme(theme));
}

/// The theme to draw `window` in: the forced one, or else the one matching the system's
/// appearance as the window reports it now.
pub fn active(window: &Window, cx: &App) -> &'static Theme {
    match cx.try_global::<ForcedTheme>() {
        Some(forced) => forced.0,
        None => for_appearance(window.appearance()),
    }
}

fn for_appearance(appearance: WindowAppearance) -> &'static Theme {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => &DARK,
        WindowAppearance::Light | WindowAppearance::VibrantLight => &LIGHT,
    }
}

/// A colour from the generator's `#RRGGBBAA` notation; `#RRGGBB` there is `FF` alpha here.
const fn color(red_green_blue_alpha: u32) -> Rgba {
    let [red, green, blue, alpha] = red_green_blue_alpha.to_be_bytes();
    Rgba {
        r: red as f32 / 255.,
        g: green as f32 / 255.,
        b: blue as f32 / 255.,
        a: alpha as f32 / 255.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_reads_as_red_green_blue_alpha() {
        assert_eq!(
            color(0xFF00_3366),
            Rgba {
                r: 1.,
                g: 0.,
                b: 0.2,
                a: 0.4
            }
        );
        assert_eq!(color(0xA99B_FFFF), gpui::rgb(0xA99BFF));
    }

    #[test]
    fn the_theme_follows_the_system_appearance() {
        assert_eq!(for_appearance(WindowAppearance::Dark), &DARK);
        assert_eq!(for_appearance(WindowAppearance::VibrantDark), &DARK);
        assert_eq!(for_appearance(WindowAppearance::Light), &LIGHT);
        assert_eq!(for_appearance(WindowAppearance::VibrantLight), &LIGHT);
    }

    #[test]
    fn browser_theme_names_a_theme_in_lower_case_only() {
        assert_eq!(named("dark"), Some(&DARK));
        assert_eq!(named("light"), Some(&LIGHT));
        assert_eq!(named("Dark"), None);
        assert_eq!(named(""), None);
    }
}
