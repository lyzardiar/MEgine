//! Shared URP upload and shadow slot selection for PBR local lights.

use crate::pbr_resources::{GpuLocalLight, LOCAL_SHADOW_FACES, LocalShadowMatrices, MAX_LIGHTS, MAX_LOCAL_SHADOWS};
use crate::{ExtractedCamera, ExtractedPointLight, ExtractedScene, ExtractedSpotLight, PointLightSource, SpotLight};
use me_base::{Mat4, Vec3};
use me_ecs::Entity;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalLightShadowStatus {
    Assigned(usize),
    Unassigned,
    Disabled,
    AngleLimitExceeded,
    NotUploaded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalLightShadowState {
    pub entity: Entity,
    pub status: LocalLightShadowStatus,
}

impl LocalLightShadowState {
    /// Index into the shared local shadow array, starting at zero.
    pub fn slot(self) -> Option<usize> {
        if let LocalLightShadowStatus::Assigned(slot) = self.status { Some(slot) } else { None }
    }
}

/// Point-light result for one camera's local shadow allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointShadowStatus {
    Assigned(usize),
    PointDisabled,
    PipelineDisabled,
    NotExtracted,
    UploadBudget,
    LowIntensity,
    RangeTooShort,
    OutsideDistance,
    BehindCamera,
    NearbyPointAssigned,
    ShadowBudget,
    InvalidProjection,
}

impl ExtractedScene {
    /// Shadow allocation for this camera and pipeline, computed by the same plan as the URP draw.
    /// Only extracted ECS lights have entity states. An inactive or degenerate light is absent.
    pub fn local_light_shadow_states(&self) -> Vec<LocalLightShadowState> {
        let plan = LocalLightPlan::new(self);
        let uploaded: HashMap<_, _> = plan.lights.iter().filter_map(|entry| Some((entry.light.entity()?, entry.slot))).collect();
        all_lights(self).filter_map(|light| {
            let entity = light.entity()?;
            let status = if let Some(Some(slot)) = uploaded.get(&entity) {
                LocalLightShadowStatus::Assigned(*slot)
            } else if !light.cast_shadows() {
                LocalLightShadowStatus::Disabled
            } else if light.exceeds_shadow_angle() {
                LocalLightShadowStatus::AngleLimitExceeded
            } else if !self.pipeline.additional_light_shadows {
                LocalLightShadowStatus::Disabled
            } else if uploaded.contains_key(&entity) {
                LocalLightShadowStatus::Unassigned
            } else {
                LocalLightShadowStatus::NotUploaded
            };
            Some(LocalLightShadowState { entity, status })
        }).collect()
    }

    /// Diagnose just the point component. A spot component on the same entity has its own slot.
    pub fn point_shadow_status(&self, entity: Entity, camera: &ExtractedCamera, additional_shadows: bool) -> PointShadowStatus {
        use PointShadowStatus::*;
        let Some(light) = all_lights(self).find(|light| light.is_point() && light.entity() == Some(entity)) else {
            return NotExtracted;
        };
        if !light.cast_shadows() { return PointDisabled; }
        if !additional_shadows { return PipelineDisabled; }
        let plan = LocalLightPlan::for_settings(self, camera, additional_shadows);
        let Some(entry) = plan.lights.iter().find(|entry| entry.light.is_point() && entry.light.entity() == Some(entity)) else {
            return UploadBudget;
        };
        if let Some(slot) = entry.slot {
            return if plan.shadow_matrices[slot].iter().all(|matrix| matrix.is_some_and(|matrix| matrix.is_finite())) {
                Assigned(slot)
            } else { InvalidProjection };
        }
        let (distance, in_front, _) = CameraLightMetrics::new(camera).measure(light);
        if let Err(reason) = point_shadow_weight(light, distance, in_front) { return reason; }
        if plan.lights.iter().any(|entry| entry.slot.is_some() && entry.light.is_point()
            && nearby_point(entry.light.position(), light.position()))
        {
            NearbyPointAssigned
        } else {
            ShadowBudget
        }
    }

    pub fn local_light_shadow_state(&self, entity: Entity) -> Option<LocalLightShadowState> {
        self.local_light_shadow_states().into_iter().find(|state| state.entity == entity)
    }
}

