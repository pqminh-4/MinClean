use iced::border;
use iced::gradient::Linear;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Font, Gradient, Radians, Shadow, Theme, Vector};

// === LOCAL STUDIO TYPOGRAPHY ===
pub const FONT_INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
pub const FONT_INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
pub const FONT_INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
pub const FONT_INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");
pub const FONT_MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
pub const FONT_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");

pub const INTER: Font = Font {
    family: iced::font::Family::Name("Inter"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const INTER_MEDIUM: Font = Font {
    family: iced::font::Family::Name("Inter"),
    weight: iced::font::Weight::Medium,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const INTER_SEMIBOLD: Font = Font {
    family: iced::font::Family::Name("Inter"),
    weight: iced::font::Weight::Semibold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const INTER_BOLD: Font = Font {
    family: iced::font::Family::Name("Inter"),
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const MONO_MEDIUM: Font = Font {
    family: iced::font::Family::Name("JetBrains Mono"),
    weight: iced::font::Weight::Medium,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn is_dark_with_system(self, system_light: bool) -> bool {
        match self {
            Self::System => !system_light,
            Self::Dark => true,
            Self::Light => false,
        }
    }

    pub fn from_setting(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        if lower == "system" || lower == "auto" {
            Self::System
        } else if lower == "light" || lower.contains("light") {
            Self::Light
        } else {
            Self::Dark
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn toggle_with_system(self, system_light: bool) -> Self {
        if self.is_dark_with_system(system_light) {
            Self::Light
        } else {
            Self::Dark
        }
    }

    pub fn palette_with_system(self, system_light: bool) -> Palette {
        if self.is_dark_with_system(system_light) {
            Palette::DARK
        } else {
            Palette::LIGHT
        }
    }
}

/// Unified Sequoia Tactile Craft palette supporting both Calm Slate Charcoal (Dark)
/// and Warm Porcelain (Light) with Sage Jade + Mint Slate editorial pairing.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_root: Color,
    pub bg_wash_tl: Color,
    pub bg_wash_br: Color,
    pub bg_rail: Color,
    pub bg_header_top: Color,
    pub bg_header_bottom: Color,
    pub bg_card_sheen: Color,
    pub bg_card_top: Color,
    pub bg_card: Color,
    pub bg_card_hover: Color,
    pub bg_dock_sheen: Color,
    pub bg_dock_top: Color,
    pub bg_dock: Color,
    pub bg_modal_sheen: Color,
    pub bg_modal_top: Color,
    pub bg_modal_bottom: Color,
    pub bg_modal_backdrop: Color,
    pub bg_tooltip: Color,
    pub bg_toast: Color,
    pub bg_input: Color,
    pub bg_pill_idle: Color,
    pub bg_pill_hover: Color,
    pub bg_track: Color,
    pub divider: Color,
    pub border_subtle: Color,
    pub border_soft: Color,
    pub shadow_card: Color,
    pub shadow_heavy: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_on_cta: Color,
    pub sage_jade: Color,
    pub sage_jade_deep: Color,
    pub mint_slate: Color,
    pub soft_violet: Color,
    pub warm_amber: Color,
    pub muted_coral: Color,
    pub steel_blue: Color,
    pub slate_teal: Color,
    pub canvas_bg: Color,
    pub canvas_container_bg: Color,
    pub hub_bg: Color,
}

impl Palette {
    /// Calm Slate Charcoal (`#111514`) + Sage Jade (`#22A374`/`#19875F`) + Mint Slate (`#4F7B78`)
    pub const DARK: Self = Self {
        is_dark: true,
        bg_root: Color::from_rgb8(0x11, 0x15, 0x14),
        bg_wash_tl: Color::from_rgb8(0x14, 0x1E, 0x1B),
        bg_wash_br: Color::from_rgb8(0x13, 0x1B, 0x1B),
        bg_rail: Color::from_rgb8(0x14, 0x19, 0x18),
        bg_header_top: Color::from_rgba(0.114, 0.145, 0.138, 0.90),
        bg_header_bottom: Color::from_rgba(0.098, 0.124, 0.119, 0.90),
        bg_card_sheen: Color::from_rgba(0.185, 0.226, 0.218, 0.92),
        bg_card_top: Color::from_rgba(0.118, 0.148, 0.142, 0.90),
        bg_card: Color::from_rgba(0.106, 0.132, 0.128, 0.88),
        bg_card_hover: Color::from_rgba(0.136, 0.166, 0.160, 0.94),
        bg_dock_sheen: Color::from_rgba(0.175, 0.215, 0.208, 0.96),
        bg_dock_top: Color::from_rgba(0.112, 0.142, 0.136, 0.95),
        bg_dock: Color::from_rgba(0.098, 0.124, 0.120, 0.95),
        bg_modal_sheen: Color::from_rgb8(0x28, 0x31, 0x2F),
        bg_modal_top: Color::from_rgb8(0x1C, 0x22, 0x20),
        bg_modal_bottom: Color::from_rgb8(0x16, 0x1B, 0x1A),
        bg_modal_backdrop: Color::from_rgba(0.02, 0.025, 0.024, 0.72),
        bg_tooltip: Color::from_rgba(0.09, 0.115, 0.11, 0.96),
        bg_toast: Color::from_rgba(0.095, 0.122, 0.118, 0.96),
        bg_input: Color::from_rgba(1.0, 1.0, 1.0, 0.045),
        bg_pill_idle: Color::from_rgba(1.0, 1.0, 1.0, 0.038),
        bg_pill_hover: Color::from_rgba(1.0, 1.0, 1.0, 0.085),
        bg_track: Color::from_rgba(1.0, 1.0, 1.0, 0.075),
        divider: Color::from_rgba(1.0, 1.0, 1.0, 0.055),
        border_subtle: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
        border_soft: Color::from_rgba(1.0, 1.0, 1.0, 0.145),
        shadow_card: Color::from_rgba(0.0, 0.0, 0.0, 0.24),
        shadow_heavy: Color::from_rgba(0.0, 0.0, 0.0, 0.56),
        text_primary: Color::from_rgb8(0xF1, 0xF5, 0xF3),
        text_secondary: Color::from_rgb8(0xA4, 0xB1, 0xAB),
        text_muted: Color::from_rgb8(0x87, 0x96, 0x90),
        text_on_cta: Color::from_rgb8(0xF4, 0xFA, 0xF7),
        sage_jade: Color::from_rgb8(0x22, 0xA3, 0x74),
        sage_jade_deep: Color::from_rgb8(0x19, 0x87, 0x5F),
        mint_slate: Color::from_rgb8(0x5B, 0x9B, 0x96),
        soft_violet: Color::from_rgb8(0x8E, 0x8A, 0xF0),
        warm_amber: Color::from_rgb8(0xE2, 0xA4, 0x48),
        muted_coral: Color::from_rgb8(0xE5, 0x6B, 0x7A),
        steel_blue: Color::from_rgb8(0x66, 0x9D, 0xF2),
        slate_teal: Color::from_rgb8(0x4F, 0x7B, 0x78),
        canvas_bg: Color::from_rgb8(0x11, 0x16, 0x15),
        canvas_container_bg: Color::from_rgba(0.095, 0.122, 0.118, 0.86),
        hub_bg: Color::from_rgba(0.075, 0.096, 0.092, 0.98),
    };

    /// Warm Porcelain (`#F4F2EC`) + Botanical Forest Sage (`#17855D`/`#126E4C`) + Deep Mint Slate (`#346E6A`)
    pub const LIGHT: Self = Self {
        is_dark: false,
        bg_root: Color::from_rgb8(0xF4, 0xF2, 0xEC),
        bg_wash_tl: Color::from_rgb8(0xEC, 0xF3, 0xEE),
        bg_wash_br: Color::from_rgb8(0xED, 0xF2, 0xF1),
        bg_rail: Color::from_rgb8(0xEC, 0xEA, 0xE3),
        bg_header_top: Color::from_rgba(0.992, 0.990, 0.982, 0.96),
        bg_header_bottom: Color::from_rgba(0.972, 0.968, 0.955, 0.94),
        bg_card_sheen: Color::from_rgba(1.0, 1.0, 1.0, 0.98),
        bg_card_top: Color::from_rgba(0.990, 0.988, 0.980, 0.95),
        bg_card: Color::from_rgba(0.978, 0.975, 0.963, 0.94),
        bg_card_hover: Color::from_rgba(0.948, 0.962, 0.956, 0.98),
        bg_dock_sheen: Color::from_rgba(1.0, 1.0, 1.0, 0.99),
        bg_dock_top: Color::from_rgba(0.988, 0.986, 0.978, 0.97),
        bg_dock: Color::from_rgba(0.972, 0.969, 0.956, 0.96),
        bg_modal_sheen: Color::from_rgb8(0xFF, 0xFF, 0xFD),
        bg_modal_top: Color::from_rgb8(0xFC, 0xFB, 0xF8),
        bg_modal_bottom: Color::from_rgb8(0xF4, 0xF2, 0xEC),
        bg_modal_backdrop: Color::from_rgba(0.07, 0.11, 0.10, 0.42),
        bg_tooltip: Color::from_rgba(0.99, 0.988, 0.98, 0.98),
        bg_toast: Color::from_rgba(0.988, 0.986, 0.978, 0.98),
        bg_input: Color::from_rgba(0.08, 0.15, 0.13, 0.045),
        bg_pill_idle: Color::from_rgba(0.08, 0.15, 0.13, 0.042),
        bg_pill_hover: Color::from_rgba(0.08, 0.15, 0.13, 0.088),
        bg_track: Color::from_rgba(0.08, 0.15, 0.13, 0.095),
        divider: Color::from_rgba(0.08, 0.15, 0.13, 0.075),
        border_subtle: Color::from_rgba(0.08, 0.15, 0.13, 0.10),
        border_soft: Color::from_rgba(0.08, 0.15, 0.13, 0.18),
        shadow_card: Color::from_rgba(0.06, 0.12, 0.10, 0.08),
        shadow_heavy: Color::from_rgba(0.06, 0.12, 0.10, 0.22),
        text_primary: Color::from_rgb8(0x16, 0x20, 0x1D),
        text_secondary: Color::from_rgb8(0x44, 0x54, 0x4E),
        text_muted: Color::from_rgb8(0x56, 0x67, 0x61),
        text_on_cta: Color::from_rgb8(0xF6, 0xFC, 0xF9),
        sage_jade: Color::from_rgb8(0x12, 0x73, 0x4F),
        sage_jade_deep: Color::from_rgb8(0x0E, 0x5E, 0x40),
        mint_slate: Color::from_rgb8(0x2C, 0x62, 0x5E),
        soft_violet: Color::from_rgb8(0x52, 0x4E, 0xBA),
        warm_amber: Color::from_rgb8(0x94, 0x59, 0x06),
        muted_coral: Color::from_rgb8(0xC0, 0x36, 0x49),
        steel_blue: Color::from_rgb8(0x2B, 0x60, 0xB5),
        slate_teal: Color::from_rgb8(0x26, 0x6B, 0x6F),
        canvas_bg: Color::from_rgb8(0xED, 0xEB, 0xE4),
        canvas_container_bg: Color::from_rgba(0.955, 0.952, 0.938, 0.92),
        hub_bg: Color::from_rgba(0.978, 0.976, 0.965, 0.98),
    };

    pub fn ring_color(self, index: usize) -> Color {
        let palette = [
            self.sage_jade,
            self.steel_blue,
            self.soft_violet,
            self.warm_amber,
            self.mint_slate,
            self.muted_coral,
            self.slate_teal,
        ];
        palette[index % palette.len()]
    }

    pub fn category_color(self, cat: u8) -> Color {
        match cat {
            0 => self.sage_jade,
            1 => self.steel_blue,
            2 => self.warm_amber,
            3 => self.soft_violet,
            4 => self.mint_slate,
            5 => self.muted_coral,
            6 => self.slate_teal,
            7 => {
                if self.is_dark {
                    Color::from_rgb8(0x7B, 0x93, 0xAD)
                } else {
                    Color::from_rgb8(0x4E, 0x68, 0x82)
                }
            }
            _ => {
                if self.is_dark {
                    Color::from_rgb8(0x64, 0x74, 0x78)
                } else {
                    Color::from_rgb8(0x6E, 0x7D, 0x7B)
                }
            }
        }
    }
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn satin_vertical(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bottom),
    ))
}

fn glass_with_top_hairline(specular: Color, top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, specular)
            .add_stop(0.025, top)
            .add_stop(1.0, bottom),
    ))
}

pub fn studio_theme(mode: ThemeMode, system_light: bool) -> Theme {
    let p = mode.palette_with_system(system_light);
    Theme::custom(
        if p.is_dark {
            "MinClean Sage Studio Dark".to_string()
        } else {
            "MinClean Warm Porcelain Light".to_string()
        },
        iced::theme::Palette {
            background: p.bg_root,
            text: p.text_primary,
            primary: p.sage_jade,
            success: p.mint_slate,
            warning: p.warm_amber,
            danger: p.muted_coral,
        },
    )
}

// === SEQUOIA TACTILE SURFACE STYLES ===

pub fn root_bg_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let grad = Linear::new(Radians(2.42))
            .add_stop(0.0, p.bg_wash_tl)
            .add_stop(0.48, p.bg_root)
            .add_stop(1.0, p.bg_wash_br);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            text_color: Some(p.text_primary),
            ..Default::default()
        }
    }
}

