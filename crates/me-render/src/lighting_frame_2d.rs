//! Build a light map only for the visible, lit world layers. Quad ranges preserve painter order.

use crate::extract_lighting_2d::{CasterGeometry, ExtractedLight2D, ExtractedLighting2D, Freeform2D, LightingDiagnostics2D, Point2D};
use crate::lighting_2d::{SORTING_LAYERS_2D, sorting_layer_bit};
use crate::sprite_pass::PixelGrid2D;
use crate::{ExtractedSprite, SpriteTexture};
use me_base::shadow_2d::{ShadowProjection2D, SoftShadowProjection2D};
use me_base::{AssetGuid, Mat4, Vec3, Vec4};
use me_ecs::Entity;
use me_gpu::{
    GpuDevice, LightMap2D, LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice,
    LightMap2DFrame, LightMap2DFrameExt, LightMap2DFreeform, LightMap2DFreeformVertex, LightMap2DObserver,
    LightMap2DPoint, LightMap2DRenderer, LightMap2DShadow, LightMap2DSlice, LightMap2DSliceExt,
    LightMap2DSoftVertex, OrderedQuad, wgpu,
};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Lighting2DPreview {
    #[default]
    Enabled,
    /// Scene viewport session override. Game and headless captures use Enabled.
    Scene { enabled: bool },
}

impl Lighting2DPreview {
    pub fn enabled(self) -> bool { !matches!(self, Self::Scene { enabled: false }) }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Lighting2DStats {
    pub active_lights: usize,
    pub spot_lights: usize,
    pub freeform_lights: usize,
    pub soft_shadow_lights: usize,
    pub lightmap_slices: usize,
    /// Physical texture layers per logical light class, or zero without a light map.
    pub lightmap_stride: u32,
    pub matched_layers: u8,
    pub preview: Lighting2DPreview,
}

impl Lighting2DStats {
    pub fn zero_light_passthrough(self) -> bool { self.active_lights == 0 }
    pub fn targets_layer(self, sorting_layer: &str) -> bool { self.matched_layers & sorting_layer_bit(sorting_layer) != 0 }
}

pub(crate) struct LitQuadRange {
    pub(crate) rank: i32,
    pub(crate) quads: Range<usize>,
}

#[derive(Default)]
pub(crate) struct LightingPlan2D {
    layers: [Option<u8>; SORTING_LAYERS_2D.len()],
    slices: Vec<Slice2D>,
}

impl LightingPlan2D {
    pub(crate) fn build(extracted: &ExtractedLighting2D, sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, grid: Option<PixelGrid2D>, visible: u8, diagnostics: &mut LightingDiagnostics2D) -> Self {
        let mut plan = Self::default();
        if visible == 0 || extracted.active_lights() == 0 { return plan; }

        let sprites_by_entity = if extracted.has_sprite_bounds() {
            sprites.iter().map(|sprite| (sprite.entity, sprite)).collect()
        } else { HashMap::new() };
        let casters = extracted.casters.iter().filter_map(|caster| match caster.geometry(&sprites_by_entity, textures, grid) {
            Ok(Some(geometry)) => Some(ResolvedCaster { entity: caster.entity, layers: caster.layers, self_shadows: caster.self_shadows, geometry }),
            Ok(None) => None,
            Err(issue) => { diagnostics.warn(caster.entity, issue); None }
        }).collect::<Vec<_>>();

        let mut signatures = Vec::new();
        let mut hard_cache = HashMap::new();
        let mut soft_cache = HashMap::new();
        for layer in 0..SORTING_LAYERS_2D.len() {
            let bit = 1 << layer;
            if visible & bit == 0 { continue; }
            let mut ambient = [0.0; 3];
            let mut dir_flat = [0.0; 3];
            let mut global_basis_rgb = [[0.0_f32; 3]; 3];
            let mut points = Vec::new();
            let mut freeforms = Vec::new();
            let basis_vecs = hl2_basis();
            for light in extracted.lights.iter().filter(|light| light.layers & bit != 0) {
                if light.is_global() {
                    if let Some(dir) = light.global_normal_dir {
                        let n = Vec3::from_array(dir).normalize_or_zero();
                        if n.length_squared() > 1e-10 {
                            for (sum, c) in dir_flat.iter_mut().zip(light.radiance) { *sum += c; }
                            for (b, basis_vec) in global_basis_rgb.iter_mut().zip(basis_vecs) {
                                let w = n.dot(basis_vec);
                                for (sum, c) in b.iter_mut().zip(light.radiance) { *sum += c * w; }
                            }
                        } else {
                            for (sum, c) in ambient.iter_mut().zip(light.radiance) { *sum += c; }
                        }
                    } else {
                        for (sum, c) in ambient.iter_mut().zip(light.radiance) { *sum += c; }
                    }
                } else if light.point.is_some() {
                    points.push(light);
                } else if light.freeform.is_some() {
                    freeforms.push(light);
                }
            }
            let layer_casters = casters.iter().filter(|caster| caster.layers & bit != 0).collect::<Vec<_>>();
            let signature = Signature {
                ambient: ambient.map(f32::to_bits),
                dir_flat: dir_flat.map(f32::to_bits),
                dir_basis: global_basis_rgb.map(|c| c.map(f32::to_bits)),
                points: points.iter().map(|light| light.entity).collect(),
                freeforms: freeforms.iter().map(|light| light.entity).collect(),
                casters: layer_casters.iter().map(|caster| caster.entity).collect(),
            };
            let index = signatures.iter().position(|other| *other == signature).unwrap_or_else(|| {
                let index = plan.slices.len();
                let points = points.into_iter().map(|l| prepare_point(l, &layer_casters, &mut hard_cache, &mut soft_cache)).collect();
                let freeforms = freeforms.into_iter().map(|l| prepare_freeform(l, &layer_casters, &mut hard_cache, &mut soft_cache)).collect();
                plan.slices.push(Slice2D { ambient, directional_global_flat_rgb: dir_flat, global_basis_rgb, points, freeforms });
                signatures.push(signature);
                index
            });
            plan.layers[layer] = Some(index as u8);
        }
        plan
    }