#[derive(Clone, Copy)]
enum LocalLight<'a> {
    Point(&'a ExtractedPointLight, Option<&'a PointLightSource>),
    Spot(&'a ExtractedSpotLight),
}

impl LocalLight<'_> {
    fn entity(self) -> Option<Entity> {
        match self {
            Self::Point(_, source) => source.map(|source| source.entity),
            Self::Spot(light) => Some(light.entity),
        }
    }

    fn hierarchy_key(self) -> (u32, u64) {
        let order = match self {
            Self::Point(_, source) => source.map_or(u32::MAX, |source| source.hierarchy_order),
            Self::Spot(light) => light.hierarchy_order,
        };
        (order, self.entity().map_or(u64::MAX, Entity::to_bits))
    }

    fn position(self) -> Vec3 {
        match self { Self::Point(light, _) => light.position, Self::Spot(light) => light.position }
    }

    fn intensity(self) -> f32 {
        match self { Self::Point(light, _) => light.intensity, Self::Spot(light) => light.light.intensity }
    }

    fn cast_shadows(self) -> bool {
        match self {
            Self::Point(_, source) => source.is_none_or(|source| source.cast_shadows),
            Self::Spot(light) => light.light.cast_shadows,
        }
    }

    fn exceeds_shadow_angle(self) -> bool {
        matches!(self, Self::Spot(light) if light.light.outer_angle_deg > SpotLight::MAX_SHADOW_OUTER_ANGLE_DEG)
    }

    fn is_point(self) -> bool { matches!(self, Self::Point(..)) }

    fn gpu(self, slot: Option<usize>, point_shadow_weight: f32, target_layers: u32) -> GpuLocalLight {
        let slot = slot.map_or(-1.0, |slot| slot as f32);
        let layers = [target_layers, 0, 0, 0];
        match self {
            Self::Point(light, _) => {
                let (near, far) = point_shadow_planes(light.range);
                // Match the legacy receiver depth offset in scene units.
                let bias_scale = (near / (far - near)) / (0.55 / (far - 0.55));
                GpuLocalLight {
                    pos_range: light.position.extend(light.range).to_array(),
                    color_intensity: light.color.extend(light.intensity).to_array(),
                    dir_scale: [point_shadow_weight, -1.0, 0.0, 0.0],
                    offset_shadow: [1.0, slot, bias_scale, near * (far / (far - near))],
                    layers,
                }
            }
            Self::Spot(spot) => {
                let light = spot.light;
                let (scale, outer_cos) = cone_parameters(light);
                GpuLocalLight {
                    pos_range: spot.position.extend(light.range).to_array(),
                    color_intensity: [light.color[0], light.color[1], light.color[2], light.intensity],
                    dir_scale: spot.direction.extend(scale).to_array(),
                    offset_shadow: [-outer_cos * scale, slot, light.shadow_bias, outer_cos],
                    layers,
                }
            }
        }
    }

    fn shadow_view_projections(self) -> [Option<Mat4>; LOCAL_SHADOW_FACES] {
        match self {
            Self::Point(light, _) => {
                let (near, far) = point_shadow_planes(light.range);
                // Leave room for PCF taps at the 90° face boundaries.
                let proj = glam::camera::rh::proj::directx::perspective(92.0f32.to_radians(), 1.0, near, far);
                [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z].map(|direction| {
                    let up = if direction.y == 0.0 { Vec3::Y } else { Vec3::Z };
                    let view = glam::camera::rh::view::look_to_mat4(light.position, direction, up);
                    Some(proj * view)
                })
            }
            Self::Spot(spot) => {
                let mut matrices = [None; LOCAL_SHADOW_FACES];
                matrices[0] = Some(spot_shadow_view_projection(*spot));
                matrices
            }
        }
    }
}

fn point_shadow_planes(range: f32) -> (f32, f32) {
    let far = range.max(8.0);
    (far.min(22.0) * 0.025, far)
}

fn cone_parameters(light: SpotLight) -> (f32, f32) {
    let inner_cos = (light.inner_angle_deg.to_radians() * 0.5).cos();
    let outer_cos = (light.outer_angle_deg.to_radians() * 0.5).cos();
    let width = inner_cos - outer_cos;
    // A negative scale represents a hard cutoff, including angles that quantize to one cosine.
    if width <= 0.0 { return (-1.0, outer_cos); }
    // Subtract the outer cosine before scaling on the GPU. The actual width keeps narrow cones
    // fully lit at the inner edge, and upward rounding avoids a one-ulp loss there.
    let scale = width.recip();
    (if width * scale < 1.0 { scale.next_up() } else { scale }, outer_cos)
}

