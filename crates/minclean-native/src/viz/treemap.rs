use crate::i18n::format_bytes;
use crate::theme::{
    category_color, theme_mode_id, with_alpha, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use iced::border;
use iced::mouse;
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Alignment, Color, Point, Rectangle, Renderer, Size, Theme};
use minclean_core::scanner::arena::FileArena;
use minclean_core::scanner::layout::{
    compute_treemap, TreemapRect, RECT_FLAG_CONTAINER, RECT_FLAG_DEV_ARTIFACT, RECT_FLAG_DIR,
};
use minstudio_ui::StudioTheme;
use std::cell::RefCell;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum TreemapEvent {
    Hover(Option<u32>),
    ClickFolder(u32),
    ClickFile(u32),
    RightClick(u32),
}

pub struct StudioTreemap {
    pub arena: Arc<FileArena>,
    pub root_id: u32,
    pub use_logical: bool,
    pub hovered_id: Option<u32>,
    pub theme: StudioTheme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TreemapKey {
    arena_ptr: usize,
    arena_gen: u64,
    root_id: u32,
    use_logical: bool,
    width: u32,
    height: u32,
    theme_mode: u8,
    backdrop_active: bool,
    is_translucent: bool,
}

#[derive(Default)]
struct TreemapLayoutData {
    key: TreemapKey,
    rects: Vec<TreemapRect>,
}

#[derive(Default)]
pub struct TreemapCanvasState {
    layout: RefCell<TreemapLayoutData>,
    base_cache: Cache,
    last_hovered: Option<u32>,
    last_cursor: Option<Point>,
}

impl TreemapCanvasState {
    /// Ensures cached layout rects match the current view. Returns `true` if the underlying
    /// arena/generation/root changed (so caller can clear stale hover state).
    fn ensure_rects(
        &self,
        arena: &Arc<FileArena>,
        root_id: u32,
        bounds: Rectangle,
        use_logical: bool,
        theme: StudioTheme,
    ) -> bool {
        let key = TreemapKey {
            arena_ptr: Arc::as_ptr(arena) as usize,
            arena_gen: arena.generation,
            root_id,
            use_logical,
            width: bounds.width.round() as u32,
            height: bounds.height.round() as u32,
            theme_mode: theme_mode_id(theme.palette.mode),
            backdrop_active: theme.backdrop_active,
            is_translucent: theme.is_translucent,
        };
        let mut data = self.layout.borrow_mut();
        if data.key == key {
            return false;
        }
        let tree_changed = data.key.arena_ptr != key.arena_ptr
            || data.key.arena_gen != key.arena_gen
            || data.key.root_id != key.root_id;
        data.rects = compute_treemap(
            arena,
            root_id,
            bounds.width,
            bounds.height,
            3,
            use_logical,
            2800,
        );
        data.key = key;
        self.base_cache.clear();
        tree_changed
    }

