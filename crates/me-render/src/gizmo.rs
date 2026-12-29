//! Late-submit 3D Editor Gizmo math (View/Translate/Rotate/Scale), 3D axis ray picking,
//! axis-line/ring drag projection, and scene entity BVH ray picking.

use crate::extract::MeshRenderer;
use crate::primitives::builtin_mesh_aabb;
use me_base::{Mat4, Quat, Vec2, Vec3, Vec4};
use me_ecs::spatial_bvh::{Aabb3, Bvh3D, BvhItem, Ray3, RayHit3};
use me_ecs::{Entity, World, WorldTransform};

/// Radius shared by the rendered colored rings, pointer picking, and rotation drags.
pub const AXIS_RING_RADIUS: f32 = 0.92;

/// Radius of the view-facing rotation ring in handle units. The colored axes
/// use 0.92, so keep its hit band well below half the separation.
pub const VIEW_RING_RADIUS: f32 = 1.04;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GizmoMode {
    /// Unity `Q` Hand / View tool (LMB drags to pan scene camera).
    View,
    /// Unity `W` Move tool.
    #[default]
    Translate,
    /// Unity `E` Rotate tool.
    Rotate,
    /// Unity `R` Scale tool.
    Scale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
    XY,
    XZ,
    YZ,
    All,
}

impl GizmoAxis {
    pub fn unit(self) -> Vec3 {
        match self {
            Self::X | Self::YZ => Vec3::X,
            Self::Y | Self::XZ => Vec3::Y,
            Self::Z | Self::XY => Vec3::Z,
            Self::All => Vec3::ONE,
        }
    }

    /// For planar move handles (`XY`, `XZ`, `YZ`), returns the local plane normal.
    pub fn plane_normal(self) -> Option<Vec3> {
        match self {
            Self::XY => Some(Vec3::Z),
            Self::XZ => Some(Vec3::Y),
            Self::YZ => Some(Vec3::X),
            _ => None,
        }
    }
}

/// Unproject screen pixel `(px, py)` inside `[w, h]` into a world-space picking ray.
pub fn screen_to_world_ray(
    px: f32,
    py: f32,
    viewport: Vec2,
    view: Mat4,
    proj: Mat4,
    camera_pos: Vec3,
) -> Ray3 {
    let nx = (px / viewport.x.max(1.0)) * 2.0 - 1.0;
    let ny = 1.0 - (py / viewport.y.max(1.0)) * 2.0;
    // Unproject relative to the eye. Inverting the translated projection loses
    // precision in the far endpoint, even for a modest camera offset.
    let mut rotation = view;
    rotation.w_axis = Vec4::W;
    let inv_vp = (proj * rotation).inverse();
    let near_clip = inv_vp * Vec4::new(nx, ny, 0.0, 1.0);
    let far_clip = inv_vp * Vec4::new(nx, ny, 1.0, 1.0);
    let near = if near_clip.w.abs() > 1e-5 {
        near_clip.truncate() / near_clip.w
    } else {
        Vec3::ZERO
    };
    let dir = (far_clip.truncate() - near * far_clip.w).normalize_or_zero();
    Ray3 {
        origin: camera_pos + near,
        direction: if dir.length_squared() < 1e-6 { -Vec3::Z } else { dir },
    }
}

/// Closest parameter `s` along line `(line_origin + line_dir * s)` to `ray`, plus closest squared distance.
pub fn ray_line_closest(ray: Ray3, line_origin: Vec3, line_dir: Vec3) -> (f32, f32) {
    let u = ray.direction.normalize_or_zero();
    let v = line_dir.normalize_or_zero();
    let w0 = ray.origin - line_origin;
    let a = u.dot(u);
    let b = u.dot(v);
    let c = v.dot(v);
    let d = u.dot(w0);
    let e = v.dot(w0);
    let denom = a * c - b * b;
    let (sc, tc) = if denom.abs() < 1e-6 {
        (0.0, e / c.max(1e-6))
    } else {
        let sc = ((b * e - c * d) / denom).max(0.0);
        let tc = (a * e - b * d) / denom;
        (sc, tc)
    };
    let p_ray = ray.origin + u * sc;
    let p_line = line_origin + v * tc;
    (tc, (p_ray - p_line).length_squared())
}