    pub(crate) fn encode_quads(&self, quads: &mut [OrderedQuad], ranges: &[LitQuadRange]) {
        for range in ranges {
            if let Some(slice) = self.slice(range.rank) {
                for quad in &mut quads[range.quads.clone()] { *quad = quad.with_light_slice(slice); }
            }
        }
    }

    pub(crate) fn slice(&self, rank: i32) -> Option<u8> { self.layers[rank_index(rank)] }
    pub(crate) fn is_empty(&self) -> bool { self.slices.is_empty() }
    pub(crate) fn len(&self) -> usize { self.slices.len() }

    fn needs_extended(&self) -> bool {
        self.slices.iter().any(|s| {
            !s.freeforms.is_empty()
                || s.directional_global_flat_rgb != [0.0; 3]
                || s.global_basis_rgb != [[0.0; 3]; 3]
                || s.points.iter().any(|p| matches!(p.shadow, PointShadow::Soft(_)))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render<'a>(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, renderer: &'a mut LightMap2DRenderer, size: [u32; 2], view_proj: Mat4,
        directional: bool, observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&'a LightMap2D> {
        let total_points = self.slices.iter().map(|s| s.points.len()).sum();
        if self.needs_extended() {
            let mut pts = Vec::with_capacity(total_points);
            let mut heights = Vec::with_capacity(total_points);
            let mut ffs = Vec::new();
            let mut ranges = Vec::with_capacity(self.slices.len());
            for s in &self.slices {
                let p_start = pts.len();
                for p in &s.points { pts.push(p.gpu()); heights.push(p.point.height); }
                let f_start = ffs.len();
                for f in &s.freeforms { ffs.push(f.gpu()); }
                ranges.push((s.ambient, s.directional_global_flat_rgb, s.global_basis_rgb, p_start..pts.len(), f_start..ffs.len()));
            }
            let slices: Vec<_> = ranges.into_iter().map(|(global_linear_rgb, directional_global_flat_rgb, global_basis_rgb, pr, fr)| {
                LightMap2DSliceExt {
                    global_linear_rgb, directional_global_flat_rgb, global_basis_rgb,
                    points: &pts[pr.clone()], point_heights: &heights[pr], freeforms: &ffs[fr],
                }
            }).collect();
            return renderer.render_ext(gpu, encoder, LightMap2DFrameExt { size, view_proj, directional, slices: &slices }, observer);
        }

        if directional {
            let mut points = Vec::with_capacity(total_points);
            let mut ranges = Vec::with_capacity(self.slices.len());
            for slice in &self.slices {
                let start = points.len();
                points.extend(slice.points.iter().map(|point| LightMap2DDirectionalPoint { light: point.gpu(), height: point.point.height }));
                ranges.push((slice.ambient, start..points.len()));
            }
            let slices: Vec<_> = ranges.into_iter().map(|(global_linear_rgb, range)| {
                LightMap2DDirectionalSlice { global_linear_rgb, points: &points[range] }
            }).collect();
            renderer.render_directional(gpu, encoder, LightMap2DDirectionalFrame { size, view_proj, slices: &slices }, observer)
        } else {
            let mut points = Vec::with_capacity(total_points);
            let mut ranges = Vec::with_capacity(self.slices.len());
            for slice in &self.slices {
                let start = points.len();
                points.extend(slice.points.iter().map(PreparedPoint::gpu));
                ranges.push((slice.ambient, start..points.len()));
            }
            let slices: Vec<_> = ranges.into_iter().map(|(global_linear_rgb, range)| {
                LightMap2DSlice { global_linear_rgb, points: &points[range] }
            }).collect();
            renderer.render(gpu, encoder, LightMap2DFrame { size, view_proj, slices: &slices }, observer)
        }
    }
}

fn hl2_basis() -> [Vec3; 3] {
    [
        Vec3::new((2.0_f32 / 3.0).sqrt(), 0.0, (1.0_f32 / 3.0).sqrt()),
        Vec3::new(-(1.0_f32 / 6.0).sqrt(), 0.5_f32.sqrt(), (1.0_f32 / 3.0).sqrt()),
        Vec3::new(-(1.0_f32 / 6.0).sqrt(), -0.5_f32.sqrt(), (1.0_f32 / 3.0).sqrt()),
    ]
}

pub(crate) fn rank_bit(rank: i32) -> u8 { 1 << rank_index(rank) }
fn rank_index(rank: i32) -> usize { SORTING_LAYERS_2D.iter().position(|&(_, value)| value == rank).unwrap_or(1) }

#[derive(PartialEq, Eq)]
struct Signature {
    ambient: [u32; 3],
    dir_flat: [u32; 3],
    dir_basis: [[u32; 3]; 3],
    points: Vec<Entity>,
    freeforms: Vec<Entity>,
    casters: Vec<Entity>,
}

struct ResolvedCaster<'a> {
    entity: Entity,
    layers: u8,
    self_shadows: bool,
    geometry: CasterGeometry<'a>,
}

struct Slice2D {
    ambient: [f32; 3],
    directional_global_flat_rgb: [f32; 3],
    global_basis_rgb: [[f32; 3]; 3],
    points: Vec<PreparedPoint>,
    freeforms: Vec<PreparedFreeform>,
}

struct PreparedPoint {
    point: Point2D,
    radiance: [f32; 3],
    shadow: PointShadow,
}

impl PreparedPoint {
    fn gpu(&self) -> LightMap2DPoint<'_> {
        LightMap2DPoint {
            center: self.point.position.to_array(),
            inner_radius: self.point.inner_radius,
            outer_radius: self.point.outer_radius,
            falloff_exponent: self.point.falloff_exponent,
            linear_rgb: self.radiance,
            shadow_strength: self.point.shadow_strength,
            shadow_softness: self.point.shadow_softness,
            spot_dir_cos: self.point.spot_dir_cos,
            shadow: self.shadow.as_gpu(),
        }
    }
}

struct PreparedFreeform {
    freeform: Freeform2D,
    vertices: Vec<LightMap2DFreeformVertex>,
    radiance: [f32; 3],
    shadow: PointShadow,
}

impl PreparedFreeform {
    fn gpu(&self) -> LightMap2DFreeform<'_> {
        LightMap2DFreeform {
            vertices: &self.vertices,
            bounds: [self.freeform.mesh.bounds[0].to_array(), self.freeform.mesh.bounds[1].to_array()],
            linear_rgb: self.radiance,
            falloff_exponent: self.freeform.falloff_exponent,
            height: self.freeform.height,
            shadow_strength: self.freeform.shadow_strength,
            shadow_softness: self.freeform.shadow_softness,
            shadow: self.shadow.as_gpu(),
        }
    }
}

