//! General pure-Rust UV2 chart unwrapper and multi-slice shelf atlas packer.

use std::collections::{HashMap, VecDeque};

use glam::{Mat4, Vec2, Vec3};

const COS_SEED_ANGLE: f32 = std::f32::consts::FRAC_PI_4; // 45 degrees
const COS_NEIGHBOR_DEG: f32 = 35.0;
const DEGENERATE_AREA_EPS: f32 = 1e-10;
const UV_AREA_EPS: f32 = 1e-8;
const TINY_FALLBACK_SIZE: f32 = 1e-3;

/// Result of unwrapping and packing a single mesh into a lightmap slice.
#[derive(Clone, Debug)]
pub struct UnwrappedMesh {
    pub remap_source_vertices: Vec<u32>,
    pub indices: Vec<u32>,
    pub uv2: Vec<[f32; 2]>,
    pub slice: u32,
    pub chart_count: usize,
}

/// Borrowed mesh slice passed into the multi-mesh scene unwrapper.
pub(crate) struct SceneMeshRef<'a> {
    pub positions: &'a [[f32; 3]],
    pub indices: &'a [u32],
    pub world_matrix: Mat4,
}

struct ChartTri {
    src_tri: usize,
    uv_local: [Vec2; 3],
}

struct Chart {
    tris: Vec<ChartTri>,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy)]
struct PlacedChart {
    x_px: u32,
    y_px: u32,
    w_px: u32,
    h_px: u32,
    slice: u32,
}

#[derive(Clone, Copy)]
struct SliceShelf {
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
}

impl SliceShelf {
    fn new(pad: u32) -> Self {
        Self {
            cursor_x: pad,
            cursor_y: pad,
            shelf_h: 0,
        }
    }

    fn try_place(&mut self, w_px: u32, h_px: u32, res: u32, pad: u32) -> Option<(u32, u32)> {
        if w_px + pad.saturating_mul(2) > res || h_px + pad.saturating_mul(2) > res {
            return None;
        }
        if self.cursor_x + w_px + pad <= res && self.cursor_y + h_px + pad <= res {
            let pos = (self.cursor_x, self.cursor_y);
            self.cursor_x += w_px + pad;
            self.shelf_h = self.shelf_h.max(h_px);
            return Some(pos);
        }
        let next_y = self.cursor_y + self.shelf_h + pad;
        if pad + w_px + pad <= res && next_y + h_px + pad <= res {
            let pos = (pad, next_y);
            self.cursor_y = next_y;
            self.cursor_x = pad + w_px + pad;
            self.shelf_h = h_px;
            return Some(pos);
        }
        None
    }
}

/// Unwraps a single mesh into a single lightmap slice of `resolution × resolution`.
pub fn unwrap_single_mesh_uv2(
    positions: &[[f32; 3]],
    indices: &[u32],
    world_matrix: Mat4,
    resolution: u32,
    padding: u32,
) -> Result<UnwrappedMesh, String> {
    if indices.len() % 3 != 0 {
        return Err(format!("mesh index count {} is not a multiple of 3", indices.len()));
    }
    let res = resolution.clamp(16, 2048);
    let pad = padding.clamp(1, (res / 4).max(1));
    let refs = [SceneMeshRef {
        positions,
        indices,
        world_matrix,
    }];
    let mut results = unwrap_scene_uv2(&refs, res, 1, 16.0, pad)?;
    results
        .pop()
        .ok_or_else(|| "failed to unwrap mesh into UV2 charts".to_owned())
}