/// Intersect `ray` with a plane `(origin, normal)`. Returns hit point if not nearly parallel.
pub fn ray_plane_intersect(ray: Ray3, plane_origin: Vec3, plane_normal: Vec3) -> Option<Vec3> {
    let denom = ray.direction.dot(plane_normal);
    if denom.abs() < 1e-4 {
        return None;
    }
    let t = (plane_origin - ray.origin).dot(plane_normal) / denom;
    if t < 0.0 {
        return None;
    }
    Some(ray.origin + ray.direction * t)
}

/// Hit the 3D Move gizmo's center sphere, with a small tolerance around its visible radius.
pub fn pick_move_center(ray: Ray3, origin: Vec3, scale: f32) -> bool {
    let Some(direction) = ray.direction.try_normalize() else { return false; };
    let delta = origin - ray.origin;
    let depth = delta.dot(direction);
    depth >= 0.0 && (delta - direction * depth).length_squared() <= (scale.max(0.15) * 0.075).powi(2)
}

/// Map the pointer ray to a radial direction on the selected rotation ring.
pub fn rotation_ring_direction(ray: Ray3, center: Vec3, normal: Vec3, radius: f32) -> Option<Vec3> {
    let eye = ray.origin - center;
    let direction = ray.direction.try_normalize()?;
    if eye.try_normalize()?.dot(normal).abs() > 0.075 {
        // Work relative to the center so a small ring offset survives at large world coordinates.
        let denom = direction.dot(normal);
        if denom.abs() < 1e-5 { return None; }
        let depth = -eye.dot(normal) / denom;
        if depth < 0.0 { return None; }
        return (eye + direction * depth).try_normalize();
    }

    // Viewed edge-on, both halves project onto the same narrow strip. Use the
    // near side of the rotation sphere, which is the bright half of the torus.
    let depth = -eye.dot(direction);
    if depth < 0.0 { return None; }
    let closest = eye + direction * depth;
    let half_chord = (radius * radius - closest.length_squared()).max(0.0).sqrt();
    let front = closest - direction * half_chord;
    (front - normal * front.dot(normal)).try_normalize()
}

/// Scene 2D retains its planar handles. Looking straight through a sprite must
/// not turn its interior into a target for tilting it about X or Y.
pub fn pick_planar_rotation_axis(ray: Ray3, origin: Vec3, basis_rot: Quat, scale: f32) -> Option<GizmoAxis> {
    let s = scale.max(0.15);
    let radius = s * AXIS_RING_RADIUS;
    let band = s * 0.15;
    let view_dir = (ray.origin - origin).normalize_or_zero();
    let mut best: Option<(GizmoAxis, f32)> = None;
    for ax in [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z] {
        let normal = (basis_rot * ax.unit()).normalize_or_zero();
        if let Some(hit) = ray_plane_intersect(ray, origin, normal) {
            let radial = hit - origin;
            let r = radial.length();
            let err = (r - radius).abs();
            // Prefer front hemisphere of the rotation sphere just like Unity
            if err <= band && radial.normalize_or_zero().dot(view_dir) > -0.25 && best.is_none_or(|(_, e)| err < e) {
                best = Some((ax, err));
            }
        }
    }
    best.map(|(ax, _)| ax)
}

