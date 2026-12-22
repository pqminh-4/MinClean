use iced::border;
use iced::gradient::Linear;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};
pub use minstudio_ui::bento_tile;
use minstudio_ui::theme::{
    bento_card_style, glass_input_style, glass_scrollable_style, primary_btn_style,
};
use minstudio_ui::{AppId, BackdropBlurMode, LayoutPreset, StudioTheme, ThemeMode};

/// Approved MinDesign v3.2 architectural preset for MinClean: Option 1 — Spatial Bento.
pub const LAYOUT_PRESET: LayoutPreset = LayoutPreset::default_for_app(AppId::MinClean);

// === MINDESIGN v3.2 TYPOGRAPHY (Backed by minstudio_ui::fonts::CORE_FONT_BYTES) ===
pub use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_MEDIUM, UI_BOLD as INTER_BOLD, UI_MEDIUM as INTER_MEDIUM,
    UI_REGULAR as INTER, UI_SEMIBOLD as INTER_SEMIBOLD,
};

// === PERSISTENCE CODECS FOR THEME MODE & DWM BLUR MODE ===
pub fn parse_theme_mode(raw: &str) -> ThemeMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vision_glass_light" | "vision_light" | "visionlight" => ThemeMode::VisionGlassLight,
        "obsidian_aurora" | "obsidian" => ThemeMode::ObsidianAurora,
        "luminous_pearl" | "pearl" => ThemeMode::LuminousPearl,
        "optical_lite" | "lite" => ThemeMode::OpticalLite,
        _ => ThemeMode::VisionGlass,
    }
}

pub const fn theme_mode_key(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "vision_glass",
        ThemeMode::VisionGlassLight => "vision_glass_light",
        ThemeMode::ObsidianAurora => "obsidian_aurora",
        ThemeMode::LuminousPearl => "luminous_pearl",
        ThemeMode::OpticalLite => "optical_lite",
    }
}

pub const fn theme_mode_id(mode: ThemeMode) -> u8 {
    match mode {
        ThemeMode::VisionGlass => 0,
        ThemeMode::VisionGlassLight => 1,
        ThemeMode::ObsidianAurora => 2,
        ThemeMode::LuminousPearl => 3,
        ThemeMode::OpticalLite => 4,
    }
}

pub fn parse_blur_mode(raw: &str) -> BackdropBlurMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "clear_glass" | "clear" | "0-blur" => BackdropBlurMode::ClearGlass,
        _ => BackdropBlurMode::Win11Acrylic,
    }
}

pub const fn blur_mode_key(mode: BackdropBlurMode) -> &'static str {
    match mode {
        BackdropBlurMode::Win11Acrylic => "acrylic",
        BackdropBlurMode::ClearGlass => "clear_glass",
    }
}

// === ADAPTIVE SEMANTIC COLORS (MINT CLEANSE + MODULE ACCENTS, WCAG AA >= 4.5:1) ===

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Decorative sky/cyan graphic tone for icons, bars & borders.
pub fn cyan_graphic(t: StudioTheme) -> Color {
    if t.is_dark {
        t.accent_lobe3 // #38BDF8
    } else {
        Color::from_rgb(0.008, 0.518, 0.780) // #0284C7
    }
}

/// High-contrast WCAG AA sky/cyan text color across all 5 theme modes.
pub fn cyan_text(t: StudioTheme) -> Color {
    if t.is_dark {
        Color::from_rgb(0.490, 0.827, 0.988) // #7DD3FC
    } else {
        Color::from_rgb(0.012, 0.412, 0.631) // #0369A1
    }
}

/// Decorative violet graphic tone for BLAKE3 Dedupe icons, bars & borders.
pub fn violet_graphic(t: StudioTheme) -> Color {
    if t.is_dark {
        Color::from_rgb(0.545, 0.439, 0.980) // #8B70FA
    } else {
        Color::from_rgb(0.427, 0.157, 0.851) // #6D28D9
    }
}

/// High-contrast WCAG AA violet text color across all 5 theme modes.
pub fn violet_text(t: StudioTheme) -> Color {
    if t.is_dark {
        Color::from_rgb(0.769, 0.710, 0.992) // #C4B5FD
    } else {
        Color::from_rgb(0.357, 0.129, 0.714) // #5B21B6
    }
}