/// Unwraps all meshes and packs each mesh's charts into a single atlas slice.
pub(crate) fn unwrap_scene_uv2(
    meshes: &[SceneMeshRef<'_>],
    resolution: u32,
    max_slices: u32,
    texels_per_unit: f32,
    chart_padding: u32,
) -> Result<Vec<UnwrappedMesh>, String> {
    let max_slices = max_slices.clamp(1, 16);
    let pad = chart_padding.clamp(1, (resolution / 4).max(1));

    let mut mesh_charts: Vec<Vec<Chart>> = Vec::with_capacity(meshes.len());
    for (mesh_idx, mesh) in meshes.iter().enumerate() {
        let charts = build_mesh_charts(mesh_idx, mesh)?;
        mesh_charts.push(charts);
    }

    let placements =
        pack_all_meshes(&mesh_charts, resolution, max_slices, texels_per_unit, pad)?;

    let mut outputs = Vec::with_capacity(meshes.len());
    let inv_res = 1.0 / resolution as f32;
    for (mesh_idx, mesh) in meshes.iter().enumerate() {
        let charts = &mesh_charts[mesh_idx];
        let chart_placements = &placements[mesh_idx];
        let slice = chart_placements.first().map(|p| p.slice).unwrap_or(0);
        let mut remap_source_vertices = Vec::new();
        let mut uv2 = Vec::new();
        let mut new_indices = Vec::with_capacity(mesh.indices.len());
        let mut vert_map: HashMap<(u32, usize), u32> = HashMap::new();

        for (chart_id, (chart, placed)) in charts.iter().zip(chart_placements.iter()).enumerate() {
            let (margin_x, span_x) = if placed.w_px >= 2 {
                (0.5_f32, (placed.w_px - 1) as f32)
            } else {
                (0.1_f32, 0.8_f32)
            };
            let (margin_y, span_y) = if placed.h_px >= 2 {
                (0.5_f32, (placed.h_px - 1) as f32)
            } else {
                (0.1_f32, 0.8_f32)
            };

            let sx = if chart.width > 1e-8 { span_x / chart.width } else { 0.0 };
            let sy = if chart.height > 1e-8 { span_y / chart.height } else { 0.0 };

            for tri in &chart.tris {
                let base = tri.src_tri * 3;
                let src_vs = [mesh.indices[base], mesh.indices[base + 1], mesh.indices[base + 2]];
                for k in 0..3 {
                    let key = (src_vs[k], chart_id);
                    let out_v = if let Some(&existing) = vert_map.get(&key) {
                        existing
                    } else {
                        let px = placed.x_px as f32 + margin_x + tri.uv_local[k].x * sx;
                        let py = placed.y_px as f32 + margin_y + tri.uv_local[k].y * sy;
                        let uv = [
                            (px * inv_res).clamp(0.0, 1.0),
                            (py * inv_res).clamp(0.0, 1.0),
                        ];
                        let id = remap_source_vertices.len() as u32;
                        remap_source_vertices.push(src_vs[k]);
                        uv2.push(uv);
                        vert_map.insert(key, id);
                        id
                    };
                    new_indices.push(out_v);
                }
            }
        }

        outputs.push(UnwrappedMesh {
            remap_source_vertices,
            indices: new_indices,
            uv2,
            slice,
            chart_count: charts.len(),
        });
    }

    Ok(outputs)
}

fn build_mesh_charts(mesh_idx: usize, mesh: &SceneMeshRef<'_>) -> Result<Vec<Chart>, String> {
    let tri_count = mesh.indices.len() / 3;
    if tri_count == 0 {
        return Ok(Vec::new());
    }

    let cos_seed = COS_SEED_ANGLE.cos();
    let cos_neighbor = COS_NEIGHBOR_DEG.to_radians().cos();
    let flip_winding = mesh.world_matrix.determinant() < 0.0;

    let mut world_tris = Vec::with_capacity(tri_count);
    let mut normals = Vec::with_capacity(tri_count);
    let mut areas = Vec::with_capacity(tri_count);

    for t in 0..tri_count {
        let base = t * 3;
        let i0 = mesh.indices[base] as usize;
        let i1 = mesh.indices[base + 1] as usize;
        let i2 = mesh.indices[base + 2] as usize;
        if i0 >= mesh.positions.len() || i1 >= mesh.positions.len() || i2 >= mesh.positions.len() {
            return Err(format!("mesh {mesh_idx} triangle {t} has out-of-bounds vertex index"));
        }
        let p0 = mesh.world_matrix.transform_point3(Vec3::from_array(mesh.positions[i0]));
        let p1 = mesh.world_matrix.transform_point3(Vec3::from_array(mesh.positions[i1]));
        let p2 = mesh.world_matrix.transform_point3(Vec3::from_array(mesh.positions[i2]));
        let mut cross = (p1 - p0).cross(p2 - p0);
        if flip_winding {
            cross = -cross;
        }
        let len = cross.length();
        world_tris.push([p0, p1, p2]);
        areas.push(0.5 * len);
        normals.push(if len > DEGENERATE_AREA_EPS { cross / len } else { Vec3::Y });
    }

    // Build triangle edge-adjacency from canonical undirected vertex index edges.
    let mut edge_map: HashMap<(u32, u32), Vec<usize>> = HashMap::with_capacity(tri_count * 2);
    for t in 0..tri_count {
        let base = t * 3;
        let v = [mesh.indices[base], mesh.indices[base + 1], mesh.indices[base + 2]];
        for e in 0..3 {
            let a = v[e];
            let b = v[(e + 1) % 3];
            let key = if a <= b { (a, b) } else { (b, a) };
            edge_map.entry(key).or_default().push(t);
        }
    }

    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); tri_count];
    for tris in edge_map.values() {
        if tris.len() < 2 {
            continue;
        }
        if tris.len() <= 8 {
            for i in 0..tris.len() {
                for j in (i + 1)..tris.len() {
                    adjacency[tris[i]].push(tris[j]);
                    adjacency[tris[j]].push(tris[i]);
                }
            }
        } else {
            // Avoid O(k^2) adjacency blowup on degenerate non-manifold pinch edges.
            let hub = tris[0];
            for &other in &tris[1..] {
                adjacency[hub].push(other);
                adjacency[other].push(hub);
            }
        }
    }

    // BFS chart clustering.
    let mut assigned = vec![false; tri_count];
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    let mut queue = VecDeque::new();

    for seed in 0..tri_count {
        if assigned[seed] {
            continue;
        }
        assigned[seed] = true;
        if areas[seed] <= DEGENERATE_AREA_EPS * 0.5 {
            clusters.push(vec![seed]);
            continue;
        }
        let seed_n = normals[seed];
        let mut cluster = vec![seed];
        queue.push_back(seed);

        while let Some(curr) = queue.pop_front() {
            let curr_n = normals[curr];
            for &nb in &adjacency[curr] {
                if assigned[nb] || areas[nb] <= DEGENERATE_AREA_EPS * 0.5 {
                    continue;
                }
                let nb_n = normals[nb];
                if nb_n.dot(seed_n) >= cos_seed && nb_n.dot(curr_n) >= cos_neighbor {
                    assigned[nb] = true;
                    cluster.push(nb);
                    queue.push_back(nb);
                }
            }
        }
        clusters.push(cluster);
    }

    // Project each cluster onto its orthonormal basis, splitting foldovers or overlaps.
    let mut charts = Vec::with_capacity(clusters.len());
    for cluster in clusters {
        project_and_split_cluster(&cluster, &world_tris, &normals, &areas, flip_winding, &mut charts);
    }

    Ok(charts)
}