/// Hit-test `ray` against the 3D Transform Gizmo handles for `mode` at `(origin, basis_rot, scale)`.
pub fn pick_gizmo_axis(
    ray: Ray3,
    mode: GizmoMode,
    origin: Vec3,
    basis_rot: Quat,
    scale: f32,
) -> Option<GizmoAxis> {
    let s = scale.max(0.15);
    let axes = [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z];
    match mode {
        GizmoMode::View => None,
        GizmoMode::Translate => {
            // 1. Check planar drag squares (XY, XZ, YZ) first so they're easy to grab like Unity
            let mut best_plane: Option<(GizmoAxis, f32)> = None;
            for (ax, u_local, v_local, n_local) in [
                (GizmoAxis::XY, Vec3::X, Vec3::Y, Vec3::Z),
                (GizmoAxis::XZ, Vec3::X, Vec3::Z, Vec3::Y),
                (GizmoAxis::YZ, Vec3::Y, Vec3::Z, Vec3::X),
            ] {
                let u = (basis_rot * u_local).normalize_or_zero();
                let v = (basis_rot * v_local).normalize_or_zero();
                let n = (basis_rot * n_local).normalize_or_zero();
                if let Some(hit) = ray_plane_intersect(ray, origin, n) {
                    let d = hit - origin;
                    let cu = d.dot(u);
                    let cv = d.dot(v);
                    if cu >= s * 0.19 && cu <= s * 0.47 && cv >= s * 0.19 && cv <= s * 0.47 {
                        let dist = (hit - ray.origin).length_squared();
                        if best_plane.is_none_or(|(_, bd)| dist < bd) {
                            best_plane = Some((ax, dist));
                        }
                    }
                }
            }
            if let Some((ax, _)) = best_plane {
                return Some(ax);
            }
            // 2. Check X/Y/Z shafts + cones
            let threshold_sq = (s * 0.14).powi(2);
            let mut best: Option<(GizmoAxis, f32)> = None;
            for ax in axes {
                let dir = (basis_rot * ax.unit()).normalize_or_zero();
                let (tc, dist_sq) = ray_line_closest(ray, origin, dir);
                if tc >= s * 0.06 && tc <= s * 1.18 && dist_sq <= threshold_sq
                    && best.is_none_or(|(_, d)| dist_sq < d)
                {
                    best = Some((ax, dist_sq));
                }
            }
            best.map(|(ax, _)| ax)
        }
        GizmoMode::Scale => {
            // 1. Check center white uniform-scale cube first
            let to_o = origin - ray.origin;
            let proj = to_o.dot(ray.direction).max(0.0);
            let closest = ray.origin + ray.direction * proj;
            if (closest - origin).length_squared() <= (s * 0.14).powi(2) {
                return Some(GizmoAxis::All);
            }
            // 2. Check X/Y/Z shafts + tip cubes
            let threshold_sq = (s * 0.14).powi(2);
            let mut best: Option<(GizmoAxis, f32)> = None;
            for ax in axes {
                let dir = (basis_rot * ax.unit()).normalize_or_zero();
                let (tc, dist_sq) = ray_line_closest(ray, origin, dir);
                if tc >= s * 0.12 && tc <= s * 1.10 && dist_sq <= threshold_sq
                    && best.is_none_or(|(_, d)| dist_sq < d)
                {
                    best = Some((ax, dist_sq));
                }
            }
            best.map(|(ax, _)| ax)
        }
        GizmoMode::Rotate => {
            let radius = s * AXIS_RING_RADIUS;
            let eye = ray.origin - origin;
            let direction = ray.direction.try_normalize()?;
            let view_dir = eye.normalize_or_zero();
            let band_sq = (s * 0.065).powi(2);
            let tie_sq = (s * 0.001).powi(2);
            let mut best: Option<(GizmoAxis, f32, f32)> = None;
            for ax in axes {
                let normal = (basis_rot * ax.unit()).normalize_or_zero();
                let Some(radial) = rotation_ring_direction(ray, origin, normal, radius) else { continue };
                if radial.dot(view_dir) < -0.25 { continue; }
                let offset = radial * radius - eye;
                let depth = offset.dot(direction);
                let distance_sq = offset.cross(direction).length_squared();
                if depth >= 0.0 && distance_sq <= band_sq &&
                    best.is_none_or(|(_, error, near)| distance_sq + tie_sq < error ||
                        (distance_sq - error).abs() <= tie_sq && depth < near)
                {
                    best = Some((ax, distance_sq, depth));
                }
            }
            best.map(|(ax, _, _)| ax)
        }
    }
}

