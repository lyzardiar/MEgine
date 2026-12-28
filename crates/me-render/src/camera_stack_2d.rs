//! Main-screen camera selection and immutable presentation data shared with Canvas.

use crate::{Camera3D, CameraFollow2D, CameraFollowViewport2D, CameraPolygonStatus2D, CameraProjection, ExtractedCamera, ExtractedScene, FrameCamera, RuntimeEntityBinding, VirtualCameraOutput2D};
use me_base::{Affine3A, camera_polygon_2d::ConvexPolygon2D};
use me_ecs::{Component, Entity, WorldTransform};
use std::collections::{HashMap, HashSet};

mod render;
mod debug;
#[cfg(test)]
mod tests;
pub use debug::{CameraStackDebugPhase2D, CameraStackDebugScope2D};
pub use render::*;

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct CameraStack2D {
    pub enabled: bool,
    pub base_layer_mask: u32,
    pub overlays: Vec<CameraStackOverlay2D>,
}

impl Default for CameraStack2D {
    fn default() -> Self { Self { enabled: true, base_layer_mask: u32::MAX, overlays: Vec::new() } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraStackOverlay2D {
    pub camera: RuntimeEntityBinding,
    pub layer_mask: u32,
}

impl Default for CameraStackOverlay2D {
    fn default() -> Self { Self { camera: RuntimeEntityBinding::Unassigned, layer_mask: u32::MAX } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenCameraTarget2D { #[default] Screen, AuxiliaryPresented, AuxiliaryUnavailable }

#[derive(Clone, Copy, Debug)]
pub struct ScreenCameraCandidate2D<'a> {
    pub entity: Entity,
    pub stable_id: Option<u64>,
    pub hierarchy_order: u32,
    pub hierarchy_active: bool,
    pub target: ScreenCameraTarget2D,
    pub camera: Option<&'a Camera3D>,
    pub transform: Option<&'a WorldTransform>,
    pub follow: Option<&'a CameraFollow2D>,
    pub held_polygon_center: Option<[f64; 2]>,
    pub stack: Option<&'a CameraStack2D>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ScreenCameraIdentity2D { pub entity: Entity, pub stable_id: Option<u64> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraStackMode2D { Suspended, Single, Stacked }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraStackRole2D { Single, Base, Overlay }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraStackColor2D { Legacy, Clear([f32; 4]), Load }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraStackDepth2D { Absent, Legacy, Clear(f32) }

#[derive(Clone, Copy, Debug)]
pub struct CameraStackMember2D {
    pub identity: Option<ScreenCameraIdentity2D>,
    pub role: CameraStackRole2D,
    pub layer_mask: u32,
    pub frame: Option<FrameCamera>,
    pub color: CameraStackColor2D,
    pub depth: CameraStackDepth2D,
    pub polygon_status: Option<CameraPolygonStatus2D>,
    pub pixel_perfect_suspended_by_polygon: bool,
    pub virtual_view_active: bool,
    pub(crate) camera: ExtractedCamera,
}

impl CameraStackMember2D {
    pub fn includes_layer(&self, layer: u8) -> bool { self.layer_mask & (1_u32 << layer.min(31)) != 0 }
    pub fn entity(&self) -> Option<Entity> { self.identity.map(|identity| identity.entity) }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CameraStackIssue2D {
    BaseConflict(ScreenCameraIdentity2D), MissingReference, DuplicateReference, SelfReference, DeclaresBase,
    MissingCamera, Inactive, NonOrthographic, InvalidProjection, AuxiliaryTarget, PixelPerfect, ThreeDimensionalContent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CameraStackDiagnostic2D {
    pub base: ScreenCameraIdentity2D,
    pub slot: Option<usize>,
    pub reference: RuntimeEntityBinding,
    pub issue: CameraStackIssue2D,
}

/// Retain per screen to report a continuous fault once, while the plan retains every affected row.
#[derive(Default)]
pub struct CameraStackDiagnostics2D {
    active: HashSet<(ScreenCameraIdentity2D, Option<u64>, CameraStackIssue2D)>,
}

impl CameraStackDiagnostics2D {
    pub fn update(&mut self, plan: &CameraStackPlan2D) -> Vec<CameraStackDiagnostic2D> {
        if plan.mode == CameraStackMode2D::Suspended { return Vec::new(); }
        let mut next = HashSet::new();
        let new = plan.diagnostics.iter().copied().filter(|row| {
            let key = (row.base, binding_id(row.reference), row.issue);
            next.insert(key) && !self.active.contains(&key)
        }).collect();
        self.active = next;
        new
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CameraStackTarget2D { pub size: [u32; 2], pub max_texture_side: u32, pub has_depth: bool }

#[derive(Clone, Debug)]
pub struct CameraStackPlan2D {
    target: CameraStackTarget2D,
    mode: CameraStackMode2D,
    members: Vec<CameraStackMember2D>,
    diagnostics: Vec<CameraStackDiagnostic2D>,
}

impl CameraStackPlan2D {
    pub fn target(&self) -> CameraStackTarget2D { self.target }
    pub fn mode(&self) -> CameraStackMode2D { self.mode }
    pub fn members(&self) -> &[CameraStackMember2D] { &self.members }
    pub fn diagnostics(&self) -> &[CameraStackDiagnostic2D] { &self.diagnostics }
    pub fn member_index(&self, entity: Entity) -> Option<usize> { self.members.iter().position(|member| member.entity() == Some(entity)) }

    /// Supply candidates in legacy camera extraction order. Include live records referenced by
    /// a stack even when they have no camera, so the plan can distinguish a stale binding.
    pub fn build(scene: &ExtractedScene, candidates: &[ScreenCameraCandidate2D<'_>], target: CameraStackTarget2D) -> Self {
        Self::build_with_virtual(scene, candidates, target, None)
    }

    pub fn build_with_virtual(scene: &ExtractedScene, candidates: &[ScreenCameraCandidate2D<'_>], target: CameraStackTarget2D, virtual_output: Option<VirtualCameraOutput2D>) -> Self {
        let mut plan = Self { target, mode: CameraStackMode2D::Suspended, members: Vec::new(), diagnostics: Vec::new() };
        if target.size.contains(&0) || target.size.iter().any(|&n| n > target.max_texture_side) { return plan; }

        let by_entity: HashMap<_, _> = candidates.iter().map(|candidate| (candidate.entity, candidate)).collect();
        let resolve = |binding| match binding {
            RuntimeEntityBinding::Entity { entity, stable_id } => by_entity.get(&entity).copied().filter(|candidate| candidate.stable_id == Some(stable_id)),
            _ => None,
        };
        let mut bases: Vec<_> = candidates.iter().filter(|candidate| candidate.stack.is_some()).collect();
        me_base::sort::sort_unstable_by_key(&mut bases, |candidate| (candidate.hierarchy_order, candidate.entity.to_bits()));
        let mut winner = None;
        for base in &bases {
            if !base.stack.unwrap().enabled { continue; }
            match base.orthographic_member(target, CameraStackRole2D::Base, base.stack.unwrap().base_layer_mask) {
                Ok(member) => {
                    if let Some((winner, _)) = winner {
                        plan.issue(base, None, RuntimeEntityBinding::Unassigned, CameraStackIssue2D::BaseConflict(winner));
                    } else { winner = Some((base.identity(), member)); }
                }
                Err(issue) => plan.issue(base, None, RuntimeEntityBinding::Unassigned, issue),
            }
        }

        let Some((winner, member)) = winner else {
            let reserved: HashSet<_> = bases.iter().flat_map(|base| &base.stack.unwrap().overlays)
                .filter_map(|entry| resolve(entry.camera)).filter(|candidate| candidate.structural_overlay()).map(|candidate| candidate.entity).collect();
            let mut legacy = candidates.iter().filter(|candidate| candidate.target == ScreenCameraTarget2D::Screen && candidate.stack.is_none()
                && !reserved.contains(&candidate.entity) && candidate.hierarchy_active && candidate.camera.is_some_and(|camera| camera.active) && candidate.transform.is_some()
                && (bases.is_empty() || FrameCamera::from_extracted(candidate.extract(scene.aspect), Some(candidate.entity), target.size,
                    target.max_texture_side, scene.has_3d_draws()).is_some()));
            let chosen = scene.active_camera.and_then(|entity| legacy.clone().find(|candidate| candidate.entity == entity)).or_else(|| legacy.next());
            let (mut camera, identity) = if let Some(candidate) = chosen {
                let camera = if scene.active_camera == Some(candidate.entity) { scene.camera } else { candidate.extract(scene.aspect) };
                (camera, Some(candidate.identity()))
            } else if bases.is_empty() && scene.active_camera.is_none() {
                (scene.camera, None)
            } else { (ExtractedCamera::default(), None) };
            let result = chosen.map(|candidate| candidate.confine_polygon(&mut camera, target, false)).unwrap_or_default();
            plan.single(scene, camera, identity);
            plan.members[0].set_polygon(result);
            return plan;
        };

        let base = by_entity[&winner.entity];
        let mut member = member;
        let virtual_view = virtual_output.filter(|output| output.overrides_base && output.base == winner.entity);
        if virtual_view.is_none() {
            let result = base.confine_polygon(&mut member.camera, target, !scene.has_3d_draws());
            member.set_polygon(result);
            member.frame = FrameCamera::from_stack_camera(&member.camera, winner.entity, target.size);
        }
        let pause = if member.camera.pixel_perfect_2d.is_some() { Some(CameraStackIssue2D::PixelPerfect) }
            else if scene.has_3d_draws() { Some(CameraStackIssue2D::ThreeDimensionalContent) } else { None };
        if let Some(issue) = pause {
            plan.issue(base, None, RuntimeEntityBinding::Unassigned, issue);
            plan.single(scene, member.camera, Some(winner));
            plan.members[0].set_polygon((member.polygon_status, member.pixel_perfect_suspended_by_polygon));
            if let Some(output) = virtual_view { plan.apply_virtual_camera(output, scene); }
            return plan;
        }

        plan.mode = CameraStackMode2D::Stacked;
        plan.members.push(member);
        let mut seen = HashSet::new();
        for (slot, entry) in base.stack.unwrap().overlays.iter().enumerate() {
            let outcome = if binding_id(entry.camera).is_some_and(|id| !seen.insert(id)) { Err(CameraStackIssue2D::DuplicateReference) }
                else { resolve(entry.camera).ok_or(CameraStackIssue2D::MissingReference).and_then(|candidate| {
                    if candidate.entity == base.entity { return Err(CameraStackIssue2D::SelfReference); }
                    if candidate.stack.is_some() { return Err(CameraStackIssue2D::DeclaresBase); }
                    let mut member = candidate.orthographic_member(target, CameraStackRole2D::Overlay, entry.layer_mask)?;
                    if member.camera.pixel_perfect_2d.is_some() { return Err(CameraStackIssue2D::PixelPerfect); }
                    if candidate.follow.is_some_and(CameraFollow2D::uses_polygon) {
                        member.polygon_status = Some(CameraPolygonStatus2D::UnsupportedPolygonView);
                    }
                    Ok(member)
                }) };
            match outcome {
                Ok(member) => plan.members.push(member),
                Err(issue) => plan.issue(base, Some(slot), entry.camera, issue),
            }
        }
        if let Some(output) = virtual_view { plan.apply_virtual_camera(output, scene); }
        plan
    }

    pub fn apply_virtual_camera(&mut self, output: crate::VirtualCameraOutput2D, scene: &ExtractedScene) {
        if !output.overrides_base { return; }
        let Some(base) = self.members.first_mut().filter(|base| base.entity() == Some(output.base)) else { return; };
        base.virtual_view_active = true;
        base.polygon_status = None;
        base.pixel_perfect_suspended_by_polygon = false;
        let [x, y, half] = output.view.map(|value| value as f32);
        let mut world = base.camera.view.inverse();
        world.w_axis.x = x;
        world.w_axis.y = y;
        base.camera.view = world.inverse();
        base.camera.position.x = x;
        base.camera.position.y = y;
        let aspect = self.target.size[0] as f32 / self.target.size[1] as f32;
        base.camera.proj.y_axis.y = 1.0 / half;
        base.camera.proj.x_axis.x = 1.0 / (aspect * half);
        base.camera.camera_follow_bounds = None;
        base.frame = if self.mode == CameraStackMode2D::Stacked {
            FrameCamera::from_stack_camera(&base.camera, output.base, self.target.size)
        } else { FrameCamera::from_extracted(base.camera, Some(output.base), self.target.size, self.target.max_texture_side, scene.has_3d_draws()) };
    }

    fn single(&mut self, scene: &ExtractedScene, camera: ExtractedCamera, identity: Option<ScreenCameraIdentity2D>) {
        let frame = FrameCamera::from_extracted(camera, identity.map(|id| id.entity), self.target.size, self.target.max_texture_side, scene.has_3d_draws());
        let pure_2d = camera.projection == CameraProjection::Orthographic && camera.clear_flags == crate::CameraClearFlags::SolidColor
            && camera.pixel_perfect_2d.is_none() && !scene.has_3d_draws();
        self.mode = CameraStackMode2D::Single;
        self.members.push(CameraStackMember2D { identity, role: CameraStackRole2D::Single, layer_mask: u32::MAX, frame, camera,
            polygon_status: None, pixel_perfect_suspended_by_polygon: false, virtual_view_active: false,
            color: if pure_2d { CameraStackColor2D::Clear(camera.clear_color) } else { CameraStackColor2D::Legacy },
            depth: match (self.target.has_depth, pure_2d) { (false, _) => CameraStackDepth2D::Absent, (true, true) => CameraStackDepth2D::Clear(1.0), (true, false) => CameraStackDepth2D::Legacy } });
    }

    fn issue(&mut self, base: &ScreenCameraCandidate2D<'_>, slot: Option<usize>, reference: RuntimeEntityBinding, issue: CameraStackIssue2D) {
        self.diagnostics.push(CameraStackDiagnostic2D { base: base.identity(), slot, reference, issue });
    }
}

impl CameraStackMember2D {
    fn set_polygon(&mut self, (status, suspended): (Option<CameraPolygonStatus2D>, bool)) {
        self.polygon_status = status;
        self.pixel_perfect_suspended_by_polygon = suspended;
    }
}

impl ScreenCameraCandidate2D<'_> {
    pub fn admits_base(&self) -> bool {
        self.stack.is_some_and(|stack| stack.enabled)
            && self.orthographic_member(CameraStackTarget2D { size: [1, 1], max_texture_side: 1, has_depth: false }, CameraStackRole2D::Base, 0).is_ok()
    }

    fn identity(&self) -> ScreenCameraIdentity2D { ScreenCameraIdentity2D { entity: self.entity, stable_id: self.stable_id } }

    fn structural_overlay(&self) -> bool {
        self.target == ScreenCameraTarget2D::Screen && self.stack.is_none() && self.camera.is_some_and(|camera| camera.projection == CameraProjection::Orthographic)
    }

    fn extract(&self, aspect: f32) -> ExtractedCamera {
        let camera = self.camera.unwrap();
        let aspect = if aspect > 0.0 { aspect.max(0.05) } else { 16.0 / 9.0 };
        ExtractedCamera::from_component(camera, self.transform.unwrap(), aspect, self.follow.and_then(|follow| follow.active_bounds(camera)))
    }

    fn confine_polygon(&self, output: &mut ExtractedCamera, target: CameraStackTarget2D, stacked: bool) -> (Option<CameraPolygonStatus2D>, bool) {
        let Some(follow) = self.follow.filter(|follow| follow.uses_polygon()) else { return (None, false); };
        let camera = self.camera.unwrap();
        let mut pose = Affine3A::from_mat4(self.transform.unwrap().to_mat4());
        let viewport = CameraFollowViewport2D { target_size: target.size, ..Default::default() };
        let Some(view) = viewport.polygon_view(camera, pose, stacked) else { return (Some(CameraPolygonStatus2D::UnsupportedPolygonView), false); };
        let candidate = pose.translation;
        let mut center = [f64::from(candidate.x), f64::from(candidate.y)];
        let status = match ConvexPolygon2D::new(&follow.bounds_vertices) {
            Ok(polygon) => {
                let solved = polygon.solve(view, center);
                center = solved.center;
                if solved.too_large { CameraPolygonStatus2D::ViewportTooLarge { max_overflow: solved.max_overflow } }
                else { CameraPolygonStatus2D::Resolved }
            }
            Err(error) => {
                if let Some(held) = self.held_polygon_center { center = held; }
                CameraPolygonStatus2D::InvalidPolygon(error)
            }
        };
        // Build the basis near the origin, where adding the forward vector retains its precision.
        pose.translation = Default::default();
        let mut world = ExtractedCamera::from_component(camera, &WorldTransform::from_affine(pose), 1.0, None).view.inverse();
        world.w_axis.x = center[0] as f32;
        world.w_axis.y = center[1] as f32;
        world.w_axis.z = candidate.z;
        output.view = world.inverse();
        output.position = world.w_axis.truncate();
        let [x, y] = crate::camera_follow::polygon_projection(camera, target.size, stacked);
        output.proj.x_axis.x = x;
        output.proj.y_axis.y = y;
        output.pixel_perfect_2d = None;
        (Some(status), camera.pixel_perfect_2d.is_some())
    }

    fn orthographic_member(&self, target: CameraStackTarget2D, role: CameraStackRole2D, layer_mask: u32) -> Result<CameraStackMember2D, CameraStackIssue2D> {
        use CameraStackIssue2D::*;
        if self.target != ScreenCameraTarget2D::Screen { return Err(AuxiliaryTarget); }
        let camera = self.camera.ok_or(MissingCamera)?;
        if !self.hierarchy_active || !camera.active { return Err(Inactive); }
        if camera.projection != CameraProjection::Orthographic { return Err(NonOrthographic); }
        let pose = self.transform.ok_or(InvalidProjection)?.to_mat4();
        if !pose.is_finite() || pose.try_inverse().is_none() || ![camera.orthographic_size, camera.near, camera.far].into_iter().all(f32::is_finite)
            || camera.orthographic_size <= 0.0 || camera.near >= camera.far { return Err(InvalidProjection); }
        if role == CameraStackRole2D::Base && !camera.clear_color.into_iter().all(f32::is_finite) { return Err(InvalidProjection); }
        let aspect = target.size[0] as f32 / target.size[1] as f32;
        let mut camera = self.extract(aspect);
        camera.proj.x_axis.x = camera.proj.y_axis.y / aspect;
        let frame = FrameCamera::from_stack_camera(&camera, self.entity, target.size).ok_or(InvalidProjection)?;
        Ok(CameraStackMember2D { identity: Some(self.identity()), role, layer_mask, frame: Some(frame), camera,
            polygon_status: None, pixel_perfect_suspended_by_polygon: false, virtual_view_active: false,
            color: if role == CameraStackRole2D::Base { CameraStackColor2D::Clear(camera.clear_color) } else { CameraStackColor2D::Load },
            depth: if target.has_depth { CameraStackDepth2D::Clear(1.0) } else { CameraStackDepth2D::Absent } })
    }
}

fn binding_id(binding: RuntimeEntityBinding) -> Option<u64> {
    match binding { RuntimeEntityBinding::Unassigned => None, RuntimeEntityBinding::Missing(id) | RuntimeEntityBinding::Entity { stable_id: id, .. } => Some(id) }
}