fn spot_shadow_view_projection(spot: ExtractedSpotLight) -> Mat4 {
    let up = if spot.direction.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z };
    let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, spot.direction, up) * Mat4::from_translation(-spot.position);
    let light = spot.light;
    let proj = glam::camera::rh::proj::directx::perspective(light.outer_angle_deg.max(4.0).to_radians(), 1.0, light.shadow_near, light.range);
    proj * view
}

fn all_lights(scene: &ExtractedScene) -> impl Iterator<Item = LocalLight<'_>> {
    scene.point_lights.iter().enumerate().map(|(index, light)| LocalLight::Point(light, scene.point_light_sources.get(index)))
        .chain(scene.spot_lights.iter().map(LocalLight::Spot))
}

struct CameraLightMetrics {
    position: Vec3,
    forward: Vec3,
    focus: Vec3,
}

impl CameraLightMetrics {
    fn new(camera: &ExtractedCamera) -> Self {
        let row2 = camera.view.row(2);
        let forward = Vec3::new(-row2.x, -row2.y, -row2.z).normalize_or_zero();
        let position = camera.position;
        Self { position, forward, focus: position + forward * 9.0 }
    }

    fn measure(&self, light: LocalLight<'_>) -> (f32, f32, f32) {
        let distance = (light.position() - self.focus).length().max(0.5);
        let to_camera = light.position() - self.position;
        let in_front = to_camera.dot(self.forward) / to_camera.length().max(0.5);
        let view_boost = 0.50 + in_front.clamp(-0.2, 1.0) * 0.50;
        (distance, in_front, light.intensity() * view_boost / (distance + 2.5))
    }
}

const POINT_SHADOW_MIN_INTENSITY: f32 = 6.0;
const POINT_SHADOW_FULL_INTENSITY: f32 = 7.0;
const POINT_SHADOW_MAX_DISTANCE: f32 = 40.0;
const POINT_SHADOW_FULL_DISTANCE: f32 = 36.0;

fn point_shadow_weight(light: LocalLight<'_>, distance: f32, in_front: f32) -> Result<f32, PointShadowStatus> {
    use PointShadowStatus::*;
    let intensity = light.intensity();
    if intensity <= POINT_SHADOW_MIN_INTENSITY { return Err(LowIntensity); }
    if matches!(light, LocalLight::Point(point, _) if point.range <= point_shadow_planes(point.range).0) { return Err(RangeTooShort); }
    if distance >= POINT_SHADOW_MAX_DISTANCE { return Err(OutsideDistance); }
    if in_front < -0.35 && distance > 16.0 { return Err(BehindCamera); }
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    Ok(smooth((intensity - POINT_SHADOW_MIN_INTENSITY) / (POINT_SHADOW_FULL_INTENSITY - POINT_SHADOW_MIN_INTENSITY))
        * smooth((POINT_SHADOW_MAX_DISTANCE - distance) / (POINT_SHADOW_MAX_DISTANCE - POINT_SHADOW_FULL_DISTANCE)))
}

fn nearby_point(a: Vec3, b: Vec3) -> bool {
    a.distance_squared(b) < 0.25
}

struct SelectedLight<'a> {
    light: LocalLight<'a>,
    slot: Option<usize>,
    point_shadow_weight: f32,
    target_layers: u32,
}

#[derive(Default)]
pub(crate) struct LocalLightScratch {
    ranked: Vec<(f32, usize)>,
    selected_indices: Vec<usize>,
    selected_slots: Vec<Option<usize>>,
    selected_weights: Vec<f32>,
    selected_layers: Vec<u32>,
    candidates: Vec<(f32, usize, f32)>,
    chosen_points: Vec<(Vec3, u32)>,
    pub(crate) gpu_lights: Vec<GpuLocalLight>,
    pub(crate) shadow_matrices: LocalShadowMatrices,
    pub(crate) shadow_layers: [u32; MAX_LOCAL_SHADOWS],
}

impl LocalLightScratch {
    pub(crate) fn clear(&mut self) {
        self.gpu_lights.clear();
        self.shadow_matrices = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        self.shadow_layers = [0; MAX_LOCAL_SHADOWS];
    }