/// Lightweight CPU copy of a mesh's positions, UVs, triangle indices, and local AABB for exact ray picking.
#[derive(Clone, Debug)]
pub struct PickMeshData {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub geometry_blake3: [u8; 32],
}

impl PickMeshData {
    pub fn from_cooked(mesh: &me_base::CookedMesh) -> Self {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        let mut positions = Vec::with_capacity(mesh.vertices.len());
        for v in &mesh.vertices {
            let p = Vec3::from_array(v.position);
            mn = mn.min(p);
            mx = mx.max(p);
            positions.push(v.position);
        }
        if !mn.x.is_finite() {
            mn = Vec3::splat(-0.5);
            mx = Vec3::splat(0.5);
        }
        #[cfg(all(feature = "assets", feature = "nav"))]
        let geometry_blake3 = me_asset::navmesh::mesh_geometry_blake3(&positions, &mesh.indices);
        #[cfg(not(all(feature = "assets", feature = "nav")))]
        let geometry_blake3 = [0u8; 32];
        Self { positions, uvs: mesh.vertices.iter().map(|v| v.uv).collect(), indices: mesh.indices.clone(), bounds_min: mn, bounds_max: mx, geometry_blake3 }
    }
}

pub fn transform_aabb(mat: Mat4, mn: Vec3, mx: Vec3) -> (Vec3, Vec3) {
    let corners = [
        Vec3::new(mn.x, mn.y, mn.z), Vec3::new(mx.x, mn.y, mn.z),
        Vec3::new(mn.x, mx.y, mn.z), Vec3::new(mx.x, mx.y, mn.z),
        Vec3::new(mn.x, mn.y, mx.z), Vec3::new(mx.x, mn.y, mx.z),
        Vec3::new(mn.x, mx.y, mx.z), Vec3::new(mx.x, mx.y, mx.z),
    ];
    let mut wmin = Vec3::splat(f32::INFINITY);
    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
    for c in corners {
        let p = mat.transform_point3(c);
        wmin = wmin.min(p);
        wmax = wmax.max(p);
    }
    (wmin, wmax)
}

fn ray_aabb_t(ray: Ray3, mn: Vec3, mx: Vec3, max_t: f32) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = max_t;
    for axis in 0..3 {
        let o = ray.origin[axis];
        let d = ray.direction[axis];
        if d.abs() < 1e-8 {
            if o < mn[axis] || o > mx[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t0 = (mn[axis] - o) * inv;
            let mut t1 = (mx[axis] - o) * inv;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            tmin = tmin.max(t0);
            tmax = tmax.min(t1);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

pub fn ray_triangle_t(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3, max_t: f32) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tvec.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    (t > 1e-4 && t < max_t).then_some(t)
}

#[cfg(all(feature = "anim", feature = "assets"))]
pub(crate) struct PickSkin<'a> {
    pub bounds: &'a crate::skinning_3d::SkinBounds,
    pub palette: &'a [me_anim::SkinMatrixGpu],
    pub vertices: &'a [me_asset::gltf_skin::SkinVertexData],
}

#[cfg(all(feature = "anim", feature = "assets"))]
impl PickSkin<'_> {
    /// Only deform ray candidates, once per vertex. Reuse the same scratch buffer across instances.
    fn positions(&self, source: &[[f32; 3]], scratch: &mut Vec<[f32; 3]>) {
        scratch.clear();
        scratch.extend(source.iter().zip(self.vertices).map(|(&point, vertex)| {
            let point = Vec3::from_array(point);
            let mut result = Vec3::ZERO;
            for (joint, weight) in vertex.joints.into_iter().zip(vertex.weights) {
                if weight > 0.0 {
                    let matrix = Mat4::from_cols_array_2d(&self.palette[joint as usize].cols);
                    result += matrix.transform_point3(point) * weight;
                }
            }
            (result / vertex.weights.iter().sum::<f32>()).to_array()
        }));
    }
}

