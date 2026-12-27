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

// === MINCLEAN — CALM DISK TELEMETRY STUDIO (SEQUOIA TACTILE CRAFT) ===
// Slate Charcoal (#111514) paired with Sage Jade (#22A374 / #19875F) + Mint Slate (#4F7B78)
pub const BG_MIDNIGHT: Color = Color::from_rgb8(0x11, 0x15, 0x14);
pub const BG_RAIL: Color = Color::from_rgb8(0x14, 0x19, 0x18);
pub const BG_HEADER: Color = Color::from_rgba(0.098, 0.124, 0.119, 0.90);
pub const BG_CARD: Color = Color::from_rgba(0.106, 0.132, 0.128, 0.88);
pub const BG_CARD_HOVER: Color = Color::from_rgba(0.136, 0.166, 0.160, 0.94);
pub const BG_DOCK: Color = Color::from_rgba(0.098, 0.124, 0.120, 0.95);

pub const BORDER_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.08);
pub const BORDER_SOFT: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.145);

pub const TEXT_PRIMARY: Color = Color::from_rgb8(0xF1, 0xF5, 0xF3);
pub const TEXT_SECONDARY: Color = Color::from_rgb8(0x9E, 0xAB, 0xA5);
pub const TEXT_MUTED: Color = Color::from_rgb8(0x6E, 0x7C, 0x77);
pub const TEXT_ON_CTA: Color = Color::from_rgb8(0xF4, 0xFA, 0xF7);

// Curated Sequoia Semantic Muted Palette (Sage Jade + Mint Slate Editorial Pairing)
pub const SAGE_JADE: Color = Color::from_rgb8(0x22, 0xA3, 0x74); // #22A374 Primary Sage Jade
pub const SAGE_JADE_DEEP: Color = Color::from_rgb8(0x19, 0x87, 0x5F); // #19875F Forest Jade Satin
pub const MINT_SLATE: Color = Color::from_rgb8(0x5B, 0x9B, 0x96); // Luminous Mint Slate (#4F7B78 family)
pub const SOFT_VIOLET: Color = Color::from_rgb8(0x8E, 0x8A, 0xF0); // Soft Periwinkle
pub const WARM_AMBER: Color = Color::from_rgb8(0xE2, 0xA4, 0x48); // Warm Ochre
pub const MUTED_CORAL: Color = Color::from_rgb8(0xE5, 0x6B, 0x7A); // Muted Rose
pub const STEEL_BLUE: Color = Color::from_rgb8(0x66, 0x9D, 0xF2); // Steel Sapphire
pub const SLATE_TEAL: Color = Color::from_rgb8(0x4F, 0x7B, 0x78); // #4F7B78 Deep Mint Slate

/// Refined DaisyDisk-inspired muted jewel tones for Sunburst wedges & breakdown bars.
pub fn aurora_ring_color(index: usize) -> Color {
    const PALETTE: [Color; 7] = [
        SAGE_JADE,
        STEEL_BLUE,
        SOFT_VIOLET,
        WARM_AMBER,
        MINT_SLATE,
        MUTED_CORAL,
        SLATE_TEAL,
    ];
    PALETTE[index % PALETTE.len()]
}

pub fn category_color(cat: u8) -> Color {
    match cat {
        0 => SAGE_JADE,   // Folder
        1 => STEEL_BLUE,  // Code & Dev
        2 => WARM_AMBER,  // Build / Cache Dev
        3 => SOFT_VIOLET, // Video & Media
        4 => MINT_SLATE,  // Images & Design
        5 => MUTED_CORAL, // Archives & ISOs
        6 => SLATE_TEAL,  // Apps & Binaries
        7 => Color::from_rgb8(0x7B, 0x93, 0xAD), // Docs & Data
        _ => Color::from_rgb8(0x64, 0x74, 0x78),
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

/// Frosted glass fill with a crisp 1px top specular hairline shimmer.
fn glass_with_top_hairline(specular: Color, top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, specular)
            .add_stop(0.025, top)
            .add_stop(1.0, bottom),
    ))
}

pub fn aurora_theme() -> Theme {
    Theme::custom(
        "MinClean Sage Studio".to_string(),
        iced::theme::Palette {
            background: BG_MIDNIGHT,
            text: TEXT_PRIMARY,
            primary: SAGE_JADE,
            success: MINT_SLATE,
            warning: WARM_AMBER,
            danger: MUTED_CORAL,
        },
    )
}

// === MACOS SEQUOIA / ARC SURFACE STYLES ===