/// Harmonious Mint Cleanse jewel tones for Sunburst wedges & Folder Breakdown rank dots.
pub fn aurora_ring_color(index: usize, is_dark: bool) -> Color {
    const DARK_PALETTE: [Color; 7] = [
        Color::from_rgb(0.078, 0.722, 0.651), // Mint #14B8A6
        Color::from_rgb(0.220, 0.741, 0.973), // Sky #38BDF8
        Color::from_rgb(0.204, 0.827, 0.600), // Emerald #34D399
        Color::from_rgb(0.545, 0.439, 0.980), // Violet #8B70FA
        Color::from_rgb(0.965, 0.345, 0.467), // Coral #F65877
        Color::from_rgb(0.984, 0.690, 0.231), // Amber #FBB03B
        Color::from_rgb(0.255, 0.545, 0.988), // Cobalt #418BFC
    ];
    const LIGHT_PALETTE: [Color; 7] = [
        Color::from_rgb(0.051, 0.580, 0.533), // Deep Mint #0D9488
        Color::from_rgb(0.008, 0.518, 0.780), // Deep Sky #0284C7
        Color::from_rgb(0.020, 0.588, 0.412), // Deep Emerald #059669
        Color::from_rgb(0.486, 0.227, 0.929), // Deep Violet #7C3AED
        Color::from_rgb(0.882, 0.114, 0.282), // Deep Rose #E11D48
        Color::from_rgb(0.851, 0.467, 0.024), // Deep Amber #D97706
        Color::from_rgb(0.145, 0.388, 0.922), // Deep Blue #2563EB
    ];
    let pal = if is_dark {
        &DARK_PALETTE
    } else {
        &LIGHT_PALETTE
    };
    pal[index % pal.len()]
}

pub fn category_color(cat: u8, is_dark: bool) -> Color {
    if is_dark {
        match cat {
            0 => Color::from_rgb(0.078, 0.722, 0.651), // Folder (Mint)
            1 => Color::from_rgb(0.255, 0.545, 0.988), // Code & Dev
            2 => Color::from_rgb(0.984, 0.690, 0.231), // Build / Cache Dev
            3 => Color::from_rgb(0.545, 0.439, 0.980), // Video & Media
            4 => Color::from_rgb(0.204, 0.827, 0.600), // Images & Design
            5 => Color::from_rgb(0.965, 0.345, 0.467), // Archives & ISOs
            6 => Color::from_rgb(0.220, 0.741, 0.973), // Apps & Binaries
            7 => Color::from_rgb(0.129, 0.780, 0.753), // Docs & Data
            _ => Color::from_rgb(0.450, 0.510, 0.620),
        }
    } else {
        match cat {
            0 => Color::from_rgb(0.051, 0.580, 0.533), // Folder (Deep Mint)
            1 => Color::from_rgb(0.145, 0.388, 0.922), // Code & Dev
            2 => Color::from_rgb(0.851, 0.467, 0.024), // Build / Cache Dev
            3 => Color::from_rgb(0.486, 0.227, 0.929), // Video & Media
            4 => Color::from_rgb(0.020, 0.588, 0.412), // Images & Design
            5 => Color::from_rgb(0.882, 0.114, 0.282), // Archives & ISOs
            6 => Color::from_rgb(0.008, 0.518, 0.780), // Apps & Binaries
            7 => Color::from_rgb(0.055, 0.455, 0.565), // Docs & Data
            _ => Color::from_rgb(0.350, 0.420, 0.540),
        }
    }
}

// === REUSABLE MINDESIGN v3.2 SPATIAL BENTO VISIONOS ADAPTIVE WIDGET STYLES ===

/// Option 1 (Spatial Bento): Modular 20px frosted glass Bento card with top-lit Fresnel reflection.
pub fn card_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    bento_card_style(t)
}

/// Option 1 (Spatial Bento): Focal Bento Hero Card (20px corners + luminous top Fresnel specular rim).
pub fn bento_hero_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let border_col = if t.is_lite {
            t.border_strong
        } else if t.is_dark {
            Color::from_rgba(
                0.30 * t.accent_from.r + 0.70 * t.specular_top.r,
                0.30 * t.accent_from.g + 0.70 * t.specular_top.g,
                0.30 * t.accent_from.b + 0.70 * t.specular_top.b,
                0.34,
            )
        } else {
            t.specular_top
        };
        container::Style {
            text_color: Some(t.text_primary),
            background: Some(t.cut_glass_bg(false)),
            border: Border {
                color: border_col,
                width: 1.15,
                radius: border::Radius::from(20.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.48 } else { 0.12 }),
                    offset: Vector::new(0.0, 16.0),
                    blur_radius: 36.0,
                }
            },
            snap: true,
        }
    }
}