fn project_and_split_cluster(
    cluster: &[usize],
    world_tris: &[[Vec3; 3]],
    normals: &[Vec3],
    areas: &[f32],
    flip_winding: bool,
    out_charts: &mut Vec<Chart>,
) {
    if cluster.len() == 1 {
        out_charts.push(build_single_tri_chart(cluster[0], world_tris[cluster[0]], normals[cluster[0]]));
        return;
    }

    let mut weighted_n = Vec3::ZERO;
    for &t in cluster {
        weighted_n += normals[t] * areas[t].max(1e-6);
    }
    let chart_n = weighted_n.normalize_or_zero();
    let chart_n = if chart_n.length_squared() < 1e-6 { normals[cluster[0]] } else { chart_n };
    let (mut tangent, bitangent) = build_basis(chart_n);
    if flip_winding {
        tangent = -tangent;
    }

    let mut projected: Vec<(usize, [Vec2; 3], Vec2, Vec2)> = Vec::with_capacity(cluster.len());
    let mut rejected: Vec<usize> = Vec::new();
    let mut grid_min = Vec2::splat(f32::INFINITY);
    let mut grid_max = Vec2::splat(f32::NEG_INFINITY);

    for &t in cluster {
        let p = world_tris[t];
        let uv = [
            Vec2::new(p[0].dot(tangent), p[0].dot(bitangent)),
            Vec2::new(p[1].dot(tangent), p[1].dot(bitangent)),
            Vec2::new(p[2].dot(tangent), p[2].dot(bitangent)),
        ];
        let signed_area = (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]);
        if signed_area <= UV_AREA_EPS {
            rejected.push(t);
            continue;
        }
        let bmin = uv[0].min(uv[1]).min(uv[2]);
        let bmax = uv[0].max(uv[1]).max(uv[2]);
        grid_min = grid_min.min(bmin);
        grid_max = grid_max.max(bmax);
        projected.push((t, uv, bmin, bmax));
    }

    // Fast 2D uniform grid spatial index so overlap checking stays O(1) avg for charts of any size.
    let grid_n = ((projected.len() as f32).sqrt().ceil() as usize).clamp(4, 64);
    let span = (grid_max - grid_min).max(Vec2::splat(1e-5));
    let inv_cell = Vec2::splat(grid_n as f32) / span;
    let max_cell = (grid_n - 1) as isize;
    let cell_range = |bmin: Vec2, bmax: Vec2| -> (usize, usize, usize, usize) {
        let pad = Vec2::splat(1e-5);
        let x0 = (((bmin.x - pad.x - grid_min.x) * inv_cell.x).floor() as isize).clamp(0, max_cell) as usize;
        let x1 = (((bmax.x + pad.x - grid_min.x) * inv_cell.x).floor() as isize).clamp(0, max_cell) as usize;
        let y0 = (((bmin.y - pad.y - grid_min.y) * inv_cell.y).floor() as isize).clamp(0, max_cell) as usize;
        let y1 = (((bmax.y + pad.y - grid_min.y) * inv_cell.y).floor() as isize).clamp(0, max_cell) as usize;
        (x0, x1, y0, y1)
    };
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); grid_n * grid_n];
    let mut overflow: Vec<usize> = Vec::new();
    let mut stamp: Vec<u32> = Vec::with_capacity(projected.len());
    let mut kept: Vec<ChartTri> = Vec::with_capacity(projected.len());
    let mut epoch = 0u32;

    for (t, uv, bmin, bmax) in projected {
        epoch = epoch.wrapping_add(1).max(1);
        let (x0, x1, y0, y1) = cell_range(bmin, bmax);
        let mut overlaps = false;
        'check: {
            for &idx in &overflow {
                if triangles_overlap_2d(&kept[idx].uv_local, &uv) {
                    overlaps = true;
                    break 'check;
                }
            }
            for cy in y0..=y1 {
                let row = cy * grid_n;
                for cx in x0..=x1 {
                    for &idx in &cells[row + cx] {
                        if stamp[idx] == epoch {
                            continue;
                        }
                        stamp[idx] = epoch;
                        if triangles_overlap_2d(&kept[idx].uv_local, &uv) {
                            overlaps = true;
                            break 'check;
                        }
                    }
                }
            }
        }
        if overlaps {
            rejected.push(t);
        } else {
            let kept_idx = kept.len();
            kept.push(ChartTri { src_tri: t, uv_local: uv });
            stamp.push(0);
            let cell_count = (x1 - x0 + 1) * (y1 - y0 + 1);
            if cell_count > 256 {
                overflow.push(kept_idx);
            } else {
                for cy in y0..=y1 {
                    let row = cy * grid_n;
                    for cx in x0..=x1 {
                        cells[row + cx].push(kept_idx);
                    }
                }
            }
        }
    }

    if !kept.is_empty() {
        out_charts.push(finalize_chart(kept));
    }
    for t in rejected {
        out_charts.push(build_single_tri_chart(t, world_tris[t], normals[t]));
    }
}

