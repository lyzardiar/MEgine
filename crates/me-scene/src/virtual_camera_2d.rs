//! Fixed-step virtual camera election and session-local Base view.

use crate::{camera_follow_2d::{display::committed_pose, hierarchy_active, live_pose}, record_keys::scene_record_id};
use bevy_ecs::prelude::*;
use me_base::{Affine3A, camera_follow_2d::SanitizedFollowParams2D};
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, WorldTransform, transform::RuntimeDisplayTransforms};
use me_render::{Camera3D, CameraFollow2D, CameraFollowRuntimeState2D, CameraFollowViewport2D, CameraStack2D, RuntimeEntityBinding,
    ScreenCameraCandidate2D, ScreenCameraTargets2D, VirtualCamera2D, VirtualCameraOutput2D, VirtualCameraRig2D, VirtualCameraView2D, interpolate_virtual_camera_2d};

#[derive(Resource)]
struct BlendSource(VirtualCameraView2D);

#[derive(Resource)]
struct LastVirtualViewport(CameraFollowViewport2D);

pub(crate) fn follow_viewport(world: &mut World, viewport: CameraFollowViewport2D) -> CameraFollowViewport2D {
    if viewport.target_size.contains(&0) {
        world.get_resource::<LastVirtualViewport>().map_or(viewport, |last| last.0)
    } else {
        world.insert_resource(LastVirtualViewport(viewport));
        viewport
    }
}

