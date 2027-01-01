//! Compact 32-byte flat triangle BVH with fast slab and Möller–Trumbore queries.

use glam::{Vec2, Vec3};

const LEAF_THRESHOLD: usize = 4;
const SAH_BINS: usize = 8;
const MAX_TRAVERSAL_STACK: usize = 64;

/// World-space triangle stored inside `BakeBvh`.
#[derive(Clone, Copy, Debug)]
pub struct BakeTriangle {
    pub v0: Vec3,
    pub e1: Vec3,
    pub e2: Vec3,
    pub n0: Vec3,
    pub n1: Vec3,
    pub n2: Vec3,
    pub uv2_0: Vec2,
    pub uv2_1: Vec2,
    pub uv2_2: Vec2,
    pub albedo: Vec3,
    pub emissive: Vec3,
    pub slice: u32,
    pub receives_lightmap: bool,
    pub double_sided: bool,
    pub geom_normal: Vec3,
}

impl BakeTriangle {
    #[inline]
    pub fn aabb(&self) -> (Vec3, Vec3) {
        let v1 = self.v0 + self.e1;
        let v2 = self.v0 + self.e2;
        (self.v0.min(v1).min(v2), self.v0.max(v1).max(v2))
    }

    #[inline]
    pub fn centroid(&self) -> Vec3 {
        let v1 = self.v0 + self.e1;
        let v2 = self.v0 + self.e2;
        (self.v0 + v1 + v2) * (1.0 / 3.0)
    }
}

/// Result returned by `BakeBvh::intersect_closest`.
#[derive(Clone, Copy, Debug)]
pub struct BvhHit {
    pub t: f32,
    pub tri_idx: u32,
    pub u: f32,
    pub v: f32,
    pub normal: Vec3,
    pub geom_normal: Vec3,
    pub uv2: Vec2,
    pub albedo: Vec3,
    pub emissive: Vec3,
    pub slice: u32,
    pub receives_lightmap: bool,
    pub double_sided: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct BvhNode {
    aabb_min: [f32; 3],
    left_or_first: u32,
    aabb_max: [f32; 3],
    count: u32,
}

const _: () = assert!(std::mem::size_of::<BvhNode>() == 32);

/// Flat array-backed bounding volume hierarchy for lightmap ray queries.
#[derive(Clone, Debug)]
pub struct BakeBvh {
    pub triangles: Vec<BakeTriangle>,
    nodes: Vec<BvhNode>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl BakeBvh {
    /// Builds a flat BVH over `triangles` using binned SAH with median fallback.
    pub fn build(mut triangles: Vec<BakeTriangle>) -> Self {
        if triangles.is_empty() {
            return Self {
                triangles,
                nodes: Vec::new(),
                bounds_min: Vec3::ZERO,
                bounds_max: Vec3::ZERO,
            };
        }
        let tri_count = triangles.len();
        let mut nodes = Vec::with_capacity(tri_count * 2);
        nodes.push(BvhNode {
            aabb_min: [0.0; 3],
            left_or_first: 0,
            aabb_max: [0.0; 3],
            count: tri_count as u32,
        });
        Self::build_node(&mut nodes, &mut triangles, 0, 0, tri_count, 0);
        let bounds_min = Vec3::from_array(nodes[0].aabb_min);
        let bounds_max = Vec3::from_array(nodes[0].aabb_max);
        Self {
            triangles,
            nodes,
            bounds_min,
            bounds_max,
        }
    }

    fn build_node(
        nodes: &mut Vec<BvhNode>,
        triangles: &mut [BakeTriangle],
        node_idx: usize,
        start: usize,
        end: usize,
        depth: usize,
    ) {
        let count = end - start;
        let mut b_min = Vec3::splat(f32::INFINITY);
        let mut b_max = Vec3::splat(f32::NEG_INFINITY);
        let mut c_min = Vec3::splat(f32::INFINITY);
        let mut c_max = Vec3::splat(f32::NEG_INFINITY);

        for tri in &triangles[start..end] {
            let (tmin, tmax) = tri.aabb();
            b_min = b_min.min(tmin);
            b_max = b_max.max(tmax);
            let c = tri.centroid();
            c_min = c_min.min(c);
            c_max = c_max.max(c);
        }

        nodes[node_idx].aabb_min = b_min.to_array();
        nodes[node_idx].aabb_max = b_max.to_array();

        if count <= LEAF_THRESHOLD || depth >= 48 {
            nodes[node_idx].left_or_first = start as u32;
            nodes[node_idx].count = count as u32;
            return;
        }

        let extent = c_max - c_min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };

        let axis_min = c_min[axis];
        let axis_span = extent[axis];
        let mut split = if axis_span > 1e-6 {
            Self::find_sah_split(&triangles[start..end], axis, axis_min, axis_span)
                .map(|pos| Self::partition_by_pos(&mut triangles[start..end], axis, pos) + start)
                .unwrap_or(start)
        } else {
            start
        };

        if split == start || split == end {
            split = start + count / 2;
            triangles[start..end].select_nth_unstable_by(count / 2, |a, b| {
                a.centroid()[axis].total_cmp(&b.centroid()[axis])
            });
        }

        let left_idx = nodes.len();
        nodes.push(BvhNode {
            aabb_min: [0.0; 3],
            left_or_first: 0,
            aabb_max: [0.0; 3],
            count: 0,
        });
        nodes.push(BvhNode {
            aabb_min: [0.0; 3],
            left_or_first: 0,
            aabb_max: [0.0; 3],
            count: 0,
        });
        nodes[node_idx].left_or_first = left_idx as u32;
        nodes[node_idx].count = 0;

        Self::build_node(nodes, triangles, left_idx, start, split, depth + 1);
        Self::build_node(nodes, triangles, left_idx + 1, split, end, depth + 1);
    }