/// Calm 2-tone diagonal ambient wash: Deep Sage Jade (top-left) -> Mint Slate (bottom-right) on #111514.
pub fn root_bg_style(_: &Theme) -> container::Style {
    let grad = Linear::new(Radians(2.42))
        .add_stop(0.0, Color::from_rgb8(0x14, 0x1E, 0x1B))
        .add_stop(0.48, BG_MIDNIGHT)
        .add_stop(1.0, Color::from_rgb8(0x13, 0x1B, 0x1B));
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
        background: Some(glass_with_top_hairline(
            Color::from_rgba(0.185, 0.228, 0.218, 0.94),
            Color::from_rgba(0.114, 0.145, 0.138, 0.90),
            BG_HEADER,
        )),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.095),
            width: 1.0,
            radius: border::Radius::from(13.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.28),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn aurora_card_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_with_top_hairline(
            Color::from_rgba(0.185, 0.226, 0.218, 0.92),
            Color::from_rgba(0.118, 0.148, 0.142, 0.90),
            BG_CARD,
        )),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: border::Radius::from(13.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.24),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn aurora_card_accent(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color {
            r: 0.102 * 0.90 + accent.r * 0.10,
            g: 0.128 * 0.90 + accent.g * 0.10,
            b: 0.124 * 0.90 + accent.b * 0.10,
            a: 0.92,
        })),
        border: Border {
            color: with_alpha(accent, 0.34),
            width: 1.0,
            radius: border::Radius::from(13.0),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn floating_dock_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_with_top_hairline(
            Color::from_rgba(0.175, 0.215, 0.208, 0.96),
            Color::from_rgba(0.112, 0.142, 0.136, 0.95),
            BG_DOCK,
        )),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.48),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 26.0,
        },
        ..Default::default()
    }
}

pub fn modal_backdrop_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.02, 0.025, 0.024, 0.72))),
        ..Default::default()
    }
}

pub fn modal_card_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_with_top_hairline(
            Color::from_rgb8(0x28, 0x31, 0x2F),
            Color::from_rgb8(0x1C, 0x22, 0x20),
            Color::from_rgb8(0x16, 0x1B, 0x1A),
        )),
        border: Border {
            color: BORDER_SOFT,
            width: 1.0,
            radius: border::Radius::from(16.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            offset: Vector::new(0.0, 16.0),
            blur_radius: 38.0,
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(with_alpha(accent, 0.12))),
        border: Border {
            color: with_alpha(accent, 0.30),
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

pub fn drive_pill_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                with_alpha(SAGE_JADE, 0.16)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.075)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.035)
            })),
            text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            border: Border {
                color: if active {
                    with_alpha(SAGE_JADE, 0.48)
                } else if hovered {
                    BORDER_SOFT
                } else {
                    BORDER_SUBTLE
                },
                width: 1.0,
                radius: border::Radius::from(9.0),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_pill_btn(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.04)
        })),
        text_color: if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
        border: Border {
            color: if hovered { BORDER_SOFT } else { BORDER_SUBTLE },
            width: 1.0,
            radius: border::Radius::from(9.0),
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
                if hovered { 0.22 } else { 0.13 },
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

/// Tactile macOS Sequoia Forest Jade Satin Primary CTA (#22A374 -> #19875F, zero neon glow).
pub fn aurora_cta_btn(_: &Theme, status: button::Status) -> button::Style {
    let (top, bottom) = match status {
        button::Status::Hovered => (
            Color::from_rgb8(0x29, 0xB4, 0x82),
            Color::from_rgb8(0x1E, 0x97, 0x6B),
        ),
        button::Status::Pressed => (
            Color::from_rgb8(0x1C, 0x8E, 0x64),
            Color::from_rgb8(0x14, 0x72, 0x50),
        ),
        button::Status::Disabled => (
            Color::from_rgba(0.13, 0.50, 0.36, 0.40),
            Color::from_rgba(0.13, 0.50, 0.36, 0.40),
        ),
        button::Status::Active => (SAGE_JADE, SAGE_JADE_DEEP),
    };
    button::Style {
        background: Some(satin_vertical(top, bottom)),
        text_color: TEXT_ON_CTA,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.20),
            width: 1.0,
            radius: border::Radius::from(10.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.28),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 6.0,
        },
        ..Default::default()
    }
}

pub fn danger_cta_btn(_: &Theme, status: button::Status) -> button::Style {
    let (top, bottom) = match status {
        button::Status::Hovered => (
            Color::from_rgb8(0xEB, 0x5C, 0x6E),
            Color::from_rgb8(0xD4, 0x45, 0x58),
        ),
        button::Status::Pressed => (
            Color::from_rgb8(0xC2, 0x39, 0x4B),
            Color::from_rgb8(0xAE, 0x30, 0x41),
        ),
        _ => (
            Color::from_rgb8(0xDC, 0x4E, 0x60),
            Color::from_rgb8(0xC4, 0x3C, 0x4E),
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

pub fn win_control_btn(is_close: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                if is_close {
                    Color::from_rgb8(0xDC, 0x26, 0x26)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.085)
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: if hovered && is_close {
                Color::WHITE
            } else if hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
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
                with_alpha(SAGE_JADE, 0.13)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.05)
            } else {
                Color::TRANSPARENT
            })),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if active {
                    with_alpha(SAGE_JADE, 0.34)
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

pub fn aurora_input_style(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.045)),
        border: Border {
            color: if focused {
                with_alpha(SAGE_JADE, 0.58)
            } else {
                BORDER_SUBTLE
            },
            width: 1.0,
            radius: border::Radius::from(9.0),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: with_alpha(SAGE_JADE, 0.28),
    }
}

pub fn tooltip_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.09, 0.115, 0.11, 0.96))),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SOFT,
            width: 1.0,
            radius: border::Radius::from(8.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.48),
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
        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16));
    base.vertical_rail.scroller.border = Border {
        radius: border::Radius::from(999.0),
        ..Default::default()
    };
    base.horizontal_rail.background = Some(Background::Color(Color::TRANSPARENT));
    base.horizontal_rail.scroller.background =
        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16));
    base.horizontal_rail.scroller.border = Border {
        radius: border::Radius::from(999.0),
        ..Default::default()
    };
    base
}