fn build_single_tri_chart(src_tri: usize, p: [Vec3; 3], normal: Vec3) -> Chart {
    let (tangent, bitangent) = build_basis(normal);
    let mut uv = [
        Vec2::new(p[0].dot(tangent), p[0].dot(bitangent)),
        Vec2::new(p[1].dot(tangent), p[1].dot(bitangent)),
        Vec2::new(p[2].dot(tangent), p[2].dot(bitangent)),
    ];
    let signed_area = (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]);
    if signed_area < -UV_AREA_EPS {
        // Flip tangent axis so orientation stays positive (e.g., negative-determinant transform).
        for c in &mut uv {
            c.x = -c.x;
        }
    } else if signed_area.abs() <= UV_AREA_EPS {
        // Degenerate triangle: assign a tiny strictly non-degenerate right triangle.
        uv = [
            Vec2::ZERO,
            Vec2::new(TINY_FALLBACK_SIZE, 0.0),
            Vec2::new(0.0, TINY_FALLBACK_SIZE),
        ];
    }
    finalize_chart(vec![ChartTri { src_tri, uv_local: uv }])
}

fn finalize_chart(mut tris: Vec<ChartTri>) -> Chart {
    let mut min_uv = Vec2::splat(f32::INFINITY);
    let mut max_uv = Vec2::splat(f32::NEG_INFINITY);
    for tri in &tris {
        for &uv in &tri.uv_local {
            min_uv = min_uv.min(uv);
            max_uv = max_uv.max(uv);
        }
    }
    for tri in &mut tris {
        for uv in &mut tri.uv_local {
            *uv -= min_uv;
        }
    }
    let size = (max_uv - min_uv).max(Vec2::ZERO);
    Chart {
        tris,
        width: size.x,
        height: size.y,
    }
}