/// Pixel-exact ray picking: coarse world-AABB cull using real mesh bounds + Möller–Trumbore
/// ray-triangle intersection across all registered built-in & imported GLB meshes.
pub fn pick_entity_ray_meshes(
    world: &mut World,
    ray: Ray3,
    meshes: &[PickMeshData],
    allow: impl FnMut(Entity) -> bool,
) -> Option<RayHit3> {
    pick_scene_meshes(world, ray, meshes, allow, None)
}

pub(crate) fn pick_scene_meshes(world: &mut World, ray: Ray3, meshes: &[PickMeshData], mut allow: impl FnMut(Entity) -> bool, renderer: Option<&crate::SceneRenderer>) -> Option<RayHit3> {
    let max_t = 1000.0f32;
    let mut q = world.query::<(Entity, &WorldTransform, &MeshRenderer)>();
    let mut candidates = Vec::new();
    for (e, wt, mr) in q.iter(world) {
        if !allow(e) {
            continue;
        }
        let mid = mr.mesh_id as usize;
        let Some(pm) = meshes.get(mid) else {
            continue;
        };
        let mat = wt.to_mat4();
        #[cfg(all(feature = "anim", feature = "assets"))]
        let mut skin = renderer.and_then(|r| r.pick_skin(world, e, mr.mesh_id));
        #[cfg(all(feature = "anim", feature = "assets"))]
        let (wmin, wmax) = match skin.as_ref().and_then(|s| s.bounds.transformed(mat, s.palette)) {
            Some((center, size)) => (center - size * 0.5, center + size * 0.5),
            None => {
                skin = None;
                transform_aabb(mat, pm.bounds_min, pm.bounds_max)
            }
        };
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let skin: Option<()> = { let _ = renderer; None };
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let (wmin, wmax) = transform_aabb(mat, pm.bounds_min, pm.bounds_max);
        if let Some(t_aabb) = ray_aabb_t(ray, wmin, wmax, max_t) {
            candidates.push((t_aabb, e, mat, mid, skin));
        }
    }
    me_base::sort::sort_by(&mut candidates, |a, b| a.0.total_cmp(&b.0));

    let mut best_t = max_t;
    let mut best_entity: Option<Entity> = None;
    let mut scratch: Vec<[f32; 3]> = Vec::new();
    for (aabb_t, entity, mat, mid, skin) in candidates {
        if aabb_t >= best_t {
            break;
        }
        let pm = &meshes[mid];
        if mat.determinant() == 0.0 { continue; }
        let inv = mat.inverse();
        let local_o = inv.transform_point3(ray.origin);
        let local_d = inv.transform_vector3(ray.direction);
        let local_len = local_d.length();
        if local_len < 1e-7 {
            continue;
        }
        let local_dir = local_d / local_len;
        let max_local_t = best_t * local_len;
        let mut hit_local_t = max_local_t;
        let mut hit_any = false;
        #[cfg(all(feature = "anim", feature = "assets"))]
        let positions = if let Some(skin) = skin {
            skin.positions(&pm.positions, &mut scratch);
            &scratch
        } else { &pm.positions };
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let positions = { let _ = (skin, &mut scratch); &pm.positions };
        for tri in pm.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
                continue;
            }
            let v0 = Vec3::from_array(positions[i0]);
            let v1 = Vec3::from_array(positions[i1]);
            let v2 = Vec3::from_array(positions[i2]);
            if let Some(t) = ray_triangle_t(local_o, local_dir, v0, v1, v2, hit_local_t) {
                hit_local_t = t;
                hit_any = true;
            }
        }
        if hit_any {
            let world_hit = mat.transform_point3(local_o + local_dir * hit_local_t);
            let world_t = (world_hit - ray.origin).dot(ray.direction);
            if world_t > 0.0 && world_t < best_t {
                best_t = world_t;
                best_entity = Some(entity);
            }
        }
    }
    best_entity.map(|entity| RayHit3 {
        entity,
        distance: best_t,
        point: ray.origin + ray.direction * best_t,
    })
}