#[derive(Default, Resource)]
pub struct VirtualCameraDiagnostics2D {
    pub base: Option<Entity>,
    pub paused: Option<&'static str>,
    pub slots: [Option<&'static str>; 2],
    references: Option<[RuntimeEntityBinding; 2]>,
}

pub(crate) fn clear(world: &mut World) {
    world.remove_resource::<VirtualCameraOutput2D>();
    world.remove_resource::<BlendSource>();
    world.remove_resource::<VirtualCameraDiagnostics2D>();
}

pub(crate) fn clear_removed_rig(world: &mut World) {
    let base = world.get_resource::<VirtualCameraDiagnostics2D>().and_then(|diagnostics| diagnostics.base);
    if base.is_some_and(|base| world.get::<VirtualCameraRig2D>(base).is_none()) { clear(world); }
}

pub fn bound_candidate(world: &World, binding: RuntimeEntityBinding) -> Option<(Entity, u64)> {
    let RuntimeEntityBinding::Entity { entity, stable_id } = binding else { return None; };
    (scene_record_id(world, entity) == Some(stable_id)).then_some((entity, stable_id))
}

fn derived_from(world: &World, mut entity: Entity, exclude: impl Fn(Entity) -> bool) -> bool {
    for _ in 0..=128 {
        if exclude(entity) { return true; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        entity = parent.0;
    }
    true
}

pub(crate) fn follow_dependency_invalid(world: &World, camera: Entity, binding: RuntimeEntityBinding) -> bool {
    let Some((target, _)) = bound_candidate(world, binding) else { return false; };
    if derived_from(world, target, |entity| entity == camera) { return true; }
    let Some(base) = main_base(world) else { return false; };
    let Some(rig) = world.get::<VirtualCameraRig2D>(base) else { return false; };
    let related = rig.cameras.map(|binding| bound_candidate(world, binding).map(|(candidate, _)| candidate));
    related.contains(&Some(camera)) && derived_from(world, target, |entity| entity == base || related.contains(&Some(entity)))
}

#[derive(Clone, Copy)]
pub struct VirtualCameraSample2D {
    pub identity: (Entity, u64),
    pub priority: i32,
    pub view: VirtualCameraView2D,
}

pub fn sample_candidate(world: &World, base: Entity, rig: &VirtualCameraRig2D, slot: usize, extent: [u32; 2], runtime: bool) -> Result<VirtualCameraSample2D, &'static str> {
    let binding = rig.cameras[slot];
    if binding == RuntimeEntityBinding::Unassigned { return Err("unassigned"); }
    let (entity, id) = bound_candidate(world, binding).ok_or("missing_reference")?;
    if entity == base { return Err("self_reference"); }
    if slot == 1 && bound_candidate(world, rig.cameras[0]) == Some((entity, id)) { return Err("duplicate_reference"); }
    let camera = world.get::<VirtualCamera2D>(entity).ok_or("missing_virtual_camera")?;
    if !camera.enabled { return Err("candidate_disabled"); }
    if !hierarchy_active(world, entity) { return Err("candidate_inactive"); }
    if !camera.valid_size() { return Err("invalid_half_height"); }
    let pose = live_pose(world, entity, 128).filter(Affine3A::is_finite).ok_or("invalid_transform")?;
    if world.get::<LocalTransform>(entity).is_none() || pose.matrix3.determinant().abs() < 1e-8 { return Err("invalid_transform"); }

    let follow = world.get::<CameraFollow2D>(entity).ok_or("missing_follow")?;
    if !follow.enabled { return Err("follow_disabled"); }
    if follow.target == RuntimeEntityBinding::Unassigned { return Err("target_unassigned"); }
    let (target, _) = bound_candidate(world, follow.target).ok_or("target_missing")?;
    if derived_from(world, target, |node| node == entity || node == base
        || rig.cameras.iter().any(|&binding| bound_candidate(world, binding).is_some_and(|(candidate, _)| candidate == node)))
    { return Err("target_dependency"); }
    if !hierarchy_active(world, target) { return Err("target_inactive"); }
    let target_pose = committed_pose(world, target, 128).filter(|pose| pose.affine.is_finite()).ok_or("target_invalid_transform")?;

    let mut center = if runtime {
        world.get::<CameraFollowRuntimeState2D>(entity).filter(|state| state.prev_target_world_xy.is_some()).ok_or("no_follow_sample")?;
        let position = display_transform(world, entity).ok_or("no_follow_sample")?.translation();
        [f64::from(position.x), f64::from(position.y)]
    } else {
        let params = SanitizedFollowParams2D::new(follow.offset, follow.dead_zone, follow.damping, follow.teleport_distance);
        params.anchor([f64::from(target_pose.affine.translation.x), f64::from(target_pose.affine.translation.y)])
    };
    let authored_camera = camera.follow_camera();
    if let Some(bounds) = follow.active_bounds(&authored_camera)
        && let Some(half) = (CameraFollowViewport2D { target_size: extent, ..Default::default() }).half_extents(&authored_camera, pose, false)
    {
        center = bounds.clamp_center(center, half);
    }
    Ok(VirtualCameraSample2D { identity: (entity, id), priority: camera.priority, view: [center[0], center[1], f64::from(camera.orthographic_size)] })
}

fn display_transform(world: &World, entity: Entity) -> Option<&WorldTransform> {
    world.get_resource::<RuntimeDisplayTransforms>().and_then(|display| display.get(entity)).or_else(|| world.get::<WorldTransform>(entity))
}

pub fn base_view(world: &World, base: Entity, runtime: bool) -> Option<VirtualCameraView2D> {
    let camera = world.get::<Camera3D>(base)?;
    let half = camera.orthographic_size;
    let half = f64::from(if half.is_finite() && half > 0.0 { half } else { 5.0 });
    let position = if runtime { display_transform(world, base)?.translation() } else { live_pose(world, base, 128)?.translation.into() };
    Some([f64::from(position.x), f64::from(position.y), half])
}

pub fn winner(samples: impl IntoIterator<Item = VirtualCameraSample2D>, previous: Option<(Entity, u64)>) -> Option<VirtualCameraSample2D> {
    samples.into_iter().max_by_key(|sample| (sample.priority, Some(sample.identity) == previous, std::cmp::Reverse(sample.identity.1)))
}

pub fn main_base(world: &World) -> Option<Entity> {
    let mut query = world.try_query::<(Entity, &Camera3D, &CameraStack2D)>()?;
    let targets = world.get_resource::<ScreenCameraTargets2D>();
    query.iter(world).filter_map(|(entity, camera, stack)| {
        if world.get::<VirtualCamera2D>(entity).is_some_and(|camera| camera.enabled)
            || world.get::<me_render::CameraTargetTexture>(entity).is_some() { return None; }
        let candidate = ScreenCameraCandidate2D {
            entity, camera: Some(camera), stack: Some(stack), stable_id: scene_record_id(world, entity),
            hierarchy_order: world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0),
            hierarchy_active: hierarchy_active(world, entity), transform: display_transform(world, entity),
            target: targets.map_or(Default::default(), |targets| targets.target(entity)), follow: world.get::<CameraFollow2D>(entity), held_polygon_center: None,
        };
        candidate.admits_base().then_some((candidate.hierarchy_order, entity.to_bits(), entity))
    }).min().map(|(_, _, entity)| entity)
}