    fn hit_test(&self, p: Point) -> Option<TreemapRect> {
        let data = self.layout.borrow();
        for r in data.rects.iter().rev() {
            if p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h {
                return Some(*r);
            }
        }
        None
    }
}

impl canvas::Program<TreemapEvent> for StudioTreemap {
    type State = TreemapCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<TreemapEvent>> {
        if state.ensure_rects(
            &self.arena,
            self.root_id,
            bounds,
            self.use_logical,
            self.theme,
        ) {
            state.last_hovered = None;
        }
        let pos = cursor.position_in(bounds);

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.last_cursor = pos;
                let next = pos.and_then(|p| state.hit_test(p)).map(|r| r.node_id);
                if next != state.last_hovered {
                    state.last_hovered = next;
                    return Some(Action::publish(TreemapEvent::Hover(next)));
                }
                None
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.last_cursor = None;
                if state.last_hovered.is_some() {
                    state.last_hovered = None;
                    return Some(Action::publish(TreemapEvent::Hover(None)));
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let hit = state.hit_test(pos?)?;
                if (hit.flags & RECT_FLAG_DIR) != 0 {
                    Some(Action::publish(TreemapEvent::ClickFolder(hit.node_id)).and_capture())
                } else {
                    Some(Action::publish(TreemapEvent::ClickFile(hit.node_id)).and_capture())
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let hit = state.hit_test(pos?)?;
                Some(Action::publish(TreemapEvent::RightClick(hit.node_id)).and_capture())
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
        let _ = state.ensure_rects(
            &self.arena,
            self.root_id,
            bounds,
            self.use_logical,
            self.theme,
        );
        if cursor
            .position_in(bounds)
            .and_then(|p| state.hit_test(p))
            .is_some()
        {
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
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let t = self.theme;
        let _ = state.ensure_rects(&self.arena, self.root_id, bounds, self.use_logical, t);

        // === LAYER 1: GPU-CACHED STATIC 2.5D CUSHION TREEMAP TILES ===
        let base_geom = state.base_cache.draw(renderer, bounds.size(), |frame| {
            let live_glass = t.is_translucent && t.backdrop_active;
            let canvas_bg = if t.is_dark {
                Color::from_rgba(0.032, 0.048, 0.090, if live_glass { 0.64 } else { 0.94 })
            } else {
                Color::from_rgba(0.885, 0.928, 0.985, if live_glass { 0.68 } else { 0.94 })
            };
            let bg_path =
                Path::rounded_rectangle(Point::ORIGIN, bounds.size(), border::Radius::from(16.0));
            frame.fill(&bg_path, canvas_bg);
            frame.stroke(
                &bg_path,
                Stroke::default()
                    .with_color(t.border_hairline)
                    .with_width(1.0),
            );

            let data = state.layout.borrow();
            for r in &data.rects {
                let is_container = (r.flags & RECT_FLAG_CONTAINER) != 0;
                let is_dev = (r.flags & RECT_FLAG_DEV_ARTIFACT) != 0;

                let pad = if is_container { 1.5 } else { 2.0 };
                let w = (r.w - pad * 2.0).max(1.0);
                let h = (r.h - pad * 2.0).max(1.0);
                let origin = Point::new(r.x + pad, r.y + pad);
                let radius = border::Radius::from(if is_container { 8.0 } else { 6.0 });

                if is_container {
                    let box_path = Path::rounded_rectangle(origin, Size::new(w, h), radius);
                    frame.fill(
                        &box_path,
                        if is_dev {
                            with_alpha(t.warn, if t.is_dark { 0.14 } else { 0.16 })
                        } else if t.is_dark {
                            Color::from_rgba(0.068, 0.092, 0.152, 0.88)
                        } else {
                            Color::from_rgba(0.968, 0.984, 1.0, 0.90)
                        },
                    );
                    frame.stroke(
                        &box_path,
                        Stroke::default()
                            .with_color(if is_dev {
                                with_alpha(t.warn, 0.52)
                            } else if t.is_dark {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                            } else {
                                Color::from_rgba(0.055, 0.165, 0.360, 0.20)
                            })
                            .with_width(1.0),
                    );

                    if w >= 72.0 {
                        let name = self.arena.node_name(r.node_id);
                        let sz = self
                            .arena
                            .nodes
                            .get(r.node_id as usize)
                            .map(|n| n.effective_size(self.use_logical))
                            .unwrap_or(0);
                        let max_chars = ((w - 16.0) / 6.5).max(4.0) as usize;
                        let label = format!("{} · {}", name, format_bytes(sz));
                        let clipped = if label.chars().count() > max_chars {
                            format!(
                                "{}…",
                                label
                                    .chars()
                                    .take(max_chars.saturating_sub(1))
                                    .collect::<String>()
                            )
                        } else {
                            label
                        };
                        frame.fill_text(Text {
                            content: clipped,
                            position: Point::new(origin.x + 7.0, origin.y + 8.5),
                            color: if is_dev {
                                t.warn_text
                            } else {
                                t.text_secondary
                            },
                            size: iced::Pixels(10.5),
                            font: INTER_SEMIBOLD,
                            align_y: Alignment::Center.into(),
                            ..Text::default()
                        });
                    }
                    continue;
                }

                let base = if is_dev {
                    t.warn
                } else {
                    category_color(r.category, t.is_dark)
                };
                let tile_path = Path::rounded_rectangle(origin, Size::new(w, h), radius);

                // 2.5D Cushion gradient tuned for WCAG AA >= 4.5:1 tile label legibility in both dark & light modes
                let grad = if t.is_dark {
                    canvas::gradient::Linear::new(origin, Point::new(origin.x + w, origin.y + h))
                        .add_stop(
                            0.0,
                            Color::from_rgba(
                                base.r * 0.56 + 0.04,
                                base.g * 0.56 + 0.05,
                                base.b * 0.56 + 0.08,
                                0.86,
                            ),
                        )
                        .add_stop(
                            1.0,
                            Color::from_rgba(
                                base.r * 0.24 + 0.02,
                                base.g * 0.24 + 0.03,
                                base.b * 0.30 + 0.06,
                                0.92,
                            ),
                        )
                } else {
                    // Luminous frosted pastel cushion for crisp dark ink typography (>= 9:1 contrast)
                    canvas::gradient::Linear::new(origin, Point::new(origin.x + w, origin.y + h))
                        .add_stop(
                            0.0,
                            Color::from_rgba(
                                0.84 + base.r * 0.16,
                                0.86 + base.g * 0.14,
                                0.90 + base.b * 0.10,
                                0.96,
                            ),
                        )
                        .add_stop(
                            1.0,
                            Color::from_rgba(
                                0.66 + base.r * 0.30,
                                0.69 + base.g * 0.28,
                                0.74 + base.b * 0.24,
                                0.96,
                            ),
                        )
                };
                frame.fill(&tile_path, grad);

                if w > 18.0 && h > 14.0 {
                    frame.stroke(
                        &Path::line(
                            Point::new(origin.x + 5.0, origin.y + 1.2),
                            Point::new(origin.x + w - 5.0, origin.y + 1.2),
                        ),
                        Stroke::default()
                            .with_color(Color::from_rgba(
                                1.0,
                                1.0,
                                1.0,
                                if t.is_dark { 0.22 } else { 0.75 },
                            ))
                            .with_width(1.0),
                    );
                }

                frame.stroke(
                    &tile_path,
                    Stroke::default()
                        .with_color(with_alpha(base, if t.is_dark { 0.45 } else { 0.55 }))
                        .with_width(0.95),
                );

                if w >= 74.0 && h >= 28.0 {
                    let name = self.arena.node_name(r.node_id);
                    let max_chars = ((w - 14.0) / 6.8).max(3.0) as usize;
                    let clipped = if name.chars().count() > max_chars {
                        format!(
                            "{}…",
                            name.chars()
                                .take(max_chars.saturating_sub(1))
                                .collect::<String>()
                        )
                    } else {
                        name.to_string()
                    };
                    frame.fill_text(Text {
                        content: clipped,
                        position: Point::new(origin.x + 7.0, origin.y + 7.0),
                        color: t.text_primary,
                        size: iced::Pixels(11.0),
                        font: INTER_MEDIUM,
                        ..Text::default()
                    });
                    if h >= 42.0 {
                        let sz = self
                            .arena
                            .nodes
                            .get(r.node_id as usize)
                            .map(|n| n.effective_size(self.use_logical))
                            .unwrap_or(0);
                        frame.fill_text(Text {
                            content: format_bytes(sz),
                            position: Point::new(origin.x + 7.0, origin.y + 22.0),
                            color: t.text_secondary,
                            size: iced::Pixels(10.0),
                            font: MONO_MEDIUM,
                            ..Text::default()
                        });
                    }
                }
            }
        });

        // === LAYER 2: HOVER HIGHLIGHT & FLOATING GLASS TOOLTIP ===
        let mut overlay = Frame::new(renderer, bounds.size());
        if let Some(hid) = self.hovered_id {
            let data = state.layout.borrow();
            if let Some(r) = data.rects.iter().rev().find(|x| x.node_id == hid) {
                let is_container = (r.flags & RECT_FLAG_CONTAINER) != 0;
                let pad = if is_container { 1.5 } else { 2.0 };
                let w = (r.w - pad * 2.0).max(1.0);
                let h = (r.h - pad * 2.0).max(1.0);
                let origin = Point::new(r.x + pad, r.y + pad);
                let radius = border::Radius::from(if is_container { 8.0 } else { 6.0 });
                let box_path = Path::rounded_rectangle(origin, Size::new(w, h), radius);

                overlay.fill(&box_path, with_alpha(t.accent_from, 0.20));
                overlay.stroke(
                    &box_path,
                    Stroke::default().with_color(t.accent_from).with_width(2.2),
                );

                // Floating glass tooltip for any hovered tile (especially helpful for small/nested tiles!)
                if let Some(node) = self.arena.nodes.get(hid as usize) {
                    let name = self.arena.node_name(hid);
                    let sz = node.effective_size(self.use_logical);
                    let root_total = self
                        .arena
                        .nodes
                        .get(self.root_id as usize)
                        .map(|n| n.effective_size(self.use_logical).max(1))
                        .unwrap_or(1);
                    let pct = (sz as f64 / root_total as f64) * 100.0;
                    let line1 = if name.chars().count() > 30 {
                        format!("{}…", name.chars().take(29).collect::<String>())
                    } else {
                        name.to_string()
                    };
                    let line2 = format!("{} · {pct:.1}%", format_bytes(sz));

                    let tip_w = ((line1.chars().count().max(line2.chars().count()) as f32) * 7.4
                        + 26.0)
                        .clamp(148.0, 320.0);
                    let tip_h = 44.0_f32;
                    let anchor = cursor
                        .position_in(bounds)
                        .or(state.last_cursor)
                        .unwrap_or_else(|| Point::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
                    let tx = (anchor.x + 14.0).min((bounds.width - tip_w - 8.0).max(6.0));
                    let ty = if anchor.y + tip_h + 18.0 <= bounds.height {
                        anchor.y + 14.0
                    } else {
                        (anchor.y - tip_h - 10.0).max(6.0)
                    };

                    let tip_path = Path::rounded_rectangle(
                        Point::new(tx, ty),
                        Size::new(tip_w, tip_h),
                        border::Radius::from(10.0),
                    );
                    overlay.fill(
                        &tip_path,
                        if t.is_dark {
                            Color::from_rgba(0.042, 0.062, 0.115, 0.96)
                        } else {
                            Color::from_rgba(0.975, 0.988, 1.0, 0.97)
                        },
                    );
                    overlay.stroke(
                        &tip_path,
                        Stroke::default()
                            .with_color(t.accent_border)
                            .with_width(1.2),
                    );
                    overlay.fill_text(Text {
                        content: line1,
                        position: Point::new(tx + 10.0, ty + 14.0),
                        color: t.text_primary,
                        size: iced::Pixels(11.5),
                        font: INTER_SEMIBOLD,
                        align_y: Alignment::Center.into(),
                        ..Text::default()
                    });
                    overlay.fill_text(Text {
                        content: line2,
                        position: Point::new(tx + 10.0, ty + 31.0),
                        color: t.text_secondary,
                        size: iced::Pixels(10.5),
                        font: MONO_MEDIUM,
                        align_y: Alignment::Center.into(),
                        ..Text::default()
                    });
                }
            }
        }

        vec![base_geom, overlay.into_geometry()]
    }
}
