use tiny_skia::Color;

/// Exact Studio Aurora color palette matching `crates/minclean-native/src/theme.rs`.
pub const BG_MIDNIGHT: [u8; 4] = [7, 9, 18, 255]; // #070912
pub const BG_HERO: [u8; 4] = [11, 14, 24, 255]; // #0B0E18
pub const BG_PANEL: [u8; 4] = [14, 18, 30, 255]; // #0E121E
pub const BG_CARD: [u8; 4] = [17, 22, 35, 255]; // #111623
pub const BG_CARD_HOVER: [u8; 4] = [23, 29, 46, 255]; // #171D2E
pub const BG_INPUT: [u8; 4] = [11, 15, 25, 255]; // #0B0F19

pub const BORDER_SUBTLE: [u8; 4] = [255, 255, 255, 20];
pub const BORDER_SOFT: [u8; 4] = [255, 255, 255, 36];

pub const TEXT_PRIMARY: [u8; 4] = [243, 245, 250, 255]; // #F3F5FA
pub const TEXT_SECONDARY: [u8; 4] = [158, 169, 191, 255]; // #9EA9BF
pub const TEXT_MUTED: [u8; 4] = [101, 112, 136, 255]; // #657088
pub const TEXT_DARK: [u8; 4] = [7, 15, 22, 255]; // Dark text on glowing Emerald/Cyan CTA

pub const AURORA_CYAN: [u8; 4] = [46, 201, 250, 255]; // #2EC9FA
pub const AURORA_EMERALD: [u8; 4] = [29, 218, 159, 255]; // #1DDA9F
pub const AURORA_VIOLET: [u8; 4] = [139, 112, 250, 255]; // #8B70FA
pub const AURORA_AMBER: [u8; 4] = [251, 176, 59, 255]; // #FBB03B
pub const AURORA_CORAL: [u8; 4] = [246, 88, 119, 255]; // #F65877

#[inline]
pub fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

#[inline]
pub fn with_alpha(c: [u8; 4], alpha: u8) -> [u8; 4] {
    [c[0], c[1], c[2], alpha]
}