#[inline]
fn build_basis(n: Vec3) -> (Vec3, Vec3) {
    let n = n.normalize_or_zero();
    let n = if n.length_squared() < 1e-6 { Vec3::Y } else { n };
    let up = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let t = up.cross(n).normalize();
    let b = n.cross(t).normalize();
    (t, b)
}

/// Conservative SAT interior overlap check (allows shared edges and vertices).
fn triangles_overlap_2d(a: &[Vec2; 3], b: &[Vec2; 3]) -> bool {
    let a_min = a[0].min(a[1]).min(a[2]);
    let a_max = a[0].max(a[1]).max(a[2]);
    let b_min = b[0].min(b[1]).min(b[2]);
    let b_max = b[0].max(b[1]).max(b[2]);
    const EPS: f32 = 1e-5;
    if a_max.x <= b_min.x + EPS || b_max.x <= a_min.x + EPS {
        return false;
    }
    if a_max.y <= b_min.y + EPS || b_max.y <= a_min.y + EPS {
        return false;
    }
    for tri in [a, b] {
        for i in 0..3 {
            let edge = tri[(i + 1) % 3] - tri[i];
            let axis = Vec2::new(-edge.y, edge.x);
            let len = axis.length();
            if len <= 1e-8 {
                continue;
            }
            let axis = axis / len;
            let (amin, amax) = project_tri(a, axis);
            let (bmin, bmax) = project_tri(b, axis);
            if amax <= bmin + EPS || bmax <= amin + EPS {
                return false;
            }
        }
    }
    true
}

#[inline]
fn project_tri(tri: &[Vec2; 3], axis: Vec2) -> (f32, f32) {
    let d0 = tri[0].dot(axis);
    let d1 = tri[1].dot(axis);
    let d2 = tri[2].dot(axis);
    (d0.min(d1).min(d2), d0.max(d1).max(d2))
}