pub(crate) fn publish(world: &mut World, steps: u32) {
    if !world.query::<&VirtualCameraRig2D>().iter(world).any(|_| true) { clear(world); return; }
    let Some(base) = main_base(world) else { clear(world); return; };
    let Some(rig) = world.get::<VirtualCameraRig2D>(base).copied() else { clear(world); return; };
    let pixel_perfect = world.get::<Camera3D>(base).is_some_and(|camera| camera.pixel_perfect_2d.is_some());
    let viewport = *world.resource::<CameraFollowViewport2D>();
    let extent = follow_viewport(world, viewport).target_size;
    let samples = [0, 1].map(|slot| sample_candidate(world, base, &rig, slot, extent, true));
    let paused = if !rig.enabled { Some("rig_disabled") } else if pixel_perfect { Some("base_pixel_perfect") } else { None };
    let slots = samples.map(Result::err);
    let previous_diagnostics = world.get_resource::<VirtualCameraDiagnostics2D>().filter(|prior| prior.base == Some(base));
    for (slot, reason) in slots.into_iter().enumerate() {
        let reference = rig.cameras[slot];
        if let Some(reason) = reason.filter(|reason| *reason != "unassigned")
            && !previous_diagnostics.is_some_and(|prior| prior.references.is_some_and(|refs| (0..2).any(|index| refs[index] == reference && prior.slots[index] == Some(reason))))
            && !(0..slot).any(|index| rig.cameras[index] == reference && slots[index] == Some(reason))
        { tracing::warn!(?base, slot, ?reference, reason, "2D virtual camera unavailable"); }
    }
    world.insert_resource(VirtualCameraDiagnostics2D { base: Some(base), paused, slots, references: Some(rig.cameras) });
    if paused.is_some() { world.remove_resource::<VirtualCameraOutput2D>(); world.remove_resource::<BlendSource>(); return; }

    let Some(fallback) = base_view(world, base, true) else { clear(world); return; };
    let prior = world.get_resource::<VirtualCameraOutput2D>().copied().filter(|prior| prior.base == base);
    let chosen = winner(samples.into_iter().filter_map(Result::ok), prior.and_then(|output| output.winner));
    let destination = chosen.map(|sample| sample.identity);
    let endpoint = chosen.map_or(fallback, |sample| sample.view);
    let mut output = VirtualCameraOutput2D { base, winner: destination, elapsed_ticks: 0, duration_ticks: 0, view: endpoint, overrides_base: destination.is_some(), hard_cut: false };
    if let Some(prior) = prior {
        let changed = prior.winner != destination;
        output.hard_cut = changed && rig.blend_ticks == 0;
        let advancing = !changed && prior.elapsed_ticks < prior.duration_ticks;
        if changed && rig.blend_ticks > 0 {
            output.duration_ticks = rig.blend_ticks;
            output.view = prior.view;
            world.insert_resource(BlendSource(prior.view));
        } else if advancing {
            output.duration_ticks = prior.duration_ticks;
            output.elapsed_ticks = (u32::from(prior.elapsed_ticks).saturating_add(steps).min(u32::from(prior.duration_ticks))) as u16;
            output.view = interpolate_virtual_camera_2d(world.resource::<BlendSource>().0, endpoint, output.elapsed_ticks, output.duration_ticks);
        }
        output.overrides_base |= output.elapsed_ticks < output.duration_ticks;
    }
    world.insert_resource(output);
}

pub fn evidence_digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

type AuthorConfig = (Option<VirtualCamera2D>, Option<VirtualCameraRig2D>);

pub fn can_add_camera(world: &World, entity: Entity) -> bool {
    crate::format::authored_scene_entity(world, entity) && world.get::<Camera3D>(entity).is_none()
        && world.get::<crate::RectTransform>(entity).is_none() && world.get::<VirtualCameraRig2D>(entity).is_none()
}

