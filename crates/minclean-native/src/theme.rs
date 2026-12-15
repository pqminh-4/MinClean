use iced::border;
use iced::gradient::{self, Linear};
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Font, Gradient, Radians, Shadow, Theme, Vector};

// === STUDIO AURORA FONTS ===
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

// === STUDIO AURORA COLOR PALETTE ===
pub const BG_MIDNIGHT: Color = Color::from_rgb(0.027, 0.035, 0.071); // #070912
pub const BG_RAIL: Color = Color::from_rgb(0.043, 0.055, 0.094); // #0B0E18
pub const BG_HEADER: Color = Color::from_rgb(0.055, 0.071, 0.118); // #0E121E
pub const BG_CARD: Color = Color::from_rgb(0.067, 0.086, 0.137); // #111623
pub const BG_CARD_HOVER: Color = Color::from_rgb(0.090, 0.114, 0.180); // #171D2E
pub const BG_DOCK: Color = Color::from_rgba(0.075, 0.098, 0.157, 0.94);

pub const BORDER_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.075);
pub const BORDER_SOFT: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.13);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.953, 0.961, 0.980); // #F3F5FA
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.620, 0.663, 0.749); // #9EA9BF
pub const TEXT_MUTED: Color = Color::from_rgb(0.396, 0.439, 0.533); // #657088

pub const AURORA_CYAN: Color = Color::from_rgb(0.180, 0.788, 0.980); // #2EC9FA
pub const AURORA_EMERALD: Color = Color::from_rgb(0.114, 0.855, 0.624); // #1DDA9F
pub const AURORA_VIOLET: Color = Color::from_rgb(0.545, 0.439, 0.980); // #8B70FA
pub const AURORA_AMBER: Color = Color::from_rgb(0.984, 0.690, 0.231); // #FBB03B
pub const AURORA_CORAL: Color = Color::from_rgb(0.965, 0.345, 0.467); // #F65877
pub const AURORA_BLUE: Color = Color::from_rgb(0.255, 0.545, 0.988); // #418BFC
pub const AURORA_TEAL: Color = Color::from_rgb(0.129, 0.780, 0.753); // #21C7C0

/// Harmonious jewel tones matching Studio Aurora mockup for file categories & top-level sunburst arcs.
pub fn aurora_ring_color(index: usize) -> Color {
    const PALETTE: [Color; 7] = [
        AURORA_CYAN,
        AURORA_EMERALD,
        AURORA_VIOLET,
        AURORA_CORAL,
        AURORA_AMBER,
        AURORA_BLUE,
        AURORA_TEAL,
    ];
    PALETTE[index % PALETTE.len()]
}

pub fn category_color(cat: u8) -> Color {
    match cat {
        0 => AURORA_CYAN,    // Folder
        1 => AURORA_BLUE,    // Code & Dev
        2 => AURORA_AMBER,   // Build / Cache Dev
        3 => AURORA_VIOLET,  // Video & Media
        4 => AURORA_EMERALD, // Images & Design
        5 => AURORA_CORAL,   // Archives & ISOs
        6 => AURORA_CYAN,    // Apps & Binaries
        7 => AURORA_TEAL,    // Docs & Data
        _ => Color::from_rgb(0.45, 0.51, 0.62),
    }
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

pub fn aurora_theme() -> Theme {
    Theme::custom(
        "Studio Aurora".to_string(),
        iced::theme::Palette {
            background: BG_MIDNIGHT,
            text: TEXT_PRIMARY,
            primary: AURORA_CYAN,
            success: AURORA_EMERALD,
            warning: AURORA_AMBER,
            danger: AURORA_CORAL,
        },
    )
}

// === REUSABLE STUDIO AURORA WIDGET STYLES ===

pub fn root_bg_style(_: &Theme) -> container::Style {
    let grad = Linear::new(Radians(2.45))
        .add_stop(0.0, Color::from_rgb(0.031, 0.047, 0.094))
        .add_stop(0.48, BG_MIDNIGHT)
        .add_stop(1.0, Color::from_rgb(0.022, 0.027, 0.055));
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(grad))),
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn rail_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_RAIL)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: border::Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn header_pill_bar_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_HEADER)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.38),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn aurora_card_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.30),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn aurora_card_accent(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color {
            r: BG_CARD.r * 0.88 + accent.r * 0.12,
            g: BG_CARD.g * 0.88 + accent.g * 0.12,
            b: BG_CARD.b * 0.88 + accent.b * 0.12,
            a: 1.0,
        })),
        border: Border {
            color: with_alpha(accent, 0.38),
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow {
            color: with_alpha(accent, 0.12),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn floating_dock_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_DOCK)),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.11),
            width: 1.0,
            radius: border::Radius::from(16.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        ..Default::default()
    }
}

