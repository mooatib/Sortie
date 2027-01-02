use gpui::{App, Hsla, WindowAppearance, rgb, rgba};
use sortie_core::ThemeChoice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl gpui::Global for Mode {}

impl Mode {
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    pub fn resolve(choice: ThemeChoice, system: Self) -> Self {
        match choice {
            ThemeChoice::Device => system,
            ThemeChoice::Light => Self::Light,
            ThemeChoice::Dark => Self::Dark,
        }
    }

    pub fn as_choice(self) -> ThemeChoice {
        match self {
            Self::Light => ThemeChoice::Light,
            Self::Dark => ThemeChoice::Dark,
        }
    }

    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or(Self::Dark)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub root_bg: Hsla,
    pub well_bg: Hsla,
    pub overlay_bg: Hsla,
    pub dropdown_bg: Hsla,
    pub row_hover: Hsla,
    pub chip_bg: Hsla,
    pub chip_partial_bg: Hsla,
    pub button_bg: Hsla,
    pub button_hover: Hsla,
    pub primary_bg: Hsla,
    pub selection: Hsla,
    pub cursor: Hsla,
    pub divider: Hsla,
    pub tile_border: Hsla,
    pub tile_border_cursor: Hsla,
    pub dropdown_border: Hsla,
    pub input_border: Hsla,
    pub accent: Hsla,
    pub text: Hsla,
    pub text_hover: Hsla,
    pub text_muted: Hsla,
    pub placeholder: Hsla,
    pub caret: Hsla,
    pub text_selection: Hsla,
    pub warning: Hsla,
    pub warning_unread: Hsla,
    pub rating: Hsla,
    pub error: Hsla,
    pub operation_label: Hsla,
    pub decision_keep: Hsla,
    pub decision_reject: Hsla,
    pub decision_undecided: Hsla,
    pub label_red: Hsla,
    pub label_yellow: Hsla,
    pub label_green: Hsla,
    pub label_blue: Hsla,
    pub label_purple: Hsla,
}

fn opaque(hex: u32) -> Hsla {
    Hsla::from(rgb(hex))
}

fn translucent(hex: u32) -> Hsla {
    Hsla::from(rgba(hex))
}

impl Palette {
    pub fn for_mode(mode: Mode) -> Self {
        match mode {
            Mode::Light => Self::light(),
            Mode::Dark => Self::dark(),
        }
    }

    pub fn current(cx: &App) -> Self {
        Self::for_mode(Mode::current(cx))
    }

    fn dark() -> Self {
        Self {
            root_bg: opaque(0x1e1e1e),
            well_bg: opaque(0x161616),
            overlay_bg: opaque(0x000000),
            dropdown_bg: opaque(0x2a2a2a),
            row_hover: opaque(0x2a2a2a),
            chip_bg: opaque(0x34455c),
            chip_partial_bg: opaque(0x2a2a2a),
            button_bg: opaque(0x2d2d2d),
            button_hover: opaque(0x3a3a3a),
            primary_bg: opaque(0x2d6a3d),
            selection: opaque(0x233f66),
            cursor: opaque(0x2a4872),
            divider: opaque(0x333333),
            tile_border: opaque(0x2a2a2a),
            tile_border_cursor: opaque(0x9cc8ff),
            dropdown_border: opaque(0x444444),
            input_border: opaque(0x444444),
            accent: opaque(0x4a86d0),
            text: opaque(0xdddddd),
            text_hover: opaque(0xffffff),
            text_muted: opaque(0xb8b8b8),
            placeholder: opaque(0x909090),
            caret: opaque(0x7fb2ff),
            text_selection: translucent(0x4a86d066),
            warning: opaque(0xe0a030),
            warning_unread: opaque(0xe0a040),
            rating: opaque(0xe6ba40),
            error: opaque(0xe06060),
            operation_label: opaque(0x88aacc),
            decision_keep: opaque(0x74cf86),
            decision_reject: opaque(0xf5a0a0),
            decision_undecided: opaque(0xb8b8b8),
            label_red: opaque(0xd9534f),
            label_yellow: opaque(0xe0b030),
            label_green: opaque(0x58b368),
            label_blue: opaque(0x4a86d0),
            label_purple: opaque(0x9b6bd0),
        }
    }