pub fn rail_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_rail)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: border::Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn header_pill_bar_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_with_top_hairline(
            p.bg_card_sheen,
            p.bg_header_top,
            p.bg_header_bottom,
        )),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: border::Radius::from(13.0),
        },
        shadow: Shadow {
            color: p.shadow_card,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn card_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_with_top_hairline(
            p.bg_card_sheen,
            p.bg_card_top,
            p.bg_card,
        )),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: border::Radius::from(13.0),
        },
        shadow: Shadow {
            color: p.shadow_card,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn card_accent(p: Palette, accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let mix = if p.is_dark { 0.10 } else { 0.08 };
        let base = p.bg_card;
        container::Style {
            background: Some(Background::Color(Color {
                r: base.r * (1.0 - mix) + accent.r * mix,
                g: base.g * (1.0 - mix) + accent.g * mix,
                b: base.b * (1.0 - mix) + accent.b * mix,
                a: 0.94,
            })),
            border: Border {
                color: with_alpha(accent, if p.is_dark { 0.34 } else { 0.32 }),
                width: 1.0,
                radius: border::Radius::from(13.0),
            },
            shadow: Shadow::default(),
            ..Default::default()
        }
    }
}

pub fn floating_dock_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_with_top_hairline(
            p.bg_dock_sheen,
            p.bg_dock_top,
            p.bg_dock,
        )),
        border: Border {
            color: p.border_soft,
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow {
            color: p.shadow_heavy,
            offset: Vector::new(0.0, 10.0),
            blur_radius: 26.0,
        },
        ..Default::default()
    }
}