    fn find_sah_split(tris: &[BakeTriangle], axis: usize, min_c: f32, span: f32) -> Option<f32> {
        #[derive(Clone, Copy)]
        struct Bin {
            min: Vec3,
            max: Vec3,
            count: u32,
        }
        let mut bins = [Bin {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
            count: 0,
        }; SAH_BINS];
        let scale = SAH_BINS as f32 / span;

        for tri in tris {
            let c = tri.centroid()[axis];
            let bin_idx = (((c - min_c) * scale) as usize).min(SAH_BINS - 1);
            let (tmin, tmax) = tri.aabb();
            bins[bin_idx].min = bins[bin_idx].min.min(tmin);
            bins[bin_idx].max = bins[bin_idx].max.max(tmax);
            bins[bin_idx].count += 1;
        }

        let mut left_area = [0.0_f32; SAH_BINS - 1];
        let mut left_count = [0u32; SAH_BINS - 1];
        let mut l_min = Vec3::splat(f32::INFINITY);
        let mut l_max = Vec3::splat(f32::NEG_INFINITY);
        let mut l_sum = 0u32;
        for i in 0..(SAH_BINS - 1) {
            l_sum += bins[i].count;
            left_count[i] = l_sum;
            if bins[i].count > 0 {
                l_min = l_min.min(bins[i].min);
                l_max = l_max.max(bins[i].max);
                left_area[i] = aabb_surface_area(l_min, l_max);
            }
        }

        let mut r_min = Vec3::splat(f32::INFINITY);
        let mut r_max = Vec3::splat(f32::NEG_INFINITY);
        let mut r_sum = 0u32;
        let mut best_cost = f32::INFINITY;
        let mut best_bin = None;
        for i in (1..SAH_BINS).rev() {
            r_sum += bins[i].count;
            if bins[i].count > 0 {
                r_min = r_min.min(bins[i].min);
                r_max = r_max.max(bins[i].max);
            }
            let lc = left_count[i - 1];
            if lc == 0 || r_sum == 0 {
                continue;
            }
            let cost = lc as f32 * left_area[i - 1] + r_sum as f32 * aabb_surface_area(r_min, r_max);
            if cost < best_cost {
                best_cost = cost;
                best_bin = Some(i);
            }
        }

        best_bin.map(|i| min_c + (i as f32 / SAH_BINS as f32) * span)
    }