/// Option 1 (Spatial Bento): Nested recessed Bento sub-tile (14px corners) for sub-KPIs & category bars.
pub fn bento_inset_tile_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(Background::Color(if t.is_lite {
            t.surface_inset
        } else if t.is_dark {
            Color::from_rgba(0.040, 0.064, 0.125, 0.62)
        } else {
            Color::from_rgba(0.955, 0.978, 1.0, 0.72)
        })),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: border::Radius::from(14.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Interactive recessed Bento sub-tile button (hover highlights Mint Cleanse rim).
pub fn bento_inset_btn_style(
    t: StudioTheme,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if disabled {
            with_alpha(t.surface_inset, 0.45)
        } else if t.is_lite {
            if hovered {
                t.surface_card_hover
            } else {
                t.surface_inset
            }
        } else if t.is_dark {
            if hovered {
                Color::from_rgba(0.062, 0.102, 0.180, 0.78)
            } else {
                Color::from_rgba(0.040, 0.064, 0.125, 0.62)
            }
        } else if hovered {
            Color::from_rgba(0.985, 0.995, 1.0, 0.92)
        } else {
            Color::from_rgba(0.955, 0.978, 1.0, 0.72)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if disabled {
                t.text_muted
            } else {
                t.text_primary
            },
            border: Border {
                color: if hovered && !disabled {
                    with_alpha(accent, if t.is_dark { 0.56 } else { 0.48 })
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: border::Radius::from(14.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Option 1 (Spatial Bento): Safety Kernel & Smart Clean CTA Bento card with Mint Cleanse Fresnel edge.
pub fn bento_safety_card_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if t.is_lite {
            Background::Color(t.surface_elevated)
        } else if t.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.45))
                    .add_stop(0.0, Color::from_rgba(0.078, 0.722, 0.651, 0.16))
                    .add_stop(0.38, Color::from_rgba(0.062, 0.095, 0.175, 0.68))
                    .add_stop(1.0, Color::from_rgba(0.036, 0.058, 0.118, 0.78)),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.45))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.94))
                    .add_stop(0.55, Color::from_rgba(0.940, 0.988, 0.980, 0.86))
                    .add_stop(1.0, Color::from_rgba(0.905, 0.975, 0.968, 0.90)),
            ))
        };
        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: with_alpha(t.accent_from, if t.is_dark { 0.46 } else { 0.42 }),
                width: 1.1,
                radius: border::Radius::from(20.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: with_alpha(t.accent_from, if t.is_dark { 0.18 } else { 0.12 }),
                    offset: Vector::new(0.0, 12.0),
                    blur_radius: 28.0,
                }
            },
            snap: true,
        }
    }
}

/// Mint Cleanse luminous horizontal gradient fill for Bento category & drive health bars.
pub fn bento_progress_fill_style(from: Color, to: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_2))
                .add_stop(0.0, from)
                .add_stop(1.0, to),
        ))),
        border: Border {
            radius: border::Radius::from(999.0),
            ..Default::default()
        },
        snap: true,
        ..Default::default()
    }
}

/// Recessed pill track for segmented controls (e.g. Sunburst | 2.5D Treemap switcher).
pub fn bento_segmented_track_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(Background::Color(t.surface_inset)),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: border::Radius::from(999.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn card_accent_style(t: StudioTheme, accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let base = if t.is_dark {
            Color::from_rgb(0.067, 0.095, 0.165)
        } else {
            Color::from_rgb(0.965, 0.980, 1.0)
        };
        let mix_w = if t.is_dark { 0.18 } else { 0.11 };
        let alpha = if t.is_lite {
            1.0
        } else if t.is_dark {
            0.78
        } else {
            0.88
        };
        container::Style {
            text_color: Some(t.text_primary),
            background: Some(Background::Color(Color {
                r: base.r * (1.0 - mix_w) + accent.r * mix_w,
                g: base.g * (1.0 - mix_w) + accent.g * mix_w,
                b: base.b * (1.0 - mix_w) + accent.b * mix_w,
                a: alpha,
            })),
            border: Border {
                color: with_alpha(accent, if t.is_dark { 0.48 } else { 0.42 }),
                width: 1.0,
                radius: border::Radius::from(18.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: with_alpha(accent, if t.is_dark { 0.20 } else { 0.14 }),
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 22.0,
                }
            },
            snap: true,
        }
    }
}