fn pack_all_meshes(
    mesh_charts: &[Vec<Chart>],
    res: u32,
    max_slices: u32,
    texels_per_unit: f32,
    pad: u32,
) -> Result<Vec<Vec<PlacedChart>>, String> {
    // Precompute mesh ordering once outside the 14-step binary search.
    let mut mesh_order: Vec<usize> = (0..mesh_charts.len()).collect();
    let mesh_areas: Vec<f32> = mesh_charts
        .iter()
        .map(|charts| charts.iter().map(|c| c.width.max(0.01) * c.height.max(0.01)).sum())
        .collect();
    mesh_order.sort_by(|&a, &b| mesh_areas[b].total_cmp(&mesh_areas[a]));

    // Prefer minimum 2-texel chart slots so texel-center insets always preserve positive area.
    for min_slot in [2u32, 1u32] {
        if let Some(placed) =
            try_pack_with_scale(mesh_charts, &mesh_order, res, max_slices, texels_per_unit, pad, min_slot)
        {
            return Ok(placed);
        }
        // Binary search uniform downscale factor in (0, 1].
        if try_pack_with_scale(mesh_charts, &mesh_order, res, max_slices, 0.0, pad, min_slot).is_some() {
            let mut lo = 0.0_f32;
            let mut hi = 1.0_f32;
            for _ in 0..14 {
                let mid = 0.5 * (lo + hi);
                if try_pack_with_scale(
                    mesh_charts,
                    &mesh_order,
                    res,
                    max_slices,
                    texels_per_unit * mid,
                    pad,
                    min_slot,
                )
                .is_some()
                {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if let Some(placed) = try_pack_with_scale(
                mesh_charts,
                &mesh_order,
                res,
                max_slices,
                texels_per_unit * lo,
                pad,
                min_slot,
            ) {
                return Ok(placed);
            }
        }
    }
    Err(format!(
        "UV2 charts do not fit inside {max_slices} slice(s) of {res}x{res} with padding {pad}"
    ))
}

fn try_pack_with_scale(
    mesh_charts: &[Vec<Chart>],
    mesh_order: &[usize],
    res: u32,
    max_slices: u32,
    scale: f32,
    pad: u32,
    min_slot: u32,
) -> Option<Vec<Vec<PlacedChart>>> {
    let mut slices: Vec<SliceShelf> = Vec::with_capacity(max_slices as usize);
    let mut out: Vec<Vec<PlacedChart>> = vec![Vec::new(); mesh_charts.len()];
    let mut chart_order: Vec<(usize, u32, u32)> = Vec::new();

    for &mesh_idx in mesh_order {
        let charts = &mesh_charts[mesh_idx];
        if charts.is_empty() {
            continue;
        }
        chart_order.clear();
        chart_order.extend(charts.iter().enumerate().map(|(ci, c)| {
            let w = ((c.width * scale).ceil() as u32).max(min_slot);
            let h = ((c.height * scale).ceil() as u32).max(min_slot);
            (ci, w, h)
        }));
        chart_order.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));

        let mut placed_mesh = None;
        for slice_idx in 0..slices.len() {
            let mut trial = slices[slice_idx];
            if let Some(positions) = try_place_chart_batch(&mut trial, &chart_order, res, pad, slice_idx as u32) {
                slices[slice_idx] = trial;
                placed_mesh = Some(positions);
                break;
            }
        }
        if placed_mesh.is_none() {
            if slices.len() >= max_slices as usize {
                return None;
            }
            let slice_idx = slices.len() as u32;
            let mut trial = SliceShelf::new(pad);
            let positions = try_place_chart_batch(&mut trial, &chart_order, res, pad, slice_idx)?;
            slices.push(trial);
            placed_mesh = Some(positions);
        }

        let mut per_chart = vec![
            PlacedChart {
                x_px: 0,
                y_px: 0,
                w_px: min_slot,
                h_px: min_slot,
                slice: 0,
            };
            charts.len()
        ];
        for (ci, placed) in placed_mesh? {
            per_chart[ci] = placed;
        }
        out[mesh_idx] = per_chart;
    }

    Some(out)
}

fn try_place_chart_batch(
    shelf: &mut SliceShelf,
    chart_order: &[(usize, u32, u32)],
    res: u32,
    pad: u32,
    slice: u32,
) -> Option<Vec<(usize, PlacedChart)>> {
    let mut results = Vec::with_capacity(chart_order.len());
    for &(ci, w_px, h_px) in chart_order {
        let (x_px, y_px) = shelf.try_place(w_px, h_px, res, pad)?;
        results.push((ci, PlacedChart { x_px, y_px, w_px, h_px, slice }));
    }
    Some(results)
}