pub fn modal_backdrop_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_modal_backdrop)),
        ..Default::default()
    }
}

pub fn modal_card_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_with_top_hairline(
            p.bg_modal_sheen,
            p.bg_modal_top,
            p.bg_modal_bottom,
        )),
        border: Border {
            color: p.border_soft,
            width: 1.0,
            radius: border::Radius::from(16.0),
        },
        shadow: Shadow {
            color: p.shadow_heavy,
            offset: Vector::new(0.0, 16.0),
            blur_radius: 38.0,
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(p: Palette, accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(with_alpha(
            accent,
            if p.is_dark { 0.13 } else { 0.11 },
        ))),
        border: Border {
            color: with_alpha(accent, if p.is_dark { 0.30 } else { 0.28 }),
            width: 1.0,
            radius: border::Radius::from(999.0),
        },
        ..Default::default()
    }
}

pub fn nav_icon_btn(
    p: Palette,
    active: bool,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(accent, if p.is_dark { 0.15 } else { 0.13 })
            } else if hovered {
                p.bg_pill_hover
            } else {
                Color::TRANSPARENT
            })),
            text_color: if active { accent } else { p.text_secondary },
            border: Border {
                color: if active {
                    with_alpha(accent, 0.36)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(11.0),
            },
            shadow: Shadow::default(),
            ..Default::default()
        }
    }
}

