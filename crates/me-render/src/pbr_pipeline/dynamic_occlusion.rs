//! Conservative color-pass occlusion by built-in cubes and static meshes with a 64x36 software depth raster.

use crate::{extract::ExtractedMeshDraw, gizmo::PickMeshData, lod_group::LodViewPlan, primitives::MeshMetadata};
use me_base::{Mat4, Vec2, Vec3, Vec4};

const DEPTH_MARGIN: f32 = 0.0001;
const MAX_BLOCKERS: usize = 16;
const RASTER_W: usize = 64;
const RASTER_H: usize = 36;
const MAX_STATIC_RASTER_TRIS: usize = 256;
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

struct SoftDepth {
    cells: [f32; RASTER_W * RASTER_H],
    any_written: bool,
}

impl Default for SoftDepth {
    fn default() -> Self {
        Self { cells: [1.0; RASTER_W * RASTER_H], any_written: false }
    }
}

impl SoftDepth {
    fn ndc_to_cell(p: Vec2) -> Vec2 {
        Vec2::new((p.x * 0.5 + 0.5) * RASTER_W as f32, (0.5 - p.y * 0.5) * RASTER_H as f32)
    }

    // Write only cells whose entire [x, x+1] x [y, y+1] square lies strictly inside the triangle.
    fn raster_convex(&mut self, pts: &[Vec2], far_z: f32) {
        if pts.len() < 3 || !far_z.is_finite() || far_z >= 1.0 - DEPTH_MARGIN { return; }
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        let mut edges = [(Vec2::ZERO, Vec2::ZERO); 4];
        let count = pts.len().min(4);
        for i in 0..count {
            let a = pts[i];
            let b = pts[(i + 1) % count];
            lo = lo.min(a);
            hi = hi.max(a);
            let e = b - a;
            // Cell space has +Y downward, so inward normal for CCW NDC becomes (e.y, -e.x).
            edges[i] = (a, Vec2::new(e.y, -e.x));
        }
        let x0 = (lo.x.ceil() as i32).clamp(0, RASTER_W as i32 - 1) as usize;
        let x1 = (hi.x.floor() as i32 - 1).clamp(-1, RASTER_W as i32 - 1);
        let y0 = (lo.y.ceil() as i32).clamp(0, RASTER_H as i32 - 1) as usize;
        let y1 = (hi.y.floor() as i32 - 1).clamp(-1, RASTER_H as i32 - 1);
        if x1 < x0 as i32 || y1 < y0 as i32 { return; }
        for y in y0..=y1 as usize {
            for x in x0..=x1 as usize {
                let inside = edges[..count].iter().all(|&(orig, n)| {
                    let cx = if n.x >= 0.0 { x as f32 } else { (x + 1) as f32 };
                    let cy = if n.y >= 0.0 { y as f32 } else { (y + 1) as f32 };
                    n.dot(Vec2::new(cx, cy) - orig) > 0.0
                });
                if inside {
                    let slot = &mut self.cells[y * RASTER_W + x];
                    if far_z < *slot {
                        *slot = far_z;
                        self.any_written = true;
                    }
                }
            }
        }
    }

    fn raster_quad(&mut self, face: [Vec2; 4], far_z: f32) {
        self.raster_convex(&face.map(Self::ndc_to_cell), far_z);
    }

    fn raster_mesh(&mut self, draw: &ExtractedMeshDraw, mesh: &PickMeshData, view: Mat4, vp: Mat4, double_sided: bool) {
        if mesh.indices.len() / 3 > MAX_STATIC_RASTER_TRIS { return; }
        let model = draw.model;
        for tri in mesh.indices.chunks_exact(3) {
            let mut cell = [Vec2::ZERO; 3];
            let mut ndc_xy = [Vec2::ZERO; 3];
            let mut far_z = f32::NEG_INFINITY;
            let mut ok = true;
            for (k, &idx) in tri.iter().enumerate() {
                let Some(&pos) = mesh.positions.get(idx as usize) else { ok = false; break; };
                let world = model * Vec3::from_array(pos).extend(1.0);
                let eye = view * world;
                let clip = vp * world;
                if !eye.is_finite() || !clip.is_finite() || eye.z >= -0.0001 || clip.w <= 0.0001 {
                    ok = false; break;
                }
                let ndc = clip.truncate() / clip.w;
                if ndc.z <= DEPTH_MARGIN || ndc.z >= 1.0 - DEPTH_MARGIN { ok = false; break; }
                ndc_xy[k] = ndc.truncate();
                cell[k] = Self::ndc_to_cell(ndc_xy[k]);
                far_z = far_z.max(ndc.z);
            }
            if !ok { continue; }
            let area = (ndc_xy[1] - ndc_xy[0]).perp_dot(ndc_xy[2] - ndc_xy[0]);
            if area > 0.0 {
                self.raster_convex(&cell, far_z);
            } else if double_sided && area < 0.0 {
                cell.swap(1, 2);
                self.raster_convex(&cell, far_z);
            }
        }
    }