    fn partition_by_pos(tris: &mut [BakeTriangle], axis: usize, split_pos: f32) -> usize {
        let mut i = 0;
        let mut j = tris.len();
        while i < j {
            if tris[i].centroid()[axis] < split_pos {
                i += 1;
            } else {
                j -= 1;
                tris.swap(i, j);
            }
        }
        i
    }

    /// Finds the closest ray-triangle intersection in `[t_min, t_max]`.
    pub fn intersect_closest(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> Option<BvhHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(dir);
        let mut best_t = t_max;
        let mut best_tri: Option<(u32, f32, f32)> = None;
        let Some(root_t) = ray_aabb(origin, dir, inv_dir, self.nodes[0].aabb_min, self.nodes[0].aabb_max, t_min, best_t) else {
            return None;
        };
        let mut stack = [(0usize, 0.0f32); MAX_TRAVERSAL_STACK];
        let mut sp = 0usize;
        let mut overflow: Vec<(usize, f32)> = Vec::new();
        let push = |idx: usize, t_entry: f32, stack: &mut [(usize, f32); MAX_TRAVERSAL_STACK], sp: &mut usize, overflow: &mut Vec<(usize, f32)>| {
            if *sp < MAX_TRAVERSAL_STACK {
                stack[*sp] = (idx, t_entry);
                *sp += 1;
            } else {
                overflow.push((idx, t_entry));
            }
        };
        push(0, root_t, &mut stack, &mut sp, &mut overflow);

        while sp > 0 || !overflow.is_empty() {
            let (node_idx, t_entry) = if let Some(entry) = overflow.pop() {
                entry
            } else {
                sp -= 1;
                stack[sp]
            };
            if t_entry > best_t {
                continue;
            }
            let node = &self.nodes[node_idx];
            if node.count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for (offset, tri) in self.triangles[first..end].iter().enumerate() {
                    if let Some((t, u, v)) = ray_triangle(origin, dir, tri, t_min, best_t) {
                        best_t = t;
                        best_tri = Some(((first + offset) as u32, u, v));
                    }
                }
            } else {
                let left = node.left_or_first as usize;
                let right = left + 1;
                let d_l = ray_aabb(origin, dir, inv_dir, self.nodes[left].aabb_min, self.nodes[left].aabb_max, t_min, best_t);
                let d_r = ray_aabb(origin, dir, inv_dir, self.nodes[right].aabb_min, self.nodes[right].aabb_max, t_min, best_t);
                match (d_l, d_r) {
                    (Some(tl), Some(tr)) => {
                        if tl <= tr {
                            push(right, tr, &mut stack, &mut sp, &mut overflow);
                            push(left, tl, &mut stack, &mut sp, &mut overflow);
                        } else {
                            push(left, tl, &mut stack, &mut sp, &mut overflow);
                            push(right, tr, &mut stack, &mut sp, &mut overflow);
                        }
                    }
                    (Some(tl), None) => push(left, tl, &mut stack, &mut sp, &mut overflow),
                    (None, Some(tr)) => push(right, tr, &mut stack, &mut sp, &mut overflow),
                    (None, None) => {}
                }
            }
        }

        let (tri_idx, u, v) = best_tri?;
        let tri = &self.triangles[tri_idx as usize];
        let w = 1.0 - u - v;
        let normal = (tri.n0 * w + tri.n1 * u + tri.n2 * v).normalize_or_zero();
        let normal = if normal.length_squared() < 1e-6 { tri.geom_normal } else { normal };
        Some(BvhHit {
            t: best_t,
            tri_idx,
            u,
            v,
            normal,
            geom_normal: tri.geom_normal,
            uv2: tri.uv2_0 * w + tri.uv2_1 * u + tri.uv2_2 * v,
            albedo: tri.albedo,
            emissive: tri.emissive,
            slice: tri.slice,
            receives_lightmap: tri.receives_lightmap,
            double_sided: tri.double_sided,
        })
    }

