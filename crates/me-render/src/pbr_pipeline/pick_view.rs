//! CPU surface picking for a Scene viewport. Triangle geometry is tested on pointer actions only.
use super::SceneRenderer;
use crate::{
    DebugViewMode, ExtractedMeshDraw, ExtractedScene, LodScenePreviewOverride,
    gizmo::PickMeshData,
    lod_group::{LodMeshIdentity, LodPlanResources, LodViewPlan, plan_view},
    pbr_resources::MAX_DRAWS,
};
use glam::{DVec3, DVec4};
use me_anim::SkinMatrixGpu;
use me_asset::gltf_skin::SkinVertexData;
use me_base::{Mat4, Vec3, Vec4};
use me_ecs::{Entity, RayHit3};
use std::sync::{Arc, OnceLock};

#[cfg(test)]
mod tests;

fn builtins() -> &'static [PickMeshData; 6] {
    static MESHES: OnceLock<[PickMeshData; 6]> = OnceLock::new();
    MESHES.get_or_init(|| {
        crate::primitives::builtin_meshes().map(|(_, mesh)| PickMeshData::from_cooked(&mesh))
    })
}

#[derive(Clone, Copy)]
struct Ray {
    origin: DVec3,
    direction: DVec3,
    far: f64,
}

impl Ray {
    fn from_view(vp: Mat4, uv: [f32; 2]) -> Option<Self> {
        if !uv.iter().all(|n| (0.0..1.0).contains(n)) {
            return None;
        }
        let matrix = vp.as_dmat4();
        if !matrix.is_finite() || matrix.determinant() == 0.0 {
            return None;
        }
        let inverse = matrix.inverse();
        let unproject = |z| {
            let h = inverse
                * DVec4::new(
                    2.0 * f64::from(uv[0]) - 1.0,
                    1.0 - 2.0 * f64::from(uv[1]),
                    z,
                    1.0,
                );
            h.truncate() / h.w
        };
        let origin = unproject(0.0);
        let segment = unproject(1.0) - origin;
        let far = segment.length();
        (origin.is_finite() && far.is_finite() && far > 0.0).then(|| Self {
            origin,
            direction: segment / far,
            far,
        })
    }

    fn overlaps(self, lo: Vec3, hi: Vec3) -> bool {
        let (mut start, mut end) = (0.0_f64, self.far);
        for i in 0..3 {
            let (a, b) = (
                f64::from(lo[i]) - self.origin[i],
                f64::from(hi[i]) - self.origin[i],
            );
            if self.direction[i] == 0.0 {
                if a > 0.0 || b < 0.0 {
                    return false;
                }
            } else {
                let (a, b) = (a / self.direction[i], b / self.direction[i]);
                start = start.max(a.min(b));
                end = end.min(a.max(b));
                if start > end {
                    return false;
                }
            }
        }
        true
    }

    fn triangle(self, a: DVec3, b: DVec3, c: DVec3, winding: f64) -> Option<(f64, f64, f64)> {
        let (e1, e2) = (b - a, c - a);
        let p = self.direction.cross(e2);
        let det = e1.dot(p);
        if det == 0.0 || winding != 0.0 && winding * det <= 0.0 {
            return None;
        }
        let offset = self.origin - a;
        let u = offset.dot(p) / det;
        let q = offset.cross(e1);
        let v = self.direction.dot(q) / det;
        let t = e2.dot(q) / det;
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t >= 0.0 && t < self.far).then_some((t, u, v))
    }
}

fn posed_positions(
    mesh: &PickMeshData,
    weights: &[SkinVertexData],
    palette: &[SkinMatrixGpu],
) -> Option<Vec<[f32; 3]>> {
    if weights.len() != mesh.positions.len() {
        return None;
    }
    let joints: Vec<_> = palette
        .iter()
        .map(|joint| Mat4::from_cols_array_2d(&joint.cols))
        .collect();
    mesh.positions
        .iter()
        .zip(weights)
        .map(|(position, skin)| {
            let p = Vec3::from_array(*position).extend(1.0);
            let mut h = Vec4::ZERO;
            for (joint, w) in skin.joints.into_iter().zip(skin.weights) {
                if w != 0.0 {
                    h += (*joints.get(usize::from(joint))? * p) * w;
                }
            }
            let position = h.truncate() / h.w;
            position.is_finite().then(|| position.to_array())
        })
        .collect()
}

/// The Forward material sampler repeats on both axes. Sample the same uploaded
/// base level, including the seam between the last and first texel centers.
struct AlphaTest<'a> {
    texels: &'a [u8],
    size: usize,
    mode: DebugViewMode,
}

