//! Conservative color-pass occlusion by a single rasterized face of a solid built-in cube.

use crate::{extract::ExtractedMeshDraw, lod_group::LodViewPlan, primitives::MeshMetadata};
use me_base::{Mat4, Vec2, Vec3, Vec4};

const DEPTH_MARGIN: f32 = 0.0001;
const MAX_BLOCKERS: usize = 16;
// Corner index bits select max X, Y and Z respectively. Winding matches create_cube_mesh.
const FACES: [[usize; 4]; 6] = [
    [4, 5, 7, 6],
    [1, 0, 2, 3],
    [5, 1, 3, 7],
    [0, 4, 6, 2],
    [6, 7, 3, 2],
    [0, 1, 5, 4],
];

struct Projection {
    min: Vec3,
    max: Vec3,
    face: Option<[Vec2; 4]>,
}

// Bound the magnitudes of all terms, including when large translations cancel.
fn absolute_product(matrix: Mat4, positive: Vec4) -> Vec4 {
    matrix.x_axis.abs() * positive.x
        + matrix.y_axis.abs() * positive.y
        + matrix.z_axis.abs() * positive.z
        + matrix.w_axis.abs() * positive.w
}

fn project(
    draw: &ExtractedMeshDraw,
    meta: &MeshMetadata,
    view: Mat4,
    vp: Mat4,
    margin: f32,
) -> Option<Projection> {
    let lo = Vec3::from_array(meta.aabb_min);
    let hi = Vec3::from_array(meta.aabb_max);
    let model = draw.model;
    if !model.is_finite()
        || model.row(3) != Vec4::W
        || !lo.is_finite()
        || !hi.is_finite()
        || !lo.cmple(hi).all()
    {
        return None;
    }
    let world_bound = absolute_product(model, lo.abs().max(hi.abs()).extend(1.0));
    let clip_error = absolute_product(vp, world_bound).max_element() * (16.0 * f32::EPSILON);
    let view_error = absolute_product(view, world_bound).z * (16.0 * f32::EPSILON);
    let mut points = [Vec2::ZERO; 8];
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for (i, point) in points.iter_mut().enumerate() {
        let corner = Vec4::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
            1.0,
        );
        // Match the two matrix multiplies used by vs_main. Some orthographic cameras
        // include positions behind the eye in their clip volume.
        let world = model * corner;
        let eye = view * world;
        let clip = vp * world;
        if !eye.is_finite()
            || !clip.is_finite()
            || eye.z >= -view_error.max(0.0001)
            || clip.w <= 0.0001
            || clip_error >= clip.w * (DEPTH_MARGIN / 16.0)
        {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z <= DEPTH_MARGIN
            || ndc.z >= 1.0 - DEPTH_MARGIN
            || ndc.truncate().abs().max_element() >= 1.0 - margin
        {
            return None;
        }
        min = min.min(ndc);
        max = max.max(ndc);
        *point = ndc.truncate();
    }
    let mut face = None;
    if draw.mesh_id == 0 {
        // Use just the largest counterclockwise face. An AABB of the cube silhouette
        // includes empty corner regions and would hide visible pixels after rotation.
        let mut largest_area = margin * margin;
        for indices in FACES {
            let [a, b, c, d] = indices.map(|i| points[i]);
            let first = (b - a).perp_dot(c - a);
            let second = (c - a).perp_dot(d - a);
            if first > 0.0 && second > 0.0 && first + second > largest_area {
                largest_area = first + second;
                face = Some([a, b, c, d]);
            }
        }
    }
    Some(Projection { min, max, face })
}

struct Blocker {
    edges: [(Vec2, Vec2); 4],
    far: f32,
}

impl Blocker {
    fn covers(&self, target: &Projection, margin: f32) -> bool {
        self.far + DEPTH_MARGIN < target.min.z
            && self.edges.iter().all(|&(origin, normal)| {
                // Evaluate the least inward corner of the target rectangle for this edge.
                let x = if normal.x >= 0.0 {
                    target.min.x
                } else {
                    target.max.x
                };
                let y = if normal.y >= 0.0 {
                    target.min.y
                } else {
                    target.max.y
                };
                normal.dot(Vec2::new(x, y) - origin) > margin
            })
    }

    fn new(face: [Vec2; 4], far: f32) -> Self {
        let edges = std::array::from_fn(|i| {
            let edge = face[(i + 1) % 4] - face[i];
            (face[i], Vec2::new(-edge.y, edge.x).normalize_or_zero())
        });
        Self { edges, far }
    }
}

