use tiny_skia::Color;

/// MinClean Native Setup palette supporting both Calm Slate Charcoal (Dark)
/// and Warm Porcelain (Light) with Sage Jade + Mint Slate editorial pairing.
#[derive(Debug, Clone, Copy)]
pub struct SetupPalette {
    pub bg_root: [u8; 4],
    pub bg_hero: [u8; 4],
    pub bg_hero_top: [u8; 4],
    pub bg_hero_bottom: [u8; 4],
    pub bg_panel: [u8; 4],
    pub bg_uninst_top: [u8; 4],
    pub bg_card: [u8; 4],
    pub bg_card_hover: [u8; 4],
    pub bg_input: [u8; 4],
    pub bg_track: [u8; 4],
    pub bg_toggle_off: [u8; 4],
    pub bg_toggle_off_hover: [u8; 4],
    pub toggle_knob: [u8; 4],
    pub border_subtle: [u8; 4],
    pub border_soft: [u8; 4],
    pub specular_top: [u8; 4],
    pub text_primary: [u8; 4],
    pub text_secondary: [u8; 4],
    pub text_muted: [u8; 4],
    pub text_on_cta: [u8; 4],
    pub text_dark: [u8; 4],
    pub sage_jade: [u8; 4],
    pub sage_jade_deep: [u8; 4],
    pub sage_jade_hover_top: [u8; 4],
    pub sage_jade_hover_bot: [u8; 4],
    pub mint_slate: [u8; 4],
    pub soft_violet: [u8; 4],
    pub warm_amber: [u8; 4],
    pub muted_coral: [u8; 4],
    pub dot_pending: [u8; 4],
}

impl SetupPalette {
    pub const DARK: Self = Self {
        bg_root: [17, 21, 20, 255],
        bg_hero: [20, 27, 25, 255],
        bg_hero_top: [20, 31, 27, 255],
        bg_hero_bottom: [18, 25, 25, 255],
        bg_panel: [22, 27, 26, 255],
        bg_uninst_top: [26, 22, 24, 255],
        bg_card: [28, 35, 34, 255],
        bg_card_hover: [36, 44, 43, 255],
        bg_input: [18, 23, 22, 255],
        bg_track: [22, 29, 27, 255],
        bg_toggle_off: [32, 40, 38, 255],
        bg_toggle_off_hover: [44, 54, 52, 255],
        toggle_knob: [241, 245, 243, 255],
        border_subtle: [255, 255, 255, 21],
        border_soft: [255, 255, 255, 38],
        specular_top: [255, 255, 255, 42],
        text_primary: [241, 245, 243, 255],
        text_secondary: [164, 177, 171, 255],
        text_muted: [135, 150, 144, 255],
        text_on_cta: [244, 250, 247, 255],
        text_dark: [20, 16, 6, 255],
        sage_jade: [22, 128, 90, 255],
        sage_jade_deep: [17, 106, 74, 255],
        sage_jade_hover_top: [26, 143, 101, 255],
        sage_jade_hover_bot: [20, 118, 83, 255],
        mint_slate: [91, 155, 150, 255],
        soft_violet: [142, 138, 240, 255],
        warm_amber: [226, 164, 72, 255],
        muted_coral: [229, 107, 122, 255],
        dot_pending: [60, 72, 69, 255],
    };

    pub const LIGHT: Self = Self {
        bg_root: [244, 242, 236, 255],        // #F4F2EC Warm Porcelain
        bg_hero: [236, 241, 236, 255],        // Soft botanical stone
        bg_hero_top: [232, 242, 236, 255],    // Faint sage porcelain wash
        bg_hero_bottom: [236, 240, 239, 255], // Faint mint slate wash
        bg_panel: [247, 245, 240, 255],       // Lifted porcelain panel
        bg_uninst_top: [247, 241, 240, 255],
        bg_card: [252, 251, 248, 255],
        bg_card_hover: [240, 245, 243, 255],
        bg_input: [238, 236, 230, 255],
        bg_track: [226, 231, 229, 255],
        bg_toggle_off: [208, 215, 212, 255],
        bg_toggle_off_hover: [192, 202, 198, 255],
        toggle_knob: [255, 255, 253, 255],
        border_subtle: [20, 38, 33, 26],
        border_soft: [20, 38, 33, 48],
        specular_top: [255, 255, 255, 190],
        text_primary: [22, 32, 29, 255],   // #16201D
        text_secondary: [68, 84, 78, 255], // #44544E
        text_muted: [86, 103, 97, 255],    // #566761 (WCAG AA >= 5.5:1 on Warm Porcelain)
        text_on_cta: [246, 252, 249, 255],
        text_dark: [26, 20, 8, 255],
        sage_jade: [18, 115, 79, 255],     // #12734F (WCAG AA >= 5.5:1)
        sage_jade_deep: [14, 96, 66, 255], // #0E6042
        sage_jade_hover_top: [22, 130, 90, 255],
        sage_jade_hover_bot: [17, 108, 75, 255],
        mint_slate: [44, 98, 94, 255],
        soft_violet: [82, 78, 186, 255],
        warm_amber: [148, 89, 6, 255],   // #945906 (WCAG AA >= 5.2:1)
        muted_coral: [192, 54, 73, 255], // #C03649 (WCAG AA >= 5.1:1 with white)
        dot_pending: [185, 194, 190, 255],
    };

    pub const fn for_light(light_mode: bool) -> Self {
        if light_mode {
            Self::LIGHT
        } else {
            Self::DARK
        }
    }
}

#[inline]
pub fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

#[inline]
pub fn with_alpha(c: [u8; 4], alpha: u8) -> [u8; 4] {
    [c[0], c[1], c[2], alpha]
}