#[derive(Default)]
enum PointShadow {
    #[default]
    None,
    FullyOccluded,
    Triangles(Vec<[[f32; 2]; 3]>),
    Soft(Vec<[LightMap2DSoftVertex; 3]>),
}

impl PointShadow {
    fn as_gpu(&self) -> LightMap2DShadow<'_> {
        match self {
            Self::None => LightMap2DShadow::None,
            Self::FullyOccluded => LightMap2DShadow::FullyOccluded,
            Self::Triangles(triangles) => LightMap2DShadow::Triangles(triangles),
            Self::Soft(triangles) => LightMap2DShadow::Soft(triangles),
        }
    }

    fn extend_hard(&mut self, triangles: impl IntoIterator<Item = [[f32; 2]; 3]>) {
        match self {
            Self::Triangles(union) => union.extend(triangles),
            _ => *self = Self::Triangles(triangles.into_iter().collect()),
        }
    }

    fn extend_soft(&mut self, triangles: impl IntoIterator<Item = [LightMap2DSoftVertex; 3]>) {
        match self {
            Self::Soft(union) => union.extend(triangles),
            _ => *self = Self::Soft(triangles.into_iter().collect()),
        }
    }
}

fn collect_shadow(
    light_entity: Entity,
    position: me_base::Vec2,
    radius: f32,
    radiance: [f32; 3],
    shadow_strength: f32,
    shadow_softness: f32,
    casters: &[&ResolvedCaster<'_>],
    hard_cache: &mut HashMap<(Entity, Entity), PointShadow>,
    soft_cache: &mut HashMap<(Entity, Entity), PointShadow>,
) -> PointShadow {
    let mut shadow = PointShadow::None;
    if shadow_strength <= 0.0 || radiance == [0.0; 3] { return shadow; }
    let use_soft = shadow_softness > 1e-4;
    for caster in casters {
        if use_soft {
            let proj = soft_cache.entry((light_entity, caster.entity)).or_insert_with(|| {
                match caster.geometry.project_soft(position, radius, shadow_softness, caster.self_shadows) {
                    SoftShadowProjection2D::None => PointShadow::None,
                    SoftShadowProjection2D::FullyOccluded => PointShadow::FullyOccluded,
                    SoftShadowProjection2D::Triangles(tris) => PointShadow::Soft(
                        tris.into_iter().map(|t| t.map(|v| LightMap2DSoftVertex { position: v.position, uv: v.uv })).collect(),
                    ),
                }
            });
            match proj {
                PointShadow::None => {}
                PointShadow::FullyOccluded => return PointShadow::FullyOccluded,
                PointShadow::Soft(tris) => shadow.extend_soft(tris.iter().copied()),
                PointShadow::Triangles(_) => {}
            }
        } else {
            let proj = hard_cache.entry((light_entity, caster.entity)).or_insert_with(|| {
                match caster.geometry.project(position, radius, caster.self_shadows) {
                    ShadowProjection2D::None => PointShadow::None,
                    ShadowProjection2D::FullyOccluded => PointShadow::FullyOccluded,
                    ShadowProjection2D::Triangles(tris) => PointShadow::Triangles(tris.into_iter().map(|t| t.map(|p| p.to_array())).collect()),
                }
            });
            match proj {
                PointShadow::None => {}
                PointShadow::FullyOccluded => return PointShadow::FullyOccluded,
                PointShadow::Triangles(tris) => shadow.extend_hard(tris.iter().copied()),
                PointShadow::Soft(_) => {}
            }
        }
    }
    shadow
}

fn prepare_point(
    light: &ExtractedLight2D,
    casters: &[&ResolvedCaster<'_>],
    hard_cache: &mut HashMap<(Entity, Entity), PointShadow>,
    soft_cache: &mut HashMap<(Entity, Entity), PointShadow>,
) -> PreparedPoint {
    let point = light.point.expect("slice point must have valid world radii");
    let shadow = collect_shadow(
        light.entity, point.position, point.outer_radius, light.radiance,
        point.shadow_strength, point.shadow_softness, casters, hard_cache, soft_cache,
    );
    PreparedPoint { point, radiance: light.radiance, shadow }
}

fn prepare_freeform(
    light: &ExtractedLight2D,
    casters: &[&ResolvedCaster<'_>],
    hard_cache: &mut HashMap<(Entity, Entity), PointShadow>,
    soft_cache: &mut HashMap<(Entity, Entity), PointShadow>,
) -> PreparedFreeform {
    let ff = light.freeform.clone().expect("slice freeform must have valid mesh");
    let vertices = ff.mesh.vertices.iter().map(|v| LightMap2DFreeformVertex {
        position: v.position, falloff: v.falloff, dir_hint: v.dir_hint,
    }).collect();
    let shadow = collect_shadow(
        light.entity, ff.center, ff.bounding_radius, light.radiance,
        ff.shadow_strength, ff.shadow_softness, casters, hard_cache, soft_cache,
    );
    PreparedFreeform { freeform: ff, vertices, radiance: light.radiance, shadow }
}

/// Clip the submitted quad bounds in homogeneous coordinates, including near/far planes.
pub(crate) fn quad_visible(view_proj: Mat4, origin: Vec3, [x, y]: [Vec3; 2]) -> bool {
    quad_corners_visible(view_proj, [origin, origin + x, origin + x + y, origin + y])
}

pub(crate) fn quad_corners_visible(view_proj: Mat4, corners: [Vec3; 4]) -> bool {
    let mut vertices = [Vec4::ZERO; 16];
    let corners = corners.map(|v| view_proj * v.extend(1.0));
    if corners.iter().any(|corner| !corner.is_finite()) { return false; }
    vertices[..4].copy_from_slice(&corners);
    let mut count = 4;
    for plane in [Vec4::X + Vec4::W, -Vec4::X + Vec4::W, Vec4::Y + Vec4::W, -Vec4::Y + Vec4::W, Vec4::Z, -Vec4::Z + Vec4::W] {
        let mut clipped = [Vec4::ZERO; 16];
        let mut output = 0;
        let mut previous = vertices[count - 1];
        let mut previous_distance = plane.dot(previous);
        for &current in &vertices[..count] {
            let distance = plane.dot(current);
            if (previous_distance < 0.0 && distance > 0.0) || (previous_distance > 0.0 && distance < 0.0) {
                clipped[output] = previous.lerp(current, previous_distance / (previous_distance - distance));
                output += 1;
            }
            if distance >= 0.0 {
                clipped[output] = current;
                output += 1;
            }
            previous = current;
            previous_distance = distance;
        }
        if output < 3 { return false; }
        vertices = clipped;
        count = output;
    }
    let xy = |v: Vec4| v.truncate().truncate().as_dvec2() / f64::from(v.w);
    let first = xy(vertices[0]);
    let area = vertices[1..count].windows(2).map(|edge| (xy(edge[0]) - first).perp_dot(xy(edge[1]) - first)).sum::<f64>();
    area.is_finite() && area != 0.0
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pillar3_tests {
    use super::*;
    use crate::lighting_2d::{Light2D, Light2DKind, ShadowCaster2D};
    use crate::RenderPlugin;
    use me_app::{App, CorePlugin};
    use me_ecs::LocalTransform;

    #[test]
    fn lighting_plan_tracks_spot_freeform_soft_shadows_and_directional_global() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn(Light2D { kind: Light2DKind::Spot, inner_angle_deg: 20.0, outer_angle_deg: 60.0, shadow_softness: 0.3, ..Default::default() });
        app.world.spawn(Light2D {
            kind: Light2DKind::Freeform,
            shape_vertices: Light2D::default_freeform_vertices(),
            falloff_distance: 1.0,
            ..Default::default()
        });
        app.world.spawn(Light2D { kind: Light2DKind::Global, global_normal_dir: [1.0, 0.0, 0.0], intensity: 0.5, ..Default::default() });
        app.world.spawn((ShadowCaster2D::default(), LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0))));
        app.tick(0.0);

        let lighting = &app.world.resource::<crate::extract::ExtractedScene>().lighting_2d;
        let mut diagnostics = LightingDiagnostics2D::default();
        let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, rank_bit(0), &mut diagnostics);
        assert_eq!((lighting.spot_lights(), lighting.freeform_lights(), lighting.soft_shadow_lights()), (1, 1, 1));
        assert!(plan.needs_extended());
        assert_eq!(plan.slices.len(), 1);
        assert_eq!(plan.slices[0].points.len(), 1);
        assert_eq!(plan.slices[0].freeforms.len(), 1);
        assert!(matches!(plan.slices[0].points[0].shadow, PointShadow::Soft(_)));
        assert!(matches!(plan.slices[0].freeforms[0].shadow, PointShadow::Triangles(_)));
        assert_eq!(plan.slices[0].ambient, [0.0; 3]);
        assert!(plan.slices[0].directional_global_flat_rgb[0] > 0.0);
        let b0 = 0.5 * (2.0_f32 / 3.0).sqrt();
        assert!((plan.slices[0].global_basis_rgb[0][0] - b0).abs() < 1e-5);
    }

    #[test]
    fn lighting_plan_sums_multiple_directional_global_lights_linearly() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn(Light2D { kind: Light2DKind::Global, color: [1.0, 0.0, 0.0], intensity: 1.0, global_normal_dir: [1.0, 0.0, 0.0], ..Default::default() });
        app.world.spawn(Light2D { kind: Light2DKind::Global, color: [0.0, 0.0, 1.0], intensity: 1.0, global_normal_dir: [-1.0, 0.0, 0.0], ..Default::default() });
        app.tick(0.0);

        let lighting = &app.world.resource::<crate::extract::ExtractedScene>().lighting_2d;
        let mut diagnostics = LightingDiagnostics2D::default();
        let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, rank_bit(0), &mut diagnostics);
        let slice = &plan.slices[0];
        let s23 = (2.0_f32 / 3.0).sqrt();
        let s16 = (1.0_f32 / 6.0).sqrt();
        assert_eq!(slice.ambient, [0.0; 3]);
        assert_eq!(slice.directional_global_flat_rgb, [1.0, 0.0, 1.0]);
        assert!((slice.global_basis_rgb[0][0] - s23).abs() < 1e-5 && (slice.global_basis_rgb[0][2] + s23).abs() < 1e-5);
        assert!((slice.global_basis_rgb[1][0] + s16).abs() < 1e-5 && (slice.global_basis_rgb[1][2] - s16).abs() < 1e-5);
        assert!((slice.global_basis_rgb[2][0] + s16).abs() < 1e-5 && (slice.global_basis_rgb[2][2] - s16).abs() < 1e-5);
    }
}