pub fn drive_pill_btn(
    p: Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(p.sage_jade, if p.is_dark { 0.16 } else { 0.13 })
            } else if hovered {
                p.bg_pill_hover
            } else {
                p.bg_pill_idle
            })),
            text_color: if active {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: if active {
                    with_alpha(p.sage_jade, 0.48)
                } else if hovered {
                    p.border_soft
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_pill_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                p.bg_pill_hover
            } else {
                p.bg_pill_idle
            })),
            text_color: if hovered {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: if hovered {
                    p.border_soft
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            ..Default::default()
        }
    }
}

pub fn accent_soft_btn(
    p: Palette,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(with_alpha(
                accent,
                if hovered {
                    if p.is_dark {
                        0.22
                    } else {
                        0.18
                    }
                } else if p.is_dark {
                    0.13
                } else {
                    0.10
                },
            ))),
            text_color: accent,
            border: Border {
                color: with_alpha(accent, if hovered { 0.52 } else { 0.34 }),
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            ..Default::default()
        }
    }
}

/// Tactile macOS Sequoia Forest Jade Satin Primary CTA (WCAG 2.1 AA >= 4.5:1 in both themes).
pub fn primary_cta_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (active_top, active_bot) = if p.is_dark {
            (
                Color::from_rgb8(0x16, 0x80, 0x5A),
                Color::from_rgb8(0x11, 0x6A, 0x4A),
            )
        } else {
            (p.sage_jade, p.sage_jade_deep)
        };
        let (top, bottom) = match status {
            button::Status::Hovered => (
                if p.is_dark {
                    Color::from_rgb8(0x1A, 0x8D, 0x64)
                } else {
                    Color::from_rgb8(0x15, 0x81, 0x59)
                },
                if p.is_dark {
                    Color::from_rgb8(0x14, 0x75, 0x52)
                } else {
                    Color::from_rgb8(0x10, 0x6A, 0x49)
                },
            ),
            button::Status::Pressed => (
                Color::from_rgb8(0x12, 0x6E, 0x4D),
                Color::from_rgb8(0x0D, 0x59, 0x3D),
            ),
            button::Status::Disabled => {
                (with_alpha(active_top, 0.40), with_alpha(active_bot, 0.40))
            }
            button::Status::Active => (active_top, active_bot),
        };
        button::Style {
            background: Some(satin_vertical(top, bottom)),
            text_color: p.text_on_cta,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.20),
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            shadow: Shadow {
                color: p.shadow_card,
                offset: Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            },
            ..Default::default()
        }
    }
}