pub fn can_add_rig(world: &World, entity: Entity) -> bool {
    crate::format::authored_scene_entity(world, entity) && world.get::<CameraStack2D>(entity).is_some()
        && world.get::<crate::RectTransform>(entity).is_none()
        && world.get::<me_render::CameraTargetTexture>(entity).is_none()
        && world.get::<Camera3D>(entity).is_some_and(|camera| camera.projection == me_render::CameraProjection::Orthographic)
}

impl crate::TransactionBatch {
    pub fn set_virtual_camera_2d(entity: Entity, camera: Option<VirtualCamera2D>, rig: Option<VirtualCameraRig2D>) -> Self {
        Self { label: "Edit Virtual Camera 2D".into(), ops: vec![crate::SceneOp::SetVirtualCamera2D { entity_bits: entity.to_bits(), camera, rig }] }
    }
}

pub(crate) fn validate_author(world: &World, bits: u64, camera: Option<VirtualCamera2D>, rig: Option<VirtualCameraRig2D>) -> Result<(Entity, AuthorConfig), crate::TxError> {
    let entity = Entity::try_from_bits(bits).filter(|&entity| world.get_entity(entity).is_ok()).ok_or(crate::TxError::UnknownEntity(bits))?;
    let before = (world.get::<VirtualCamera2D>(entity).copied(), world.get::<VirtualCameraRig2D>(entity).copied());
    let invalid = crate::TxError::InvalidVirtualCamera;
    if before.0.is_none() && camera.is_some() && !can_add_camera(world, entity) {
        return Err(invalid("Add a Virtual Camera to a separate scene object without a Camera, Rig or Rect Transform"));
    }
    if let Some(camera) = camera && !camera.valid_size()
        && before.0.is_none_or(|old| old.orthographic_size.to_bits() != camera.orthographic_size.to_bits() || !old.enabled && camera.enabled) {
        return Err(invalid("Orthographic Size must be within 0.01 to 10000"));
    }
    if let Some(rig) = rig {
        if before.1.is_none() && (camera.is_some() || !can_add_rig(world, entity)) {
            return Err(invalid("Rig requires an orthographic screen Base"));
        }
        for (slot, binding) in rig.cameras.into_iter().enumerate() {
            if before.1.is_some_and(|prior| prior.cameras[slot] == binding) { continue; }
            if binding != RuntimeEntityBinding::Unassigned && !bound_candidate(world, binding).is_some_and(|(candidate, _)| {
                candidate != entity && world.get::<VirtualCamera2D>(candidate).is_some()
            }) { return Err(invalid("Choose a virtual camera in this scene")); }
        }
    }
    Ok((entity, before))
}

