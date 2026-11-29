//! Late-submit 3D Editor Gizmo geometry (XYZ translate/rotate/scale handles) + Ray picking.

use me_base::{Mat4, Vec2, Vec3, Vec4};
use me_ecs::spatial_bvh::{Aabb3, Bvh3D, BvhItem, Ray3, RayHit3};
use me_ecs::{Entity, World, WorldTransform};
use crate::extract::MeshRenderer;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GizmoMode {
    #[default]
    Translate,
    Rotate,
    Scale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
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
    let far_clip = inv_vp * Vec4::new(nx, ny, 1.0, 1.0);
    let far_world = far_clip.truncate() / far_clip.w.max(1e-5);
    let dir = (far_world - camera_pos).normalize_or_zero();
    Ray3 {
        origin: camera_pos,
        direction: if dir.length_squared() < 1e-6 { -Vec3::Z } else { dir },
    }
}

/// Pick the nearest entity in `world` along `ray` via `me_ecs::Bvh3D`.
pub fn pick_entity_ray(world: &mut World, ray: Ray3) -> Option<RayHit3> {
    let mut bvh = Bvh3D::default();
    let mut q = world.query::<(Entity, &WorldTransform, &MeshRenderer)>();
    let items: Vec<BvhItem> = q
        .iter(world)
        .map(|(e, wt, mr)| {
            let c = wt.translation();
            let half = if mr.mesh_id == 2 {
                Vec3::new(10.0, 0.05, 10.0)
            } else {
                Vec3::splat(0.5)
            };
            BvhItem {
                entity: e,
                bounds: Aabb3::new(c - half, c + half),
            }
        })
        .collect();
    bvh.rebuild(items);
    bvh.raycast_first(ray, 1000.0)
}