pub fn danger_cta_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (top, bottom) = match status {
            button::Status::Hovered => (
                Color::from_rgb8(0xD4, 0x42, 0x56),
                Color::from_rgb8(0xBD, 0x32, 0x45),
            ),
            button::Status::Pressed => (
                Color::from_rgb8(0xB4, 0x2E, 0x40),
                Color::from_rgb8(0x9E, 0x24, 0x35),
            ),
            _ => (
                if p.is_dark {
                    Color::from_rgb8(0xC9, 0x3B, 0x4E)
                } else {
                    Color::from_rgb8(0xC2, 0x35, 0x48)
                },
                if p.is_dark {
                    Color::from_rgb8(0xB0, 0x2E, 0x40)
                } else {
                    Color::from_rgb8(0xA8, 0x29, 0x3B)
                },
            ),
        };
        button::Style {
            background: Some(satin_vertical(top, bottom)),
            text_color: Color::WHITE,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn win_control_btn(
    p: Palette,
    is_close: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                if is_close {
                    Color::from_rgb8(0xDC, 0x26, 0x26)
                } else {
                    p.bg_pill_hover
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: if hovered && is_close {
                Color::WHITE
            } else if hovered {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                radius: border::Radius::from(8.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn row_hover_btn(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(p.sage_jade, if p.is_dark { 0.13 } else { 0.11 })
            } else if hovered {
                p.bg_pill_hover
            } else {
                Color::TRANSPARENT
            })),
            text_color: p.text_primary,
            border: Border {
                color: if active {
                    with_alpha(p.sage_jade, 0.34)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(p.bg_input),
            border: Border {
                color: if focused {
                    with_alpha(p.sage_jade, 0.58)
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: with_alpha(p.sage_jade, 0.28),
        }
    }
}

pub fn tooltip_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_tooltip)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_soft,
            width: 1.0,
            radius: border::Radius::from(8.0),
        },
        shadow: Shadow {
            color: p.shadow_card,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

pub fn scrollable_style(p: Palette) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut base = scrollable::default(theme, status);
        let scroller_col = if p.is_dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
        } else {
            Color::from_rgba(0.08, 0.15, 0.13, 0.22)
        };
        base.vertical_rail.background = Some(Background::Color(Color::TRANSPARENT));
        base.vertical_rail.scroller.background = Background::Color(scroller_col);
        base.vertical_rail.scroller.border = Border {
            radius: border::Radius::from(999.0),
            ..Default::default()
        };
        base.horizontal_rail.background = Some(Background::Color(Color::TRANSPARENT));
        base.horizontal_rail.scroller.background = Background::Color(scroller_col);
        base.horizontal_rail.scroller.border = Border {
            radius: border::Radius::from(999.0),
            ..Default::default()
        };
        base
    }
}