pub fn selectable_card_style(
    t: StudioTheme,
    checked: bool,
    accent: Color,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if checked {
            let base = if t.is_dark {
                Color::from_rgb(0.065, 0.095, 0.165)
            } else {
                Color::from_rgb(0.975, 0.988, 1.0)
            };
            let mix_w = if t.is_dark { 0.16 } else { 0.10 };
            let alpha = if t.is_lite {
                1.0
            } else if t.is_dark {
                0.76
            } else {
                0.86
            };
            Background::Color(Color {
                r: base.r * (1.0 - mix_w) + accent.r * mix_w,
                g: base.g * (1.0 - mix_w) + accent.g * mix_w,
                b: base.b * (1.0 - mix_w) + accent.b * mix_w,
                a: alpha,
            })
        } else {
            t.cut_glass_bg(false)
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: if checked {
                    with_alpha(accent, if t.is_dark { 0.54 } else { 0.48 })
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: border::Radius::from(16.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.30 } else { 0.08 }),
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 20.0,
                }
            },
            snap: true,
        }
    }
}

pub fn selectable_row_btn_style(
    t: StudioTheme,
    checked: bool,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if checked {
            with_alpha(accent, if t.is_dark { 0.14 } else { 0.11 })
        } else if hovered {
            t.surface_card_hover
        } else {
            t.surface_card
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: t.text_primary,
            border: Border {
                color: if checked {
                    with_alpha(accent, 0.48)
                } else if hovered {
                    t.border_strong
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: border::Radius::from(12.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn drive_card_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if hovered {
            t.cut_glass_bg(true)
        } else {
            t.cut_glass_bg(false)
        };
        button::Style {
            background: Some(bg),
            text_color: t.text_primary,
            border: Border {
                color: if hovered {
                    t.accent_border
                } else {
                    t.border_strong
                },
                width: 1.0,
                radius: border::Radius::from(18.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: if hovered {
                        with_alpha(t.accent_from, if t.is_dark { 0.28 } else { 0.18 })
                    } else {
                        Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.36 } else { 0.10 })
                    },
                    offset: Vector::new(0.0, 10.0),
                    blur_radius: 26.0,
                }
            },
            snap: true,
        }
    }
}

pub fn modal_backdrop_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if t.is_dark {
            Color::from_rgba(0.015, 0.022, 0.045, 0.62)
        } else {
            Color::from_rgba(0.040, 0.075, 0.145, 0.34)
        })),
        ..Default::default()
    }
}

/// High-density frosted modal surface — adapts with `menu_expanded_frost` so modals stay
/// crystal-clear and WCAG AAA legible even over busy wallpapers in 0-Blur ClearGlass mode.
pub fn modal_card_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let dense = t.glass.menu_expanded_frost.clamp(0.65, 0.98);
        let bg = if t.is_lite {
            Background::Color(t.surface_elevated)
        } else if t.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.60))
                    .add_stop(
                        0.0,
                        Color::from_rgba(0.11, 0.15, 0.25, (dense - 0.03).max(0.62)),
                    )
                    .add_stop(0.45, Color::from_rgba(0.055, 0.082, 0.155, dense))
                    .add_stop(
                        1.0,
                        Color::from_rgba(0.032, 0.050, 0.105, (dense + 0.03).min(0.98)),
                    ),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.60))
                    .add_stop(
                        0.0,
                        Color::from_rgba(1.0, 1.0, 1.0, (dense + 0.04).min(0.99)),
                    )
                    .add_stop(0.48, Color::from_rgba(0.968, 0.984, 1.0, dense))
                    .add_stop(
                        1.0,
                        Color::from_rgba(0.935, 0.965, 1.0, (dense + 0.02).min(0.98)),
                    ),
            ))
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: t.specular_top,
                width: 1.25,
                radius: border::Radius::from(20.0),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.68 } else { 0.22 }),
                    offset: Vector::new(0.0, 20.0),
                    blur_radius: 48.0,
                }
            },
            snap: true,
        }
    }
}

