use crate::i18n::{format_bytes, format_count, Lang};
use crate::theme::{
    aurora_ring_color, theme_mode_id, with_alpha, DISPLAY_BOLD, INTER_MEDIUM, MONO_MEDIUM,
};
use iced::mouse;
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Alignment, Color, Point, Rectangle, Renderer, Theme};
use minclean_core::scanner::arena::{FileArena, FLAG_DEV_ARTIFACT};
use minclean_core::scanner::layout::{
    compute_sunburst, SunburstArc, RECT_FLAG_DEV_ARTIFACT, RECT_FLAG_DIR,
};
use minstudio_ui::StudioTheme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum SunburstEvent {
    Hover(Option<u32>),
    ClickFolder(u32),
    ClickFile(u32),
    ClickCenterUp,
    RightClick(u32),
}

/// Shared color assignment between Sunburst wedges and the right-side Folder Breakdown list
/// so rank N ALWAYS has the exact same jewel tone in both views!
pub fn branch_color_for_rank(rank: usize, is_dev: bool, t: StudioTheme) -> Color {
    if is_dev {
        t.warn
    } else {
        aurora_ring_color(rank, t.is_dark)
    }
}

#[derive(Debug, Clone, Copy)]
struct ColoredArc {
    arc: SunburstArc,
    color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct SunburstKey {
    arena_ptr: usize,
    arena_gen: u64,
    root_id: u32,
    use_logical: bool,
    width: u32,
    height: u32,
    theme_mode: u8,
}

#[derive(Default)]
struct SunburstLayoutData {
    key: SunburstKey,
    arcs: Vec<ColoredArc>,
}

#[derive(Default)]
pub struct SunburstCanvasState {
    layout: RefCell<SunburstLayoutData>,
    base_cache: Cache,
    last_hovered: Option<u32>,
}

pub struct StudioSunburst {
    pub arena: Arc<FileArena>,
    pub root_id: u32,
    pub use_logical: bool,
    pub hovered_id: Option<u32>,
    pub lang: Lang,
    pub drive_total_bytes: Option<u64>,
    pub drive_free_bytes: Option<u64>,
    pub can_zoom_out: bool,
    pub theme: StudioTheme,
}

impl StudioSunburst {
    fn geometry_params(bounds: Rectangle) -> (Point, f32, f32, f32) {
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let max_r = (bounds.width.min(bounds.height) * 0.44).max(60.0);
        let inner_hub = max_r * 0.36;
        let data_outer = max_r * 0.90;
        let ring_w = (data_outer - inner_hub) / 4.0;
        (center, max_r, inner_hub, ring_w)
    }

    fn ensure_layout(&self, state: &SunburstCanvasState, bounds: Rectangle) -> bool {
        let key = SunburstKey {
            arena_ptr: Arc::as_ptr(&self.arena) as usize,
            arena_gen: self.arena.generation,
            root_id: self.root_id,
            use_logical: self.use_logical,
            width: bounds.width.round() as u32,
            height: bounds.height.round() as u32,
            theme_mode: theme_mode_id(self.theme.palette.mode),
        };

        let mut data = state.layout.borrow_mut();
        if data.key == key {
            return false;
        }
        let tree_changed = data.key.arena_ptr != key.arena_ptr
            || data.key.arena_gen != key.arena_gen
            || data.key.root_id != key.root_id;

        let raw_arcs = compute_sunburst(&self.arena, self.root_id, 4, self.use_logical, 1800);

        let mut branch_colors: HashMap<u32, Color> = HashMap::new();
        let mut depth1_rank = 0usize;
        for a in &raw_arcs {
            if a.depth == 1 {
                let col = branch_color_for_rank(
                    depth1_rank,
                    (a.flags & RECT_FLAG_DEV_ARTIFACT) != 0,
                    self.theme,
                );
                depth1_rank += 1;
                branch_colors.insert(a.node_id, col);
            }
        }

        data.arcs = raw_arcs
            .into_iter()
            .map(|a| {
                let col = if let Some(&c) = branch_colors.get(&a.node_id) {
                    c
                } else {
                    let mut cur = self
                        .arena
                        .nodes
                        .get(a.node_id as usize)
                        .map(|n| n.parent)
                        .unwrap_or(u32::MAX);
                    let mut found = self.theme.accent_from;
                    let mut guard = 0;
                    while cur != u32::MAX
                        && cur != self.root_id
                        && (cur as usize) < self.arena.nodes.len()
                        && guard < 12
                    {
                        if let Some(&c) = branch_colors.get(&cur) {
                            found = c;
                            break;
                        }
                        cur = self.arena.nodes[cur as usize].parent;
                        guard += 1;
                    }
                    found
                };
                ColoredArc { arc: a, color: col }
            })
            .collect();

        data.key = key;
        state.base_cache.clear();
        tree_changed
    }

