use super::arena::{FileArena, FLAG_DEV_ARTIFACT};
use std::cmp::Reverse;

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

#[allow(clippy::too_many_arguments)]
fn squarify_children(
    arena: &FileArena,
    parent_id: u32,
    mut rx: f64,
    mut ry: f64,
    mut rw: f64,
    mut rh: f64,
    depth: u8,
    max_depth: u8,
    use_logical: bool,
    max_rects: usize,
    out: &mut Vec<TreemapRect>,
) {
    if rw < 2.0 || rh < 2.0 || out.len() >= max_rects {
        return;
    }

    let children = arena.children_of(parent_id);
    if children.is_empty() {
        return;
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
        return;
    }

    // Always guarantee descending order so `worst_ratio` invariant holds even after deletions
    weighted.sort_unstable_by_key(|a| Reverse(a.1));

    let total_area = rw * rh;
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
        return;
    }

    let kept_area: f64 = items.iter().map(|x| x.1).sum();
    if kept_area > 0.0 && kept_area < total_area * 0.999 {
        let boost = total_area / kept_area;
        for item in &mut items {
            item.1 *= boost;
        }
    }

    let mut idx = 0usize;
    let mut row_ids: Vec<u32> = Vec::with_capacity(32);
    let mut row_areas: Vec<f64> = Vec::with_capacity(32);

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
                && depth < max_depth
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
                    depth,
                    flags: rflags,
                });

                let pad = 2.0;
                let header_h = 18.0;
                let ix = tx + pad;
                let iy = ty + header_h;
                let iw = tw - pad * 2.0;
                let ih = th - header_h - pad;
                if iw >= 8.0 && ih >= 8.0 {
                    squarify_children(
                        arena,
                        cid,
                        ix,
                        iy,
                        iw,
                        ih,
                        depth + 1,
                        max_depth,
                        use_logical,
                        max_rects,
                        out,
                    );
                }
            } else {
                out.push(TreemapRect {
                    node_id: cid,
                    x: tx as f32,
                    y: ty as f32,
                    w: tw as f32,
                    h: th as f32,
                    category: cn.category,
                    depth,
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

pub fn compute_treemap(
    arena: &FileArena,
    root_id: u32,
    width: f32,
    height: f32,
    max_depth: u8,
    use_logical: bool,
    max_rects: usize,
) -> Vec<TreemapRect> {
    if (root_id as usize) >= arena.nodes.len() || width < 4.0 || height < 4.0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(max_rects.min(2048));
    squarify_children(
        arena,
        root_id,
        0.0,
        0.0,
        width as f64,
        height as f64,
        1,
        max_depth.clamp(1, 5),
        use_logical,
        max_rects,
        &mut out,
    );
    out
}

#[allow(clippy::too_many_arguments)]
fn build_sunburst_ring(
    arena: &FileArena,
    parent_id: u32,
    start_angle: f64,
    span_angle: f64,
    root_total: f64,
    depth: u8,
    max_depth: u8,
    use_logical: bool,
    max_arcs: usize,
    out: &mut Vec<SunburstArc>,
) {
    if depth > max_depth || span_angle < 0.008 || out.len() >= max_arcs {
        return;
    }
    let children = arena.children_of(parent_id);
    if children.is_empty() {
        return;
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
        return;
    }
    // Always guarantee descending order before early-break optimization
    weighted.sort_unstable_by_key(|a| Reverse(a.1));

    let mut cur_angle = start_angle;
    for (cid, w) in weighted {
        if out.len() >= max_arcs {
            break;
        }
        let frac = (w as f64) / (parent_sum as f64);
        let child_span = span_angle * frac;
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
            depth,
            flags,
        });

        if cn.is_dir() && depth < max_depth && child_span >= 0.025 {
            build_sunburst_ring(
                arena,
                cid,
                cur_angle,
                child_span,
                root_total,
                depth + 1,
                max_depth,
                use_logical,
                max_arcs,
                out,
            );
        }

        cur_angle = end_angle;
    }
}

pub fn compute_sunburst(
    arena: &FileArena,
    root_id: u32,
    max_depth: u8,
    use_logical: bool,
    max_arcs: usize,
) -> Vec<SunburstArc> {
    if (root_id as usize) >= arena.nodes.len() {
        return Vec::new();
    }
    let root_total = node_metric(arena, root_id, use_logical) as f64;
    if root_total <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(512);
    build_sunburst_ring(
        arena,
        root_id,
        -std::f64::consts::FRAC_PI_2,
        std::f64::consts::TAU,
        root_total,
        1,
        max_depth.clamp(1, 5),
        use_logical,
        max_arcs,
        &mut out,
    );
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
}