    fn covers(&self, target: &Projection) -> bool {
        if !self.any_written { return false; }
        let lo = Self::ndc_to_cell(Vec2::new(target.min.x, target.max.y));
        let hi = Self::ndc_to_cell(Vec2::new(target.max.x, target.min.y));
        let x0 = (lo.x.floor() as i32 - 1).clamp(0, RASTER_W as i32 - 1) as usize;
        let x1 = (hi.x.floor() as i32 + 1).clamp(0, RASTER_W as i32 - 1) as usize;
        let y0 = (lo.y.floor() as i32 - 1).clamp(0, RASTER_H as i32 - 1) as usize;
        let y1 = (hi.y.floor() as i32 + 1).clamp(0, RASTER_H as i32 - 1) as usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if self.cells[y * RASTER_W + x] + DEPTH_MARGIN >= target.min.z {
                    return false;
                }
            }
        }
        true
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
    hidden_draws_with_meshes(draws, metadata, &[], plan, view, vp, size)
}

#[allow(dead_code)]
pub(super) fn hidden_draws_with_meshes(
    draws: &[ExtractedMeshDraw],
    metadata: &[MeshMetadata],
    pick_meshes: &[PickMeshData],
    plan: Option<&LodViewPlan>,
    view: Mat4,
    vp: Mat4,
    size: [u32; 2],
) -> Vec<bool> {
    hidden_draws_with_surface_shaders(
        draws,
        metadata,
        pick_meshes,
        plan,
        #[cfg(feature = "surface-shader")]
        None,
        view,
        vp,
        size,
    )
}

#[cfg(feature = "surface-shader")]
fn is_non_occluder_surface(program: &me_asset::surface_shader::Program) -> bool {
    let state = program.render_state();
    let state_non_occluder = !state.is_default()
        && (state.blend != me_asset::surface_shader::BlendMode::Opaque
            || state.alpha_cutoff > 0.001
            || !state.depth_write
            || state.depth_compare == me_asset::surface_shader::DepthCompare::Never
            || state.color_write_mask == 0
            || state.cull == me_asset::surface_shader::CullMode::Front);
    let graph_non_occluder = program
        .graph()
        .is_some_and(|graph| graph.uses_vertex_offset() || graph.has_alpha_clip());
    state_non_occluder || graph_non_occluder
}

