//! Build a light map only for the visible, lit world layers. Quad ranges preserve painter order.

use crate::extract_lighting_2d::{CasterGeometry, ExtractedLight2D, ExtractedLighting2D, LightingDiagnostics2D, Point2D};
use crate::lighting_2d::{SORTING_LAYERS_2D, sorting_layer_bit};
use crate::sprite_pass::PixelGrid2D;
use crate::{ExtractedSprite, SpriteTexture};
use me_base::shadow_2d::ShadowProjection2D;
use me_base::{AssetGuid, Mat4, Vec3, Vec4};
use me_ecs::Entity;
use me_gpu::{GpuDevice, LightMap2D, LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice, LightMap2DFrame, LightMap2DObserver, LightMap2DPoint, LightMap2DRenderer, LightMap2DShadow, LightMap2DSlice, OrderedQuad, wgpu};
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
        let mut shadows = HashMap::new();
        for layer in 0..SORTING_LAYERS_2D.len() {
            let bit = 1 << layer;
            if visible & bit == 0 { continue; }
            let mut ambient = [0.0; 3];
            let mut points = Vec::new();
            for light in extracted.lights.iter().filter(|light| light.layers & bit != 0) {
                if light.is_global() {
                    for (sum, channel) in ambient.iter_mut().zip(light.radiance) { *sum += channel; }
                } else if light.point.is_some() { points.push(light); }
            }
            let layer_casters = casters.iter().filter(|caster| caster.layers & bit != 0).collect::<Vec<_>>();
            let signature = Signature {
                ambient: ambient.map(f32::to_bits),
                points: points.iter().map(|light| light.entity).collect(),
                casters: layer_casters.iter().map(|caster| caster.entity).collect(),
            };
            let index = signatures.iter().position(|other| *other == signature).unwrap_or_else(|| {
                let index = plan.slices.len();
                let points = points.into_iter().map(|light| prepare_point(light, &layer_casters, &mut shadows)).collect();
                plan.slices.push(Slice2D { ambient, points });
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

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render<'a>(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, renderer: &'a mut LightMap2DRenderer, size: [u32; 2], view_proj: Mat4,
        directional: bool, observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&'a LightMap2D> {
        let total_points = self.slices.iter().map(|slice| slice.points.len()).sum();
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

pub(crate) fn rank_bit(rank: i32) -> u8 { 1 << rank_index(rank) }

fn rank_index(rank: i32) -> usize {
    SORTING_LAYERS_2D.iter().position(|&(_, value)| value == rank).unwrap_or(1)
}

#[derive(PartialEq, Eq)]
struct Signature {
    ambient: [u32; 3],
    points: Vec<Entity>,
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
    points: Vec<PreparedPoint>,
}

struct PreparedPoint {
    point: Point2D,
    radiance: [f32; 3],
    shadow: PointShadow,
}

impl PreparedPoint {
    fn gpu(&self) -> LightMap2DPoint<'_> {
        LightMap2DPoint {
            center: self.point.position.to_array(), inner_radius: self.point.inner_radius, outer_radius: self.point.outer_radius,
            falloff_exponent: self.point.falloff_exponent, linear_rgb: self.radiance, shadow_strength: self.point.shadow_strength,
            shadow: match &self.shadow {
                PointShadow::None => LightMap2DShadow::None,
                PointShadow::FullyOccluded => LightMap2DShadow::FullyOccluded,
                PointShadow::Triangles(triangles) => LightMap2DShadow::Triangles(triangles),
            },
        }
    }
}

#[derive(Default)]
enum PointShadow {
    #[default]
    None,
    FullyOccluded,
    Triangles(Vec<[[f32; 2]; 3]>),
}

impl PointShadow {
    fn extend(&mut self, triangles: impl IntoIterator<Item = [[f32; 2]; 3]>) {
        match self {
            Self::Triangles(union) => union.extend(triangles),
            _ => *self = Self::Triangles(triangles.into_iter().collect()),
        }
    }
}

fn prepare_point(light: &ExtractedLight2D, casters: &[&ResolvedCaster<'_>], cache: &mut HashMap<(Entity, Entity), PointShadow>) -> PreparedPoint {
    let point = light.point.expect("slice point must have valid world radii");
    let mut shadow = PointShadow::None;
    if point.shadow_strength > 0.0 && light.radiance != [0.0; 3] {
        for caster in casters {
            let projection = cache.entry((light.entity, caster.entity)).or_insert_with(|| {
                match caster.geometry.project(point.position, point.outer_radius, caster.self_shadows) {
                    ShadowProjection2D::None => PointShadow::None,
                    ShadowProjection2D::FullyOccluded => PointShadow::FullyOccluded,
                    ShadowProjection2D::Triangles(triangles) => PointShadow::Triangles(triangles.into_iter().map(|triangle| triangle.map(|point| point.to_array())).collect()),
                }
            });
            match projection {
                PointShadow::None => {}
                PointShadow::FullyOccluded => { shadow = PointShadow::FullyOccluded; break; }
                PointShadow::Triangles(triangles) => shadow.extend(triangles.iter().copied()),
            }
        }
    }
    PreparedPoint { point, radiance: light.radiance, shadow }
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