impl AlphaTest<'_> {
    fn sample(&self, uv: [f64; 2]) -> Option<f32> {
        let n = self.size;
        if n == 0 || n.checked_mul(n)? != self.texels.len() || !uv.iter().all(|x| x.is_finite()) {
            return None;
        }
        let axis = |v: f64| {
            let p = v.rem_euclid(1.0) * n as f64 - 0.5;
            let i = (p.floor() as i64).rem_euclid(n as i64) as usize;
            (i, (i + 1) % n, (p - p.floor()) as f32)
        };
        let (x0, x1, fx) = axis(uv[0]);
        let (y0, y1, fy) = axis(uv[1]);
        let read = |x: usize, y: usize| f32::from(self.texels[y * n + x]) / 255.0;
        let row = |y| read(x0, y) * (1.0 - fx) + read(x1, y) * fx;
        Some(row(y0) * (1.0 - fy) + row(y1) * fy)
    }

    fn passes(&self, mesh: &PickMeshData, draw: &ExtractedMeshDraw, indices: [u32; 3], u: f64, v: f64) -> Option<bool> {
        let [a, b, c] = indices.map(|i| mesh.uvs.get(i as usize));
        let (a, b, c) = (a?, b?, c?);
        let st = draw.uv_scale_offset;
        let uv = [0, 1].map(|i| {
            let coord = f64::from(a[i]) * (1.0 - u - v) + f64::from(b[i]) * u + f64::from(c[i]) * v;
            coord * f64::from(st[i]) + f64::from(st[i + 2])
        });
        Some(material_contributes(draw, self.sample(uv)?, self.mode))
    }
}

fn intersect(
    ray: Ray,
    mesh: &PickMeshData,
    indices: &[u32],
    draw: &ExtractedMeshDraw,
    posed: Option<&[[f32; 3]]>,
    two_sided: bool,
    alpha: Option<AlphaTest<'_>>,
) -> Option<f64> {
    let model = draw.model.as_dmat4();
    if !model.is_finite() || model.determinant() == 0.0 {
        return None;
    }
    let inverse = model.inverse();
    if !inverse.is_finite() {
        return None;
    }
    // Leave direction unnormalized so triangle parameters remain world distances under any scale.
    let local = Ray {
        origin: inverse.transform_point3(ray.origin),
        direction: inverse.transform_vector3(ray.direction),
        far: ray.far,
    };
    let vertices = posed.unwrap_or(&mesh.positions);
    let (lo, hi) = posed.map_or((mesh.bounds_min, mesh.bounds_max), |points| {
        points.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| {
                let p = Vec3::from_array(*p);
                (lo.min(p), hi.max(p))
            },
        )
    });
    if !local.overlaps(lo, hi) {
        return None;
    }
    let winding = if two_sided {
        0.0
    } else {
        model.determinant().signum()
    };
    let vertex = |i: u32| {
        vertices
            .get(i as usize)
            .map(|p| Vec3::from_array(*p).as_dvec3())
    };
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|&[a, b, c]| {
            let (t, u, v) = local.triangle(vertex(a)?, vertex(b)?, vertex(c)?, winding)?;
            // Reject before taking the nearest triangle. A cutout may expose another
            // face of this same draw. Missing UV data retains the geometric fallback.
            if alpha.as_ref().is_some_and(|test| test.passes(mesh, draw, [a, b, c], u, v) == Some(false)) {
                return None;
            }
            Some(t)
        })
        .min_by(f64::total_cmp)
}

