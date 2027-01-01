//! Triangle extraction, conservative UV2 rasterization, bilateral denoiser,
//! and gutter dilation for the lightmap baker.

use glam::{Mat3, Vec2, Vec3};

use super::bvh::{BakeBvh, BakeTriangle};
use super::{BakeSceneInput, BakedEntityLightmap};

#[derive(Clone, Copy, Debug)]
pub(crate) struct TexelSample {
    pub valid: bool,
    pub world_pos: Vec3,
    pub world_normal: Vec3,
    pub geom_normal: Vec3,
    pub albedo: Vec3,
    pub double_sided: bool,
}

impl Default for TexelSample {
    fn default() -> Self {
        Self {
            valid: false,
            world_pos: Vec3::ZERO,
            world_normal: Vec3::Y,
            geom_normal: Vec3::Y,
            albedo: Vec3::ZERO,
            double_sided: false,
        }
    }
}

/// Converts scene meshes into world-space `BakeTriangle`s for BVH construction.
pub(crate) fn build_bake_triangles(
    scene: &BakeSceneInput,
    receiver_map: &[Option<usize>],
    entities: &[BakedEntityLightmap],
) -> Vec<BakeTriangle> {
    let mut tris = Vec::new();
    for (mesh_idx, mesh) in scene.meshes.iter().enumerate() {
        let model = mesh.world_matrix;
        let upper = Mat3::from_mat4(model);
        let det = upper.determinant();
        let normal_mat = if det.abs() > 1e-10 {
            upper.inverse().transpose()
        } else {
            upper
        };
        let flip_winding = det < 0.0;
        let albedo = Vec3::from_array(mesh.albedo).max(Vec3::ZERO);
        let emissive = Vec3::from_array(mesh.emissive).max(Vec3::ZERO);
        let has_normals = mesh.normals.len() == mesh.positions.len();

        let (slice, receives, use_indices, remap, uv2_opt) = match receiver_map[mesh_idx] {
            Some(ent_idx) => {
                let ent = &entities[ent_idx];
                (
                    ent.slice,
                    true,
                    ent.indices.as_slice(),
                    Some(ent.remap_source_vertices.as_slice()),
                    Some(ent.uv2.as_slice()),
                )
            }
            None => (0, false, mesh.indices.as_slice(), None, None),
        };

        for tri_i in (0..use_indices.len()).step_by(3) {
            let out0 = use_indices[tri_i] as usize;
            let out1 = use_indices[tri_i + 1] as usize;
            let out2 = use_indices[tri_i + 2] as usize;

            let (i0, i1, i2) = match remap {
                Some(r) => (r[out0] as usize, r[out1] as usize, r[out2] as usize),
                None => (out0, out1, out2),
            };

            let v0 = model.transform_point3(Vec3::from_array(mesh.positions[i0]));
            let v1 = model.transform_point3(Vec3::from_array(mesh.positions[i1]));
            let v2 = model.transform_point3(Vec3::from_array(mesh.positions[i2]));
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let mut raw_gn = e1.cross(e2);
            if flip_winding {
                raw_gn = -raw_gn;
            }
            let gn_len = raw_gn.length();
            let geom_normal = if gn_len > 1e-10 { raw_gn / gn_len } else { Vec3::Y };

            let (n0, n1, n2) = if has_normals {
                let tr = |idx: usize| {
                    let n = (normal_mat * Vec3::from_array(mesh.normals[idx])).normalize_or_zero();
                    if n.length_squared() < 1e-6 { geom_normal } else { n }
                };
                (tr(i0), tr(i1), tr(i2))
            } else {
                (geom_normal, geom_normal, geom_normal)
            };

            let (uv2_0, uv2_1, uv2_2) = match uv2_opt {
                Some(uvs) => (
                    Vec2::from_array(uvs[out0]),
                    Vec2::from_array(uvs[out1]),
                    Vec2::from_array(uvs[out2]),
                ),
                None => (Vec2::ZERO, Vec2::ZERO, Vec2::ZERO),
            };

            tris.push(BakeTriangle {
                v0,
                e1,
                e2,
                n0,
                n1,
                n2,
                uv2_0,
                uv2_1,
                uv2_2,
                albedo,
                emissive,
                slice,
                receives_lightmap: receives,
                double_sided: mesh.double_sided,
                geom_normal,
            });
        }
    }
    tris
}