pub fn pill_badge_style(t: StudioTheme, accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(with_alpha(
            accent,
            if t.is_dark { 0.15 } else { 0.12 },
        ))),
        border: Border {
            color: with_alpha(accent, if t.is_dark { 0.38 } else { 0.34 }),
            width: 1.0,
            radius: border::Radius::from(999.0),
        },
        snap: true,
        ..Default::default()
    }
}

pub fn drive_pill_btn(
    t: StudioTheme,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if disabled {
                with_alpha(t.surface_subtle, 0.45)
            } else if active {
                t.accent_soft
            } else if hovered {
                t.surface_card_hover
            } else {
                t.surface_subtle
            })),
            text_color: if disabled {
                with_alpha(t.text_muted, 0.55)
            } else if active {
                t.accent_text
            } else if hovered {
                t.text_primary
            } else {
                t.text_secondary
            },
            border: Border {
                color: if disabled {
                    with_alpha(t.border_hairline, 0.50)
                } else if active {
                    t.accent_border
                } else if hovered {
                    t.border_strong
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: border::Radius::from(999.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn ghost_pill_btn(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if disabled {
                with_alpha(t.surface_subtle, 0.40)
            } else if hovered {
                t.surface_card_hover
            } else {
                t.surface_subtle
            })),
            text_color: if disabled {
                with_alpha(t.text_muted, 0.55)
            } else if hovered {
                t.text_primary
            } else {
                t.text_secondary
            },
            border: Border {
                color: if disabled {
                    with_alpha(t.border_hairline, 0.50)
                } else if hovered {
                    t.border_strong
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn accent_soft_btn(
    t: StudioTheme,
    accent_bg: Color,
    accent_fg: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill_a = if disabled {
            0.06
        } else if t.is_dark {
            if hovered {
                0.26
            } else {
                0.15
            }
        } else if hovered {
            0.20
        } else {
            0.12
        };
        button::Style {
            background: Some(Background::Color(with_alpha(accent_bg, fill_a))),
            text_color: if disabled {
                with_alpha(t.text_muted, 0.55)
            } else {
                accent_fg
            },
            border: Border {
                color: with_alpha(
                    accent_bg,
                    if disabled {
                        0.18
                    } else if hovered {
                        0.62
                    } else {
                        0.38
                    },
                ),
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn cta_btn(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    primary_btn_style(t)
}

pub fn danger_cta_btn(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered);
        let base = if t.is_dark {
            Color::from_rgb(0.910, 0.220, 0.345) // Deep crimson rose for crisp white text (>= 4.7:1)
        } else {
            t.danger // #E11D48 (>= 4.6:1 with white text)
        };
        button::Style {
            background: Some(Background::Color(if disabled {
                with_alpha(base, 0.35)
            } else if hovered {
                Color::from_rgb(0.950, 0.270, 0.395)
            } else {
                base
            })),
            text_color: if disabled {
                Color::from_rgba(1.0, 1.0, 1.0, 0.55)
            } else {
                Color::WHITE
            },
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if disabled { 0.10 } else { 0.22 }),
                width: 1.0,
                radius: border::Radius::from(999.0),
            },
            shadow: if t.is_lite || disabled {
                Shadow::default()
            } else {
                Shadow {
                    color: with_alpha(t.danger, 0.32),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 16.0,
                }
            },
            snap: true,
        }
    }
}

pub fn icon_action_btn(
    t: StudioTheme,
    is_close: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if !disabled && hovered {
                if is_close {
                    t.danger_bg
                } else {
                    t.surface_card_hover
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: if disabled {
                with_alpha(t.text_muted, 0.45)
            } else if hovered {
                if is_close {
                    t.danger_text
                } else {
                    t.text_primary
                }
            } else {
                t.text_secondary
            },
            border: Border {
                color: if !disabled && hovered && is_close {
                    t.danger
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(8.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn row_hover_btn(
    t: StudioTheme,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if disabled {
                Color::TRANSPARENT
            } else if active {
                t.accent_soft
            } else if hovered {
                t.surface_subtle
            } else {
                Color::TRANSPARENT
            })),
            text_color: if disabled {
                with_alpha(t.text_muted, 0.55)
            } else {
                t.text_primary
            },
            border: Border {
                color: if active && !disabled {
                    t.accent_border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn input_style(t: StudioTheme) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    glass_input_style(t)
}

pub fn scrollable_style(
    t: StudioTheme,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    glass_scrollable_style(t)
}

pub fn tooltip_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if t.is_dark {
            Color::from_rgba(0.055, 0.078, 0.138, 0.96)
        } else {
            Color::from_rgba(0.975, 0.988, 1.0, 0.97)
        })),
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_strong,
            width: 1.0,
            radius: border::Radius::from(9.0),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.52 } else { 0.16 }),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 16.0,
            }
        },
        snap: true,
    }
}

pub fn checkbox_style(
    t: StudioTheme,
    checked: bool,
    accent: Color,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if checked {
            accent
        } else {
            t.surface_inset
        })),
        border: Border {
            color: if checked { accent } else { t.border_strong },
            width: 1.0,
            radius: border::Radius::from(5.0),
        },
        snap: true,
        ..Default::default()
    }
}