    fn hit_test(
        &self,
        state: &SunburstCanvasState,
        bounds: Rectangle,
        cursor_pos: Point,
    ) -> Option<HitResult> {
        let (center, _max_r, inner_hub, ring_w) = Self::geometry_params(bounds);
        let dx = cursor_pos.x - center.x;
        let dy = cursor_pos.y - center.y;
        let r = dx.hypot(dy);
        if r < inner_hub {
            return Some(HitResult::Center);
        }
        let depth = ((r - inner_hub) / ring_w).floor() as i32 + 1;
        if !(1..=4).contains(&depth) {
            return None;
        }
        let mut ang = dy.atan2(dx);
        if ang < -FRAC_PI_2 {
            ang += TAU;
        }
        let data = state.layout.borrow();
        for ca in &data.arcs {
            if ca.arc.depth as i32 == depth && ang >= ca.arc.start_angle && ang <= ca.arc.end_angle
            {
                return Some(HitResult::Arc(ca.arc));
            }
        }
        None
    }
}

enum HitResult {
    Center,
    Arc(SunburstArc),
}

fn build_ring_wedge_path(
    center: Point,
    r_inner: f32,
    r_outer: f32,
    start_a: f32,
    end_a: f32,
) -> Path {
    let span = (end_a - start_a).max(0.002);
    let steps = ((span * r_outer) / 4.5).ceil().clamp(4.0, 72.0) as usize;

    Path::new(|b| {
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = start_a + span * t;
            let pt = Point::new(center.x + a.cos() * r_outer, center.y + a.sin() * r_outer);
            if i == 0 {
                b.move_to(pt);
            } else {
                b.line_to(pt);
            }
        }
        for i in (0..=steps).rev() {
            let t = i as f32 / steps as f32;
            let a = start_a + span * t;
            let pt = Point::new(center.x + a.cos() * r_inner, center.y + a.sin() * r_inner);
            b.line_to(pt);
        }
        b.close();
    })
}

fn build_arc_stroke_path(center: Point, radius: f32, start_a: f32, end_a: f32) -> Path {
    let span = (end_a - start_a).max(0.002);
    let steps = ((span * radius) / 4.5).ceil().clamp(4.0, 72.0) as usize;
    Path::new(|b| {
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = start_a + span * t;
            let pt = Point::new(center.x + a.cos() * radius, center.y + a.sin() * radius);
            if i == 0 {
                b.move_to(pt);
            } else {
                b.line_to(pt);
            }
        }
    })
}

