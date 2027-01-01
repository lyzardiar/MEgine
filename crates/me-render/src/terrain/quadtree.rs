//! Quadtree LOD chunk selection, frustum culling, and unit patch mesh with downward skirts.

use super::Terrain3D;
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec3, Vec4};

pub const MAX_TERRAIN_CHUNKS: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct TerrainChunkInstance {
    /// `xy` = local chunk origin (m), `zw` = local chunk extent (m).
    pub origin_scale_xz: [f32; 4],
    /// `xy` = UV origin `[0..1]`, `zw` = UV extent `[0..1]`.
    pub uv_origin_scale: [f32; 4],
    /// `x` = LOD depth, `y` = skirt depth (m), `z` = morph/reserved, `w` = reserved.
    pub lod_skirt: [f32; 4],
}

fn extract_frustum_planes(vp: Mat4) -> [Vec4; 6] {
    let r0 = vp.row(0);
    let r1 = vp.row(1);
    let r2 = vp.row(2);
    let r3 = vp.row(3);
    let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
    raw.map(|p| {
        let len = p.truncate().length();
        if len > 1e-6 { p / len } else { p }
    })
}

fn aabb_in_frustum(planes: &[Vec4; 6], bmin: Vec3, bmax: Vec3) -> bool {
    for p in planes {
        let px = if p.x >= 0.0 { bmax.x } else { bmin.x };
        let py = if p.y >= 0.0 { bmax.y } else { bmin.y };
        let pz = if p.z >= 0.0 { bmax.z } else { bmin.z };
        if p.x * px + p.y * py + p.z * pz + p.w < 0.0 {
            return false;
        }
    }
    true
}

fn world_aabb(model: Mat4, lmin: Vec3, lmax: Vec3) -> (Vec3, Vec3) {
    let mut wmin = Vec3::splat(f32::INFINITY);
    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
    for ix in 0..2 {
        for iy in 0..2 {
            for iz in 0..2 {
                let p = Vec3::new(
                    if ix == 0 { lmin.x } else { lmax.x },
                    if iy == 0 { lmin.y } else { lmax.y },
                    if iz == 0 { lmin.z } else { lmax.z },
                );
                let wp = model.transform_point3(p);
                wmin = wmin.min(wp);
                wmax = wmax.max(wp);
            }
        }
    }
    (wmin, wmax)
}

fn dist_point_to_aabb(p: Vec3, bmin: Vec3, bmax: Vec3) -> f32 {
    let q = p.clamp(bmin, bmax);
    p.distance(q)
}

fn chunk_height_bounds(terrain: &Terrain3D, u0: f32, v0: f32, uv_span: f32) -> (f32, f32) {
    let res = terrain.resolution as usize;
    let fallback = (0.0, terrain.max_height.max(0.1));
    if res < 2 || terrain.heights.len() != res * res {
        return fallback;
    }
    let max_i = (res - 1) as f32;
    let x0 = (u0 * max_i).floor().clamp(0.0, max_i) as usize;
    let x1 = ((u0 + uv_span) * max_i).ceil().clamp(0.0, max_i) as usize;
    let z0 = (v0 * max_i).floor().clamp(0.0, max_i) as usize;
    let z1 = ((v0 + uv_span) * max_i).ceil().clamp(0.0, max_i) as usize;
    let mut min_h = f32::INFINITY;
    let mut max_h = f32::NEG_INFINITY;
    for iz in z0..=z1 {
        let row = &terrain.heights[iz * res + x0..=iz * res + x1];
        for &h in row {
            if h.is_finite() {
                min_h = min_h.min(h);
                max_h = max_h.max(h);
            }
        }
    }
    if min_h.is_finite() && max_h.is_finite() {
        (min_h, max_h.max(min_h + 0.01))
    } else {
        fallback
    }
}