/// Pick the nearest entity in `world` along `ray` via `me_ecs::Bvh3D`, respecting an optional skip predicate.
pub fn pick_entity_ray(world: &mut World, ray: Ray3) -> Option<RayHit3> {
    pick_entity_ray_filtered(world, ray, |_| true)
}

pub fn pick_entity_ray_filtered(
    world: &mut World,
    ray: Ray3,
    mut allow: impl FnMut(Entity) -> bool,
) -> Option<RayHit3> {
    let mut bvh = Bvh3D::default();
    let mut q = world.query::<(Entity, &WorldTransform, &MeshRenderer)>();
    let items: Vec<BvhItem> = q
        .iter(world)
        .filter(|(e, _, _)| allow(*e))
        .map(|(e, wt, mr)| {
            let mat = wt.to_mat4();
            let (mn, mx) = builtin_mesh_aabb(mr.mesh_id);
            let local_half = (Vec3::from_array(mx) - Vec3::from_array(mn)).abs() * 0.5;
            let local_center = (Vec3::from_array(mn) + Vec3::from_array(mx)) * 0.5;
            let c = mat.transform_point3(local_center);
            let sx = mat.x_axis.truncate().length().max(0.1);
            let sy = mat.y_axis.truncate().length().max(0.1);
            let sz = mat.z_axis.truncate().length().max(0.1);
            let half = Vec3::new(local_half.x * sx, local_half.y * sy, local_half.z * sz);
            BvhItem {
                entity: e,
                bounds: Aabb3::new(c - half, c + half),
            }
        })
        .collect();
    bvh.rebuild(items);
    bvh.raycast_first(ray, 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_direction_is_independent_of_camera_translation() {
        use crate::extract::ExtractedCamera;
        let forward = Quat::from_rotation_x(-0.5) * Vec3::NEG_Z;
        let offset = Vec3::new(4096.0, 0.0, 0.0);
        for mut camera in [
            ExtractedCamera::from_pose_perspective(Vec3::ZERO, forward, Vec3::Y, 60.0, 2.0, 0.08, 600.0),
            ExtractedCamera::from_pose_ortho(Vec3::ZERO, forward, Vec3::Y, 10.0, 2.0),
        ] {
            let ray = |view, eye, x| screen_to_world_ray(x, 250.0, Vec2::new(1000.0, 500.0), view, camera.proj, eye);
            let original = ray(camera.view, Vec3::ZERO, 300.0);
            camera.view *= Mat4::from_translation(-offset);
            let translated = ray(camera.view, offset, 300.0);
            assert!(translated.direction.abs_diff_eq(original.direction, 1e-6));
            assert!(translated.origin.abs_diff_eq(offset + original.origin, 1e-5));
            assert!(ray(camera.view, offset, 500.0).direction.abs_diff_eq(forward, 1e-6));
        }
    }

    #[test]
    fn gizmo_axis_picking_hits_translate_rotate_and_scale_handles() {
        let origin = Vec3::ZERO;
        // Ray aiming directly at +X translate handle at (0.8, 0, 0) from (0.8, 0, 5)
        let ray_x = Ray3 {
            origin: Vec3::new(0.8, 0.0, 5.0),
            direction: Vec3::NEG_Z,
        };
        assert_eq!(
            pick_gizmo_axis(ray_x, GizmoMode::Translate, origin, Quat::IDENTITY, 1.5),
            Some(GizmoAxis::X)
        );
        assert_eq!(
            pick_gizmo_axis(ray_x, GizmoMode::Scale, origin, Quat::IDENTITY, 1.5),
            Some(GizmoAxis::X)
        );
        // A diagonal point on the blue ring, away from the edge-on red and green rings.
        let ray_ring_z = Ray3 {
            origin: Vec3::new(0.6, 0.8, 0.0) * (1.5 * AXIS_RING_RADIUS) + Vec3::Z * 5.0,
            direction: Vec3::NEG_Z,
        };
        assert_eq!(
            pick_gizmo_axis(ray_ring_z, GizmoMode::Rotate, origin, Quat::IDENTITY, 1.5),
            Some(GizmoAxis::Z)
        );
        // View mode never picks a transform handle
        assert_eq!(
            pick_gizmo_axis(ray_x, GizmoMode::View, origin, Quat::IDENTITY, 1.5),
            None
        );
    }

    #[test]
    fn rotation_ring_edge_on_strip_uses_the_front_arc_and_misses_empty_pixels() {
        let center = Vec3::new(125.0, -375.0, 267.0);
        let radius = AXIS_RING_RADIUS;
        for (axis, eye_axis) in [(GizmoAxis::X, Vec3::Z), (GizmoAxis::Z, Vec3::X)] {
            let direction = -eye_axis;
            let ray = |offset: Vec3| Ray3 { origin: center + eye_axis * 9.0 + offset, direction };
            let exact = ray(Vec3::Y * (0.6 * radius));
            let expected = eye_axis * 0.8 + Vec3::Y * 0.6;
            let radial = rotation_ring_direction(exact, center, axis.unit(), radius).unwrap();
            assert!(radial.abs_diff_eq(expected, 0.0001), "{axis:?}: {radial:?}");
            let pick = |ray| pick_gizmo_axis(ray, GizmoMode::Rotate, center, Quat::IDENTITY, 1.0);
            assert_eq!(pick(exact), Some(axis));
            assert_eq!(pick_planar_rotation_axis(exact, center, Quat::IDENTITY, 1.0), None);
            assert_eq!(pick(ray(Vec3::Y * (0.6 * radius) + axis.unit() * 0.03)), Some(axis));
            assert_eq!(pick(ray(Vec3::Y * (0.6 * radius) + axis.unit() * 0.18)), None);
        }
    }

    #[test]
    fn exact_mesh_ray_pick_hits_baked_world_off_origin_geometry() {
        let mut world = World::new();
        let e = world
            .spawn((
                WorldTransform::IDENTITY,
                MeshRenderer { mesh_id: 0, ..Default::default() },
            ))
            .id();
        // Mesh vertices baked far from origin (-16, 0.5, 11) like ORCA Bistro Vespa
        let pm = PickMeshData {
            uvs: Vec::new(),
            geometry_blake3: [0; 32],
            positions: vec![
                [-16.5, 0.0, 11.0],
                [-15.5, 0.0, 11.0],
                [-16.0, 1.2, 11.0],
            ],
            indices: vec![0, 1, 2],
            bounds_min: Vec3::new(-16.5, 0.0, 11.0),
            bounds_max: Vec3::new(-15.5, 1.2, 11.0),
        };
        let ray = Ray3 {
            origin: Vec3::new(-16.0, 0.4, 16.0),
            direction: Vec3::NEG_Z,
        };
        let hit = pick_entity_ray_meshes(&mut world, ray, &[pm], |_| true)
            .expect("exact triangle raycast must hit baked-world mesh");
        assert_eq!(hit.entity, e);
        assert!((hit.distance - 5.0).abs() < 1e-3);
    }
}