/// Conservatively rasterizes all lightmap-receiving triangles into per-slice texel G-buffers.
pub(crate) fn rasterize_gbuffer(bvh: &BakeBvh, slice_count: usize, resolution: u32) -> Vec<TexelSample> {
    let res = resolution as usize;
    let slice_texels = res * res;
    let mut gbuffer = vec![TexelSample::default(); slice_count * slice_texels];
    // 0 = empty, 1 = conservative edge hit, 2 = exact texel-center hit.
    let mut priority = vec![0u8; slice_count * slice_texels];
    let res_f = resolution as f32;
    let max_coord = res as i32 - 1;

    for tri in &bvh.triangles {
        if !tri.receives_lightmap || (tri.slice as usize) >= slice_count {
            continue;
        }
        let base = (tri.slice as usize) * slice_texels;
        let p0 = tri.uv2_0 * res_f;
        let p1 = tri.uv2_1 * res_f;
        let p2 = tri.uv2_2 * res_f;

        let min_x = (p0.x.min(p1.x).min(p2.x).floor() as i32 - 1).max(0);
        let max_x = (p0.x.max(p1.x).max(p2.x).ceil() as i32 + 1).min(max_coord);
        let min_y = (p0.y.min(p1.y).min(p2.y).floor() as i32 - 1).max(0);
        let max_y = (p0.y.max(p1.y).max(p2.y).ceil() as i32 + 1).min(max_coord);

        let v1 = tri.v0 + tri.e1;
        let v2 = tri.v0 + tri.e2;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let idx = base + (y as usize) * res + (x as usize);
                let center = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);

                let (hit_prio, bary) = if let Some(b) = barycentric_2d(center, p0, p1, p2) {
                    if b.x >= -1e-4 && b.y >= -1e-4 && b.z >= -1e-4 {
                        (2u8, b)
                    } else if priority[idx] < 2 && tri_overlaps_pixel(p0, p1, p2, x as f32, y as f32) {
                        (1u8, closest_point_barycentric_2d(center, p0, p1, p2))
                    } else {
                        continue;
                    }
                } else if priority[idx] < 2 && tri_overlaps_pixel(p0, p1, p2, x as f32, y as f32) {
                    (1u8, closest_point_barycentric_2d(center, p0, p1, p2))
                } else {
                    continue;
                };

                if hit_prio < priority[idx] {
                    continue;
                }
                let w = bary.clamp(Vec3::ZERO, Vec3::ONE);
                let sum = w.x + w.y + w.z;
                let w = if sum > 1e-6 { w / sum } else { Vec3::new(1.0, 0.0, 0.0) };

                let pos = tri.v0 * w.x + v1 * w.y + v2 * w.z;
                let wn = (tri.n0 * w.x + tri.n1 * w.y + tri.n2 * w.z).normalize_or_zero();
                let wn = if wn.length_squared() < 1e-6 { tri.geom_normal } else { wn };

                priority[idx] = hit_prio;
                gbuffer[idx] = TexelSample {
                    valid: true,
                    world_pos: pos,
                    world_normal: wn,
                    geom_normal: tri.geom_normal,
                    albedo: tri.albedo,
                    double_sided: tri.double_sided,
                };
            }
        }
    }

    gbuffer
}

/// Edge-preserving 3×3 bilateral filter guided by world normal and world position.
pub(crate) fn bilateral_denoise(
    rgb: &[Vec3],
    samples: &[TexelSample],
    res: usize,
    sigma_pos2: f32,
) -> Vec<Vec3> {
    let mut out = rgb.to_vec();
    let res_i = res as i32;
    for y in 0..res_i {
        for x in 0..res_i {
            let c_idx = (y as usize) * res + (x as usize);
            let sc = &samples[c_idx];
            if !sc.valid {
                continue;
            }
            let mut sum = Vec3::ZERO;
            let mut w_sum = 0.0_f32;
            for dy in -1..=1 {
                let ny = y + dy;
                if ny < 0 || ny >= res_i {
                    continue;
                }
                for dx in -1..=1 {
                    let nx = x + dx;
                    if nx < 0 || nx >= res_i {
                        continue;
                    }
                    let q_idx = (ny as usize) * res + (nx as usize);
                    let sq = &samples[q_idx];
                    if !sq.valid {
                        continue;
                    }
                    let nd = sc.world_normal.dot(sq.world_normal);
                    if nd <= 0.85 {
                        continue;
                    }
                    let dist2 = (sc.world_pos - sq.world_pos).length_squared();
                    let wp = (-dist2 / sigma_pos2).exp();
                    let spatial = if dx == 0 && dy == 0 {
                        2.0
                    } else if dx == 0 || dy == 0 {
                        1.0
                    } else {
                        0.7
                    };
                    let w = spatial * wp * nd * nd;
                    sum += rgb[q_idx] * w;
                    w_sum += w;
                }
            }
            if w_sum > 0.0 {
                out[c_idx] = sum / w_sum;
            }
        }
    }
    out
}