#[allow(clippy::too_many_arguments)]
pub(super) fn hidden_draws_with_surface_shaders(
    draws: &[ExtractedMeshDraw],
    metadata: &[MeshMetadata],
    pick_meshes: &[PickMeshData],
    plan: Option<&LodViewPlan>,
    #[cfg(feature = "surface-shader")]
    surface_shaders: Option<&crate::extract::SurfaceShaderAssignments>,
    view: Mat4,
    vp: Mat4,
    size: [u32; 2],
) -> Vec<bool> {
    let any_candidate = draws.iter().any(|d| d.dynamic_occlusion || d.static_occlusion);
    let any_blocker = draws.iter().any(|d| d.mesh_id == 0 || d.static_occlusion);
    if draws.len() < 2
        || !any_blocker
        || !any_candidate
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
        let eligible = draw.dynamic_occlusion || draw.static_occlusion;
        let surface_non_occluder = {
            #[cfg(feature = "surface-shader")]
            {
                surface_shaders
                    .and_then(|map| map.get(&draw.entity))
                    .is_some_and(|program| is_non_occluder_surface(program))
            }
            #[cfg(not(feature = "surface-shader"))]
            { false }
        };
        if (!eligible && draw.mesh_id != 0)
            || surface_non_occluder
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
        let Some(meta) = metadata.get(draw.mesh_id as usize) else {
            continue;
        };
        if !meta.is_builtin && !draw.static_occlusion {
            continue;
        }
        if let Some(bounds) = project(draw, meta, view, vp, margin) {
            items.push((index, bounds));
        }
    }
    me_base::sort::sort_unstable_by(&mut items, |a, b| a.1.min.z.total_cmp(&b.1.min.z).then(a.0.cmp(&b.0)));
    let mut blockers: Vec<Blocker> = Vec::new();
    let mut raster = SoftDepth::default();
    let mut raster_blockers = 0usize;
    let mut hidden = vec![false; draws.len()];
    for (index, bounds) in items {
        let draw = &draws[index];
        let can_cull = draw.dynamic_occlusion || draw.static_occlusion;
        if can_cull
            && (blockers.iter().any(|blocker| blocker.covers(&bounds, margin))
                || raster.covers(&bounds))
        {
            hidden[index] = true;
        } else if let Some(face) = bounds.face
            && blockers.len() < MAX_BLOCKERS
        {
            raster.raster_quad(face, bounds.max.z);
            blockers.push(Blocker::new(face, bounds.max.z));
            raster_blockers += 1;
        } else if draw.static_occlusion
            && raster_blockers < MAX_BLOCKERS
            && let Some(pick) = pick_meshes.get(draw.mesh_id as usize)
        {
            raster.raster_mesh(draw, pick, view, vp, draw.tex_extra[3] > 0.5);
            raster_blockers += 1;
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
            ..scene.draws[0].clone()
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
            assert_eq!(hidden(front.clone(), back.clone()), [true, false]);
            assert_eq!(hidden(back.clone(), front.clone()), [false, true]);
            let visible = |a, b| assert!(!hidden(a, b).contains(&true));
            visible(
                front.clone(),
                ExtractedMeshDraw {
                    dynamic_occlusion: false,
                    ..back.clone()
                },
            );
            visible(make(0.0, 1.0), back.clone()); // camera inside
            visible(make(-0.1, 1.0), back.clone()); // across the camera or near plane
            visible(make(-4.0, 20.0), back.clone()); // clipped silhouette
            visible(front.clone(), make(-4.7, 1.0)); // overlapping depth ranges
            visible(
                ExtractedMeshDraw {
                    mesh_id: 1,
                    ..front.clone()
                },
                back.clone(),
            );
            visible(
                ExtractedMeshDraw {
                    mesh_id: 6,
                    ..front.clone()
                },
                back.clone(),
            );
            visible(front.clone(), ExtractedMeshDraw { mesh_id: 6, ..back.clone() });
            let skin = Some(extract_skin(
                &mut Vec::new(),
                SkinAssetIdentity::new(None, "test"),
                false,
                &[],
                None,
            ));
            visible(ExtractedMeshDraw { skin, ..front.clone() }, back.clone());
            visible(front.clone(), ExtractedMeshDraw { skin, ..back.clone() });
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
                visible(change(front.clone()), back.clone());
                visible(front.clone(), change(back.clone()));
            }
        }
        // All vertices are in front of the eye, but some cross the perspective near plane.
        let near = make(-0.105, 0.04);
        assert!(
            !hidden_draws(
                &[near, back.clone()],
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
            ..front.clone()
        };
        let edge = ExtractedMeshDraw {
            model: Mat4::from_translation(Vec3::new(1.05, 1.05, 0.0)) * back.model,
            ..back.clone()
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

    #[test]
    fn cpu_coarse_raster_culls_static_aabbs_behind_combined_blockers() {
        let cube = create_cube_mesh(0.5);
        let pick = PickMeshData::from_cooked(&cube);
        let meshes = (0..7)
            .map(|id| MeshMetadata::from_cooked(id, "test", None, id < 6, &cube))
            .collect::<Vec<_>>();
        let picks = vec![pick; 7];
        let scene = ExtractedScene::material_preview(None, 1.0);
        let make_static = |mesh_id, pos: Vec3, scale: Vec3| ExtractedMeshDraw {
            mesh_id,
            dynamic_occlusion: false,
            static_occlusion: true,
            model: Mat4::from_translation(pos) * Mat4::from_scale(scale),
            ..scene.draws[0].clone()
        };
        let cam = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 16.0 / 9.0, 0.1, 50.0);
        let left_wall = make_static(6, Vec3::new(-0.9, 0.0, -3.0), Vec3::new(2.0, 3.0, 0.4));
        let right_wall = make_static(6, Vec3::new(0.9, 0.0, -3.0), Vec3::new(2.0, 3.0, 0.4));
        let hidden_box = make_static(6, Vec3::new(0.0, 0.0, -8.0), Vec3::splat(0.6));
        let visible_side = make_static(6, Vec3::new(4.0, 0.0, -8.0), Vec3::splat(0.6));
        let opt_out = ExtractedMeshDraw { static_occlusion: false, ..hidden_box.clone() };
        let hidden = hidden_draws_with_meshes(
            &[left_wall, right_wall, hidden_box, visible_side, opt_out],
            &meshes,
            &picks,
            None,
            cam.view,
            cam.proj * cam.view,
            [256, 144],
        );
        assert_eq!(hidden, [false, false, true, false, false]);
    }

    #[cfg(feature = "surface-shader")]
    #[test]
    fn dynamic_occlusion_skips_non_opaque_surface_shader_blockers() {
        use me_asset::surface_shader::{BlendMode, CullMode, DepthCompare, RenderState, graph::{Graph, Kind, Link, Node, compile_graph}};
        use std::sync::Arc;
        let cube = create_cube_mesh(0.5);
        let meshes = (0..7).map(|id| MeshMetadata::from_cooked(id, "test", None, id < 6, &cube)).collect::<Vec<_>>();
        let scene = ExtractedScene::material_preview(None, 1.0);
        let mut world = me_ecs::World::new();
        let make = |entity, z, scale| ExtractedMeshDraw {
            entity,
            mesh_id: 0,
            model: Mat4::from_translation(Vec3::new(0.0, 0.0, z)) * Mat4::from_scale(Vec3::splat(scale)),
            ..scene.draws[0].clone()
        };
        let cam = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 16.0 / 9.0, 0.1, 50.0);
        let front = make(world.spawn_empty().id(), -4.0, 2.0);
        let back = make(world.spawn_empty().id(), -8.0, 0.5);
        assert_eq!(hidden_draws_with_surface_shaders(&[front.clone(), back.clone()], &meshes, &[], None, None, cam.view, cam.proj * cam.view, [256, 144]), [false, true]);
        for render_state in [
            RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() },
            RenderState { alpha_cutoff: 0.5, ..Default::default() },
            RenderState { depth_write: false, ..Default::default() },
            RenderState { depth_compare: DepthCompare::Never, ..Default::default() },
            RenderState { color_write_mask: 0, ..Default::default() },
            RenderState { cull: CullMode::Front, ..Default::default() },
        ] {
            let program = Arc::new(compile_graph(&Graph { render_state: render_state.clone(), ..Default::default() }).unwrap().program);
            let shaders = crate::extract::SurfaceShaderAssignments::from([(front.entity, program)]);
            let hidden = hidden_draws_with_surface_shaders(&[front.clone(), back.clone()], &meshes, &[], None, Some(&shaders), cam.view, cam.proj * cam.view, [256, 144]);
            assert_eq!(hidden, [false, false], "non-opaque surface state {render_state:?} must not occlude");
        }
        let vertex_offset_graph = Graph {
            nodes: vec![
                Node { id: 1, at: [0.0; 2], kind: Kind::Color([1.0, 1.0, 1.0]) },
                Node { id: 2, at: [0.0; 2], kind: Kind::Float(0.2) },
                Node { id: 3, at: [0.0; 2], kind: Kind::Pbr },
            ],
            links: vec![Link { from: 1, to: 3, input: 0 }, Link { from: 2, to: 3, input: 14 }],
            ..Default::default()
        };
        let pbr_clip_graph = Graph {
            nodes: vec![
                Node { id: 1, at: [0.0; 2], kind: Kind::Color([1.0, 1.0, 1.0]) },
                Node { id: 2, at: [0.0; 2], kind: Kind::Float(0.5) },
                Node { id: 3, at: [0.0; 2], kind: Kind::Pbr },
            ],
            links: vec![Link { from: 1, to: 3, input: 0 }, Link { from: 2, to: 3, input: 11 }],
            ..Default::default()
        };
        let unlit_clip_graph = Graph {
            nodes: vec![
                Node { id: 1, at: [0.0; 2], kind: Kind::Color([1.0, 1.0, 1.0]) },
                Node { id: 2, at: [0.0; 2], kind: Kind::Float(0.5) },
                Node { id: 3, at: [0.0; 2], kind: Kind::Unlit },
            ],
            links: vec![Link { from: 1, to: 3, input: 0 }, Link { from: 2, to: 3, input: 2 }],
            ..Default::default()
        };
        for graph in [vertex_offset_graph, pbr_clip_graph, unlit_clip_graph] {
            let program = Arc::new(compile_graph(&graph).unwrap().program);
            let shaders = crate::extract::SurfaceShaderAssignments::from([(front.entity, program)]);
            let hidden = hidden_draws_with_surface_shaders(&[front.clone(), back.clone()], &meshes, &[], None, Some(&shaders), cam.view, cam.proj * cam.view, [256, 144]);
            assert_eq!(hidden, [false, false], "vertex-offset or alpha-clip graph must not occlude");
        }
    }
}