    fn light() -> Self {
        Self {
            root_bg: opaque(0xf3f3f3),
            well_bg: opaque(0xffffff),
            overlay_bg: translucent(0xffffffd9),
            dropdown_bg: opaque(0xffffff),
            row_hover: opaque(0xe8e8e8),
            chip_bg: opaque(0xd3dce8),
            chip_partial_bg: opaque(0xe6e6e6),
            button_bg: opaque(0xe4e4e4),
            button_hover: opaque(0xd4d4d4),
            primary_bg: opaque(0xbfe6cb),
            selection: opaque(0xc7dbf7),
            cursor: opaque(0x9fc2f0),
            divider: opaque(0xd0d0d0),
            tile_border: opaque(0xe0e0e0),
            tile_border_cursor: opaque(0x1a5bb8),
            dropdown_border: opaque(0xc4c4c4),
            input_border: opaque(0xb0b0b0),
            accent: opaque(0x2f6fd6),
            text: opaque(0x1e1e1e),
            text_hover: opaque(0x000000),
            text_muted: opaque(0x4e4e4e),
            placeholder: opaque(0x6b6b6b),
            caret: opaque(0x1e1e1e),
            text_selection: translucent(0x2f6fd655),
            warning: opaque(0x6e4600),
            warning_unread: opaque(0x6c4600),
            rating: opaque(0x694800),
            error: opaque(0x981e14),
            operation_label: opaque(0x255176),
            decision_keep: opaque(0x1e5930),
            decision_reject: opaque(0x962019),
            decision_undecided: opaque(0x4e4e4e),
            label_red: opaque(0xc9302c),
            label_yellow: opaque(0xc99a00),
            label_green: opaque(0x3d8f52),
            label_blue: opaque(0x2f6fd6),
            label_purple: opaque(0x7a4fb0),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Rgba, WindowAppearance};

    use super::*;

    fn linear(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = Rgba::from(color);
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (light, dark) = {
            let (la, lb) = (luminance(a), luminance(b));
            if la > lb { (la, lb) } else { (lb, la) }
        };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn dark_palette_matches_the_expected_literals() {
        let p = Palette::for_mode(Mode::Dark);
        let expected = [
            (p.root_bg, 0x1e1e1e),
            (p.well_bg, 0x161616),
            (p.overlay_bg, 0x000000),
            (p.dropdown_bg, 0x2a2a2a),
            (p.row_hover, 0x2a2a2a),
            (p.chip_bg, 0x34455c),
            (p.chip_partial_bg, 0x2a2a2a),
            (p.button_bg, 0x2d2d2d),
            (p.button_hover, 0x3a3a3a),
            (p.primary_bg, 0x2d6a3d),
            (p.selection, 0x233f66),
            (p.cursor, 0x2a4872),
            (p.divider, 0x333333),
            (p.tile_border, 0x2a2a2a),
            (p.tile_border_cursor, 0x9cc8ff),
            (p.dropdown_border, 0x444444),
            (p.input_border, 0x444444),
            (p.accent, 0x4a86d0),
            (p.text, 0xdddddd),
            (p.text_hover, 0xffffff),
            (p.text_muted, 0xb8b8b8),
            (p.placeholder, 0x909090),
            (p.caret, 0x7fb2ff),
            (p.warning, 0xe0a030),
            (p.warning_unread, 0xe0a040),
            (p.rating, 0xe6ba40),
            (p.error, 0xe06060),
            (p.operation_label, 0x88aacc),
            (p.decision_keep, 0x74cf86),
            (p.decision_reject, 0xf5a0a0),
            (p.decision_undecided, 0xb8b8b8),
            (p.label_red, 0xd9534f),
            (p.label_yellow, 0xe0b030),
            (p.label_green, 0x58b368),
            (p.label_blue, 0x4a86d0),
            (p.label_purple, 0x9b6bd0),
        ];
        for (actual, hex) in expected {
            assert_eq!(actual, opaque(hex), "dark colour {hex:#08x}");
        }
        assert_eq!(p.text_selection, translucent(0x4a86d066));
    }

    #[test]
    fn mode_follows_the_os_appearance_and_toggles() {
        assert_eq!(Mode::from_appearance(WindowAppearance::Light), Mode::Light);
        assert_eq!(
            Mode::from_appearance(WindowAppearance::VibrantLight),
            Mode::Light
        );
        assert_eq!(Mode::from_appearance(WindowAppearance::Dark), Mode::Dark);
        assert_eq!(
            Mode::from_appearance(WindowAppearance::VibrantDark),
            Mode::Dark
        );
        assert_eq!(Mode::Dark.toggled(), Mode::Light);
        assert_eq!(Mode::Light.toggled(), Mode::Dark);
    }

    #[test]
    fn only_the_device_choice_depends_on_the_system() {
        for system in [Mode::Light, Mode::Dark] {
            assert_eq!(Mode::resolve(ThemeChoice::Device, system), system);
            assert_eq!(Mode::resolve(ThemeChoice::Light, system), Mode::Light);
            assert_eq!(Mode::resolve(ThemeChoice::Dark, system), Mode::Dark);
        }
    }

    #[test]
    fn light_and_dark_palettes_differ() {
        assert_ne!(
            Palette::for_mode(Mode::Light),
            Palette::for_mode(Mode::Dark)
        );
        assert_ne!(
            Palette::for_mode(Mode::Light).root_bg,
            Palette::for_mode(Mode::Dark).root_bg
        );
    }

    #[test]
    fn light_status_colours_are_readable_on_light_backgrounds() {
        let p = Palette::for_mode(Mode::Light);
        let texts = [
            ("warning", p.warning),
            ("warning_unread", p.warning_unread),
            ("rating", p.rating),
            ("error", p.error),
            ("operation_label", p.operation_label),
            ("decision_keep", p.decision_keep),
            ("decision_reject", p.decision_reject),
            ("decision_undecided", p.decision_undecided),
        ];
        for (name, color) in texts {
            for background in [p.root_bg, p.well_bg, p.selection, p.cursor, p.chip_bg] {
                let ratio = contrast(color, background);
                assert!(ratio >= 4.5, "{name} contrast {ratio:.2} is below 4.5");
            }
        }
    }

    #[test]
    fn dark_status_colours_are_readable_on_dark_backgrounds() {
        let p = Palette::for_mode(Mode::Dark);
        let texts = [
            ("rating", p.rating),
            ("decision_keep", p.decision_keep),
            ("decision_reject", p.decision_reject),
            ("decision_undecided", p.decision_undecided),
        ];
        let backgrounds = [
            ("root_bg", p.root_bg),
            ("well_bg", p.well_bg),
            ("button_bg", p.button_bg),
            ("button_hover", p.button_hover),
            ("selection", p.selection),
            ("cursor", p.cursor),
        ];
        for (name, color) in texts {
            for (background_name, background) in backgrounds {
                let ratio = contrast(color, background);
                assert!(
                    ratio >= 4.5,
                    "{name} on {background_name} contrast {ratio:.2} is below 4.5"
                );
            }
        }
    }

    #[test]
    fn text_roles_are_readable_on_every_surface_in_both_modes() {
        for mode in [Mode::Light, Mode::Dark] {
            let p = Palette::for_mode(mode);
            let texts = [
                ("text", p.text),
                ("text_hover", p.text_hover),
                ("text_muted", p.text_muted),
            ];
            let surfaces = [
                ("root_bg", p.root_bg),
                ("well_bg", p.well_bg),
                ("dropdown_bg", p.dropdown_bg),
                ("row_hover", p.row_hover),
                ("chip_bg", p.chip_bg),
                ("chip_partial_bg", p.chip_partial_bg),
                ("button_bg", p.button_bg),
                ("button_hover", p.button_hover),
                ("selection", p.selection),
                ("cursor", p.cursor),
            ];
            let mut pairs = vec![
                ("text", p.text, "primary_bg", p.primary_bg),
                ("placeholder", p.placeholder, "well_bg", p.well_bg),
            ];
            for (name, color) in texts {
                for (surface_name, surface) in surfaces {
                    pairs.push((name, color, surface_name, surface));
                }
            }
            for (name, color, surface_name, surface) in pairs {
                let ratio = contrast(color, surface);
                assert!(
                    ratio >= 4.5,
                    "{mode:?} {name} on {surface_name} contrast {ratio:.2} is below 4.5"
                );
            }
        }
    }

    #[test]
    fn dark_messages_are_readable_on_the_window_background() {
        let p = Palette::for_mode(Mode::Dark);
        for (name, color) in [("warning", p.warning), ("error", p.error)] {
            let ratio = contrast(color, p.root_bg);
            assert!(ratio >= 4.5, "{name} contrast {ratio:.2} is below 4.5");
        }
    }
}