/// Select the contributing mesh surface at normalized top-left viewport coordinates.
/// Without a renderer, only built-in meshes have known geometry and residency.
pub fn pick_scene_view<'a>(
    renderer: Option<&SceneRenderer>,
    scene: &ExtractedScene,
    size: [u32; 2],
    uv: [f32; 2],
    preview: Option<LodScenePreviewOverride>,
    allow: impl Fn(Entity) -> bool,
    weights: impl Fn(Entity, u32) -> Option<&'a [SkinVertexData]>,
) -> Option<RayHit3> {
    if size.contains(&0) || scene.draws.is_empty() {
        return None;
    }
    let limit = renderer.map_or(4096, |r| r.gpu.device.limits().max_texture_dimension_2d);
    let size = size.map(|n| n.min(limit));
    let plan = (!scene.lod_groups.is_empty()).then(|| match renderer {
        Some(r) => r.build_lod_view_plan(scene, size, preview),
        None => plan_view(
            scene,
            size,
            limit,
            LodPlanResources {
                generation: Arc::new(()),
                mesh_slots: 6,
            },
            preview,
            |draw| {
                if draw.mesh_id >= 6 { return Some(crate::LodMemberIssueKind::MeshUnavailable); }
                #[cfg(all(feature = "anim", feature = "assets"))]
                { crate::lod_group::lod_skin_issue(scene, draw, None) }
                #[cfg(not(all(feature = "anim", feature = "assets")))]
                { None }
            },
            |id| LodMeshIdentity(u64::from(id)),
        ),
    });
    let vp = plan.as_ref().map_or_else(
        || scene.frame_projection(size, None).view_proj(),
        |p| p.view_proj,
    );
    let ray = Ray::from_view(vp, uv)?;
    let draws = plan.as_ref().map_or_else(
        || &scene.draws[..scene.draws.len().min(MAX_DRAWS)],
        LodViewPlan::draws,
    );
    let hidden = renderer
        .filter(|_| scene.debug_mode == DebugViewMode::Lit)
        .map(|r| {
            super::dynamic_occlusion::hidden_draws(
                draws,
                &r.mesh_meta,
                plan.as_ref(),
                scene.camera.view,
                vp,
                size,
            )
        })
        .unwrap_or_default();
    let mut opaque = None;
    let mut depth = ray.far;
    let mut transparent = Vec::new();
    let mut palette_used = 1; // identity at slot zero
    let mut remaining_sections = MAX_DRAWS;
    let generation = renderer.map_or(0, SceneRenderer::project_texture_generation);
    for (index, draw) in draws.iter().enumerate() {
        if remaining_sections == 0 { break; }
        // Shadows-only, locked and frustum-culled draws can still consume the shared
        // palette budget before the Forward pass. Resolve this before filtering.
        let palette = renderer.and_then(|r| {
            let palette = draw
                .skin?
                .draw_palette(&scene.skin_matrices, r.mesh_skin_joint_count(draw.mesh_id))
                .ok()?;
            if palette_used + palette.len() > r.skin_palette.limit {
                return None;
            }
            palette_used += palette.len();
            Some(palette)
        });
        let mesh = match renderer {
            Some(r) => r.cpu_mesh(draw.mesh_id),
            None => builtins().get(draw.mesh_id as usize),
        };
        // Budget resident geometry in submission order before visibility tests.
        let Some(mesh) = mesh else { continue };
        let sections = renderer.map(|r| r.model_materials.draw_sections(draw, generation, scene.preview_model_sections.as_ref(), &mut remaining_sections))
            .into_iter().flatten().chain(renderer.is_none().then_some(None));
        if !allow(draw.entity)
            || draw.render_flags[2].round() as u8 == 3
            || hidden.get(index) == Some(&true)
            || plan
                .as_ref()
                .and_then(|p| p.draw_source(draw.entity))
                .is_some_and(|(_, visible)| !visible)
        {
            continue;
        }
        let wire = matches!(
            scene.debug_mode,
            DebugViewMode::Wireframe | DebugViewMode::ShadedWireframe
        ) && renderer.is_none_or(|r| {
            r.wire_meshes
                .get(draw.mesh_id as usize)
                .is_some_and(|wire| wire.index_count > 0)
        });
        let posed = if let Some(palette) = palette {
            let Some(points) = weights(draw.entity, draw.mesh_id)
                .and_then(|skin| posed_positions(mesh, skin, palette))
            else {
                continue;
            };
            Some(points)
        } else {
            None
        };
        for section in sections {
            let draw = section.map_or_else(|| draw.clone(), |section| section.draw(draw.clone()));
            let Some(indices) = section.map_or(Some(mesh.indices.as_slice()), |section| mesh.indices.get(section.indices())) else { continue; };
            let mut alpha = None;
            if !wire {
                let mode = scene.debug_mode;
                if mode == DebugViewMode::Wireframe { continue; }
                // Plain opaque and Fresnel surfaces need no texture lookup.
                if !material_contributes(&draw, 0.0, mode) {
                    let binding = renderer.map(|r| {
                        let layer = r.model_materials.resolve(draw.mesh_id, draw.metallic_roughness_model[3]);
                        (&r.textures, layer.round() as usize)
                    });
                    let max = binding.and_then(|(bank, layer)| bank.albedo_max_alpha.get(layer)).copied().unwrap_or(255);
                    if !material_contributes(&draw, f32::from(max) / 255.0, mode) { continue; }
                    alpha = binding.and_then(|(bank, layer)| Some(AlphaTest {
                        texels: bank.albedo_pick_alpha.get(layer)?.as_deref()?,
                        size: bank.albedo_size as usize,
                        mode,
                    }));
                }
            }
            let blended = draw.is_transparent();
            let Some(t) = intersect(ray, mesh, indices, &draw, posed.as_deref(), wire || blended || draw.tex_extra[3] > 0.5, alpha) else { continue; };
            if t >= depth { continue; }
            if blended {
                transparent.push((draw.entity, t));
            } else {
                depth = t;
                opaque = Some((draw.entity, t));
            }
        }
    }
    // Forward draws opaque geometry with Less, then blends in submission order
    // without writes to depth. A transparent surface behind an opaque one cannot win.
    let (entity, t) = transparent
        .into_iter()
        .rev()
        .find(|(_, t)| *t < depth)
        .or(opaque)?;
    Some(RayHit3 {
        entity,
        distance: t as f32,
        point: (ray.origin + ray.direction * t).as_vec3(),
    })
}

fn material_contributes(draw: &ExtractedMeshDraw, alpha: f32, mode: DebugViewMode) -> bool {
    let bound = draw.base_color[3].max(0.0) * alpha;
    let cutoff = draw.tex_extra[2];
    if cutoff > 0.001 && bound < cutoff {
        return false;
    }
    // Lit glass retains Fresnel coverage even at authored alpha zero; Unlit returns the raw alpha.
    !(mode == DebugViewMode::Lit
        && draw.is_transparent()
        && draw.metallic_roughness_model[2].round() as u32 == 2
        && bound == 0.0)
}