    /// Returns `true` if any triangle intersects the ray segment `[t_min, t_max]`.
    pub fn intersect_any(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = safe_inv_dir(dir);
        if ray_aabb(origin, dir, inv_dir, self.nodes[0].aabb_min, self.nodes[0].aabb_max, t_min, t_max).is_none() {
            return false;
        }
        let mut stack = [0usize; MAX_TRAVERSAL_STACK];
        let mut sp = 0usize;
        let mut overflow: Vec<usize> = Vec::new();
        stack[sp] = 0;
        sp += 1;

        while sp > 0 || !overflow.is_empty() {
            let node_idx = if let Some(idx) = overflow.pop() {
                idx
            } else {
                sp -= 1;
                stack[sp]
            };
            let node = &self.nodes[node_idx];
            if node.count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for tri in &self.triangles[first..end] {
                    if ray_triangle(origin, dir, tri, t_min, t_max).is_some() {
                        return true;
                    }
                }
            } else {
                let left = node.left_or_first as usize;
                let right = left + 1;
                if ray_aabb(origin, dir, inv_dir, self.nodes[left].aabb_min, self.nodes[left].aabb_max, t_min, t_max).is_some() {
                    if sp < MAX_TRAVERSAL_STACK { stack[sp] = left; sp += 1; } else { overflow.push(left); }
                }
                if ray_aabb(origin, dir, inv_dir, self.nodes[right].aabb_min, self.nodes[right].aabb_max, t_min, t_max).is_some() {
                    if sp < MAX_TRAVERSAL_STACK { stack[sp] = right; sp += 1; } else { overflow.push(right); }
                }
            }
        }
        false
    }
}

#[inline]
fn aabb_surface_area(b_min: Vec3, b_max: Vec3) -> f32 {
    let e = (b_max - b_min).max(Vec3::ZERO);
    2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
}

#[inline]
fn safe_inv_dir(dir: Vec3) -> Vec3 {
    Vec3::new(
        if dir.x.abs() > 1e-12 { 1.0 / dir.x } else { 0.0 },
        if dir.y.abs() > 1e-12 { 1.0 / dir.y } else { 0.0 },
        if dir.z.abs() > 1e-12 { 1.0 / dir.z } else { 0.0 },
    )
}

#[inline]
fn ray_aabb(
    origin: Vec3,
    dir: Vec3,
    inv_dir: Vec3,
    b_min: [f32; 3],
    b_max: [f32; 3],
    t_min: f32,
    t_max: f32,
) -> Option<f32> {
    let bmin = Vec3::from_array(b_min);
    let bmax = Vec3::from_array(b_max);
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let zero = dir.abs().cmple(Vec3::splat(1e-12));
    let outside = origin.cmplt(bmin) | origin.cmpgt(bmax);
    let slab_min = Vec3::select(
        zero,
        Vec3::select(outside, Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        t0.min(t1),
    );
    let slab_max = Vec3::select(
        zero,
        Vec3::select(outside, Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY)),
        t0.max(t1),
    );
    let near = slab_min.x.max(slab_min.y).max(slab_min.z).max(t_min);
    let far = slab_max.x.min(slab_max.y).min(slab_max.z).min(t_max);
    (near <= far).then_some(near)
}

#[inline]
fn ray_triangle(origin: Vec3, dir: Vec3, tri: &BakeTriangle, t_min: f32, t_max: f32) -> Option<(f32, f32, f32)> {
    let pvec = dir.cross(tri.e2);
    let det = tri.e1.dot(pvec);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - tri.v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(tri.e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = tri.e2.dot(qvec) * inv_det;
    if t < t_min || t > t_max {
        return None;
    }
    Some((t, u, v))
}