impl canvas::Program<SunburstEvent> for StudioSunburst {
    type State = SunburstCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<SunburstEvent>> {
        if self.ensure_layout(state, bounds) {
            state.last_hovered = None;
        }
        let pos = cursor.position_in(bounds);
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let next = pos.and_then(|p| match self.hit_test(state, bounds, p) {
                    Some(HitResult::Arc(a)) => Some(a.node_id),
                    _ => None,
                });
                if next != state.last_hovered {
                    state.last_hovered = next;
                    return Some(Action::publish(SunburstEvent::Hover(next)));
                }
                None
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.last_hovered.is_some() {
                    state.last_hovered = None;
                    return Some(Action::publish(SunburstEvent::Hover(None)));
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = pos?;
                match self.hit_test(state, bounds, p)? {
                    HitResult::Center => {
                        if self.can_zoom_out {
                            Some(Action::publish(SunburstEvent::ClickCenterUp).and_capture())
                        } else {
                            None
                        }
                    }
                    HitResult::Arc(a) => {
                        if (a.flags & RECT_FLAG_DIR) != 0 {
                            Some(
                                Action::publish(SunburstEvent::ClickFolder(a.node_id))
                                    .and_capture(),
                            )
                        } else {
                            Some(Action::publish(SunburstEvent::ClickFile(a.node_id)).and_capture())
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let p = pos?;
                if let HitResult::Arc(a) = self.hit_test(state, bounds, p)? {
                    return Some(
                        Action::publish(SunburstEvent::RightClick(a.node_id)).and_capture(),
                    );
                }
                None
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let _ = self.ensure_layout(state, bounds);
        if let Some(p) = cursor.position_in(bounds) {
            if let Some(hit) = self.hit_test(state, bounds, p) {
                return match hit {
                    HitResult::Center if self.can_zoom_out => mouse::Interaction::Pointer,
                    HitResult::Arc(_) => mouse::Interaction::Pointer,
                    _ => mouse::Interaction::default(),
                };
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let _ = self.ensure_layout(state, bounds);
        let t = self.theme;
        let (center, max_r, inner_hub, ring_w) = Self::geometry_params(bounds);
        let dial_inner = max_r * 0.93;
        let dial_outer = max_r * 0.99;

        // === LAYER 1: GPU-CACHED STATIC HALO + 120-TICK DIAL + LUMINOUS RINGS ===
        let base_geom = state.base_cache.draw(renderer, bounds.size(), |frame| {
            if !t.is_lite {
                let halo_scale = if t.is_dark { 1.0 } else { 0.42 };
                for (offset_x, offset_y, col, rad_mult, alpha) in [
                    (max_r * 0.28, -max_r * 0.22, t.accent_from, 0.92, 0.055),
                    (max_r * 0.22, max_r * 0.30, t.accent_to, 0.85, 0.045),
                    (-max_r * 0.30, max_r * 0.16, t.accent_lobe3, 0.88, 0.050),
                ] {
                    let halo_center = Point::new(center.x + offset_x, center.y + offset_y);
                    for step in 0..4 {
                        let f = 1.0 - step as f32 * 0.2;
                        let c = Path::circle(halo_center, max_r * rad_mult * f);
                        frame.fill(
                            &c,
                            with_alpha(col, alpha * halo_scale * (0.4 + step as f32 * 0.2)),
                        );
                    }
                }
            }

            let dial_ink = if t.is_dark {
                Color::WHITE
            } else {
                Color::from_rgb(0.055, 0.145, 0.300)
            };

            frame.stroke(
                &Path::circle(center, dial_outer),
                Stroke::default()
                    .with_color(with_alpha(dial_ink, if t.is_dark { 0.12 } else { 0.20 }))
                    .with_width(1.0),
            );
            frame.stroke(
                &Path::circle(center, dial_inner),
                Stroke::default()
                    .with_color(with_alpha(dial_ink, if t.is_dark { 0.07 } else { 0.12 }))
                    .with_width(1.0),
            );

            let ticks = 120;
            for i in 0..ticks {
                let ang = (i as f32 / ticks as f32) * TAU - FRAC_PI_2;
                let major = i % 10 == 0;
                let r0 = if major {
                    dial_inner - 3.0
                } else {
                    dial_inner + 1.0
                };
                let r1 = dial_outer;
                let p0 = Point::new(center.x + ang.cos() * r0, center.y + ang.sin() * r0);
                let p1 = Point::new(center.x + ang.cos() * r1, center.y + ang.sin() * r1);
                let tick_alpha = if t.is_dark {
                    if major {
                        0.26
                    } else {
                        0.09
                    }
                } else if major {
                    0.40
                } else {
                    0.16
                };
                frame.stroke(
                    &Path::line(p0, p1),
                    Stroke::default()
                        .with_color(with_alpha(dial_ink, tick_alpha))
                        .with_width(if major { 1.25 } else { 0.8 }),
                );
            }

            for d in 0..=4 {
                frame.stroke(
                    &Path::circle(center, inner_hub + d as f32 * ring_w),
                    Stroke::default()
                        .with_color(with_alpha(dial_ink, if t.is_dark { 0.055 } else { 0.10 }))
                        .with_width(1.0),
                );
            }

            let data = state.layout.borrow();
            for ca in &data.arcs {
                let a = ca.arc;
                let span = a.end_angle - a.start_angle;
                let gap_rad = (0.012_f32 / (a.depth as f32 * 0.75)).min(span * 0.22);
                let s_a = a.start_angle + gap_rad * 0.5;
                let e_a = a.end_angle - gap_rad * 0.5;
                if e_a <= s_a + 0.002 {
                    continue;
                }

                let r0 = inner_hub + (a.depth - 1) as f32 * ring_w + 2.5;
                let r1 = inner_hub + a.depth as f32 * ring_w - 2.5;
                let base_alpha = if t.is_dark {
                    match a.depth {
                        1 => 0.48,
                        2 => 0.37,
                        3 => 0.28,
                        _ => 0.21,
                    }
                } else {
                    match a.depth {
                        1 => 0.68,
                        2 => 0.54,
                        3 => 0.42,
                        _ => 0.30,
                    }
                };
                let wedge = build_ring_wedge_path(center, r0, r1, s_a, e_a);
                frame.fill(&wedge, with_alpha(ca.color, base_alpha));
                frame.stroke(
                    &wedge,
                    Stroke::default()
                        .with_color(with_alpha(
                            ca.color,
                            (if t.is_dark { 0.68 } else { 0.85 }) - (a.depth - 1) as f32 * 0.10,
                        ))
                        .with_width(1.1),
                );

                if a.depth == 1 && span > 0.22 {
                    let accent_arc = build_arc_stroke_path(center, dial_outer + 3.0, s_a, e_a);
                    frame.stroke(
                        &accent_arc,
                        Stroke::default()
                            .with_color(with_alpha(ca.color, if t.is_dark { 0.62 } else { 0.80 }))
                            .with_width(2.0),
                    );
                }
            }
        });

        // === LAYER 2: LIGHTWEIGHT DYNAMIC HOVER GLOW + CENTER TELEMETRY HUB ===
        let mut overlay = Frame::new(renderer, bounds.size());

        if let Some(hid) = self.hovered_id {
            let data = state.layout.borrow();
            if let Some(ca) = data.arcs.iter().find(|x| x.arc.node_id == hid) {
                let a = ca.arc;
                let span = a.end_angle - a.start_angle;
                let gap_rad = (0.012_f32 / (a.depth as f32 * 0.75)).min(span * 0.22);
                let s_a = a.start_angle + gap_rad * 0.5;
                let e_a = a.end_angle - gap_rad * 0.5;
                if e_a > s_a + 0.002 {
                    let r0 = inner_hub + (a.depth - 1) as f32 * ring_w + 2.5;
                    let r1 = inner_hub + a.depth as f32 * ring_w - 2.5;
                    let wedge = build_ring_wedge_path(center, r0, r1, s_a, e_a);
                    overlay.stroke(
                        &wedge,
                        Stroke::default()
                            .with_color(with_alpha(ca.color, 0.42))
                            .with_width(6.0),
                    );
                    overlay.fill(
                        &wedge,
                        with_alpha(ca.color, if t.is_dark { 0.68 } else { 0.86 }),
                    );
                    overlay.stroke(
                        &wedge,
                        Stroke::default().with_color(ca.color).with_width(2.0),
                    );
                    if a.depth == 1 && span > 0.15 {
                        let accent_arc = build_arc_stroke_path(center, dial_outer + 3.0, s_a, e_a);
                        overlay.stroke(
                            &accent_arc,
                            Stroke::default()
                                .with_color(with_alpha(ca.color, 0.98))
                                .with_width(3.2),
                        );
                    }
                }
            }
        }

        // Frosted Center Hub (adapts cleanly to dark & light modes for WCAG AAA typography)
        let hub_r = inner_hub - 5.0;
        let hub_fill = if t.is_dark {
            Color::from_rgba(0.045, 0.068, 0.120, 0.95)
        } else {
            Color::from_rgba(0.975, 0.988, 1.0, 0.95)
        };
        let hub_border = if t.is_dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            Color::from_rgba(0.055, 0.165, 0.360, 0.22)
        };
        overlay.fill(&Path::circle(center, hub_r), hub_fill);
        overlay.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(hub_border).with_width(1.25),
        );

        let display_id = self
            .hovered_id
            .filter(|&id| (id as usize) < self.arena.nodes.len())
            .unwrap_or(
                self.root_id
                    .min((self.arena.nodes.len().saturating_sub(1)) as u32),
            );
        let Some(node) = self.arena.nodes.get(display_id as usize) else {
            return vec![base_geom, overlay.into_geometry()];
        };
        let Some(root_node) = self.arena.nodes.get(self.root_id as usize) else {
            return vec![base_geom, overlay.into_geometry()];
        };

        let bytes = node.effective_size(self.use_logical);
        let root_total = root_node.effective_size(self.use_logical).max(1);

        // Real proportional progress arc inside center hub!
        let ring_ratio: f32 = if self.hovered_id.is_some() {
            (bytes as f64 / root_total as f64).clamp(0.02, 1.0) as f32
        } else if let (Some(free), Some(total)) = (self.drive_free_bytes, self.drive_total_bytes) {
            if self.root_id == 0 && total > 0 {
                (total.saturating_sub(free) as f64 / total as f64).clamp(0.02, 1.0) as f32
            } else {
                let top_total = self.arena.nodes[0].effective_size(self.use_logical).max(1);
                (bytes as f64 / top_total as f64).clamp(0.02, 1.0) as f32
            }
        } else {
            let top_total = self.arena.nodes[0].effective_size(self.use_logical).max(1);
            (bytes as f64 / top_total as f64).clamp(0.02, 1.0) as f32
        };

        let ring_color = if ring_ratio > 0.88 && self.hovered_id.is_none() && self.root_id == 0 {
            t.danger
        } else {
            t.accent_from
        };
        let progress_arc = build_arc_stroke_path(
            center,
            hub_r - 7.0,
            -FRAC_PI_2,
            -FRAC_PI_2 + TAU * ring_ratio,
        );
        overlay.stroke(
            &progress_arc,
            Stroke::default()
                .with_color(with_alpha(ring_color, 0.86))
                .with_width(2.6),
        );

        let title_max = ((hub_r * 0.24) as usize).clamp(11, 20);
        let raw_name = self.arena.node_name(display_id);
        let title_str = if raw_name.chars().count() > title_max {
            format!(
                "{}…",
                raw_name
                    .chars()
                    .take(title_max.saturating_sub(1))
                    .collect::<String>()
            )
        } else {
            raw_name.to_string()
        };

        let subtitle = if self.hovered_id.is_some() {
            let pct = (bytes as f64 / root_total as f64) * 100.0;
            if node.is_dir() {
                format!(
                    "{pct:.1}% · {} {}",
                    format_count(node.desc_files as u64),
                    self.lang.t("tệp", "files")
                )
            } else {
                format!("{pct:.1}%")
            }
        } else if let (Some(free), Some(total)) = (self.drive_free_bytes, self.drive_total_bytes) {
            if self.root_id == 0 {
                format!(
                    "{} {} / {}",
                    format_bytes(free),
                    self.lang.t("trống", "free"),
                    format_bytes(total)
                )
            } else {
                format!(
                    "{} {}",
                    format_count(node.desc_files as u64),
                    self.lang.t("tệp", "files")
                )
            }
        } else {
            format!(
                "{} {}",
                format_count(node.desc_files as u64),
                self.lang.t("tệp", "files")
            )
        };

        let name_color = if (node.flags & FLAG_DEV_ARTIFACT) != 0 {
            t.warn_text
        } else {
            t.text_secondary
        };

        let name_size = (hub_r * 0.145).clamp(10.0, 13.0);
        let val_size = (hub_r * 0.265).clamp(14.5, 28.0);
        let sub_size = (hub_r * 0.125).clamp(9.0, 11.0);
        let up_size = (hub_r * 0.115).clamp(8.5, 10.5);
        let name_dy = (hub_r * 0.34).clamp(16.0, 25.0);
        let sub_dy = (hub_r * 0.35).clamp(16.0, 26.0);
        let up_dy = (hub_r * 0.56).clamp(27.0, 44.0);

        overlay.fill_text(Text {
            content: title_str,
            position: Point::new(center.x, center.y - name_dy),
            color: name_color,
            size: iced::Pixels(name_size),
            font: INTER_MEDIUM,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        overlay.fill_text(Text {
            content: format_bytes(bytes),
            position: Point::new(center.x, center.y + 1.0),
            color: t.text_primary,
            size: iced::Pixels(val_size),
            font: MONO_MEDIUM,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        overlay.fill_text(Text {
            content: subtitle,
            position: Point::new(center.x, center.y + sub_dy),
            color: t.text_muted,
            size: iced::Pixels(sub_size),
            font: MONO_MEDIUM,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        if self.can_zoom_out && self.hovered_id.is_none() && hub_r >= 52.0 {
            overlay.fill_text(Text {
                content: self.lang.t("↑ Lên cấp cha", "↑ Parent folder").to_string(),
                position: Point::new(center.x, center.y + up_dy),
                color: t.accent_text,
                size: iced::Pixels(up_size),
                font: INTER_MEDIUM,
                align_x: iced::widget::text::Alignment::Center,
                align_y: Alignment::Center.into(),
                ..Text::default()
            });
        }

        vec![base_geom, overlay.into_geometry()]
    }
}

/// A single concentric luminous arc rendered inside [`OverviewSunburst`].
#[derive(Debug, Clone)]
pub struct OverviewRing {
    /// Fill fraction (`0.0..=1.0`) around the concentric ring track.
    pub fraction: f32,
    /// Start offset in turns (`0.0..1.0`, measured clockwise from 12 o'clock).
    pub start_turn: f32,
    /// Primary Mint Cleanse / semantic ring stroke color.
    pub color: Color,
}

/// MinDesign v3.2 Option 1 (Spatial Bento) — Signature 120-Tick Radial Sunburst
/// storage/reclaimable overview dial in Mint Cleanse (`#14B8A6 -> #34D399 -> #38BDF8`)
/// with tabular `JetBrains Mono` center readout.
pub struct OverviewSunburst<Message> {
    pub rings: Vec<OverviewRing>,
    pub center_value: String,
    pub center_label: String,
    pub center_meta: Option<String>,
    pub theme: StudioTheme,
    pub on_press: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct OverviewCacheKey {
    width: u32,
    height: u32,
    theme_mode: u8,
    rings_sig: u64,
    center_value: String,
    center_label: String,
    center_meta: Option<String>,
}

#[derive(Default)]
pub struct OverviewSunburstState {
    cache: Cache,
    last_key: RefCell<OverviewCacheKey>,
}

fn hash_overview_rings(rings: &[OverviewRing]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for r in rings.iter().take(4) {
        r.fraction.to_bits().hash(&mut h);
        r.start_turn.to_bits().hash(&mut h);
        r.color.r.to_bits().hash(&mut h);
        r.color.g.to_bits().hash(&mut h);
        r.color.b.to_bits().hash(&mut h);
        r.color.a.to_bits().hash(&mut h);
    }
    h.finish()
}

impl<Message: Clone> canvas::Program<Message> for OverviewSunburst<Message> {
    type State = OverviewSunburstState;

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.position_in(bounds).is_some() {
                if let Some(ref msg) = self.on_press {
                    return Some(Action::publish(msg.clone()).and_capture());
                }
            }
        }
        None
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.on_press.is_some() && cursor.position_in(bounds).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let t = self.theme;
        let key = OverviewCacheKey {
            width: bounds.width.round() as u32,
            height: bounds.height.round() as u32,
            theme_mode: theme_mode_id(t.palette.mode),
            rings_sig: hash_overview_rings(&self.rings),
            center_value: self.center_value.clone(),
            center_label: self.center_label.clone(),
            center_meta: self.center_meta.clone(),
        };
        {
            let mut last = state.last_key.borrow_mut();
            if *last != key {
                *last = key;
                state.cache.clear();
            }
        }

        let geom = state.cache.draw(renderer, bounds.size(), |frame| {
            let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
            let max_r = (bounds.width.min(bounds.height) * 0.45).max(58.0);
            let dial_inner = max_r * 0.92;
            let dial_outer = max_r * 0.99;
            let inner_hub = max_r * 0.40;
            let ring_outer_limit = max_r * 0.87;

            // Ambient Mint Cleanse aurora glow behind dial (skipped in Optical Lite)
            if !t.is_lite {
                let halo_scale = if t.is_dark { 1.0 } else { 0.36 };
                for (ox, oy, col, rm, alpha) in [
                    (max_r * 0.22, -max_r * 0.18, t.accent_from, 0.90, 0.055),
                    (-max_r * 0.20, max_r * 0.22, t.accent_to, 0.84, 0.045),
                    (max_r * 0.14, max_r * 0.24, t.accent_lobe3, 0.82, 0.045),
                ] {
                    let hc = Point::new(center.x + ox, center.y + oy);
                    for step in 0..4 {
                        let f = 1.0 - step as f32 * 0.2;
                        frame.fill(
                            &Path::circle(hc, max_r * rm * f),
                            with_alpha(col, alpha * halo_scale * (0.4 + step as f32 * 0.2)),
                        );
                    }
                }
            }

            // 120-Tick Radial Precision Dial
            let dial_ink = if t.is_dark {
                Color::WHITE
            } else {
                Color::from_rgb(0.055, 0.145, 0.300)
            };
            frame.stroke(
                &Path::circle(center, dial_outer),
                Stroke::default()
                    .with_color(with_alpha(dial_ink, if t.is_dark { 0.10 } else { 0.18 }))
                    .with_width(1.0),
            );
            let ticks = 120usize;
            for i in 0..ticks {
                let ang = (i as f32 / ticks as f32) * TAU - FRAC_PI_2;
                let major = i % 10 == 0;
                let r0 = if major {
                    dial_inner - 2.5
                } else {
                    dial_inner + 1.5
                };
                let r1 = dial_outer;
                let p0 = Point::new(center.x + ang.cos() * r0, center.y + ang.sin() * r0);
                let p1 = Point::new(center.x + ang.cos() * r1, center.y + ang.sin() * r1);
                let tick_alpha = if t.is_dark {
                    if major {
                        0.28
                    } else {
                        0.09
                    }
                } else if major {
                    0.42
                } else {
                    0.15
                };
                frame.stroke(
                    &Path::line(p0, p1),
                    Stroke::default()
                        .with_color(with_alpha(dial_ink, tick_alpha))
                        .with_width(if major { 1.25 } else { 0.8 }),
                );
            }

            // Concentric rounded-cap luminous Mint Cleanse rings
            let count = self.rings.len().clamp(1, 4);
            let usable_span = (ring_outer_limit - inner_hub - 8.0).max(20.0);
            let step = usable_span / count as f32;
            let stroke_w = (step * 0.56).clamp(7.0, 14.0);

            for (idx, ring) in self.rings.iter().take(4).enumerate() {
                let radius = ring_outer_limit - step * (idx as f32 + 0.5);
                // Subtle recessed circular track
                frame.stroke(
                    &Path::circle(center, radius),
                    Stroke::default()
                        .with_color(with_alpha(dial_ink, if t.is_dark { 0.075 } else { 0.11 }))
                        .with_width(stroke_w),
                );

                let frac = ring.fraction.clamp(0.0, 0.96);
                if frac > 0.008 {
                    let start_a = -FRAC_PI_2 + ring.start_turn * TAU;
                    let end_a = start_a + (frac * TAU).max(0.12);
                    let arc_path = build_arc_stroke_path(center, radius, start_a, end_a);
                    if !t.is_lite {
                        frame.stroke(
                            &arc_path,
                            Stroke::default()
                                .with_color(with_alpha(
                                    ring.color,
                                    if t.is_dark { 0.22 } else { 0.16 },
                                ))
                                .with_width(stroke_w + 6.0)
                                .with_line_cap(canvas::LineCap::Round),
                        );
                    }
                    frame.stroke(
                        &arc_path,
                        Stroke::default()
                            .with_color(with_alpha(ring.color, if t.is_dark { 0.94 } else { 0.88 }))
                            .with_width(stroke_w)
                            .with_line_cap(canvas::LineCap::Round),
                    );
                }
            }

            // Frosted Center Telemetry Hub
            let hub_r = inner_hub - 3.0;
            let hub_fill = if t.is_dark {
                Color::from_rgba(0.042, 0.066, 0.120, 0.92)
            } else {
                Color::from_rgba(0.975, 0.990, 1.0, 0.94)
            };
            let hub_border = if t.is_dark {
                with_alpha(t.accent_from, 0.34)
            } else {
                Color::from_rgba(0.055, 0.165, 0.360, 0.22)
            };
            frame.fill(&Path::circle(center, hub_r), hub_fill);
            frame.stroke(
                &Path::circle(center, hub_r),
                Stroke::default().with_color(hub_border).with_width(1.25),
            );

            let val_size = (hub_r * 0.31).clamp(15.0, 29.0);
            let lbl_size = (hub_r * 0.13).clamp(8.5, 11.0);
            let meta_size = (hub_r * 0.115).clamp(8.0, 10.0);
            let val_dy = (hub_r * 0.12).clamp(6.0, 10.0);
            let lbl_dy = (hub_r * 0.27).clamp(13.0, 20.0);
            let meta_dy = (hub_r * 0.50).clamp(24.0, 36.0);

            frame.fill_text(Text {
                content: self.center_value.clone(),
                position: Point::new(center.x, center.y - val_dy),
                color: t.text_primary,
                size: iced::Pixels(val_size),
                font: MONO_MEDIUM,
                align_x: iced::widget::text::Alignment::Center,
                align_y: Alignment::Center.into(),
                ..Text::default()
            });

            frame.fill_text(Text {
                content: self.center_label.clone(),
                position: Point::new(center.x, center.y + lbl_dy),
                color: t.text_secondary,
                size: iced::Pixels(lbl_size),
                font: DISPLAY_BOLD,
                align_x: iced::widget::text::Alignment::Center,
                align_y: Alignment::Center.into(),
                ..Text::default()
            });

            if let Some(ref meta) = self.center_meta {
                if hub_r >= 46.0 {
                    frame.fill_text(Text {
                        content: meta.clone(),
                        position: Point::new(center.x, center.y + meta_dy),
                        color: t.accent_text,
                        size: iced::Pixels(meta_size),
                        font: MONO_MEDIUM,
                        align_x: iced::widget::text::Alignment::Center,
                        align_y: Alignment::Center.into(),
                        ..Text::default()
                    });
                }
            }
        });

        vec![geom]
    }
}