    pub(crate) fn prepare(&mut self, scene: &ExtractedScene, camera: &ExtractedCamera) {
        self.ranked.clear();
        self.selected_indices.clear();
        self.selected_slots.clear();
        self.selected_weights.clear();
        self.selected_layers.clear();
        self.candidates.clear();
        self.chosen_points.clear();
        self.gpu_lights.clear();
        self.shadow_matrices = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        self.shadow_layers = [0; MAX_LOCAL_SHADOWS];

        let point_len = scene.point_lights.len();
        let total_len = point_len + scene.spot_lights.len();
        if total_len == 0 {
            return;
        }
        let light_at = |raw_idx: usize| -> LocalLight<'_> {
            if raw_idx < point_len {
                LocalLight::Point(&scene.point_lights[raw_idx], scene.point_light_sources.get(raw_idx))
            } else {
                LocalLight::Spot(&scene.spot_lights[raw_idx - point_len])
            }
        };

        let metrics = CameraLightMetrics::new(camera);
        let active_count_gt_max = {
            let mut active = 0usize;
            for raw_idx in 0..total_len {
                if scene.target_layers_3d(light_at(raw_idx).entity()) != 0 {
                    active += 1;
                    if active > MAX_LIGHTS { break; }
                }
            }
            active > MAX_LIGHTS
        };
        let rank_uploads = total_len > MAX_LIGHTS
            && active_count_gt_max
            && scene.spot_lights.iter().any(|light| scene.target_layers_3d(Some(light.entity)) != 0);

        if rank_uploads {
            for raw_idx in 0..total_len {
                let light = light_at(raw_idx);
                if scene.target_layers_3d(light.entity()) != 0 {
                    self.ranked.push((metrics.measure(light).2, raw_idx));
                }
            }
            me_base::sort::sort_by(&mut self.ranked, |(score_a, a), (score_b, b)| {
                score_b.total_cmp(score_a).then_with(|| light_at(*a).hierarchy_key().cmp(&light_at(*b).hierarchy_key()))
            });
            self.selected_indices.extend(self.ranked.iter().take(MAX_LIGHTS).map(|&(_, idx)| idx));
        } else {
            for raw_idx in 0..total_len {
                if scene.target_layers_3d(light_at(raw_idx).entity()) != 0 {
                    self.selected_indices.push(raw_idx);
                    if self.selected_indices.len() == MAX_LIGHTS { break; }
                }
            }
        }

        let sel_len = self.selected_indices.len();
        self.selected_slots.resize(sel_len, None);
        self.selected_weights.resize(sel_len, 0.0);
        self.selected_layers.reserve(sel_len);
        for &raw_idx in &self.selected_indices {
            self.selected_layers.push(scene.target_layers_3d(light_at(raw_idx).entity()));
        }

        if scene.pipeline.additional_light_shadows {
            for (index, &raw_idx) in self.selected_indices.iter().enumerate() {
                let light = light_at(raw_idx);
                if !light.cast_shadows() || light.exceeds_shadow_angle() { continue; }
                let (distance, in_front, score) = metrics.measure(light);
                let weight = if light.is_point() {
                    let Ok(weight) = point_shadow_weight(light, distance, in_front) else { continue; };
                    weight
                } else {
                    if light.intensity() <= 0.0 { continue; }
                    1.0
                };
                self.candidates.push((score * weight, index, weight));
            }
            me_base::sort::sort_by(&mut self.candidates, |a, b| b.0.total_cmp(&a.0));
            let mut slot = 0;
            for &(_, index, weight) in &self.candidates {
                let light = light_at(self.selected_indices[index]);
                let target_layers = self.selected_layers[index];
                if light.is_point() {
                    if self.chosen_points.iter().any(|(pos, layers)| *layers == target_layers && nearby_point(*pos, light.position())) {
                        continue;
                    }
                    self.chosen_points.push((light.position(), target_layers));
                    self.selected_weights[index] = weight;
                }
                self.selected_slots[index] = Some(slot);
                self.shadow_matrices[slot] = light.shadow_view_projections();
                self.shadow_layers[slot] = target_layers;
                slot += 1;
                if slot == MAX_LOCAL_SHADOWS { break; }
            }
        }

