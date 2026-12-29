//! Authored mesh LOD and camera-local selection for URP.

use crate::extract::{CameraProjection, ExtractedCamera, ExtractedMeshDraw, MeshRenderer};
use crate::pbr_resources::MAX_DRAWS;
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::SkinPaletteStatus;
use crate::FrameCamera;
use glam::DVec3;
use me_base::Mat4;
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Component, Entity, ParentEntity, Query, SceneHierarchy, SceneRecordId, WorldTransform};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct LodGroup {
    pub local_center: [f32; 3],
    pub local_diameter: f32,
    pub levels: Vec<LodLevel>,
}

impl Default for LodGroup {
    fn default() -> Self {
        Self { local_center: [0.0; 3], local_diameter: 1.0, levels: [0.5, 0.25, 0.0625].map(|min_screen_height| LodLevel { min_screen_height, members: Vec::new() }).into() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LodLevel {
    pub min_screen_height: f32,
    pub members: Vec<LodMemberRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodMemberRef {
    Resolved { entity: Entity, stable_id: u64 },
    Missing(u64),
}

impl LodMemberRef {
    pub fn stable_id(self) -> u64 {
        match self { Self::Resolved { stable_id, .. } | Self::Missing(stable_id) => stable_id }
    }
}

/// A caller may apply this to a single Scene group. Pass `None` for Auto and to all other views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodScenePreviewOverride {
    Level { group: Entity, level: usize },
    Cull { group: Entity },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LodWorldSphere {
    pub center: [f64; 3],
    pub diameter: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LodMemberIssueKind {
    Missing,
    NotStrictDescendant,
    OwnedByNearerGroup,
    SkinUnavailable,
    Duplicate,
    MissingMeshRenderer,
    MissingWorldTransform,
    Inactive,
    Disabled,
    MeshUnavailable,
    FilteredByView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LodMemberIssue {
    pub stable_id: u64,
    pub kind: LodMemberIssueKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LodLevelAvailability {
    pub min_screen_height: f32,
    pub empty: bool,
    pub member_issues: Vec<LodMemberIssue>,
}

impl LodLevelAvailability {
    pub fn is_usable(&self) -> bool { !self.empty && self.member_issues.is_empty() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LodSelectionIssue {
    InvalidThresholds,
    InvalidWorldSphere,
    InvalidProjection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodSelectionStatus {
    Selected,
    Fallback,
    CulledByThreshold,
    CulledByPreview,
    NoUsableLevels,
    LodUnresolved,
    ViewportSuspended,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LodSelection {
    pub group: Entity,
    pub group_stable_id: Option<u64>,
    pub world_sphere: Option<LodWorldSphere>,
    pub coverage: Option<f64>,
    pub pixel_height: Option<f64>,
    pub requested_level: Option<usize>,
    pub effective_level: Option<usize>,
    /// `None` means the reference sphere or the frustum could not be evaluated.
    pub color_visible: Option<bool>,
    pub preview: Option<LodScenePreviewOverride>,
    pub status: LodSelectionStatus,
    pub issues: Vec<LodSelectionIssue>,
    pub levels: Vec<LodLevelAvailability>,
}

/// Deterministic fingerprint of the mesh source or anonymous geometry, independent of GPU slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LodMeshIdentity(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LodDrawSource {
    pub group_stable_id: Option<u64>,
    pub member_stable_id: u64,
    pub requested_level: Option<usize>,
    pub effective_level: usize,
    pub coverage: Option<f64>,
    pub mesh_identity: LodMeshIdentity,
}

/// Camera, selection and submission candidates frozen for one target and renderer asset generation.
#[derive(Clone)]
pub struct LodViewPlan {
    pub(crate) resources: LodPlanResources,
    size: [u32; 2],
    pub(crate) camera: ExtractedCamera,
    pub(crate) view_proj: Mat4,
    frame_camera: Option<FrameCamera>,
    selections: Vec<LodSelection>,
    draws: Vec<ExtractedMeshDraw>,
    sources: HashMap<Entity, (LodDrawSource, bool)>,
}

#[derive(Clone)]
pub(crate) struct LodPlanResources {
    pub generation: Arc<()>,
    pub mesh_slots: usize,
}

impl LodViewPlan {
    pub fn target_size(&self) -> [u32; 2] { self.size }
    pub fn is_suspended(&self) -> bool { self.size.contains(&0) }
    pub fn frame_camera(&self) -> Option<FrameCamera> { self.frame_camera }
    pub fn selections(&self) -> &[LodSelection] { &self.selections }
    pub fn selection(&self, group: Entity) -> Option<&LodSelection> { self.selections.iter().find(|selection| selection.group == group) }
    /// Ordered submission candidates for both Forward and shadow passes, including ordinary draws.
    pub fn draws(&self) -> &[ExtractedMeshDraw] { &self.draws }
    /// The selected member's LOD evidence and its Forward frustum result.
    pub fn draw_source(&self, entity: Entity) -> Option<(LodDrawSource, bool)> { self.sources.get(&entity).copied() }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum ViewIssue {
    Selection(LodSelectionIssue),
    EmptyLevel(usize),
    Member(usize, LodMemberIssue),
}

/// Diagnostics state for one logical view. Keep it with that view across frames and reset on scene replacement.
#[derive(Default)]
pub struct LodViewDiagnostics {
    reported: HashSet<(Entity, Option<u64>, ViewIssue)>,
}

impl LodViewDiagnostics {
    pub fn record(&mut self, view_id: u64, plan: &LodViewPlan) {
        if plan.is_suspended() { return; }
        let mut current = HashSet::new();
        let mut report = |selection: &LodSelection, issue| {
            let key = (selection.group, selection.group_stable_id, issue);
            if current.insert(key) && !self.reported.contains(&key) {
                tracing::warn!(view_id, group = ?key.0, group_stable_id = ?key.1, ?issue, "LODGroup issue");
            }
        };
        for selection in plan.selections() {
            for &issue in &selection.issues { report(selection, ViewIssue::Selection(issue)); }
            for (index, level) in selection.levels.iter().enumerate() {
                if level.empty { report(selection, ViewIssue::EmptyLevel(index)); }
                for &issue in &level.member_issues { report(selection, ViewIssue::Member(index, issue)); }
            }
        }
        for &(group, group_stable_id, issue) in self.reported.difference(&current) {
            if plan.selection(group).is_some_and(|selection| selection.group_stable_id == group_stable_id) {
                tracing::info!(view_id, ?group, ?group_stable_id, ?issue, "LODGroup issue resolved");
            }
        }
        self.reported = current;
    }
}

#[derive(Clone, Default)]
pub struct ExtractedLodGroups {
    groups: Vec<GroupCandidate>,
    owned: HashSet<Entity>,
}

impl ExtractedLodGroups {
    pub fn is_empty(&self) -> bool { self.groups.is_empty() }
    pub(crate) fn owns(&self, entity: Entity) -> bool { self.owned.contains(&entity) }
}

#[derive(Clone)]
struct GroupCandidate {
    entity: Entity,
    stable_id: Option<u64>,
    sphere: Option<LodWorldSphere>,
    levels: Vec<LevelCandidate>,
}

#[derive(Clone)]
struct LevelCandidate {
    threshold: f32,
    members: Vec<MemberCandidate>,
}

#[derive(Clone, Copy)]
struct MemberCandidate {
    stable_id: u64,
    state: Result<Entity, LodMemberIssueKind>,
}

#[derive(SystemParam)]
pub(crate) struct LodQueries<'w, 's> {
    groups: Query<'w, 's, (Entity, &'static LodGroup, Option<&'static WorldTransform>, Option<&'static SceneRecordId>)>,
    nodes: Query<'w, 's, (Option<&'static ParentEntity>, Option<&'static SceneRecordId>)>,
    renderers: Query<'w, 's, (Option<&'static MeshRenderer>, Option<&'static WorldTransform>)>,
}

impl LodQueries<'_, '_> {
    pub(crate) fn extract(&self, hierarchy: &SceneHierarchy<'_, '_>, display: Option<&RuntimeDisplayTransforms>) -> ExtractedLodGroups {
        let mut out = ExtractedLodGroups::default();
        for (entity, group, transform, record_id) in &self.groups {
            let levels = group.levels.iter().map(|level| LevelCandidate {
                threshold: level.min_screen_height,
                members: level.members.iter().map(|&member| MemberCandidate {
                    stable_id: member.stable_id(),
                    state: self.member_state(entity, member, hierarchy, &mut out.owned),
                }).collect(),
            }).collect();
            out.groups.push(GroupCandidate {
                entity,
                stable_id: record_id.map(|id| id.0),
                sphere: transform.and_then(|transform| world_sphere(group, crate::display_transform(display, entity, transform).to_mat4())),
                levels,
            });
        }
        out
    }

    fn member_state(&self, group: Entity, member: LodMemberRef, hierarchy: &SceneHierarchy<'_, '_>, owned: &mut HashSet<Entity>) -> Result<Entity, LodMemberIssueKind> {
        use LodMemberIssueKind::*;
        let LodMemberRef::Resolved { entity, stable_id } = member else { return Err(Missing); };
        let (_, record_id) = self.nodes.get(entity).map_err(|_| Missing)?;
        if record_id.is_none_or(|id| id.0 != stable_id) { return Err(Missing); }
        if entity == group { return Err(NotStrictDescendant); }
        self.validate_ancestry(entity, group)?;
        if self.groups.contains(entity) { return Err(OwnedByNearerGroup); }
        let (renderer, transform) = self.renderers.get(entity).map_err(|_| Missing)?;
        if !owned.insert(entity) { return Err(Duplicate); }
        let renderer = renderer.ok_or(MissingMeshRenderer)?;
        if transform.is_none() { return Err(MissingWorldTransform); }
        if !hierarchy.is_active(entity) { return Err(Inactive); }
        if !renderer.enabled { return Err(Disabled); }
        if renderer.mesh_id == u32::MAX { return Err(MeshUnavailable); }
        Ok(entity)
    }

    fn validate_ancestry(&self, entity: Entity, group: Entity) -> Result<(), LodMemberIssueKind> {
        let mut visited = HashSet::new();
        let mut next = entity;
        let mut nearer = false;
        while visited.insert(next) {
            let Ok((Some(parent), _)) = self.nodes.get(next) else { break; };
            next = parent.0;
            if next == group {
                return if nearer { Err(LodMemberIssueKind::OwnedByNearerGroup) } else { Ok(()) };
            }
            nearer |= self.groups.contains(next);
        }
        Err(LodMemberIssueKind::NotStrictDescendant)
    }
}

fn world_sphere(group: &LodGroup, world: Mat4) -> Option<LodWorldSphere> {
    let world = world.as_dmat4();
    let center = world.transform_point3(DVec3::from_array(group.local_center.map(f64::from)));
    let axes = [world.x_axis.truncate(), world.y_axis.truncate(), world.z_axis.truncate()];
    let gram_bound = axes.iter().map(|a| axes.iter().map(|b| a.dot(*b).abs()).sum::<f64>()).fold(0.0, f64::max);
    let diameter = f64::from(group.local_diameter) * gram_bound.sqrt();
    (world.is_finite() && center.is_finite() && diameter.is_finite() && diameter > 0.0).then(|| LodWorldSphere { center: center.to_array(), diameter })
}

fn projected_coverage(sphere: LodWorldSphere, frame: FrameCamera, projection: Mat4) -> Option<f64> {
    let vertical = f64::from(projection.y_axis.y).abs();
    let diameter = sphere.diameter * vertical;
    let ratio = match frame.projection {
        CameraProjection::Perspective => {
            let near = f64::from(projection.w_axis.z) / f64::from(projection.z_axis.z);
            if !near.is_finite() || near <= 0.0 { return None; }
            let depth = (DVec3::from_array(sphere.center) - frame.position.as_dvec3()).dot(frame.forward.as_dvec3());
            diameter / (2.0 * depth.max(near))
        }
        CameraProjection::Orthographic => diameter * 0.5,
    };
    (vertical > 0.0 && ratio.is_finite()).then(|| ratio.clamp(0.0, 1.0))
}

fn intersects_frustum(sphere: LodWorldSphere, frame: FrameCamera) -> bool {
    let matrix = frame.view_proj.as_dmat4();
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| matrix.row(i));
    let center = DVec3::from_array(sphere.center).extend(1.0);
    // DirectX/WGPU homogeneous bounds: -w <= x,y <= w and 0 <= z <= w.
    [w + x, w - x, w + y, w - y, z, w - z].into_iter().all(|plane| {
        plane.dot(center) >= -0.5 * sphere.diameter * plane.truncate().length()
    })
}

impl GroupCandidate {
    fn select(&self, size: [u32; 2], frame: Option<FrameCamera>, projection: Mat4, preview: Option<LodScenePreviewOverride>, member_issue: impl Fn(Entity) -> Option<LodMemberIssueKind>) -> LodSelection {
        let levels: Vec<_> = self.levels.iter().map(|level| LodLevelAvailability {
            min_screen_height: level.threshold,
            empty: level.members.is_empty(),
            member_issues: level.members.iter().filter_map(|member| {
                let kind = match member.state { Ok(entity) => member_issue(entity)?, Err(kind) => kind };
                Some(LodMemberIssue { stable_id: member.stable_id, kind })
            }).collect(),
        }).collect();
        let coverage = self.sphere.zip(frame).and_then(|(sphere, frame)| projected_coverage(sphere, frame, projection));
        let preview = preview.filter(|preview| match *preview {
            LodScenePreviewOverride::Level { group, level } => group == self.entity && level < levels.len(),
            LodScenePreviewOverride::Cull { group } => group == self.entity,
        });
        let mut selection = LodSelection {
            group: self.entity, group_stable_id: self.stable_id, world_sphere: self.sphere, coverage,
            pixel_height: coverage.zip(frame).map(|(coverage, frame)| coverage * frame.projection_rect[3] as f64),
            requested_level: None, effective_level: None, color_visible: self.sphere.zip(frame).map(|(sphere, frame)| intersects_frustum(sphere, frame)),
            preview, status: LodSelectionStatus::ViewportSuspended, issues: Vec::new(), levels,
        };
        if size.contains(&0) { return selection; }
        let valid_thresholds = (1..=8).contains(&self.levels.len())
            && self.levels.iter().all(|level| level.threshold > 0.0 && level.threshold <= 1.0)
            && self.levels.windows(2).all(|pair| pair[0].threshold > pair[1].threshold);
        if !valid_thresholds { selection.issues.push(LodSelectionIssue::InvalidThresholds); }
        if self.sphere.is_none() { selection.issues.push(LodSelectionIssue::InvalidWorldSphere); }
        if frame.is_none() || (self.sphere.is_some() && coverage.is_none()) { selection.issues.push(LodSelectionIssue::InvalidProjection); }

        use LodSelectionStatus::*;
        let requested = match preview {
            Some(LodScenePreviewOverride::Cull { .. }) => { selection.status = CulledByPreview; return selection; }
            Some(LodScenePreviewOverride::Level { level, .. }) => Some(level),
            None if selection.issues.is_empty() => coverage.and_then(|ratio| self.levels.iter().position(|level| ratio >= f64::from(level.threshold))),
            None => None,
        };
        selection.requested_level = requested;
        let usable = |&index: &usize| selection.levels[index].is_usable();
        if let Some(requested) = requested {
            selection.effective_level = (requested..self.levels.len()).find(usable).or_else(|| (0..requested).rev().find(usable));
            selection.status = match selection.effective_level {
                Some(effective) if effective == requested => Selected,
                Some(_) => Fallback,
                None => NoUsableLevels,
            };
        } else if selection.issues.is_empty() {
            selection.status = CulledByThreshold;
        } else {
            selection.effective_level = (0..self.levels.len()).find(usable);
            selection.status = LodUnresolved;
        }
        selection
    }
}

#[cfg(all(feature = "anim", feature = "assets"))]
pub(crate) fn lod_skin_issue(scene: &crate::ExtractedScene, draw: &ExtractedMeshDraw, joint_count: Option<u16>) -> Option<LodMemberIssueKind> {
    match (draw.skin, joint_count) {
        (None, None) => None,
        (Some(skin), Some(_)) if skin.status() == SkinPaletteStatus::Disabled => None,
        (Some(skin), Some(joints)) if skin.draw_palette(&scene.skin_matrices, Some(joints)).is_ok_and(|palette| palette.len() == usize::from(joints)) => None,
        _ => Some(LodMemberIssueKind::SkinUnavailable),
    }
}

pub(crate) fn plan_view(
    scene: &crate::ExtractedScene, size: [u32; 2], max_texture_side: u32, resources: LodPlanResources,
    preview: Option<LodScenePreviewOverride>, mesh_issue: impl Fn(&ExtractedMeshDraw) -> Option<LodMemberIssueKind>, mesh_identity: impl Fn(u32) -> LodMeshIdentity,
) -> LodViewPlan {
    let mut camera = scene.camera;
    if !scene.lod_groups.is_empty() && !size.contains(&0) && camera.projection == CameraProjection::Perspective
        && camera.proj.x_axis.x.is_finite() && camera.proj.x_axis.x != 0.0
    {
        // URP uses the target aspect and preserves the authored vertical FOV.
        camera.proj.x_axis.x = (camera.proj.y_axis.y.abs() / (size[0] as f32 / size[1] as f32)).copysign(camera.proj.x_axis.x);
    }
    let projection = camera.projection_for_target(size[0], size[1]);
    let frame_camera = FrameCamera::from_extracted(camera, scene.active_camera, size, max_texture_side, true);
    let mut plan = LodViewPlan { resources, size, camera, view_proj: projection * camera.view, frame_camera,
        selections: Vec::new(), draws: Vec::new(), sources: HashMap::new() };
    let mut selected = HashMap::new();
    let candidates: HashMap<_, _> = if scene.lod_groups.is_empty() { HashMap::new() }
        else { scene.draws.iter().filter(|draw| scene.lod_groups.owns(draw.entity)).map(|draw| (draw.entity, draw)).collect() };
    for group in &scene.lod_groups.groups {
        let mut selection = group.select(size, frame_camera, projection, preview, |entity| {
            let Some(draw) = candidates.get(&entity) else { return Some(LodMemberIssueKind::FilteredByView); };
            mesh_issue(draw)
        });
        if let Some(level) = selection.effective_level {
            let sphere_visible = selection.color_visible.unwrap_or(true);
            for member in &group.levels[level].members {
                let entity = member.state.expect("usable level owns every member");
                // A deformed mesh can extend past the authored reference sphere.
                #[cfg(all(feature = "anim", feature = "assets"))]
                let visible = sphere_visible || candidates[&entity].skin.is_some_and(|skin| skin.status() == SkinPaletteStatus::Skinned);
                #[cfg(not(all(feature = "anim", feature = "assets")))]
                let visible = sphere_visible;
                if !sphere_visible && visible { selection.color_visible = Some(true); }
                selected.insert(entity, (plan.selections.len(), member.stable_id, visible));
            }
        }
        plan.selections.push(selection);
    }
    if plan.is_suspended() { return plan; }

    let mut identities = HashMap::new();
    for &draw in &scene.draws {
        if let Some(&(index, member_stable_id, visible)) = selected.get(&draw.entity) {
            let selection = &plan.selections[index];
            let source = LodDrawSource {
                group_stable_id: selection.group_stable_id, member_stable_id, requested_level: selection.requested_level,
                effective_level: selection.effective_level.expect("selected member has an effective level"), coverage: selection.coverage,
                mesh_identity: *identities.entry(draw.mesh_id).or_insert_with(|| mesh_identity(draw.mesh_id)),
            };
            plan.sources.insert(draw.entity, (source, visible));
        } else if scene.lod_groups.owns(draw.entity) {
            continue;
        }
        plan.draws.push(draw);
        if plan.draws.len() == MAX_DRAWS { break; }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ExtractedScene;
    use me_base::{Vec3, Vec4};
    use me_ecs::{SceneActive, World, bevy_ecs::system::RunSystemOnce};

    fn transform(matrix: Mat4) -> WorldTransform { WorldTransform { matrix: matrix.to_cols_array() } }

    fn extract(queries: LodQueries, hierarchy: SceneHierarchy) -> ExtractedLodGroups { queries.extract(&hierarchy, None) }

    fn camera(projection: CameraProjection, half_height: f32) -> ExtractedCamera {
        let proj = match projection {
            CameraProjection::Perspective => {
                let mut proj = glam::camera::rh::proj::directx::perspective(std::f32::consts::FRAC_PI_2, 1.0, 0.1, 100.0);
                proj.y_axis.y = 1.0;
                proj
            }
            CameraProjection::Orthographic => glam::camera::rh::proj::directx::orthographic(-half_height, half_height, -half_height, half_height, 1.0, 17.0),
        };
        ExtractedCamera { view: Mat4::IDENTITY, proj, position: Vec3::ZERO, projection, ..Default::default() }
    }

    fn fixture(center: [f32; 3], scale: Vec3) -> ExtractedScene {
        let mut world = World::new();
        let group = world.spawn((SceneRecordId(100), transform(Mat4::from_scale_rotation_translation(scale, glam::Quat::IDENTITY, Vec3::from_array(center))))).id();
        let mut component = LodGroup { local_diameter: 2.0, ..Default::default() };
        let draw = ExtractedScene::material_preview(None, 1.0).draws[0];
        let draws = component.levels.iter_mut().zip(1..=3).map(|(level, id)| {
            let renderer = MeshRenderer { mesh_id: id, ..Default::default() };
            let entity = world.spawn((SceneRecordId(u64::from(id)), renderer, WorldTransform::IDENTITY, ParentEntity(group))).id();
            level.members.push(LodMemberRef::Resolved { entity, stable_id: u64::from(id) });
            ExtractedMeshDraw { entity, mesh_id: id, ..draw }
        }).collect();
        world.entity_mut(group).insert(component);
        let lod_groups = world.run_system_once(extract).unwrap();
        ExtractedScene { camera: camera(CameraProjection::Perspective, 1.0), lod_groups, draws, ..Default::default() }
    }

    fn plan(scene: &ExtractedScene, size: [u32; 2], ready: [bool; 3], preview: Option<LodScenePreviewOverride>) -> LodViewPlan {
        plan_view(scene, size, 8192, LodPlanResources { generation: Arc::new(()), mesh_slots: 4 }, preview,
            |draw| (!ready[(draw.mesh_id - 1) as usize]).then_some(LodMemberIssueKind::MeshUnavailable), |id| LodMeshIdentity(u64::from(id) * 10))
    }

    #[test]
    fn scene_mesh_pick_uses_selected_lod_preview_fallback_cull_and_frustum() {
        let pick = |scene: &ExtractedScene, preview| crate::pbr_pipeline::pick_scene_view(None, scene, [256; 2],
            [0.5; 2], preview, |_| true, |_, _| None).map(|h| h.entity);
        let meshes_at_center = |scene: &mut ExtractedScene| for draw in &mut scene.draws {
            draw.mesh_id = 0;
            draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
        };
        let mut scene = fixture([0.0, 0.0, -3.0], Vec3::ONE);
        meshes_at_center(&mut scene);
        let group = scene.lod_groups.groups[0].entity;
        assert_eq!(pick(&scene, None), Some(scene.draws[1].entity));
        let forced = Some(LodScenePreviewOverride::Level { group, level: 0 });
        assert_eq!(pick(&scene, forced), Some(scene.draws[0].entity));
        scene.draws[0].mesh_id = u32::MAX;
        assert_eq!(pick(&scene, forced), Some(scene.draws[1].entity));
        assert_eq!(pick(&scene, Some(LodScenePreviewOverride::Cull { group })), None);
        let mut outside = fixture([30.0, 0.0, -3.0], Vec3::ONE);
        meshes_at_center(&mut outside);
        assert_eq!(pick(&outside, None), None);
    }

    #[test]
    fn perspective_and_orthographic_thresholds_keep_the_finer_level_at_equality() {
        let all = [true; 3];
        let depths = [1.99, 2.0, 2.01, 3.99, 4.0, 4.01, 15.99, 16.0, 16.01];
        for (depth, expected) in depths.into_iter().zip([Some(0), Some(0), Some(1), Some(1), Some(1), Some(2), Some(2), Some(2), None]) {
            let scene = fixture([0.0, 0.0, -depth], Vec3::ONE);
            let perspective = plan(&scene, [400, 400], all, None);
            assert_eq!(perspective.selections()[0].effective_level, expected, "depth {depth}");
            assert_eq!(perspective.draws().len(), usize::from(expected.is_some()));
        }
        let mut scene = fixture([0.0, 0.0, -3.0], Vec3::ONE);
        let game = plan(&scene, [400, 400], all, None);
        for (half_height, expected) in [2.0, 2.01, 4.0, 4.01, 16.0, 16.01].into_iter().zip([Some(0), Some(1), Some(1), Some(2), Some(2), None]) {
            scene.camera = camera(CameraProjection::Orthographic, half_height);
            assert_eq!(plan(&scene, [400, 400], all, None).selections()[0].effective_level, expected, "half-height {half_height}");
        }
        scene.camera = camera(CameraProjection::Orthographic, 8.0);
        assert_eq!(plan(&scene, [400, 400], all, None).selections()[0].coverage, Some(0.125));
        assert_eq!(game.selections()[0].coverage, Some(1.0 / 3.0));
        assert_eq!(game.draws()[0].mesh_id, 2);
    }

    #[test]
    fn world_sphere_accounts_for_shear_mirror_scale_and_near_plane_clamping() {
        let group = LodGroup { local_center: [1.0, 2.0, 3.0], local_diameter: 2.0, ..Default::default() };
        let shear = Mat4::from_cols(Vec4::X, Vec4::new(1.0, 1.0, 0.0, 0.0), Vec4::Z, Vec4::new(5.0, 0.0, 0.0, 1.0));
        let sphere = world_sphere(&group, shear).unwrap();
        assert_eq!(sphere, LodWorldSphere { center: [8.0, 2.0, 3.0], diameter: 2.0 * 3.0_f64.sqrt() });
        let mut mirrored = fixture([0.0, 0.0, -3.0], Vec3::new(-2.0, 1.0, 1.0));
        mirrored.camera = camera(CameraProjection::Orthographic, 4.0);
        let plan_mirrored = plan(&mirrored, [400, 400], [true; 3], None);
        assert_eq!(plan_mirrored.selections()[0].coverage, Some(0.5));
        assert_eq!(plan_mirrored.selections()[0].effective_level, Some(0));

        let near = fixture([0.0, 0.0, -0.09], Vec3::splat(0.02));
        let near = plan(&near, [400, 400], [true; 3], None);
        assert!((near.selections()[0].coverage.unwrap() - 0.2).abs() < 1e-6);
        assert_eq!(near.selections()[0].color_visible, Some(true));
    }

    #[test]
    fn resizing_changes_color_visibility_and_pixel_height_without_reselecting_shadows() {
        let scene = fixture([6.0, 0.0, -4.0], Vec3::ONE);
        for (size, color_visible, pixels) in [([800, 400], true, 100.0), ([400, 400], false, 100.0), ([1600, 800], true, 200.0)] {
            let plan = plan(&scene, size, [true; 3], None);
            let selection = &plan.selections()[0];
            assert_eq!((selection.coverage, selection.pixel_height), (Some(0.25), Some(pixels)));
            assert_eq!(selection.color_visible, Some(color_visible));
            assert_eq!(plan.draws().len(), 1);
            let draw = &plan.draws()[0];
            let (source, visible) = plan.draw_source(draw.entity).unwrap();
            assert_eq!((source.group_stable_id, source.member_stable_id, source.mesh_identity), (Some(100), 2, LodMeshIdentity(20)));
            assert_eq!((source.requested_level, source.effective_level, visible), (Some(1), 1, color_visible));
        }
        let paused = plan(&scene, [0, 400], [true; 3], None);
        assert!(paused.draws().is_empty());
        assert_eq!(paused.selections()[0].status, LodSelectionStatus::ViewportSuspended);
        assert_eq!(paused.selections()[0].coverage, None);

        for (center, visible) in [([3.0, 0.0, -2.0], true), ([3.01, 0.0, -2.0], false), ([0.0, 0.0, 0.0], true), ([0.0, 0.0, 0.01], false), ([0.0, 0.0, -18.0], true), ([0.0, 0.0, -18.01], false)] {
            let mut scene = fixture(center, Vec3::ONE);
            scene.camera = camera(CameraProjection::Orthographic, 2.0);
            assert_eq!(plan(&scene, [400, 400], [true; 3], None).selections()[0].color_visible, Some(visible), "center {center:?}");
        }
    }

    #[test]
    fn plans_apply_residency_fallback_recovery_and_scene_preview_independently() {
        let mut scene = fixture([0.0, 0.0, -3.0], Vec3::ONE);
        let group = scene.lod_groups.groups[0].entity;
        let all = [true; 3];
        let game = plan(&scene, [400, 400], all, None);
        for (ready, level, status) in [
            (all, Some(1), LodSelectionStatus::Selected),
            ([true, false, true], Some(2), LodSelectionStatus::Fallback),
            ([true, false, false], Some(0), LodSelectionStatus::Fallback),
            ([false; 3], None, LodSelectionStatus::NoUsableLevels),
            (all, Some(1), LodSelectionStatus::Selected),
        ] {
            let plan = plan(&scene, [400, 400], ready, None);
            let selection = plan.selection(group).unwrap();
            assert_eq!((selection.requested_level, selection.effective_level, selection.status), (Some(1), level, status));
            assert_eq!(selection.levels[1].is_usable(), ready[1]);
        }
        let forced = plan(&scene, [400, 400], [false, true, true], Some(LodScenePreviewOverride::Level { group, level: 0 }));
        assert_eq!(forced.selections()[0].requested_level, Some(0));
        assert_eq!(forced.selections()[0].effective_level, Some(1));
        assert_eq!(forced.selections()[0].coverage, game.selections()[0].coverage);
        let culled = plan(&scene, [400, 400], all, Some(LodScenePreviewOverride::Cull { group }));
        assert!(culled.draws().is_empty());
        assert_eq!(culled.selections()[0].status, LodSelectionStatus::CulledByPreview);
        assert_eq!(game.draws()[0].mesh_id, 2);

        scene.draws.retain(|draw| draw.mesh_id != 2);
        let filtered = plan(&scene, [400, 400], all, None);
        assert_eq!(filtered.selections()[0].effective_level, Some(2));
        assert_eq!(filtered.selections()[0].levels[1].member_issues[0].kind, LodMemberIssueKind::FilteredByView);
    }

    #[test]
    fn illegal_author_data_and_projection_resolve_to_the_finest_available() {
        use LodSelectionIssue::*;
        for issue in [InvalidThresholds, InvalidWorldSphere, InvalidProjection] {
            let mut scene = fixture([0.0, 0.0, -17.0], Vec3::ONE);
            match issue {
                InvalidThresholds => scene.lod_groups.groups[0].levels[1].threshold = 0.5,
                InvalidWorldSphere => scene.lod_groups.groups[0].sphere = None,
                InvalidProjection => scene.camera.proj = Mat4::ZERO,
            };
            let plan = plan(&scene, [400, 400], [false, true, true], None);
            let selection = &plan.selections()[0];
            assert_eq!(selection.status, LodSelectionStatus::LodUnresolved);
            assert_eq!(selection.issues, [issue]);
            assert_eq!((selection.requested_level, selection.effective_level), (None, Some(1)));
        }
        assert!(world_sphere(&LodGroup::default(), Mat4::ZERO).is_none());
        assert!(world_sphere(&LodGroup { local_diameter: f32::NAN, ..Default::default() }, Mat4::IDENTITY).is_none());
    }

    #[test]
    fn stable_references_respect_strict_ancestry_first_ownership_and_ordinary_draws() {
        use LodMemberIssueKind::*;
        let mut world = World::new();
        let spawn = |world: &mut World, id| world.spawn((SceneRecordId(id), WorldTransform::IDENTITY, MeshRenderer::default())).id();
        let root = spawn(&mut world, 1);
        let nested = spawn(&mut world, 2);
        let child = spawn(&mut world, 3);
        let nested_child = spawn(&mut world, 4);
        let skinned = spawn(&mut world, 5);
        let unrelated = spawn(&mut world, 6);
        let muted = spawn(&mut world, 7);
        let inactive = spawn(&mut world, 8);
        world.entity_mut(nested).insert(ParentEntity(root));
        world.entity_mut(nested_child).insert(ParentEntity(nested));
        world.entity_mut(skinned).insert(ParentEntity(root));
        #[cfg(all(feature = "anim", feature = "assets"))]
        world.entity_mut(skinned).insert(crate::SkinnedMesh3D::default());
        world.entity_mut(muted).insert((ParentEntity(root), MeshRenderer { enabled: false, ..Default::default() }));
        world.entity_mut(inactive).insert((ParentEntity(root), SceneActive(false)));
        world.entity_mut(child).insert(ParentEntity(root));
        let reference = |entity, stable_id| LodMemberRef::Resolved { entity, stable_id };
        let level = |min_screen_height, members| LodLevel { min_screen_height, members };
        world.entity_mut(root).insert(LodGroup { local_center: [0.0, 0.0, -1.0], local_diameter: 2.0, levels: vec![
            level(0.5, vec![reference(child, 3)]),
            level(0.25, vec![reference(child, 3), reference(nested_child, 4), reference(nested, 2), reference(root, 1), reference(skinned, 5),
                reference(unrelated, 6), reference(unrelated, 999), LodMemberRef::Missing(99), reference(muted, 7), reference(inactive, 8)]),
        ] });
        world.entity_mut(nested).insert(LodGroup { local_center: [0.0, 0.0, -1.0], local_diameter: 2.0, levels: vec![level(0.5, vec![reference(nested_child, 4)])] });
        let lod_groups = world.run_system_once(extract).unwrap();
        let draw = ExtractedScene::material_preview(None, 1.0).draws[0];
        let draws = [root, nested, child, nested_child, skinned, unrelated].map(|entity| ExtractedMeshDraw { entity, ..draw }).into();
        let scene = ExtractedScene { camera: camera(CameraProjection::Perspective, 1.0), lod_groups, draws, ..Default::default() };
        let plan = plan(&scene, [400, 400], [true; 3], None);
        assert_eq!(plan.selection(root).unwrap().levels[1].member_issues.iter().map(|issue| issue.kind).collect::<Vec<_>>(),
            [Duplicate, OwnedByNearerGroup, OwnedByNearerGroup, NotStrictDescendant, NotStrictDescendant, Missing, Missing, Disabled, Inactive]);
        assert_eq!(plan.draws().len(), 5);
        assert!(!plan.draws().iter().any(|draw| draw.entity == skinned));
        assert_eq!(plan.draw_source(child).unwrap().0.group_stable_id, Some(1));
        assert_eq!(plan.draw_source(nested_child).unwrap().0.group_stable_id, Some(2));
        for ordinary in [root, nested, unrelated] { assert!(plan.draw_source(ordinary).is_none()); }
    }
}
