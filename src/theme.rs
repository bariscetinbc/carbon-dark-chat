use eframe::egui::{Color32, Visuals};

/// Every colour used by the window. The "dark" values come from the palette
/// in the ZapFast source; "darker" is the deeper variant used by default.
#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub chat: Color32,
    pub bubble_in: Color32,
    pub bubble_out: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub dim: Color32,
    pub border: Color32,
    pub online: Color32,
    pub danger: Color32,
    pub link: Color32,
    pub on_accent: Color32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeChoice {
    Amoled,
    Darker,
    Dark,
    Slate,
    Light,
}

impl ThemeChoice {
    /// Stable number for the preferences file; adding a theme appends a value.
    pub fn code(self) -> u8 {
        match self {
            ThemeChoice::Amoled => 0,
            ThemeChoice::Darker => 1,
            ThemeChoice::Dark => 2,
            ThemeChoice::Slate => 3,
            ThemeChoice::Light => 4,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Darker,
            2 => Self::Dark,
            3 => Self::Slate,
            4 => Self::Light,
            _ => Self::Amoled,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Amoled => "AMOLED black",
            ThemeChoice::Darker => "Darker",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::Slate => "Slate",
            ThemeChoice::Light => "Daylight",
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            // True black saves power on AMOLED screens. The surfaces stay just
            // light enough to separate panels, bubbles and controls.
            ThemeChoice::Amoled => Palette {
                window: rgb(0x00, 0x00, 0x00),
                panel: rgb(0x00, 0x00, 0x00),
                surface: rgb(0x11, 0x16, 0x15),
                surface_hover: rgb(0x1a, 0x23, 0x21),
                accent: rgb(0x00, 0xdc, 0xac),
                accent_soft: rgb(0x10, 0x3a, 0x31),
                chat: rgb(0x00, 0x00, 0x00),
                bubble_in: rgb(0x14, 0x1b, 0x1a),
                bubble_out: rgb(0x02, 0x45, 0x36),
                text: rgb(0xf2, 0xf6, 0xf5),
                secondary: rgb(0xa7, 0xb6, 0xb1),
                dim: rgb(0x7c, 0x8d, 0x88),
                border: rgb(0x19, 0x22, 0x20),
                online: rgb(0x2c, 0xe0, 0xb0),
                danger: rgb(0xff, 0x6b, 0x78),
                link: rgb(0x6b, 0xcd, 0xf4),
                on_accent: rgb(0x00, 0x14, 0x0f),
            },
            ThemeChoice::Dark => Palette {
                window: rgb(0x0b, 0x14, 0x1a),
                panel: rgb(0x11, 0x1b, 0x21),
                surface: rgb(0x20, 0x2c, 0x33),
                surface_hover: rgb(0x2a, 0x39, 0x42),
                accent: rgb(0x00, 0xa8, 0x84),
                accent_soft: rgb(0x1f, 0x4d, 0x43),
                chat: rgb(0x0b, 0x14, 0x1a),
                bubble_in: rgb(0x20, 0x2c, 0x33),
                bubble_out: rgb(0x00, 0x5c, 0x4b),
                text: rgb(0xe9, 0xed, 0xef),
                secondary: rgb(0x97, 0xa5, 0xae),
                dim: rgb(0x8a, 0x98, 0x9f),
                border: rgb(0x22, 0x2d, 0x34),
                online: rgb(0x06, 0xcf, 0x9c),
                danger: rgb(0xf1, 0x5c, 0x6d),
                link: rgb(0x53, 0xbd, 0xeb),
                on_accent: rgb(0x0b, 0x14, 0x1a),
            },
            ThemeChoice::Darker => Palette {
                window: rgb(0x06, 0x0c, 0x10),
                panel: rgb(0x0c, 0x14, 0x19),
                surface: rgb(0x16, 0x21, 0x28),
                surface_hover: rgb(0x1d, 0x2c, 0x35),
                accent: rgb(0x00, 0xc1, 0x97),
                accent_soft: rgb(0x14, 0x3e, 0x38),
                chat: rgb(0x07, 0x0e, 0x13),
                bubble_in: rgb(0x15, 0x22, 0x29),
                bubble_out: rgb(0x00, 0x4b, 0x3d),
                text: rgb(0xef, 0xf5, 0xf6),
                secondary: rgb(0x96, 0xa9, 0xb2),
                dim: rgb(0x74, 0x88, 0x92),
                border: rgb(0x18, 0x25, 0x2c),
                online: rgb(0x28, 0xe0, 0xb0),
                danger: rgb(0xf1, 0x5c, 0x6d),
                link: rgb(0x65, 0xc8, 0xf2),
                on_accent: rgb(0x06, 0x0c, 0x10),
            },
            ThemeChoice::Slate => Palette {
                window: rgb(0x11, 0x13, 0x17),
                panel: rgb(0x19, 0x1c, 0x22),
                surface: rgb(0x26, 0x2b, 0x33),
                surface_hover: rgb(0x30, 0x37, 0x41),
                accent: rgb(0x64, 0x9d, 0xff),
                accent_soft: rgb(0x27, 0x3d, 0x64),
                chat: rgb(0x13, 0x16, 0x1b),
                bubble_in: rgb(0x26, 0x2b, 0x33),
                bubble_out: rgb(0x2f, 0x4e, 0x7b),
                text: rgb(0xf2, 0xf4, 0xf8),
                secondary: rgb(0xa6, 0xb0, 0xbe),
                dim: rgb(0x80, 0x8c, 0x9b),
                border: rgb(0x24, 0x2a, 0x32),
                online: rgb(0x64, 0x9d, 0xff),
                danger: rgb(0xff, 0x6b, 0x6b),
                link: rgb(0x8b, 0xc6, 0xff),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
            ThemeChoice::Light => Palette {
                window: rgb(0xf0, 0xf2, 0xf5),
                panel: rgb(0xff, 0xff, 0xff),
                surface: rgb(0xf0, 0xf2, 0xf5),
                surface_hover: rgb(0xe5, 0xe9, 0xed),
                accent: rgb(0x00, 0x80, 0x69),
                accent_soft: rgb(0xd3, 0xf0, 0xe8),
                chat: rgb(0xef, 0xea, 0xe2),
                bubble_in: rgb(0xff, 0xff, 0xff),
                bubble_out: rgb(0xd9, 0xfd, 0xd3),
                text: rgb(0x11, 0x1b, 0x21),
                secondary: rgb(0x51, 0x5f, 0x67),
                dim: rgb(0x63, 0x6b, 0x72),
                border: rgb(0xe1, 0xe6, 0xea),
                online: rgb(0x06, 0xcf, 0x9c),
                danger: rgb(0xea, 0x00, 0x38),
                link: rgb(0x02, 0x7e, 0xb5),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
        }
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Apply the palette to egui's own widgets so inputs, buttons and scrollbars
/// match the hand-painted panels.
pub fn apply_visuals(ctx: &eframe::egui::Context, p: Palette, dark_mode: bool) {
    let mut visuals = if dark_mode {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.window_fill = p.panel;
    visuals.panel_fill = p.panel;
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.secondary);
    visuals.hyperlink_color = p.link;
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.fg_stroke.color = p.secondary;
    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.fg_stroke.color = p.text;
    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.hovered.fg_stroke.color = p.text;
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.fg_stroke.color = p.on_accent;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke.color = p.accent;
    ctx.set_visuals(visuals);
}
