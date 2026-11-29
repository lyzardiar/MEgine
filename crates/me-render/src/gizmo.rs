//! Late-submit 3D Editor Gizmo math (View/Translate/Rotate/Scale), 3D axis ray picking,
//! axis-line/ring drag projection, and scene entity BVH ray picking.

use crate::extract::MeshRenderer;
use crate::primitives::builtin_mesh_aabb;
use me_base::{Mat4, Quat, Vec2, Vec3, Vec4};
use me_ecs::spatial_bvh::{Aabb3, Bvh3D, BvhItem, Ray3, RayHit3};
use me_ecs::{Entity, World, WorldTransform};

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
}

impl GizmoAxis {
    pub fn unit(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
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
    let inv_vp = (proj * view).inverse();
    let near_clip = inv_vp * Vec4::new(nx, ny, 0.0, 1.0);
    let far_clip = inv_vp * Vec4::new(nx, ny, 1.0, 1.0);
    let origin = if near_clip.w.abs() > 1e-5 {
        near_clip.truncate() / near_clip.w
    } else {
        camera_pos
    };
    let far_world = if far_clip.w.abs() > 1e-5 {
        far_clip.truncate() / far_clip.w
    } else {
        origin - Vec3::Z
    };
    let dir = (far_world - origin).normalize_or_zero();
    Ray3 {
        origin,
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

/// Hit-test `ray` against the 3D Transform Gizmo handles for `mode` at `(origin, basis_rot, scale)`.
pub fn pick_gizmo_axis(
    ray: Ray3,
    mode: GizmoMode,
    origin: Vec3,
    basis_rot: Quat,
    scale: f32,
) -> Option<GizmoAxis> {
    let s = scale.max(0.6);
    let axes = [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z];
    match mode {
        GizmoMode::View => None,
        GizmoMode::Translate | GizmoMode::Scale => {
            let threshold_sq = (s * 0.16).powi(2);
            let mut best: Option<(GizmoAxis, f32)> = None;
            for ax in axes {
                let dir = (basis_rot * ax.unit()).normalize_or_zero();
                let (tc, dist_sq) = ray_line_closest(ray, origin, dir);
                if tc >= s * 0.08 && tc <= s * 1.15 && dist_sq <= threshold_sq
                    && best.is_none_or(|(_, d)| dist_sq < d)
                {
                    best = Some((ax, dist_sq));
                }
            }
            best.map(|(ax, _)| ax)
        }
        GizmoMode::Rotate => {
            let radius = s * 0.85;
            let band = s * 0.16;
            let mut best: Option<(GizmoAxis, f32)> = None;
            for ax in axes {
                let normal = (basis_rot * ax.unit()).normalize_or_zero();
                if let Some(hit) = ray_plane_intersect(ray, origin, normal) {
                    let r = (hit - origin).length();
                    let err = (r - radius).abs();
                    if err <= band && best.is_none_or(|(_, e)| err < e) {
                        best = Some((ax, err));
                    }
                }
            }
            best.map(|(ax, _)| ax)
        }
    }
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
        // Ray aiming at Z-ring (XY plane, radius = 0.85 * 1.5 = 1.275) at (1.275, 0, 0)
        let ray_ring_z = Ray3 {
            origin: Vec3::new(1.275, 0.0, 5.0),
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
}