pub fn modal_backdrop_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.015, 0.02, 0.04, 0.78))),
        ..Default::default()
    }
}

pub fn modal_card_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb(0.075, 0.094, 0.149))),
        border: Border {
            color: BORDER_SOFT,
            width: 1.0,
            radius: border::Radius::from(18.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.72),
            offset: Vector::new(0.0, 18.0),
            blur_radius: 44.0,
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(with_alpha(accent, 0.12))),
        border: Border {
            color: with_alpha(accent, 0.36),
            width: 1.0,
            radius: border::Radius::from(999.0),
        },
        ..Default::default()
    }
}

pub fn nav_icon_btn(active: bool, accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(accent, 0.15)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.06)
            } else {
                Color::TRANSPARENT
            })),
            text_color: if active { accent } else { TEXT_SECONDARY },
            border: Border {
                color: if active {
                    with_alpha(accent, 0.40)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(12.0),
            },
            shadow: if active {
                Shadow {
                    color: with_alpha(accent, 0.22),
                    offset: Vector::new(0.0, 0.0),
                    blur_radius: 14.0,
                }
            } else {
                Shadow::default()
            },
            ..Default::default()
        }
    }
}

pub fn drive_pill_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(AURORA_CYAN, 0.15)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.07)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.03)
            })),
            text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            border: Border {
                color: if active {
                    with_alpha(AURORA_CYAN, 0.55)
                } else if hovered {
                    BORDER_SOFT
                } else {
                    BORDER_SUBTLE
                },
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_pill_btn(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered {
            Color::from_rgba(1.0, 1.0, 1.0, 0.085)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.035)
        })),
        text_color: if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
        border: Border {
            color: if hovered { BORDER_SOFT } else { BORDER_SUBTLE },
            width: 1.0,
            radius: border::Radius::from(10.0),
        },
        ..Default::default()
    }
}

pub fn accent_soft_btn(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(with_alpha(
                accent,
                if hovered { 0.24 } else { 0.14 },
            ))),
            text_color: accent,
            border: Border {
                color: with_alpha(accent, if hovered { 0.60 } else { 0.36 }),
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn aurora_cta_btn(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered);
    let pressed = matches!(status, button::Status::Pressed);
    let grad = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
        .add_stop(
            0.0,
            if hovered {
                Color::from_rgb(0.28, 0.84, 1.0)
            } else {
                AURORA_CYAN
            },
        )
        .add_stop(
            1.0,
            if pressed {
                Color::from_rgb(0.08, 0.72, 0.54)
            } else {
                AURORA_EMERALD
            },
        );
    button::Style {
        background: Some(Background::Gradient(Gradient::Linear(grad))),
        text_color: Color::from_rgb(0.02, 0.05, 0.08),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
            width: 1.0,
            radius: border::Radius::from(11.0),
        },
        shadow: Shadow {
            color: with_alpha(AURORA_CYAN, if hovered { 0.42 } else { 0.26 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn danger_cta_btn(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered);
    button::Style {
        background: Some(Background::Color(if hovered {
            Color::from_rgb(1.0, 0.42, 0.53)
        } else {
            AURORA_CORAL
        })),
        text_color: Color::WHITE,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            width: 1.0,
            radius: border::Radius::from(10.0),
        },
        ..Default::default()
    }
}

pub fn win_control_btn(is_close: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                if is_close {
                    Color::from_rgba(0.95, 0.25, 0.35, 0.88)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
            border: Border {
                radius: border::Radius::from(8.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn row_hover_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(AURORA_CYAN, 0.10)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.045)
            } else {
                Color::TRANSPARENT
            })),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if active {
                    with_alpha(AURORA_CYAN, 0.28)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn aurora_input_style(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04)),
        border: Border {
            color: if focused {
                with_alpha(AURORA_CYAN, 0.55)
            } else {
                BORDER_SUBTLE
            },
            width: 1.0,
            radius: border::Radius::from(10.0),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: with_alpha(AURORA_CYAN, 0.30),
    }
}

pub fn tooltip_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.055, 0.075, 0.125, 0.96))),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SOFT,
            width: 1.0,
            radius: border::Radius::from(8.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

pub fn aurora_scrollable_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut base = scrollable::default(theme, status);
    base.vertical_rail.background = Some(Background::Color(Color::TRANSPARENT));
    base.vertical_rail.scroller.background =
        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.15));
    base.vertical_rail.scroller.border = Border {
        radius: border::Radius::from(999.0),
        ..Default::default()
    };
    base.horizontal_rail.background = Some(Background::Color(Color::TRANSPARENT));
    base.horizontal_rail.scroller.background =
        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.15));
    base.horizontal_rail.scroller.border = Border {
        radius: border::Radius::from(999.0),
        ..Default::default()
    };
    base
}