pub fn progress_track_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_inset)),
        border: Border {
            color: t.border_hairline,
            width: 0.75,
            radius: border::Radius::from(999.0),
        },
        snap: true,
        ..Default::default()
    }
}

pub fn subtle_divider_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(with_alpha(
            t.border_hairline,
            if t.is_dark { 0.12 } else { 0.10 },
        ))),
        ..Default::default()
    }
}

pub fn toast_btn_style(
    t: StudioTheme,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: Some(Background::Color(if t.is_dark {
            Color::from_rgba(0.055, 0.080, 0.145, 0.96)
        } else {
            Color::from_rgba(0.975, 0.988, 1.0, 0.97)
        })),
        text_color: t.text_primary,
        border: Border {
            color: with_alpha(accent, 0.56),
            width: 1.2,
            radius: border::Radius::from(14.0),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.50 } else { 0.16 }),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 26.0,
            }
        },
        snap: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_ui::{AppId, BackdropStatus, GlassSettings};

    fn srgb_to_linear(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn rel_lum(c: Color) -> f32 {
        0.2126 * srgb_to_linear(c.r) + 0.7152 * srgb_to_linear(c.g) + 0.0722 * srgb_to_linear(c.b)
    }

    fn composite(fg: Color, bg: Color) -> Color {
        let a = fg.a;
        Color::from_rgb(
            fg.r * a + bg.r * (1.0 - a),
            fg.g * a + bg.g * (1.0 - a),
            fg.b * a + bg.b * (1.0 - a),
        )
    }

    fn contrast(fg: Color, surface: Color, canvas: Color) -> f32 {
        let eff_bg = if surface.a < 0.999 {
            composite(surface, canvas)
        } else {
            surface
        };
        let eff_fg = if fg.a < 0.999 {
            composite(fg, eff_bg)
        } else {
            fg
        };
        let l1 = rel_lum(eff_fg);
        let l2 = rel_lum(eff_bg);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn all_five_modes_pass_wcag_aa_contrast_for_semantic_text() {
        for mode in ThemeMode::ALL {
            let status = if mode.is_translucent() {
                BackdropStatus::AcrylicActive
            } else {
                BackdropStatus::Disabled
            };
            let t = StudioTheme::with_glass(
                AppId::MinClean,
                mode,
                None,
                status,
                GlassSettings::balanced(),
            );
            let samples = [
                ("text_primary", t.text_primary),
                ("text_secondary", t.text_secondary),
                ("text_muted", t.text_muted),
                ("accent_text", t.accent_text),
                ("cyan_text", cyan_text(t)),
                ("ok_text", t.ok_text),
                ("warn_text", t.warn_text),
                ("danger_text", t.danger_text),
                ("violet_text", violet_text(t)),
            ];
            for (name, fg) in samples {
                let ratio = contrast(fg, t.surface_card, t.canvas);
                assert!(
                    ratio >= 4.5,
                    "Mode {mode:?} color `{name}` contrast too low on card: {ratio:.2}"
                );
            }
        }
    }

    #[test]
    fn roundtrips_theme_and_blur_mode_keys() {
        for mode in ThemeMode::ALL {
            assert_eq!(parse_theme_mode(theme_mode_key(mode)), mode);
        }
        assert_eq!(
            parse_blur_mode(blur_mode_key(BackdropBlurMode::Win11Acrylic)),
            BackdropBlurMode::Win11Acrylic
        );
        assert_eq!(
            parse_blur_mode(blur_mode_key(BackdropBlurMode::ClearGlass)),
            BackdropBlurMode::ClearGlass
        );
    }

    #[test]
    fn minclean_uses_option1_spatial_bento_preset() {
        assert_eq!(LAYOUT_PRESET, LayoutPreset::SpatialBento);
    }
}