pub fn toast_btn_style(
    p: Palette,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: Some(Background::Color(p.bg_toast)),
        border: Border {
            color: with_alpha(accent, 0.52),
            width: 1.0,
            radius: border::Radius::from(12.0),
        },
        shadow: Shadow {
            color: p.shadow_card,
            offset: Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

/// Computes relative luminance per WCAG 2.1 for an sRGB color.
pub fn relative_luminance(c: Color) -> f32 {
    fn chan(v: f32) -> f32 {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * chan(c.r) + 0.7152 * chan(c.g) + 0.0722 * chan(c.b)
}

/// Computes WCAG 2.1 contrast ratio (`1.0 ..= 21.0`) between two opaque sRGB colors.
#[cfg(test)]
fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn composite_over(fg: Color, bg: Color) -> Color {
        let a = fg.a;
        Color::from_rgb(
            fg.r * a + bg.r * (1.0 - a),
            fg.g * a + bg.g * (1.0 - a),
            fg.b * a + bg.b * (1.0 - a),
        )
    }

    #[test]
    fn dark_and_light_palettes_meet_wcag_aa_contrast() {
        // Dark Mode checks
        let d = Palette::DARK;
        let d_card = composite_over(d.bg_card, d.bg_root);
        assert!(contrast_ratio(d.text_primary, d.bg_root) >= 12.0);
        assert!(contrast_ratio(d.text_secondary, d_card) >= 6.0);
        assert!(
            contrast_ratio(d.text_muted, d_card) >= 4.5,
            "dark text_muted on card = {:.2}",
            contrast_ratio(d.text_muted, d_card)
        );
        assert!(
            contrast_ratio(d.text_on_cta, Color::from_rgb8(0x16, 0x80, 0x5A)) >= 4.5,
            "dark CTA top = {:.2}",
            contrast_ratio(d.text_on_cta, Color::from_rgb8(0x16, 0x80, 0x5A))
        );
        assert!(
            contrast_ratio(Color::WHITE, Color::from_rgb8(0xC9, 0x3B, 0x4E)) >= 4.5,
            "dark danger top = {:.2}",
            contrast_ratio(Color::WHITE, Color::from_rgb8(0xC9, 0x3B, 0x4E))
        );

        // Light Mode checks
        let l = Palette::LIGHT;
        let l_card = composite_over(l.bg_card, l.bg_root);
        assert!(contrast_ratio(l.text_primary, l.bg_root) >= 12.0);
        assert!(contrast_ratio(l.text_secondary, l_card) >= 7.0);
        assert!(
            contrast_ratio(l.text_muted, l.bg_root) >= 4.5,
            "light text_muted on root = {:.2}",
            contrast_ratio(l.text_muted, l.bg_root)
        );
        assert!(
            contrast_ratio(l.warm_amber, l_card) >= 4.5,
            "light warm_amber on card = {:.2}",
            contrast_ratio(l.warm_amber, l_card)
        );
        assert!(
            contrast_ratio(l.sage_jade, l_card) >= 4.5,
            "light sage_jade on card = {:.2}",
            contrast_ratio(l.sage_jade, l_card)
        );
        assert!(
            contrast_ratio(l.text_on_cta, l.sage_jade) >= 4.5,
            "light CTA top = {:.2}",
            contrast_ratio(l.text_on_cta, l.sage_jade)
        );
        assert!(
            contrast_ratio(Color::WHITE, Color::from_rgb8(0xC2, 0x35, 0x48)) >= 4.5,
            "light danger top = {:.2}",
            contrast_ratio(Color::WHITE, Color::from_rgb8(0xC2, 0x35, 0x48))
        );
    }
}