/// Wave-front BFS gutter dilation in `O(res^2)` without full-buffer copies per iteration.
pub(crate) fn dilate_gutters(rgb: &mut [Vec3], valid: &mut [bool], res: usize, iterations: u32) {
    if iterations == 0 || res == 0 {
        return;
    }
    let res_i = res as i32;
    let total = res * res;
    let mut queued = valid.to_vec();
    let mut frontier: Vec<usize> = Vec::new();
    let mut next_frontier: Vec<usize> = Vec::new();
    let mut pending: Vec<(usize, Vec3)> = Vec::new();

    // Seed frontier with invalid texels adjacent to at least one valid 8-neighbor.
    for idx in 0..total {
        if !valid[idx] {
            continue;
        }
        let x = (idx % res) as i32;
        let y = (idx / res) as i32;
        for dy in -1..=1 {
            let ny = y + dy;
            if ny < 0 || ny >= res_i { continue; }
            for dx in -1..=1 {
                if dx == 0 && dy == 0 { continue; }
                let nx = x + dx;
                if nx < 0 || nx >= res_i { continue; }
                let n_idx = (ny as usize) * res + (nx as usize);
                if !queued[n_idx] {
                    queued[n_idx] = true;
                    frontier.push(n_idx);
                }
            }
        }
    }

    for _ in 0..iterations {
        if frontier.is_empty() {
            break;
        }
        pending.clear();
        next_frontier.clear();
        for &idx in &frontier {
            let x = (idx % res) as i32;
            let y = (idx / res) as i32;
            let mut sum = Vec3::ZERO;
            let mut count = 0u32;
            for dy in -1..=1 {
                let ny = y + dy;
                if ny < 0 || ny >= res_i { continue; }
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 { continue; }
                    let nx = x + dx;
                    if nx < 0 || nx >= res_i { continue; }
                    let n_idx = (ny as usize) * res + (nx as usize);
                    if valid[n_idx] {
                        sum += rgb[n_idx];
                        count += 1;
                    } else if !queued[n_idx] {
                        queued[n_idx] = true;
                        next_frontier.push(n_idx);
                    }
                }
            }
            if count > 0 {
                pending.push((idx, sum / (count as f32)));
            }
        }
        for &(idx, color) in &pending {
            rgb[idx] = color;
            valid[idx] = true;
        }
        std::mem::swap(&mut frontier, &mut next_frontier);
    }
}

#[inline]
fn barycentric_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Option<Vec3> {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = p - a;
    let denom = v0.perp_dot(v1);
    if denom.abs() < 1e-10 {
        return None;
    }
    let inv = 1.0 / denom;
    let v = v2.perp_dot(v1) * inv;
    let w = v0.perp_dot(v2) * inv;
    let u = 1.0 - v - w;
    Some(Vec3::new(u, v, w))
}

/// Closest point barycentric coordinates on 2D triangle `(a, b, c)` to point `p`.
fn closest_point_barycentric_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return Vec3::new(1.0, 0.0, 0.0);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return Vec3::new(0.0, 1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-12);
        return Vec3::new(1.0 - v, v, 0.0);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return Vec3::new(0.0, 0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-12);
        return Vec3::new(1.0 - w, 0.0, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12);
        return Vec3::new(0.0, 1.0 - w, w);
    }
    let denom = (va + vb + vc).max(1e-12);
    let v = vb / denom;
    let w = vc / denom;
    Vec3::new(1.0 - v - w, v, w)
}

/// Exact SAT overlap test between a 2D triangle and pixel square `[px, px+1] × [py, py+1]`.
fn tri_overlaps_pixel(a: Vec2, b: Vec2, c: Vec2, px: f32, py: f32) -> bool {
    let t_min = a.min(b).min(c);
    let t_max = a.max(b).max(c);
    if t_max.x < px || t_min.x > px + 1.0 || t_max.y < py || t_min.y > py + 1.0 {
        return false;
    }
    let corners = [
        Vec2::new(px, py),
        Vec2::new(px + 1.0, py),
        Vec2::new(px + 1.0, py + 1.0),
        Vec2::new(px, py + 1.0),
    ];
    let edges = [b - a, c - b, a - c];
    for e in edges {
        let axis = Vec2::new(-e.y, e.x);
        if axis.length_squared() < 1e-12 {
            continue;
        }
        let ta = a.dot(axis);
        let tb = b.dot(axis);
        let tc = c.dot(axis);
        let tmin = ta.min(tb).min(tc);
        let tmax = ta.max(tb).max(tc);

        let mut bmin = f32::INFINITY;
        let mut bmax = f32::NEG_INFINITY;
        for corner in corners {
            let d = corner.dot(axis);
            bmin = bmin.min(d);
            bmax = bmax.max(d);
        }
        if tmax < bmin || bmax < tmin {
            return false;
        }
    }
    true
}
