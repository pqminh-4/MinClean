use tiny_skia::Color;

/// MinClean — macOS Sequoia / Arc Tactile Craft (Sage Jade + Mint Slate) palette for native Setup.
pub const BG_MIDNIGHT: [u8; 4] = [16, 20, 19, 255]; // #101413
pub const BG_HERO: [u8; 4] = [20, 27, 25, 255]; // #141B19
pub const BG_PANEL: [u8; 4] = [22, 27, 26, 255]; // #161B1A
pub const BG_CARD: [u8; 4] = [28, 35, 34, 255]; // #1C2322
pub const BG_CARD_HOVER: [u8; 4] = [36, 44, 43, 255]; // #242C2B
pub const BG_INPUT: [u8; 4] = [18, 23, 22, 255]; // #121716

pub const BORDER_SUBTLE: [u8; 4] = [255, 255, 255, 21];
pub const BORDER_SOFT: [u8; 4] = [255, 255, 255, 38];

pub const TEXT_PRIMARY: [u8; 4] = [241, 245, 243, 255]; // #F1F5F3
pub const TEXT_SECONDARY: [u8; 4] = [158, 171, 165, 255]; // #9EABA5
pub const TEXT_MUTED: [u8; 4] = [110, 124, 119, 255]; // #6E7C77
pub const TEXT_DARK: [u8; 4] = [3, 29, 19, 255]; // Deep forest ink on Satin Sage CTA

pub const AURORA_CYAN: [u8; 4] = [52, 199, 150, 255]; // #34C796 Sage Jade
pub const AURORA_EMERALD: [u8; 4] = [56, 184, 174, 255]; // #38B8AE Mint Teal
pub const AURORA_VIOLET: [u8; 4] = [142, 138, 240, 255]; // #8E8AF0 Soft Periwinkle
pub const AURORA_AMBER: [u8; 4] = [226, 164, 72, 255]; // #E2A448 Warm Ochre
pub const AURORA_CORAL: [u8; 4] = [229, 107, 122, 255]; // #E56B7A Muted Rose

#[inline]
pub fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

#[inline]
pub fn with_alpha(c: [u8; 4], alpha: u8) -> [u8; 4] {
    [c[0], c[1], c[2], alpha]
}