pub(super) fn hidden_draws(
    draws: &[ExtractedMeshDraw],
    metadata: &[MeshMetadata],
    plan: Option<&LodViewPlan>,
    view: Mat4,
    vp: Mat4,
    size: [u32; 2],
) -> Vec<bool> {
    if draws.len() < 2
        || !draws.iter().any(|d| d.mesh_id == 0)
        || !draws.iter().any(|d| d.dynamic_occlusion)
        || size.contains(&0)
        || !view.is_finite()
        || !vp.is_finite()
    {
        return Vec::new();
    }
    // Inset by one full pixel on the shorter axis plus projection roundoff.
    let margin = 2.0 / size[0].min(size[1]) as f32 + DEPTH_MARGIN;
    let mut items = Vec::new();
    for (index, draw) in draws.iter().enumerate() {
        if (!draw.dynamic_occlusion && draw.mesh_id != 0)
            || {
                #[cfg(all(feature = "anim", feature = "assets"))]
                { draw.skin.is_some() }
                #[cfg(not(all(feature = "anim", feature = "assets")))]
                { false }
            }
            || draw.render_flags[3] != 0.0
            || !matches!(draw.render_flags[2], 0.0 | 1.0 | 2.0)
            || draw.tex_extra[2] != 0.0
            || draw.base_color[3] != 1.0
            || plan.is_some_and(|plan| plan.draw_source(draw.entity).is_some())
        {
            continue;
        }
        let Some(meta) = metadata
            .get(draw.mesh_id as usize)
            .filter(|meta| meta.is_builtin)
        else {
            continue;
        };
        if let Some(bounds) = project(draw, meta, view, vp, margin) {
            items.push((index, bounds));
        }
    }
    me_base::sort::sort_unstable_by(&mut items, |a, b| a.1.min.z.total_cmp(&b.1.min.z).then(a.0.cmp(&b.0)));
    let mut blockers: Vec<Blocker> = Vec::new();
    let mut hidden = vec![false; draws.len()];
    for (index, bounds) in items {
        if draws[index].dynamic_occlusion
            && blockers
                .iter()
                .any(|blocker| blocker.covers(&bounds, margin))
        {
            hidden[index] = true;
        } else if let Some(face) = bounds.face
            && blockers.len() < MAX_BLOCKERS
        {
            blockers.push(Blocker::new(face, bounds.max.z));
        }
    }
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ExtractedCamera, ExtractedScene,
        primitives::create_cube_mesh,
        skinning_3d::{SkinAssetIdentity, extract_skin},
    };

    #[test]
    fn dynamic_occlusion_conservative_camera_geometry_and_materials() {
        let cube = create_cube_mesh(0.5);
        let meshes = (0..7)
            .map(|id| MeshMetadata::from_cooked(id, "test", None, id < 6, &cube))
            .collect::<Vec<_>>();
        let scene = ExtractedScene::material_preview(None, 1.0);
        let make = |z, scale| ExtractedMeshDraw {
            mesh_id: 0,
            model: Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                * Mat4::from_scale(Vec3::splat(scale)),
            ..scene.draws[0]
        };
        let front = make(-4.0, 2.0);
        let back = make(-7.0, 0.5);
        let ortho = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 3.0, 1.0);
        let perspective = ExtractedCamera::from_pose_perspective(
            Vec3::ZERO,
            Vec3::NEG_Z,
            Vec3::Y,
            60.0,
            1.0,
            0.1,
            50.0,
        );
        for camera in [ortho, perspective] {
            let hidden = |a, b| {
                hidden_draws(
                    &[b, a],
                    &meshes,
                    None,
                    camera.view,
                    camera.proj * camera.view,
                    [128, 128],
                )
            };
            assert_eq!(hidden(front, back), [true, false]);
            assert_eq!(hidden(back, front), [false, true]);
            let visible = |a, b| assert!(!hidden(a, b).contains(&true));
            visible(
                front,
                ExtractedMeshDraw {
                    dynamic_occlusion: false,
                    ..back
                },
            );
            visible(make(0.0, 1.0), back); // camera inside
            visible(make(-0.1, 1.0), back); // across the camera or near plane
            visible(make(-4.0, 20.0), back); // clipped silhouette
            visible(front, make(-4.7, 1.0)); // overlapping depth ranges
            visible(
                ExtractedMeshDraw {
                    mesh_id: 1,
                    ..front
                },
                back,
            );
            visible(
                ExtractedMeshDraw {
                    mesh_id: 6,
                    ..front
                },
                back,
            );
            visible(front, ExtractedMeshDraw { mesh_id: 6, ..back });
            let skin = Some(extract_skin(
                &mut Vec::new(),
                SkinAssetIdentity::new(None, "test"),
                false,
                &[],
                None,
            ));
            visible(ExtractedMeshDraw { skin, ..front }, back);
            visible(front, ExtractedMeshDraw { skin, ..back });
            for which in 0..5 {
                let change = |mut mesh: ExtractedMeshDraw| {
                    match which {
                        0 => mesh.render_flags[3] = 1.0,
                        1 => mesh.tex_extra[2] = 0.3,
                        2 => mesh.base_color[3] = 0.5,
                        3 => mesh.render_flags[2] = 3.0,
                        _ => mesh.model.x_axis.x = f32::NAN,
                    }
                    mesh
                };
                visible(change(front), back);
                visible(front, change(back));
            }
        }
        // All vertices are in front of the eye, but some cross the perspective near plane.
        let near = make(-0.105, 0.04);
        assert!(
            !hidden_draws(
                &[near, back],
                &meshes,
                None,
                perspective.view,
                perspective.proj * perspective.view,
                [128, 128]
            )
            .contains(&true)
        );
        // Target lies inside the diamond's screen-aligned box, but outside its face.
        let rotated = ExtractedMeshDraw {
            model: front.model * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4),
            ..front
        };
        let edge = ExtractedMeshDraw {
            model: Mat4::from_translation(Vec3::new(1.05, 1.05, 0.0)) * back.model,
            ..back
        };
        assert!(
            !hidden_draws(
                &[rotated, edge],
                &meshes,
                None,
                ortho.view,
                ortho.proj * ortho.view,
                [128, 128]
            )
            .contains(&true)
        );
    }
}