pub(crate) fn restore_author(world: &mut World, entity: Entity, camera: Option<VirtualCamera2D>, rig: Option<VirtualCameraRig2D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(camera) = camera { owner.insert(camera); } else { owner.remove::<VirtualCamera2D>(); }
        if let Some(rig) = rig { owner.insert(rig); } else { owner.remove::<VirtualCameraRig2D>(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Vec3;
    use me_ecs::SceneRecordId;

    #[test]
    fn virtual_camera_authoring_rejects_a_new_mixed_camera_and_keeps_dormant_bindings() {
        use crate::{TransactionBatch, TransactionLog, TxError};
        let mut world = World::new();
        let real = Camera3D { projection: me_render::CameraProjection::Orthographic, ..Default::default() };
        let base = world.spawn((SceneRecordId(10), LocalTransform::IDENTITY, real, CameraStack2D::default())).id();
        let camera = VirtualCamera2D { priority: 17, ..Default::default() };
        let follow = CameraFollow2D::default();
        let candidate = world.spawn((SceneRecordId(20), LocalTransform::IDENTITY, camera, follow)).id();
        let binding = RuntimeEntityBinding::Entity { entity: candidate, stable_id: 20 };
        let rig = VirtualCameraRig2D { cameras: [binding, RuntimeEntityBinding::Unassigned], blend_ticks: 9, ..Default::default() };
        let mut log = TransactionLog::default();
        let mixed = TransactionBatch::set_virtual_camera_2d(base, Some(camera), None);

        assert!(matches!(log.apply(&mut world, mixed), Err(TxError::InvalidVirtualCamera(_))));
        assert_eq!(log.undo_len(), 0);
        log.apply(&mut world, TransactionBatch::set_virtual_camera_2d(base, None, Some(rig))).unwrap();
        log.apply(&mut world, TransactionBatch::set_virtual_camera_2d(candidate, None, None)).unwrap();
        assert_eq!(world.get::<VirtualCameraRig2D>(base), Some(&rig));
        assert!(world.get::<CameraFollow2D>(candidate).is_some());
        assert!(matches!(sample_candidate(&world, base, &rig, 0, [320, 180], false), Err("missing_virtual_camera")));
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<VirtualCamera2D>(candidate), Some(&camera));
        log.redo(&mut world).unwrap();
        assert!(world.get::<VirtualCamera2D>(candidate).is_none());
        let scene = crate::capture_scene_document(&mut world, "Virtual cameras");
        let mut reopened = World::new();
        let ids = crate::format::try_restore_scene_snapshot(&mut reopened, &scene).unwrap();
        let restored_rig = reopened.get::<VirtualCameraRig2D>(ids[&10]).unwrap();
        assert_eq!(bound_candidate(&reopened, restored_rig.cameras[0]), Some((ids[&20], 20)));
        assert!(reopened.get::<CameraFollow2D>(ids[&20]).is_some());
        assert!(reopened.get::<VirtualCamera2D>(ids[&20]).is_none());
    }

    #[test]
    fn virtual_camera_removal_is_local_to_the_prefab_instance() {
        use crate::{PrefabInstanceNode, PrefabSourceRef, TransactionBatch, TransactionLog, capture_prefab_subtree, instantiate_linked_prefab};
        let mut world = World::new();
        let camera = VirtualCamera2D { priority: 5, ..Default::default() };
        let source_entity = world.spawn((SceneRecordId(10), LocalTransform::IDENTITY, camera)).id();
        let source = PrefabSourceRef { guid: None, path: "assets/virtual-camera.prefab.ron".into() };
        let exported = capture_prefab_subtree(&mut world, source_entity).unwrap();
        let first = instantiate_linked_prefab(&mut world, &exported.prefab, source.clone(), Vec3::X).unwrap()[0];
        let second = instantiate_linked_prefab(&mut world, &exported.prefab, source, Vec3::Y).unwrap()[0];
        let mut log = TransactionLog::default();
        log.apply(&mut world, TransactionBatch::set_virtual_camera_2d(first, None, None)).unwrap();
        assert!(world.get::<VirtualCamera2D>(first).is_none());
        assert!(world.get::<PrefabInstanceNode>(first).unwrap().overridden_fields.contains("virtual_camera_2d"));
        assert_eq!(world.get::<VirtualCamera2D>(second), Some(&camera));
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<VirtualCamera2D>(first), Some(&camera));
        assert!(!world.get::<PrefabInstanceNode>(first).unwrap().overridden_fields.contains("virtual_camera_2d"));
        log.redo(&mut world).unwrap();
        assert!(world.get::<VirtualCamera2D>(first).is_none());
    }

    #[test]
    fn virtual_camera_despawn_undo_restores_authored_components() {
        use crate::{SceneOp, TransactionBatch, TransactionLog};
        let mut world = World::new();
        let camera = VirtualCamera2D { priority: 11, orthographic_size: 8.0, ..Default::default() };
        let candidate = world.spawn((SceneRecordId(20), LocalTransform::IDENTITY, camera)).id();
        let binding = RuntimeEntityBinding::Entity { entity: candidate, stable_id: 20 };
        let rig = VirtualCameraRig2D { cameras: [binding, RuntimeEntityBinding::Unassigned], blend_ticks: 6, ..Default::default() };
        let base = world.spawn((SceneRecordId(1), LocalTransform::IDENTITY, rig)).id();
        let mut history = TransactionLog::default();
        let delete = |entity: Entity| TransactionBatch { label: "Delete camera".into(), ops: vec![SceneOp::Despawn { entity_bits: entity.to_bits() }] };

        history.apply(&mut world, delete(candidate)).unwrap();
        assert!(bound_candidate(&world, binding).is_none());
        history.undo(&mut world).unwrap();
        let restored_binding = world.get::<VirtualCameraRig2D>(base).unwrap().cameras[0];
        let (restored, id) = bound_candidate(&world, restored_binding).unwrap();
        assert_ne!(restored, candidate);
        assert_eq!(id, 20);
        assert_eq!(world.get::<VirtualCamera2D>(restored), Some(&camera));

        history.apply(&mut world, delete(base)).unwrap();
        history.undo(&mut world).unwrap();
        let (_, restored_rig) = world.query::<(&SceneRecordId, &VirtualCameraRig2D)>().iter(&world).find(|(id, _)| id.0 == 1).unwrap();
        assert_eq!(*restored_rig, VirtualCameraRig2D { cameras: [restored_binding, RuntimeEntityBinding::Unassigned], ..rig });
    }

    #[test]
    fn virtual_camera_election_keeps_ties_and_interrupts_from_the_published_view() {
        let mut world = World::new();
        world.init_resource::<CameraFollowViewport2D>();
        let mut spawn = |id, x, y, half, priority| {
            let local = LocalTransform::from_translation(Vec3::new(x, y, 0.0));
            let target = world.spawn((SceneRecordId(id + 1), local)).id();
            let follow = CameraFollow2D { target: RuntimeEntityBinding::Entity { entity: target, stable_id: id + 1 }, ..Default::default() };
            let camera = VirtualCamera2D { priority, orthographic_size: half, ..Default::default() };
            let tracked = CameraFollowRuntimeState2D { prev_target_world_xy: Some([f64::from(x), f64::from(y)]), ..Default::default() };
            let entity = world.spawn((SceneRecordId(id), camera, follow, tracked, local, WorldTransform::from_affine(local.to_affine()))).id();
            (entity, RuntimeEntityBinding::Entity { entity, stable_id: id }, target)
        };
        let (a, slot_a, target_a) = spawn(10, 0.0, 0.0, 4.0, 10);
        let (b, slot_b, target_b) = spawn(20, 12.0, 6.0, 8.0, 0);
        let fallback = LocalTransform::from_translation(Vec3::new(-8.0, 0.0, 10.0));
        let camera = Camera3D { projection: me_render::CameraProjection::Orthographic, orthographic_size: 2.0, ..Default::default() };
        let rig = VirtualCameraRig2D { cameras: [slot_a, slot_b], blend_ticks: 4, ..Default::default() };
        let base = world.spawn((SceneRecordId(1), camera, CameraStack2D::default(), rig, fallback, WorldTransform::from_affine(fallback.to_affine()))).id();
        let sample = |world: &mut World, steps| {
            publish(world, steps);
            let output = world.resource::<VirtualCameraOutput2D>();
            (output.winner.map(|(_, id)| id), output.elapsed_ticks, output.duration_ticks, output.view)
        };
        assert_eq!(sample(&mut world, 0), (Some(10), 0, 0, [0.0, 0.0, 4.0]));
        world.get_mut::<VirtualCamera2D>(b).unwrap().priority = 11;
        assert_eq!(sample(&mut world, 1), (Some(20), 0, 4, [0.0, 0.0, 4.0]));
        assert_eq!(sample(&mut world, 1), (Some(20), 1, 4, [3.0, 1.5, 5.0]));
        world.get_mut::<VirtualCamera2D>(a).unwrap().priority = 11;
        world.get_mut::<VirtualCameraRig2D>(base).unwrap().cameras.swap(0, 1);
        assert_eq!(sample(&mut world, 1), (Some(20), 2, 4, [6.0, 3.0, 6.0]));
        world.get_mut::<VirtualCamera2D>(a).unwrap().priority = 12;
        assert_eq!(sample(&mut world, 1), (Some(10), 0, 4, [6.0, 3.0, 6.0]));
        assert_eq!(sample(&mut world, 1), (Some(10), 1, 4, [4.5, 2.25, 5.5]));
        world.despawn(target_a);
        assert_eq!(sample(&mut world, 1), (Some(20), 0, 4, [4.5, 2.25, 5.5]));
        world.despawn(target_b);
        assert_eq!(sample(&mut world, 1), (None, 0, 4, [4.5, 2.25, 5.5]));
        assert_eq!(sample(&mut world, 4), (None, 4, 4, [-8.0, 0.0, 2.0]));
        assert!(!world.resource::<VirtualCameraOutput2D>().overrides_base);
        clear(&mut world);
        assert!(world.get_resource::<VirtualCameraOutput2D>().is_none());
    }
}