/// Selects LOD quadtree leaf chunks for `terrain` relative to `camera_pos` and `view_proj`.
pub fn select_terrain_chunks(
    terrain: &Terrain3D,
    world_mat: Mat4,
    camera_pos: Vec3,
    view_proj: Mat4,
    cull_frustum: bool,
) -> Vec<TerrainChunkInstance> {
    let planes = extract_frustum_planes(view_proj);
    let max_depth = terrain.max_lod_depth.min(5);
    let dist_scale = terrain.lod_distance_scale.clamp(0.25, 16.0);
    let hx = terrain.size_x * 0.5;
    let hz = terrain.size_z * 0.5;
    let skirt = terrain.skirt_depth.max(0.0);
    let mut out = Vec::with_capacity(64);
    let mut stack = Vec::with_capacity(64);
    stack.push((0u32, 0.0f32, 0.0f32, 1.0f32));

    while let Some((depth, u0, v0, uv_span)) = stack.pop() {
        let x0 = (u0 - 0.5) * terrain.size_x;
        let z0 = (v0 - 0.5) * terrain.size_z;
        let sx = uv_span * terrain.size_x;
        let sz = uv_span * terrain.size_z;
        let (min_h, max_h) = chunk_height_bounds(terrain, u0, v0, uv_span);
        let lmin = Vec3::new(x0.max(-hx), min_h - skirt, z0.max(-hz));
        let lmax = Vec3::new((x0 + sx).min(hx), max_h, (z0 + sz).min(hz));
        let (wmin, wmax) = world_aabb(world_mat, lmin, lmax);
        if cull_frustum && !aabb_in_frustum(&planes, wmin, wmax) {
            continue;
        }
        let extent = sx.max(sz);
        let dist = dist_point_to_aabb(camera_pos, wmin, wmax);
        let can_subdivide = depth < max_depth && (out.len() + stack.len() + 4) <= MAX_TERRAIN_CHUNKS;
        if can_subdivide && extent * dist_scale > dist {
            let half = uv_span * 0.5;
            stack.push((depth + 1, u0, v0, half));
            stack.push((depth + 1, u0 + half, v0, half));
            stack.push((depth + 1, u0, v0 + half, half));
            stack.push((depth + 1, u0 + half, v0 + half, half));
        } else {
            out.push(TerrainChunkInstance {
                origin_scale_xz: [x0, z0, sx, sz],
                uv_origin_scale: [u0, v0, uv_span, uv_span],
                lod_skirt: [depth as f32, skirt, 0.0, 0.0],
            });
            if out.len() >= MAX_TERRAIN_CHUNKS { break; }
        }
    }
    out
}

/// Builds a unit `[0..1] x [0..1]` patch grid with a downward skirt ring along all 4 edges.
/// Vertex layout: `[u, v, skirt_flag (0 or 1), 0]`.
pub fn build_terrain_patch_mesh(grid_cells: u32) -> (Vec<[f32; 4]>, Vec<u32>) {
    let n = grid_cells.clamp(2, 64);
    let side = n + 1;
    let mut verts = Vec::with_capacity((side * side + 4 * side) as usize);
    let mut indices = Vec::with_capacity((n * n * 6 + 4 * n * 6) as usize);
    let inv = 1.0 / n as f32;

    for iz in 0..side {
        for ix in 0..side {
            verts.push([ix as f32 * inv, iz as f32 * inv, 0.0, 0.0]);
        }
    }
    for iz in 0..n {
        for ix in 0..n {
            let i00 = iz * side + ix;
            let i10 = i00 + 1;
            let i01 = i00 + side;
            let i11 = i01 + 1;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }

    // 4 downward skirt strips sealing LOD T-junctions
    let mut add_skirt = |edge_indices: Vec<u32>| {
        let base = verts.len() as u32;
        for &ei in &edge_indices {
            let v = verts[ei as usize];
            verts.push([v[0], v[1], 1.0, 0.0]);
        }
        for i in 0..n as usize {
            let t0 = edge_indices[i];
            let t1 = edge_indices[i + 1];
            let b0 = base + i as u32;
            let b1 = base + i as u32 + 1;
            indices.extend_from_slice(&[t0, b0, t1, t1, b0, b1]);
        }
    };
    add_skirt((0..side).collect()); // -Z edge
    add_skirt((0..side).rev().map(|i| n * side + i).collect()); // +Z edge
    add_skirt((0..side).rev().map(|i| i * side).collect()); // -X edge
    add_skirt((0..side).map(|i| i * side + n).collect()); // +X edge

    (verts, indices)
}
