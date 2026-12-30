use crate::i18n::{format_bytes, format_count, Lang};
use crate::theme::{with_alpha, Palette, INTER_BOLD, INTER_MEDIUM, MONO_MEDIUM};
use iced::mouse;
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Alignment, Color, Point, Rectangle, Renderer, Theme};
use minclean_core::scanner::arena::{FileArena, FLAG_DEV_ARTIFACT};
use minclean_core::scanner::layout::{
    compute_sunburst, SunburstArc, RECT_FLAG_DEV_ARTIFACT, RECT_FLAG_DIR,
};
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
/// so rank N ALWAYS has the exact same tone in both views (and adapts cleanly to Dark/Light).
pub fn branch_color_for_rank(p: Palette, rank: usize, is_dev: bool) -> Color {
    if is_dev {
        p.warm_amber
    } else {
        p.ring_color(rank)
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
    is_dark: bool,
    width: u32,
    height: u32,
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
    pub palette: Palette,
    pub drive_total_bytes: Option<u64>,
    pub drive_free_bytes: Option<u64>,
    pub can_zoom_out: bool,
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

    fn ensure_layout(&self, state: &SunburstCanvasState, bounds: Rectangle) {
        let key = SunburstKey {
            arena_ptr: Arc::as_ptr(&self.arena) as usize,
            arena_gen: self.arena.generation,
            root_id: self.root_id,
            use_logical: self.use_logical,
            is_dark: self.palette.is_dark,
            width: bounds.width.round() as u32,
            height: bounds.height.round() as u32,
        };

        let mut data = state.layout.borrow_mut();
        if data.key == key {
            return;
        }

        let raw_arcs = compute_sunburst(&self.arena, self.root_id, 4, self.use_logical, 1800);

        let mut branch_colors: HashMap<u32, Color> = HashMap::new();
        let mut depth1_rank = 0usize;
        for a in &raw_arcs {
            if a.depth == 1 {
                let col = branch_color_for_rank(
                    self.palette,
                    depth1_rank,
                    (a.flags & RECT_FLAG_DEV_ARTIFACT) != 0,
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
                    let mut found = self.palette.sage_jade;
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
        self.ensure_layout(state, bounds);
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
        self.ensure_layout(state, bounds);
        let p = self.palette;
        let (center, max_r, inner_hub, ring_w) = Self::geometry_params(bounds);
        let dial_inner = max_r * 0.93;
        let dial_outer = max_r * 0.99;

        let ink_base = if p.is_dark {
            Color::WHITE
        } else {
            Color::from_rgb8(0x16, 0x26, 0x20)
        };

        // === LAYER 1: GPU-CACHED PRECISION 120-TICK DIAL + DAISYDISK-INSPIRED RINGS ===
        let base_geom = state.base_cache.draw(renderer, bounds.size(), |frame| {
            frame.fill(
                &Path::circle(center, dial_outer),
                with_alpha(ink_base, if p.is_dark { 0.018 } else { 0.028 }),
            );

            frame.stroke(
                &Path::circle(center, dial_outer),
                Stroke::default()
                    .with_color(with_alpha(ink_base, if p.is_dark { 0.095 } else { 0.14 }))
                    .with_width(1.0),
            );
            frame.stroke(
                &Path::circle(center, dial_inner),
                Stroke::default()
                    .with_color(with_alpha(ink_base, if p.is_dark { 0.06 } else { 0.09 }))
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
                frame.stroke(
                    &Path::line(p0, p1),
                    Stroke::default()
                        .with_color(with_alpha(
                            ink_base,
                            if major {
                                if p.is_dark {
                                    0.22
                                } else {
                                    0.28
                                }
                            } else if p.is_dark {
                                0.08
                            } else {
                                0.11
                            },
                        ))
                        .with_width(if major { 1.2 } else { 0.8 }),
                );
            }

            for d in 0..=4 {
                frame.stroke(
                    &Path::circle(center, inner_hub + d as f32 * ring_w),
                    Stroke::default()
                        .with_color(with_alpha(ink_base, if p.is_dark { 0.045 } else { 0.075 }))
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
                let base_alpha = if p.is_dark {
                    match a.depth {
                        1 => 0.44,
                        2 => 0.34,
                        3 => 0.26,
                        _ => 0.19,
                    }
                } else {
                    match a.depth {
                        1 => 0.56,
                        2 => 0.42,
                        3 => 0.31,
                        _ => 0.22,
                    }
                };
                let wedge = build_ring_wedge_path(center, r0, r1, s_a, e_a);
                frame.fill(&wedge, with_alpha(ca.color, base_alpha));
                frame.stroke(
                    &wedge,
                    Stroke::default()
                        .with_color(with_alpha(ca.color, 0.72 - (a.depth - 1) as f32 * 0.1))
                        .with_width(1.1),
                );

                if a.depth == 1 && span > 0.22 {
                    let accent_arc = build_arc_stroke_path(center, dial_outer + 3.0, s_a, e_a);
                    frame.stroke(
                        &accent_arc,
                        Stroke::default()
                            .with_color(with_alpha(ca.color, 0.65))
                            .with_width(2.0),
                    );
                }
            }
        });

        // === LAYER 2: LIGHTWEIGHT DYNAMIC HOVER HIGHLIGHT + CENTER TELEMETRY HUB ===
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
                            .with_color(with_alpha(ca.color, 0.36))
                            .with_width(5.0),
                    );
                    overlay.fill(
                        &wedge,
                        with_alpha(ca.color, if p.is_dark { 0.65 } else { 0.76 }),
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

        // Tactile Center Hub (Dark Pine-Slate or Warm Porcelain)
        let hub_r = inner_hub - 5.0;
        overlay.fill(&Path::circle(center, hub_r), p.hub_bg);
        overlay.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(p.border_soft).with_width(1.2),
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

        let is_drive_critical = self.drive_total_bytes.is_some()
            && ring_ratio > 0.88
            && self.hovered_id.is_none()
            && self.root_id == 0;
        let ring_color = if is_drive_critical {
            p.muted_coral
        } else {
            p.sage_jade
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
                .with_color(with_alpha(ring_color, 0.84))
                .with_width(2.5),
        );

        let raw_name = self.arena.node_name(display_id);
        let title_str = if raw_name.chars().count() > 20 {
            format!("{}…", raw_name.chars().take(19).collect::<String>())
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
                if hub_r < 85.0 {
                    format!("{} / {}", format_bytes(free), format_bytes(total))
                } else {
                    format!(
                        "{} {} / {}",
                        format_bytes(free),
                        self.lang.t("trống", "free"),
                        format_bytes(total)
                    )
                }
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
            p.warm_amber
        } else {
            p.text_secondary
        };

        let sub_size = if hub_r < 85.0 { 9.5 } else { 11.0 };
        overlay.fill_text(Text {
            content: title_str,
            position: Point::new(center.x, center.y - 24.0),
            color: name_color,
            size: iced::Pixels(if hub_r < 85.0 { 11.5 } else { 13.0 }),
            font: INTER_MEDIUM,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        overlay.fill_text(Text {
            content: format_bytes(bytes),
            position: Point::new(center.x, center.y + 1.0),
            color: p.text_primary,
            size: iced::Pixels((hub_r * 0.28).clamp(16.0, 30.0)),
            font: INTER_BOLD,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        overlay.fill_text(Text {
            content: subtitle,
            position: Point::new(center.x, center.y + 25.0),
            color: p.text_muted,
            size: iced::Pixels(sub_size),
            font: MONO_MEDIUM,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Alignment::Center.into(),
            ..Text::default()
        });

        if self.can_zoom_out && self.hovered_id.is_none() {
            overlay.fill_text(Text {
                content: self.lang.t("↑ Lên cấp cha", "↑ Parent folder").to_string(),
                position: Point::new(center.x, center.y + 44.0),
                color: with_alpha(p.sage_jade, 0.90),
                size: iced::Pixels(10.5),
                font: INTER_MEDIUM,
                align_x: iced::widget::text::Alignment::Center,
                align_y: Alignment::Center.into(),
                ..Text::default()
            });
        }

        vec![base_geom, overlay.into_geometry()]
    }
}
