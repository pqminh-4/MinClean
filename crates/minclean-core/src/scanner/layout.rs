use super::arena::{FileArena, FLAG_DEV_ARTIFACT};
use std::cmp::Reverse;
use std::collections::VecDeque;

pub const RECT_FLAG_DIR: u8 = 1 << 0;
pub const RECT_FLAG_CONTAINER: u8 = 1 << 1;
pub const RECT_FLAG_DEV_ARTIFACT: u8 = 1 << 2;

#[derive(Debug, Clone, Copy)]
pub struct TreemapRect {
    pub node_id: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub category: u8,
    pub depth: u8,
    pub flags: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct SunburstArc {
    pub node_id: u32,
    pub start_angle: f32,
    pub end_angle: f32,
    pub size_ratio: f32,
    pub category: u8,
    pub depth: u8,
    pub flags: u8,
}

#[inline]
pub fn node_metric(arena: &FileArena, id: u32, use_logical: bool) -> u64 {
    let Some(n) = arena.nodes.get(id as usize) else {
        return 0;
    };
    if n.is_deleted() {
        return 0;
    }
    n.effective_size(use_logical)
}

/// Computes worst aspect ratio for a candidate row in Bruls-Huizing-van Wijk Squarified Treemap.
#[inline]
fn worst_ratio(row_areas: &[f64], side_len: f64) -> f64 {
    if row_areas.is_empty() || side_len <= 0.0 {
        return f64::INFINITY;
    }
    let sum: f64 = row_areas.iter().sum();
    if sum <= 0.0 {
        return f64::INFINITY;
    }
    let max_a = row_areas[0]; // row is guaranteed sorted descending
    let min_a = *row_areas.last().unwrap();
    if min_a <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = side_len * side_len;
    let sum2 = sum * sum;
    ((s2 * max_a) / sum2).max(sum2 / (s2 * min_a))
}

struct TreemapTask {
    parent_id: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    depth: u8,
}

/// Computes a Breadth-First (level-order) Squarified Treemap so depth-1 siblings always claim
/// their full visual footprint before deeper nested folders consume the `max_rects` budget.
pub fn compute_treemap(
    arena: &FileArena,
    root_id: u32,
    width: f32,
    height: f32,
    max_depth: u8,
    use_logical: bool,
    max_rects: usize,
) -> Vec<TreemapRect> {
    if (root_id as usize) >= arena.nodes.len() || width < 4.0 || height < 4.0 || max_rects == 0 {
        return Vec::new();
    }

    let clamped_max_depth = max_depth.clamp(1, 5);
    let mut out = Vec::with_capacity(max_rects.min(2048));
    let mut queue = VecDeque::with_capacity(64);
    queue.push_back(TreemapTask {
        parent_id: root_id,
        x: 0.0,
        y: 0.0,
        w: width as f64,
        h: height as f64,
        depth: 1,
    });

    let mut row_ids: Vec<u32> = Vec::with_capacity(32);
    let mut row_areas: Vec<f64> = Vec::with_capacity(32);

    while let Some(task) = queue.pop_front() {
        if task.w < 2.0 || task.h < 2.0 || out.len() >= max_rects {
            continue;
        }
        let children = arena.children_of(task.parent_id);
        if children.is_empty() {
            continue;
        }

        let mut weighted: Vec<(u32, u64)> = Vec::with_capacity(children.len().min(512));
        let mut total_weight: u64 = 0;

        for &cid in children {
            let w = node_metric(arena, cid, use_logical);
            if w > 0 {
                weighted.push((cid, w));
                total_weight = total_weight.saturating_add(w);
            }
        }
        if total_weight == 0 || weighted.is_empty() {
            continue;
        }

        // Always guarantee descending order so `worst_ratio` invariant holds even after deletions
        weighted.sort_unstable_by_key(|a| Reverse(a.1));

        let total_area = task.w * task.h;
        let scale = total_area / (total_weight as f64);

        let min_area = 2.5_f64;
        let mut items: Vec<(u32, f64)> = Vec::with_capacity(weighted.len());
        for (cid, w) in weighted {
            let a = (w as f64) * scale;
            if a >= min_area {
                items.push((cid, a));
            }
        }
        if items.is_empty() {
            continue;
        }

        let kept_area: f64 = items.iter().map(|x| x.1).sum();
        if kept_area > 0.0 && kept_area < total_area * 0.999 {
            let boost = total_area / kept_area;
            for item in &mut items {
                item.1 *= boost;
            }
        }

        let mut rx = task.x;
        let mut ry = task.y;
        let mut rw = task.w;
        let mut rh = task.h;
        let mut idx = 0usize;

        while idx < items.len() && rw >= 1.5 && rh >= 1.5 && out.len() < max_rects {
            row_ids.clear();
            row_areas.clear();

            let vertical_strip = rw >= rh;
            let side = if vertical_strip { rh } else { rw };

            row_ids.push(items[idx].0);
            row_areas.push(items[idx].1);
            idx += 1;

            let mut cur_worst = worst_ratio(&row_areas, side);

            while idx < items.len() {
                row_areas.push(items[idx].1);
                let next_worst = worst_ratio(&row_areas, side);
                if next_worst <= cur_worst {
                    row_ids.push(items[idx].0);
                    cur_worst = next_worst;
                    idx += 1;
                } else {
                    row_areas.pop();
                    break;
                }
            }

            let row_sum: f64 = row_areas.iter().sum();
            let strip_thickness = (row_sum / side).min(if vertical_strip { rw } else { rh });
            let mut cursor = if vertical_strip { ry } else { rx };

            for i in 0..row_ids.len() {
                if out.len() >= max_rects {
                    break;
                }
                let cid = row_ids[i];
                let area = row_areas[i];
                let span = if strip_thickness > 0.0 {
                    area / strip_thickness
                } else {
                    0.0
                };

                let (tx, ty, tw, th) = if vertical_strip {
                    let rect = (rx, cursor, strip_thickness, span.min(ry + rh - cursor));
                    cursor += span;
                    rect
                } else {
                    let rect = (cursor, ry, span.min(rx + rw - cursor), strip_thickness);
                    cursor += span;
                    rect
                };

                if tw < 1.5 || th < 1.5 {
                    continue;
                }

                let cn = &arena.nodes[cid as usize];
                let mut rflags = 0u8;
                if cn.is_dir() {
                    rflags |= RECT_FLAG_DIR;
                }
                if (cn.flags & FLAG_DEV_ARTIFACT) != 0 {
                    rflags |= RECT_FLAG_DEV_ARTIFACT;
                }

                let can_recurse = cn.is_dir()
                    && task.depth < clamped_max_depth
                    && !arena.children_of(cid).is_empty()
                    && tw >= 44.0
                    && th >= 36.0;

                if can_recurse {
                    rflags |= RECT_FLAG_CONTAINER;
                    out.push(TreemapRect {
                        node_id: cid,
                        x: tx as f32,
                        y: ty as f32,
                        w: tw as f32,
                        h: th as f32,
                        category: cn.category,
                        depth: task.depth,
                        flags: rflags,
                    });

                    let pad = 2.0;
                    let header_h = 18.0;
                    let ix = tx + pad;
                    let iy = ty + header_h;
                    let iw = tw - pad * 2.0;
                    let ih = th - header_h - pad;
                    if iw >= 8.0 && ih >= 8.0 {
                        queue.push_back(TreemapTask {
                            parent_id: cid,
                            x: ix,
                            y: iy,
                            w: iw,
                            h: ih,
                            depth: task.depth + 1,
                        });
                    }
                } else {
                    out.push(TreemapRect {
                        node_id: cid,
                        x: tx as f32,
                        y: ty as f32,
                        w: tw as f32,
                        h: th as f32,
                        category: cn.category,
                        depth: task.depth,
                        flags: rflags,
                    });
                }
            }

            if vertical_strip {
                rx += strip_thickness;
                rw = (rw - strip_thickness).max(0.0);
            } else {
                ry += strip_thickness;
                rh = (rh - strip_thickness).max(0.0);
            }
        }
    }

    out
}

struct SunburstTask {
    parent_id: u32,
    start_angle: f64,
    span_angle: f64,
    depth: u8,
}

/// Computes a Breadth-First (ring-by-ring) Radial Sunburst layout so inner rings (depth 1, 2)
/// are always emitted completely before outer rings consume `max_arcs`.
pub fn compute_sunburst(
    arena: &FileArena,
    root_id: u32,
    max_depth: u8,
    use_logical: bool,
    max_arcs: usize,
) -> Vec<SunburstArc> {
    if (root_id as usize) >= arena.nodes.len() || max_arcs == 0 {
        return Vec::new();
    }
    let root_total = node_metric(arena, root_id, use_logical) as f64;
    if root_total <= 0.0 {
        return Vec::new();
    }

    let clamped_max_depth = max_depth.clamp(1, 5);
    let mut out = Vec::with_capacity(max_arcs.min(512));
    let mut queue = VecDeque::with_capacity(64);
    queue.push_back(SunburstTask {
        parent_id: root_id,
        start_angle: -std::f64::consts::FRAC_PI_2,
        span_angle: std::f64::consts::TAU,
        depth: 1,
    });

    while let Some(task) = queue.pop_front() {
        if task.depth > clamped_max_depth || task.span_angle < 0.008 || out.len() >= max_arcs {
            continue;
        }
        let children = arena.children_of(task.parent_id);
        if children.is_empty() {
            continue;
        }

        let mut weighted: Vec<(u32, u64)> = Vec::new();
        let mut parent_sum: u64 = 0;
        for &cid in children {
            let w = node_metric(arena, cid, use_logical);
            if w > 0 {
                weighted.push((cid, w));
                parent_sum = parent_sum.saturating_add(w);
            }
        }
        if parent_sum == 0 {
            continue;
        }
        weighted.sort_unstable_by_key(|a| Reverse(a.1));

        let mut cur_angle = task.start_angle;
        for (cid, w) in weighted {
            if out.len() >= max_arcs {
                break;
            }
            let frac = (w as f64) / (parent_sum as f64);
            let child_span = task.span_angle * frac;
            if child_span < 0.007 {
                break;
            }
            let cn = &arena.nodes[cid as usize];
            let mut flags = 0u8;
            if cn.is_dir() {
                flags |= RECT_FLAG_DIR;
            }
            if (cn.flags & FLAG_DEV_ARTIFACT) != 0 {
                flags |= RECT_FLAG_DEV_ARTIFACT;
            }

            let end_angle = cur_angle + child_span;
            out.push(SunburstArc {
                node_id: cid,
                start_angle: cur_angle as f32,
                end_angle: end_angle as f32,
                size_ratio: ((w as f64) / root_total.max(1.0)) as f32,
                category: cn.category,
                depth: task.depth,
                flags,
            });

            if cn.is_dir() && task.depth < clamped_max_depth && child_span >= 0.025 {
                queue.push_back(SunburstTask {
                    parent_id: cid,
                    start_angle: cur_angle,
                    span_angle: child_span,
                    depth: task.depth + 1,
                });
            }

            cur_angle = end_angle;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::arena::{ScanMode, FLAG_DIR};

    #[test]
    fn treemap_rects_stay_within_viewport_bounds() {
        let mut arena = FileArena::with_capacity("D:\\".into(), ScanMode::NtfsMft, 32);
        let d1 = arena.add_node(0, "Games", FLAG_DIR, 0, 0, 100, 1);
        arena.add_node(d1, "cyber.pak", 0, 50_000_000, 50_000_000, 100, 1);
        arena.add_node(d1, "textures.pak", 0, 30_000_000, 30_000_000, 100, 1);
        arena.add_node(0, "movie.mkv", 0, 20_000_000, 20_000_000, 100, 1);
        arena.finalize(1);

        let rects = compute_treemap(&arena, 0, 1000.0, 600.0, 3, false, 2000);
        assert!(rects.len() >= 3);
        for r in &rects {
            assert!(r.x >= -0.01 && r.y >= -0.01);
            assert!(r.x + r.w <= 1000.5, "Rect x+w overflow: {} + {}", r.x, r.w);
            assert!(r.y + r.h <= 600.5, "Rect y+h overflow: {} + {}", r.y, r.h);
        }

        let arcs = compute_sunburst(&arena, 0, 4, false, 1000);
        assert!(arcs.len() >= 3);
    }

    #[test]
    fn bfs_layout_preserves_all_depth1_siblings_under_tight_budget() {
        let mut arena = FileArena::with_capacity("C:\\".into(), ScanMode::NtfsMft, 64);
        let d_a = arena.add_node(0, "FolderA", FLAG_DIR, 0, 0, 1, 1);
        for i in 0..25 {
            arena.add_node(d_a, &format!("a_{i}.bin"), 0, 2_000_000, 2_000_000, 1, 1);
        }
        let d_b = arena.add_node(0, "FolderB", FLAG_DIR, 0, 0, 1, 1);
        arena.add_node(d_b, "b_0.bin", 0, 40_000_000, 40_000_000, 1, 1);
        let d_c = arena.add_node(0, "FolderC", FLAG_DIR, 0, 0, 1, 1);
        arena.add_node(d_c, "c_0.bin", 0, 30_000_000, 30_000_000, 1, 1);
        arena.finalize(1);

        // Even with a tight budget of 6 items, BFS must include ALL three depth-1 folders first!
        let rects = compute_treemap(&arena, 0, 800.0, 600.0, 3, false, 6);
        assert!(rects.iter().any(|r| r.node_id == d_a));
        assert!(rects.iter().any(|r| r.node_id == d_b));
        assert!(rects.iter().any(|r| r.node_id == d_c));

        let arcs = compute_sunburst(&arena, 0, 4, false, 6);
        assert!(arcs.iter().any(|a| a.node_id == d_a && a.depth == 1));
        assert!(arcs.iter().any(|a| a.node_id == d_b && a.depth == 1));
        assert!(arcs.iter().any(|a| a.node_id == d_c && a.depth == 1));
    }
}
