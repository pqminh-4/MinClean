use crate::i18n::format_bytes;
use crate::theme::{with_alpha, Palette, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::mouse;
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Alignment, Color, Point, Rectangle, Renderer, Size, Theme};
use minclean_core::scanner::arena::FileArena;
use minclean_core::scanner::layout::{
    compute_treemap, TreemapRect, RECT_FLAG_CONTAINER, RECT_FLAG_DEV_ARTIFACT, RECT_FLAG_DIR,
};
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
    pub palette: Palette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TreemapKey {
    arena_ptr: usize,
    arena_gen: u64,
    root_id: u32,
    use_logical: bool,
    is_dark: bool,
    width: u32,
    height: u32,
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
    fn ensure_rects(
        &self,
        arena: &Arc<FileArena>,
        root_id: u32,
        bounds: Rectangle,
        use_logical: bool,
        is_dark: bool,
    ) {
        let key = TreemapKey {
            arena_ptr: Arc::as_ptr(arena) as usize,
            arena_gen: arena.generation,
            root_id,
            use_logical,
            is_dark,
            width: bounds.width.round() as u32,
            height: bounds.height.round() as u32,
        };
        let mut data = self.layout.borrow_mut();
        if data.key == key {
            return;
        }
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
        state.ensure_rects(
            &self.arena,
            self.root_id,
            bounds,
            self.use_logical,
            self.palette.is_dark,
        );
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
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.position_in(bounds).is_some() {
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
        let p = self.palette;
        state.ensure_rects(
            &self.arena,
            self.root_id,
            bounds,
            self.use_logical,
            p.is_dark,
        );

        // === LAYER 1: GPU-CACHED STATIC TREEMAP TILES ===
        let base_geom = state.base_cache.draw(renderer, bounds.size(), |frame| {
            frame.fill(
                &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), border::Radius::from(13.0)),
                p.canvas_bg,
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
                            with_alpha(p.warm_amber, if p.is_dark { 0.10 } else { 0.12 })
                        } else {
                            p.canvas_container_bg
                        },
                    );
                    frame.stroke(
                        &box_path,
                        Stroke::default()
                            .with_color(if is_dev {
                                with_alpha(p.warm_amber, 0.45)
                            } else {
                                p.border_subtle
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
                                p.warm_amber
                            } else {
                                p.text_secondary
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
                    p.warm_amber
                } else {
                    p.category_color(r.category)
                };
                let tile_path = Path::rounded_rectangle(origin, Size::new(w, h), radius);

                let grad = if p.is_dark {
                    canvas::gradient::Linear::new(origin, Point::new(origin.x + w, origin.y + h))
                        .add_stop(0.0, with_alpha(base, 0.46))
                        .add_stop(
                            1.0,
                            with_alpha(
                                Color::from_rgb(base.r * 0.35, base.g * 0.35, base.b * 0.45),
                                0.72,
                            ),
                        )
                } else {
                    canvas::gradient::Linear::new(origin, Point::new(origin.x + w, origin.y + h))
                        .add_stop(0.0, with_alpha(base, 0.24))
                        .add_stop(1.0, with_alpha(base, 0.38))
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
                                if p.is_dark { 0.14 } else { 0.45 },
                            ))
                            .with_width(1.0),
                    );
                }

                frame.stroke(
                    &tile_path,
                    Stroke::default()
                        .with_color(with_alpha(base, if p.is_dark { 0.36 } else { 0.46 }))
                        .with_width(0.9),
                );

                if w >= 74.0 && h >= 28.0 {
                    // Composite tile top tint over canvas_bg to ensure WCAG AA contrast on warm_amber & bright tiles
                    let alpha = if p.is_dark { 0.46 } else { 0.28 };
                    let blended_bg = Color::from_rgb(
                        base.r * alpha + p.canvas_bg.r * (1.0 - alpha),
                        base.g * alpha + p.canvas_bg.g * (1.0 - alpha),
                        base.b * alpha + p.canvas_bg.b * (1.0 - alpha),
                    );
                    let tile_lum = crate::theme::relative_luminance(blended_bg);
                    let title_col = if tile_lum > 0.34 {
                        Color::from_rgb8(0x12, 0x1A, 0x18)
                    } else {
                        Color::from_rgb8(0xF6, 0xFA, 0xF8)
                    };
                    let sub_col = if tile_lum > 0.34 {
                        Color::from_rgb8(0x28, 0x37, 0x33)
                    } else {
                        Color::from_rgb8(0xDC, 0xE6, 0xE2)
                    };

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
                        color: title_col,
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
                            color: sub_col,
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

                overlay.fill(&box_path, with_alpha(p.sage_jade, 0.16));
                overlay.stroke(
                    &box_path,
                    Stroke::default().with_color(p.sage_jade).with_width(2.0),
                );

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
                    let line1 = if name.chars().count() > 36 {
                        format!("{}…", name.chars().take(35).collect::<String>())
                    } else {
                        name.to_string()
                    };
                    let line2 = format!("{} · {pct:.1}%", format_bytes(sz));

                    let tip_w = ((line1.chars().count().max(line2.chars().count()) as f32) * 6.8
                        + 24.0)
                        .clamp(140.0, 300.0);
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
                        border::Radius::from(9.0),
                    );
                    overlay.fill(&tip_path, p.bg_tooltip);
                    overlay.stroke(
                        &tip_path,
                        Stroke::default()
                            .with_color(with_alpha(p.sage_jade, 0.55))
                            .with_width(1.1),
                    );
                    overlay.fill_text(Text {
                        content: line1,
                        position: Point::new(tx + 10.0, ty + 14.0),
                        color: p.text_primary,
                        size: iced::Pixels(11.5),
                        font: INTER_SEMIBOLD,
                        align_y: Alignment::Center.into(),
                        ..Text::default()
                    });
                    overlay.fill_text(Text {
                        content: line2,
                        position: Point::new(tx + 10.0, ty + 31.0),
                        color: p.text_muted,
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
