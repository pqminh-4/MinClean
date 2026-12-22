use crate::sfx::decompress_embedded_lzma2;
use crate::ui::theme::{self, AURORA_CYAN, AURORA_EMERALD, BORDER_SOFT};
use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Rect as SkRect, SpreadMode, Stroke, Transform,
};

const INTER_REGULAR_LZMA2: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/inter_regular.lzma2"));
const INTER_SEMIBOLD_LZMA2: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/inter_semibold.lzma2"));
const MONO_REGULAR_LZMA2: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mono_regular.lzma2"));
const APP_ICON_PNG: &[u8] = include_bytes!("../../../minclean-native/assets/icons/icon.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontKind {
    Regular,
    SemiBold,
    Mono,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct RenderAssets {
    inter_regular: Font,
    inter_semibold: Font,
    mono_regular: Font,
    glyph_cache: HashMap<(FontKind, u32, char), (Metrics, Vec<u8>)>,
    pub app_icon: Option<Pixmap>,
}

impl RenderAssets {
    pub fn load() -> Self {
        let reg_bytes = decompress_embedded_lzma2(INTER_REGULAR_LZMA2);
        let semi_bytes = decompress_embedded_lzma2(INTER_SEMIBOLD_LZMA2);
        let mono_bytes = decompress_embedded_lzma2(MONO_REGULAR_LZMA2);

        let settings = FontSettings {
            scale: 40.0,
            ..FontSettings::default()
        };
        let inter_regular = Font::from_bytes(reg_bytes, settings).expect("Inter-Regular valid");
        let inter_semibold = Font::from_bytes(semi_bytes, settings).expect("Inter-SemiBold valid");
        let mono_regular = Font::from_bytes(mono_bytes, settings).expect("JetBrainsMono valid");

        Self {
            inter_regular,
            inter_semibold,
            mono_regular,
            glyph_cache: HashMap::with_capacity(512),
            app_icon: decode_png_pixmap(APP_ICON_PNG),
        }
    }

    fn font(&self, kind: FontKind) -> &Font {
        match kind {
            FontKind::Regular => &self.inter_regular,
            FontKind::SemiBold => &self.inter_semibold,
            FontKind::Mono => &self.mono_regular,
        }
    }

    fn rasterize_cached(
        &mut self,
        kind: FontKind,
        px_tenths: u32,
        ch: char,
    ) -> &(Metrics, Vec<u8>) {
        let key = (kind, px_tenths, ch);
        if !self.glyph_cache.contains_key(&key) {
            let size = (px_tenths as f32) / 10.0;
            let val = self.font(kind).rasterize(ch, size);
            self.glyph_cache.insert(key, val);
        }
        self.glyph_cache.get(&key).unwrap()
    }

    pub fn measure_text_px(&mut self, text: &str, kind: FontKind, px: f32) -> f32 {
        let px_tenths = (px * 10.0).round().max(10.0) as u32;
        let mut width = 0.0f32;
        let mut prev: Option<char> = None;
        for ch in text.chars() {
            if let Some(p) = prev {
                if let Some(k) = self.font(kind).horizontal_kern(p, ch, px) {
                    width += k;
                }
            }
            let (m, _) = self.rasterize_cached(kind, px_tenths, ch);
            width += m.advance_width;
            prev = Some(ch);
        }
        width
    }
}

fn decode_png_pixmap(png_bytes: &[u8]) -> Option<Pixmap> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];

    let mut pm = Pixmap::new(info.width, info.height)?;
    let dst = pm.data_mut();
    match info.color_type {
        png::ColorType::Rgba => {
            for (i, px) in raw.as_chunks::<4>().0.iter().enumerate() {
                let a = px[3] as u16;
                let o = i * 4;
                dst[o] = ((px[0] as u16 * a + 127) / 255) as u8;
                dst[o + 1] = ((px[1] as u16 * a + 127) / 255) as u8;
                dst[o + 2] = ((px[2] as u16 * a + 127) / 255) as u8;
                dst[o + 3] = px[3];
            }
        }
        png::ColorType::Rgb => {
            for (i, px) in raw.as_chunks::<3>().0.iter().enumerate() {
                let o = i * 4;
                dst[o] = px[0];
                dst[o + 1] = px[1];
                dst[o + 2] = px[2];
                dst[o + 3] = 255;
            }
        }
        _ => return None,
    }
    Some(pm)
}

fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.1 {
        let mut pb = PathBuilder::new();
        pb.push_rect(SkRect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    // Cubic Bezier circle approximation constant (4/3 * (sqrt(2) - 1))
    let k = r * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Logical-coordinate DPI-aware canvas backed by a `tiny-skia` premultiplied RGBA `Pixmap`.
pub struct Canvas {
    pub pixmap: Pixmap,
    pub scale: f32,
}

impl Canvas {
    pub fn new(logical_w: u32, logical_h: u32, scale: f32) -> Self {
        let pw = ((logical_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((logical_h as f32) * scale).round().max(1.0) as u32;
        Self {
            pixmap: Pixmap::new(pw, ph).expect("valid pixmap size"),
            scale,
        }
    }

    pub fn resize_if_needed(&mut self, logical_w: u32, logical_h: u32, scale: f32) {
        let pw = ((logical_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((logical_h as f32) * scale).round().max(1.0) as u32;
        self.scale = scale;
        if self.pixmap.width() != pw || self.pixmap.height() != ph {
            self.pixmap = Pixmap::new(pw, ph).expect("valid pixmap size");
        }
    }

    pub fn clear(&mut self, c: [u8; 4]) {
        self.pixmap.fill(theme::rgba(c));
    }

    #[inline]
    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [u8; 4]) {
        if let Some(r) = SkRect::from_xywh(self.s(x), self.s(y), self.s(w), self.s(h)) {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            self.pixmap
                .fill_rect(r, &paint, Transform::identity(), None);
        }
    }

    pub fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, c: [u8; 4]) {
        if let Some(path) =
            build_rounded_rect_path(self.s(x), self.s(y), self.s(w), self.s(h), self.s(radius))
        {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_w: f32,
        c: [u8; 4],
    ) {
        if let Some(path) =
            build_rounded_rect_path(self.s(x), self.s(y), self.s(w), self.s(h), self.s(radius))
        {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (stroke_w * self.scale).max(1.0),
                ..Stroke::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_rounded_rect_gradient(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        start_c: [u8; 4],
        end_c: [u8; 4],
    ) {
        let sx = self.s(x);
        let sy = self.s(y);
        let sw = self.s(w);
        let sh = self.s(h);
        if let Some(path) = build_rounded_rect_path(sx, sy, sw, sh, self.s(radius)) {
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(sx, sy),
                Point::from_xy(sx + sw, sy + sh * 0.4),
                vec![
                    GradientStop::new(0.0, theme::rgba(start_c)),
                    GradientStop::new(1.0, theme::rgba(end_c)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                self.pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    pub fn fill_radial_glow(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        color: [u8; 4],
        max_alpha: u8,
    ) {
        let scx = self.s(cx);
        let scy = self.s(cy);
        let sr = self.s(radius).max(1.0);
        if let Some(shader) = RadialGradient::new(
            Point::from_xy(scx, scy),
            0.0,
            Point::from_xy(scx, scy),
            sr,
            vec![
                GradientStop::new(
                    0.0,
                    Color::from_rgba8(color[0], color[1], color[2], max_alpha),
                ),
                GradientStop::new(
                    0.5,
                    Color::from_rgba8(color[0], color[1], color[2], max_alpha / 3),
                ),
                GradientStop::new(1.0, Color::from_rgba8(color[0], color[1], color[2], 0)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            if let Some(r) = SkRect::from_xywh(scx - sr, scy - sr, sr * 2.0, sr * 2.0) {
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                self.pixmap
                    .fill_rect(r, &paint, Transform::identity(), None);
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, c: [u8; 4]) {
        if let Some(path) = PathBuilder::from_circle(self.s(cx), self.s(cy), self.s(radius)) {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, stroke_w: f32, c: [u8; 4]) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(x0), self.s(y0));
        pb.line_to(self.s(x1), self.s(y1));
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (stroke_w * self.scale).max(1.0),
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_app_icon(&mut self, assets: &RenderAssets, x: f32, y: f32, size: f32) {
        if let Some(ref icon) = assets.app_icon {
            let target_px = self.s(size);
            let scale_x = target_px / icon.width() as f32;
            let scale_y = target_px / icon.height() as f32;
            let paint = PixmapPaint {
                opacity: 1.0,
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            let xf = Transform::from_scale(scale_x, scale_y).post_translate(self.s(x), self.s(y));
            self.pixmap
                .draw_pixmap(0, 0, icon.as_ref(), &paint, xf, None);
        }
    }

    // === CRISP VECTOR ICONS ===

    pub fn draw_icon_close(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
        self.draw_line(cx - r, cy - r, cx + r, cy + r, 1.5, c);
        self.draw_line(cx + r, cy - r, cx - r, cy + r, 1.5, c);
    }

    pub fn draw_icon_minimize(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
        self.draw_line(cx - r, cy, cx + r, cy, 1.5, c);
    }

    pub fn draw_icon_check(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx - size * 0.42), self.s(cy + size * 0.02));
        pb.line_to(self.s(cx - size * 0.10), self.s(cy + size * 0.34));
        pb.line_to(self.s(cx + size * 0.45), self.s(cy - size * 0.32));
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (1.9 * self.scale).max(1.2),
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_icon_shield(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let h = size * 0.52;
        let w = size * 0.44;
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx), self.s(cy - h));
        pb.line_to(self.s(cx + w), self.s(cy - h * 0.55));
        pb.line_to(self.s(cx + w * 0.85), self.s(cy + h * 0.20));
        pb.quad_to(
            self.s(cx + w * 0.55),
            self.s(cy + h * 0.78),
            self.s(cx),
            self.s(cy + h),
        );
        pb.quad_to(
            self.s(cx - w * 0.55),
            self.s(cy + h * 0.78),
            self.s(cx - w * 0.85),
            self.s(cy + h * 0.20),
        );
        pb.line_to(self.s(cx - w), self.s(cy - h * 0.55));
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (1.4 * self.scale).max(1.0),
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_icon_bolt(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let r = size * 0.48;
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx + r * 0.15), self.s(cy - r));
        pb.line_to(self.s(cx - r * 0.65), self.s(cy + r * 0.12));
        pb.line_to(self.s(cx + r * 0.05), self.s(cy + r * 0.12));
        pb.line_to(self.s(cx - r * 0.18), self.s(cy + r));
        pb.line_to(self.s(cx + r * 0.65), self.s(cy - r * 0.14));
        pb.line_to(self.s(cx - r * 0.02), self.s(cy - r * 0.14));
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn draw_icon_diamond(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let r = size * 0.45;
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx), self.s(cy - r));
        pb.line_to(self.s(cx + r * 0.8), self.s(cy));
        pb.line_to(self.s(cx), self.s(cy + r));
        pb.line_to(self.s(cx - r * 0.8), self.s(cy));
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn draw_icon_folder(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let w = size * 0.52;
        let h = size * 0.38;
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx - w), self.s(cy - h));
        pb.line_to(self.s(cx - w * 0.25), self.s(cy - h));
        pb.line_to(self.s(cx - w * 0.05), self.s(cy - h * 0.45));
        pb.line_to(self.s(cx + w), self.s(cy - h * 0.45));
        pb.line_to(self.s(cx + w), self.s(cy + h));
        pb.line_to(self.s(cx - w), self.s(cy + h));
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(theme::rgba(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (1.35 * self.scale).max(1.0),
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_icon_arrow_right(&mut self, cx: f32, cy: f32, size: f32, c: [u8; 4]) {
        let r = size * 0.42;
        self.draw_line(cx - r, cy, cx + r, cy, 1.7, c);
        self.draw_line(cx + r * 0.2, cy - r * 0.65, cx + r, cy, 1.7, c);
        self.draw_line(cx + r * 0.2, cy + r * 0.65, cx + r, cy, 1.7, c);
    }

    // === REUSABLE STUDIO AURORA WIDGETS ===

    pub fn draw_toggle_switch(&mut self, x: f32, y: f32, on: bool, hovered: bool) {
        let w = 36.0;
        let h = 20.0;
        let track_c = if on {
            if hovered {
                theme::with_alpha(AURORA_EMERALD, 255)
            } else {
                theme::with_alpha(AURORA_EMERALD, 220)
            }
        } else if hovered {
            [45, 55, 78, 255]
        } else {
            [33, 41, 61, 255]
        };

        if on {
            self.fill_radial_glow(x + w - 10.0, y + h * 0.5, 16.0, AURORA_EMERALD, 48);
        }
        self.fill_rounded_rect(x, y, w, h, h * 0.5, track_c);
        self.stroke_rounded_rect(
            x,
            y,
            w,
            h,
            h * 0.5,
            1.0,
            if on {
                theme::with_alpha(AURORA_EMERALD, 255)
            } else {
                BORDER_SOFT
            },
        );
        let knob_cx = if on { x + w - 10.0 } else { x + 10.0 };
        self.fill_circle(knob_cx, y + h * 0.5, 7.0, [246, 249, 255, 255]);
    }

    pub fn draw_progress_bar(&mut self, x: f32, y: f32, w: f32, h: f32, frac: f32, phase: f32) {
        let r = h * 0.5;
        self.fill_rounded_rect(x, y, w, h, r, [20, 27, 45, 255]);
        self.stroke_rounded_rect(x, y, w, h, r, 1.0, BORDER_SOFT);

        let fill_w = (w * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { h } else { 0.0 });
        if fill_w > 0.5 {
            self.fill_rounded_rect_gradient(x, y, fill_w, h, r, AURORA_EMERALD, AURORA_CYAN);
            // Animated subtle sheen traveling along the filled bar
            let sheen_x = x + ((phase % 1.0) * (fill_w + 48.0)) - 24.0;
            if sheen_x > x + 4.0 && sheen_x < x + fill_w - 4.0 {
                self.fill_radial_glow(sheen_x, y + h * 0.5, h * 2.2, [255, 255, 255, 255], 70);
            }
        }
    }

    // === HIGH-QUALITY TEXT RENDERING (FONTDUE + INTER / MONO) ===

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        assets: &mut RenderAssets,
        text: &str,
        x: f32,
        y_top: f32,
        logical_px: f32,
        kind: FontKind,
        color: [u8; 4],
    ) -> f32 {
        let phys_px = logical_px * self.scale;
        let px_tenths = (phys_px * 10.0).round().max(10.0) as u32;

        // Baseline derived from font horizontal line metrics (ascent)
        let ascent = assets
            .font(kind)
            .horizontal_line_metrics(phys_px)
            .map(|m| m.ascent)
            .unwrap_or(phys_px * 0.82);

        let baseline_y = self.s(y_top) + ascent;
        let mut pen_x = self.s(x);
        let mut prev: Option<char> = None;

        let pm_w = self.pixmap.width() as i32;
        let pm_h = self.pixmap.height() as i32;
        let cr = color[0] as u32;
        let cg = color[1] as u32;
        let cb = color[2] as u32;
        let ca = color[3] as u32;

        for ch in text.chars() {
            if let Some(p) = prev {
                if let Some(k) = assets.font(kind).horizontal_kern(p, ch, phys_px) {
                    pen_x += k;
                }
            }
            let (metrics, bitmap) = assets.rasterize_cached(kind, px_tenths, ch);
            let gx = (pen_x + metrics.xmin as f32).round() as i32;
            let gy = (baseline_y - metrics.height as f32 - metrics.ymin as f32).round() as i32;

            if metrics.width > 0 && metrics.height > 0 {
                let dst = self.pixmap.data_mut();
                for row in 0..metrics.height {
                    let py = gy + row as i32;
                    if py < 0 || py >= pm_h {
                        continue;
                    }
                    let row_off = row * metrics.width;
                    let dst_row = (py as usize) * (pm_w as usize) * 4;
                    for col in 0..metrics.width {
                        let px = gx + col as i32;
                        if px < 0 || px >= pm_w {
                            continue;
                        }
                        let cov = bitmap[row_off + col] as u32;
                        if cov == 0 {
                            continue;
                        }
                        let src_a = (cov * ca + 127) / 255;
                        if src_a == 0 {
                            continue;
                        }
                        let inv_a = 255 - src_a;
                        let idx = dst_row + (px as usize) * 4;
                        // Premultiplied alpha SrcOver blending
                        let sr = (cr * src_a + 127) / 255;
                        let sg = (cg * src_a + 127) / 255;
                        let sb = (cb * src_a + 127) / 255;

                        dst[idx] = (sr + (dst[idx] as u32 * inv_a + 127) / 255).min(255) as u8;
                        dst[idx + 1] =
                            (sg + (dst[idx + 1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        dst[idx + 2] =
                            (sb + (dst[idx + 2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        dst[idx + 3] =
                            (src_a + (dst[idx + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }
            pen_x += metrics.advance_width;
            prev = Some(ch);
        }

        (pen_x - self.s(x)) / self.scale
    }

    pub fn measure_text(
        &self,
        assets: &mut RenderAssets,
        text: &str,
        logical_px: f32,
        kind: FontKind,
    ) -> f32 {
        assets.measure_text_px(text, kind, logical_px * self.scale) / self.scale
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered(
        &mut self,
        assets: &mut RenderAssets,
        text: &str,
        cx: f32,
        y_top: f32,
        logical_px: f32,
        kind: FontKind,
        color: [u8; 4],
    ) {
        let w = self.measure_text(assets, text, logical_px, kind);
        self.draw_text(assets, text, cx - w * 0.5, y_top, logical_px, kind, color);
    }

    /// Draws text clipped with an ellipsis (`…`) if it exceeds `max_logical_w`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_ellipsis(
        &mut self,
        assets: &mut RenderAssets,
        text: &str,
        x: f32,
        y_top: f32,
        max_logical_w: f32,
        logical_px: f32,
        kind: FontKind,
        color: [u8; 4],
    ) {
        if self.measure_text(assets, text, logical_px, kind) <= max_logical_w {
            self.draw_text(assets, text, x, y_top, logical_px, kind, color);
            return;
        }
        let ell = "…";
        let ell_w = self.measure_text(assets, ell, logical_px, kind);
        let chars: Vec<char> = text.chars().collect();
        // Keep the tail visible for long file paths (e.g. "C:\…\MinCleanApp")
        if chars.len() > 14 && (text.contains('\\') || text.contains('/')) {
            let prefix: String = chars.iter().take(4).collect();
            let prefix_w = self.measure_text(assets, &prefix, logical_px, kind);
            let avail = (max_logical_w - prefix_w - ell_w).max(16.0);
            let mut tail = String::new();
            for &ch in chars.iter().rev() {
                let candidate = format!("{ch}{tail}");
                if self.measure_text(assets, &candidate, logical_px, kind) > avail {
                    break;
                }
                tail = candidate;
            }
            let out = format!("{prefix}{ell}{tail}");
            self.draw_text(assets, &out, x, y_top, logical_px, kind, color);
            return;
        }

        let mut acc = String::new();
        for ch in chars {
            let cand = format!("{acc}{ch}");
            if self.measure_text(assets, &cand, logical_px, kind) + ell_w > max_logical_w {
                break;
            }
            acc = cand;
        }
        let out = format!("{acc}{ell}");
        self.draw_text(assets, &out, x, y_top, logical_px, kind, color);
    }

    /// Word-wraps and draws multi-line text up to `max_lines`, returning total height used.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_wrapped(
        &mut self,
        assets: &mut RenderAssets,
        text: &str,
        x: f32,
        y_top: f32,
        max_w: f32,
        line_h: f32,
        max_lines: usize,
        logical_px: f32,
        kind: FontKind,
        color: [u8; 4],
    ) -> f32 {
        let mut lines: Vec<String> = Vec::new();
        for para in text.split('\n') {
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let cand = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{cur} {word}")
                };
                if self.measure_text(assets, &cand, logical_px, kind) <= max_w || cur.is_empty() {
                    cur = cand;
                } else {
                    lines.push(cur);
                    cur = word.to_string();
                }
            }
            if !cur.is_empty() || para.is_empty() {
                lines.push(cur);
            }
        }

        let count = lines.len().min(max_lines);
        for (i, line) in lines.into_iter().take(count).enumerate() {
            let ly = y_top + i as f32 * line_h;
            if i + 1 == count {
                self.draw_text_ellipsis(assets, &line, x, ly, max_w, logical_px, kind, color);
            } else {
                self.draw_text(assets, &line, x, ly, logical_px, kind, color);
            }
        }
        count as f32 * line_h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_inter_fonts_cover_all_vietnamese_setup_strings() {
        let assets = RenderAssets::load();
        assert!(assets.app_icon.is_some());
        let samples = [
            "Cài đặt ngay",
            "Cập nhật ngay",
            "Phạm vi cài đặt",
            "Chỉ mình tôi",
            "Mọi người dùng",
            "Thư mục cài đặt",
            "Tùy chọn tích hợp",
            "Quét bằng MinClean",
            "Đóng MinClean và tiếp tục",
            "Gỡ cài đặt MinClean",
            "Xóa toàn bộ dữ liệu cá nhân (cài đặt, nhật ký và bản sao lưu .reg)",
            "Cài đặt thành công!",
            "Đã phát hiện phiên bản cũ — Sẵn sàng cập nhật",
        ];
        for s in samples {
            for ch in s.chars() {
                if ch.is_whitespace() {
                    continue;
                }
                assert!(
                    assets.inter_regular.lookup_glyph_index(ch) != 0,
                    "Missing glyph in Inter-Regular for char '{ch}' in '{s}'"
                );
                assert!(
                    assets.inter_semibold.lookup_glyph_index(ch) != 0,
                    "Missing glyph in Inter-SemiBold for char '{ch}' in '{s}'"
                );
            }
        }
    }
}