        self.gpu_lights.reserve(sel_len);
        for i in 0..sel_len {
            let light = light_at(self.selected_indices[i]);
            self.gpu_lights.push(light.gpu(self.selected_slots[i], self.selected_weights[i], self.selected_layers[i]));
        }
    }
}

pub(crate) struct LocalLightPlan<'a> {
    lights: Vec<SelectedLight<'a>>,
    pub(crate) shadow_matrices: LocalShadowMatrices,
    pub(crate) shadow_layers: [u32; MAX_LOCAL_SHADOWS],
}

impl<'a> LocalLightPlan<'a> {
    pub(crate) fn new(scene: &'a ExtractedScene) -> Self {
        Self::for_camera(scene, &scene.camera)
    }

    pub(crate) fn for_camera(scene: &'a ExtractedScene, camera: &ExtractedCamera) -> Self {
        Self::for_settings(scene, camera, scene.pipeline.additional_light_shadows)
    }

    fn for_settings(scene: &'a ExtractedScene, camera: &ExtractedCamera, additional_shadows: bool) -> Self {
        let metrics = CameraLightMetrics::new(camera);
        let active_lights = || all_lights(scene).filter(|light| scene.target_layers_3d(light.entity()) != 0);
        let rank_uploads = scene.point_lights.len() + scene.spot_lights.len() > MAX_LIGHTS
            && scene.spot_lights.iter().any(|light| scene.target_layers_3d(Some(light.entity)) != 0)
            && active_lights().nth(MAX_LIGHTS).is_some();
        let lights: Vec<_> = if rank_uploads {
            let mut ranked: Vec<_> = active_lights().map(|light| (metrics.measure(light).2, light)).collect();
            me_base::sort::sort_by(&mut ranked, |(score_a, a), (score_b, b)| score_b.total_cmp(score_a).then_with(|| a.hierarchy_key().cmp(&b.hierarchy_key())));
            ranked.into_iter().take(MAX_LIGHTS).map(|(_, light)| light).collect()
        } else {
            active_lights().take(MAX_LIGHTS).collect()
        };

        let mut plan = Self {
            lights: lights.into_iter().map(|light| SelectedLight { light, slot: None, point_shadow_weight: 0.0, target_layers: scene.target_layers_3d(light.entity()) }).collect(),
            shadow_matrices: [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
            shadow_layers: [0; MAX_LOCAL_SHADOWS],
        };
        if !additional_shadows { return plan; }

        let mut candidates = Vec::new();
        for (index, entry) in plan.lights.iter().enumerate() {
            let light = entry.light;
            if !light.cast_shadows() || light.exceeds_shadow_angle() { continue; }
            let (distance, in_front, score) = metrics.measure(light);
            let weight = if light.is_point() {
                let Ok(weight) = point_shadow_weight(light, distance, in_front) else { continue; };
                weight
            } else {
                if light.intensity() <= 0.0 { continue; }
                1.0
            };
            candidates.push((score * weight, index, weight));
        }
        // Stable sorting preserves legacy point-light tie order and the mixed upload ordering.
        me_base::sort::sort_by(&mut candidates, |a, b| b.0.total_cmp(&a.0));
        let mut chosen_points = Vec::<(Vec3, u32)>::with_capacity(MAX_LOCAL_SHADOWS);
        let mut slot = 0;
        for (_, index, weight) in candidates {
            let entry = &mut plan.lights[index];
            let light = entry.light;
            if light.is_point() {
                // Coincident spotlights can aim in distinct directions. Deduplicate legacy bulbs.
                if chosen_points.iter().any(|(pos, layers)| *layers == entry.target_layers && nearby_point(*pos, light.position())) { continue; }
                chosen_points.push((light.position(), entry.target_layers));
                entry.point_shadow_weight = weight;
            }
            entry.slot = Some(slot);
            plan.shadow_matrices[slot] = light.shadow_view_projections();
            plan.shadow_layers[slot] = entry.target_layers;
            slot += 1;
            if slot == MAX_LOCAL_SHADOWS { break; }
        }
        plan
    }

    #[cfg(test)]
    pub(crate) fn gpu_lights(&self) -> Vec<GpuLocalLight> {
        self.lights.iter().map(|entry| entry.light.gpu(entry.slot, entry.point_shadow_weight, entry.target_layers)).collect()
    }
}

#[cfg(test)]
#[path = "spot_light_tests.rs"]
mod tests;
