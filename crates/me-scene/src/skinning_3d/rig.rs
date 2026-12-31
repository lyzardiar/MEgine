use super::rig_compile::{RigBindings, compile_rig};
pub(crate) use super::rig_compile::validate_rig_bindings_for_skin_3d;
use super::*;
use crate::rig_3d::{RigEditError3D, RigJointRef3D, SerializedRig3D};
use me_anim::{AuthoredRigPlayback3D, BoneConstraint3D, FootGroundingHits3D, RootMotionDelta};
use me_ecs::LocalTransform;
use std::sync::Weak;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RigJointChoice3D {
    pub reference: RigJointRef3D,
    pub label: String,
    pub parent: Option<RigJointRef3D>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RigClipChoice3D {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RigChoices3D {
    pub joints: Vec<RigJointChoice3D>,
    pub clips: Vec<RigClipChoice3D>,
}

/// A temporary aim target addressed by joint path in an imported skinned model.
#[derive(Clone, Debug, PartialEq)]
pub struct RigAim3D {
    pub joint: RigJointRef3D,
    pub local_axis: Vec3,
    /// Point in the skinned model's space.
    pub target: Vec3,
    pub weight: f32,
}

impl RigAim3D {
    fn bind(&self, bindings: &RigBindings<'_>) -> Result<AimConstraint3D, RigEditError3D> {
        if !self.target.is_finite() || !(0.0..=1.0).contains(&self.weight) { return Err(RigEditError3D::InvalidValue("aim target or weight")); }
        let local_axis = self.local_axis.try_normalize().ok_or(RigEditError3D::InvalidValue("aim axis"))?;
        let joint = bindings.joint(&self.joint).map_err(RigEditError3D::InvalidBinding)?;
        Ok(AimConstraint3D { joint, local_axis, target: self.target, weight: self.weight })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RigBindingDiagnostic3D {
    pub field: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct RigPreview3D {
    pub matrices: SkinMatrices,
    pub chain_points: Option<[Vec3; 3]>,
    pub root_motion: RootMotionDelta,
    pub owner_local: Option<LocalTransform>,
    pub diagnostics: Vec<RigBindingDiagnostic3D>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RigPreviewError3D {
    #[error("the Skinned Mesh skeleton and animations are unavailable")]
    SkinUnavailable,
    #[error("preview time must be finite")]
    InvalidTime,
    #[error("Rig preview exceeds 8192 fixed steps. Reduce Preview Time.")]
    StepLimit,
}

fn assembled_model<'a>(assets: &'a Assets, assembly: &Assembly, binding: &SkinnedMesh3D) -> Option<&'a Arc<CookedGltfModel>> {
    let current = &assembly.binding;
    if assembly.static_model || (current.model_guid, &current.model_path, current.skin_index) != (binding.model_guid, &binding.model_path, binding.skin_index) { return None; }
    assets.models.get(assembly.key.as_ref()?)?.cooked.as_ref().ok()
}

fn assembled_skin<'a>(assets: &'a Assets, assembly: &Assembly, binding: &SkinnedMesh3D) -> Option<&'a CookedSkin> {
    assembled_model(assets, assembly, binding)?.skin.as_ref()?.as_ref().ok()
}

pub(super) fn rig_source<'a>(world: &'a World, entity: Entity, binding: &SkinnedMesh3D) -> Option<(&'a Skeleton, &'a CookedSkin)> {
    let skin = assembled_skin(world.get_resource::<Assets>()?, world.get::<Assembly>(entity)?, binding)?;
    Some((world.get::<Skeleton>(entity)?, skin))
}

/// Set or clear the model instance's aim constraint and resample at its current playhead.
pub fn set_runtime_aim_3d(world: &mut World, entity: Entity, aim: Option<&RigAim3D>) -> Result<(), RigEditError3D> {
    let row = world.get_entity(entity).map_err(|_| RigEditError3D::MissingEntity)?;
    if let Some(aim) = aim {
        let binding = row.get::<SkinnedMesh3D>().ok_or(RigEditError3D::MissingSkinnedMesh)?;
        let (skeleton, skin) = rig_source(world, entity, binding).filter(|_| !row.contains::<SkinBindPose3D>())
            .ok_or_else(|| RigEditError3D::InvalidBinding("Aim requires an assembled Skinned Mesh 3D".into()))?;
        let aim = aim.bind(&RigBindings::new(skeleton, skin))?;
        if row.get::<AimConstraint3D>() == Some(&aim) { return Ok(()); }
        world.entity_mut(entity).insert(aim);
    } else if row.contains::<AimConstraint3D>() {
        world.entity_mut(entity).remove::<AimConstraint3D>();
    } else { return Ok(()); }
    resample_modifiers(world, entity);
    Ok(())
}

pub fn rig_choices_3d(world: &World, entity: Entity) -> Option<RigChoices3D> {
    let (skeleton, skin) = rig_source(world, entity, world.get::<SkinnedMesh3D>(entity)?)?;
    let bindings = RigBindings::new(skeleton, skin);
    let joints = bindings.paths.iter().enumerate().filter_map(|(index, path)| {
        let reference = path.as_ref()?;
        bindings.joint(reference).ok()?;
        let parent = skeleton.joints[index].parent.and_then(|parent| bindings.paths[parent].as_ref())
            .filter(|parent| bindings.joint(parent).is_ok()).cloned();
        Some(RigJointChoice3D { reference: reference.clone(), label: reference.path.join("/"), parent })
    }).collect();
    let clips = skin.clips.iter().filter_map(|clip| {
        let key = preview_clip_key(clip);
        bindings.clip(&key).ok()?;
        Some(RigClipChoice3D { key, label: clip.name.clone() })
    }).collect();
    Some(RigChoices3D { joints, clips })
}

pub fn validate_rig_bindings_3d(world: &World, entity: Entity, before: Option<&SerializedRig3D>, next: &SerializedRig3D) -> Result<(), RigEditError3D> {
    let Some(binding) = world.get::<SkinnedMesh3D>(entity) else { return Ok(()); };
    validate_rig_bindings_for_skin_3d(world, entity, binding, before, next)
}

#[derive(Component)]
pub(super) struct RigSnapshot {
    pub(super) authored: SerializedRig3D,
    pub(super) layer_indices: Vec<usize>,
    pub(super) constraint_indices: Vec<usize>,
}

pub(crate) fn set_animator_controller_layer_weight(world: &mut World, entity: Entity, layer_index: u32, weight: f64) {
    if !weight.is_finite() { return; }
    if let Some(mut animator) = world.get_mut::<AnimatorStateMachine>(entity) {
        let _ = animator.set_animator_layer_weight(layer_index as usize, weight as f32);
    }
}

pub(crate) fn set_runtime_layer_weight(world: &mut World, entity: Entity, layer_index: u32, weight: f64) {
    if !weight.is_finite() { return; }
    let Ok(row) = world.get_entity(entity) else { return; };
    let Some(snapshot) = row.get::<RigSnapshot>() else { return; };
    let Some(binding) = row.get::<SkinnedMesh3D>() else { return; };
    let Some(assembly) = row.get::<Assembly>() else { return; };
    if row.get::<SerializedRig3D>() != Some(&snapshot.authored) || !same_binding(&assembly.binding, binding) { return; }
    let Ok(compiled_index) = snapshot.layer_indices.binary_search(&(layer_index as usize)) else { return; };
    if let Some(mut rig) = world.get_mut::<AuthoredRigPlayback3D>(entity)
        && let Some(layer) = rig.layers.layers.get_mut(compiled_index) {
        layer.weight = weight.clamp(0.0, 1.0) as f32;
    }
}

/// Set the runtime weight (clamped to `0..=1`) of an entity's 3D foot grounding IK solver and resample.
pub fn set_runtime_foot_ik_weight_3d(world: &mut World, entity: Entity, weight: f32) {
    if !weight.is_finite() { return; }
    let clamped = weight.clamp(0.0, 1.0);
    let changed = if let Some(mut rig) = world.get_mut::<AuthoredRigPlayback3D>(entity)
        && let Some(foot_ik) = rig.foot_grounding.as_mut()
    {
        foot_ik.weight = clamped;
        true
    } else {
        false
    };
    if changed { resample_modifiers(world, entity); }
}

/// Set the runtime weight (clamped to `0..=1`) of an entity's authored rig constraint by index and resample.
pub fn set_runtime_rig_constraint_weight_3d(world: &mut World, entity: Entity, index: usize, weight: f32) {
    if !weight.is_finite() { return; }
    let clamped = weight.clamp(0.0, 1.0);
    let target_idx = match world.get::<RigSnapshot>(entity) {
        Some(snapshot) => match snapshot.constraint_indices.binary_search(&index) {
            Ok(compiled) => compiled,
            Err(_) => return,
        },
        None => index,
    };
    let changed = if let Some(mut rig) = world.get_mut::<AuthoredRigPlayback3D>(entity)
        && let Some(constraint) = rig.constraints.get_mut(target_idx)
    {
        match constraint {
            BoneConstraint3D::TwoBoneIk(c) => c.weight = clamped,
            BoneConstraint3D::Aim(c) => c.weight = clamped,
            BoneConstraint3D::Parent(c) => c.weight = clamped,
            BoneConstraint3D::Rotation(c) => c.weight = clamped,
            BoneConstraint3D::Position(c) => c.weight = clamped,
        }
        true
    } else {
        false
    };
    if changed { resample_modifiers(world, entity); }
}

/// A single selected instance. Hold no reference to the old asset after reimport.
#[derive(Default)]
pub struct RigPreviewCache3D {
    model: Weak<CookedGltfModel>,
    looping: bool,
    clips: HashMap<String, AnimationClip>,
    layers: HashMap<String, Arc<AnimationClip>>,
    last: Option<PreviewFrame>,
}

struct PreviewFrame {
    entity: Entity,
    binding: SkinnedMesh3D,
    controller: Option<AnimatorController>,
    local: Option<LocalTransform>,
    authored: SerializedRig3D,
    aim: Option<RigAim3D>,
    time: f32,
    fixed_dt: f64,
    result: Arc<RigPreview3D>,
}

impl RigPreviewCache3D {
    pub fn sample(&mut self, world: &World, entity: Entity, authored: &SerializedRig3D, time_seconds: f32) -> Result<Arc<RigPreview3D>, RigPreviewError3D> {
        self.sample_with_aim(world, entity, authored, None, time_seconds)
    }

    pub fn sample_with_aim(&mut self, world: &World, entity: Entity, authored: &SerializedRig3D, aim: Option<&RigAim3D>, time_seconds: f32) -> Result<Arc<RigPreview3D>, RigPreviewError3D> {
        use RigPreviewError3D::SkinUnavailable;
        if !time_seconds.is_finite() { return Err(RigPreviewError3D::InvalidTime); }
        let binding = world.get::<SkinnedMesh3D>(entity).ok_or(SkinUnavailable)?;
        let model = assembled_model(world.get_resource::<Assets>().ok_or(SkinUnavailable)?, world.get::<Assembly>(entity).ok_or(SkinUnavailable)?, binding).ok_or(SkinUnavailable)?;
        let skeleton = world.get::<Skeleton>(entity).ok_or(SkinUnavailable)?;
        let skin = model.skin.as_ref().and_then(|value| value.as_ref().ok()).ok_or(SkinUnavailable)?;
        let controller = world.get::<AnimatorController>(entity);
        let local = world.get::<LocalTransform>(entity).copied();
        let fixed_dt = world.get_resource::<me_app::Time>().map_or(1.0 / 60.0, me_app::Time::fixed_step_seconds);
        if self.model.as_ptr() != Arc::as_ptr(model) || self.looping != binding.looping {
            self.model = Arc::downgrade(model);
            self.looping = binding.looping;
            self.last = None;
            self.layers.clear();
            self.clips = skin.clips.iter().map(|clip| (clip.name.clone(), convert_clip(clip, clip.name.clone(), binding.looping))).collect();
        } else if let Some(last) = &self.last
            && last.entity == entity && last.time == time_seconds && last.fixed_dt == fixed_dt && last.local == local
            && same_binding(&last.binding, binding) && last.controller.as_ref() == controller && &last.authored == authored && last.aim.as_ref() == aim {
            return Ok(last.result.clone());
        }

        // Start from the same state as assembly, without advancing the ECS controller or duplicating tracks.
        let mut graph = controller.cloned();
        let missing = graph.is_none() && !binding.clip_name.is_empty() && !self.clips.contains_key(&binding.clip_name);
        let mut animator = AnimatorStateMachine::new(&binding.clip_name);
        animator.clips = std::mem::take(&mut self.clips);
        configure_animator(&mut animator, binding, missing, graph.as_mut());
        let compiled_rig = compile_rig(skeleton, skin, authored, binding.looping, None, &mut self.layers);
        let (mut rig, mut diagnostics) = (compiled_rig.rig, compiled_rig.diagnostics);
        let compiled_aim = aim.and_then(|aim| match aim.bind(&RigBindings::new(skeleton, skin)) {
            Ok(aim) => Some(aim),
            Err(error) => { diagnostics.push(RigBindingDiagnostic3D { field: "aim_3d".into(), message: error.to_string() }); None }
        });
        let mut owner_local = local.filter(|_| !missing && rig.root_motion.is_some_and(|motion| motion.apply_to_transform));
        let mut matrices = SkinMatrices::default();
        let delta = if missing {
            animator.sample_skin(skeleton, &mut matrices);
            matrices.palette.fill(SkinMatrixGpu::IDENTITY);
            Some(RootMotionDelta::default())
        } else {
            animator.sample_rig_preview_with_aim(skeleton, &mut matrices, &mut rig, time_seconds, graph.as_mut(), fixed_dt, owner_local.as_mut(), compiled_aim.as_ref())
        };
        self.clips = animator.clips;
        let root_motion = delta.ok_or(RigPreviewError3D::StepLimit)?;
        let chain_points = rig.two_bone_ik.filter(|_| !missing).map(|ik| [ik.root, ik.mid, ik.tip].map(|index| matrices.model_space[index].transform_point3(Vec3::ZERO)));
        let result = Arc::new(RigPreview3D { matrices, chain_points, root_motion, owner_local, diagnostics });
        self.last = Some(PreviewFrame {
            entity, binding: binding.clone(), controller: controller.cloned(), local, authored: authored.clone(), aim: aim.cloned(), time: time_seconds, fixed_dt, result: result.clone(),
        });
        Ok(result)
    }
}

pub fn preview_rig_3d(world: &World, entity: Entity, authored: &SerializedRig3D, time_seconds: f32) -> Result<RigPreview3D, RigPreviewError3D> {
    let preview = RigPreviewCache3D::default().sample(world, entity, authored, time_seconds)?;
    Ok(Arc::unwrap_or_clone(preview))
}

impl Assets {
    pub(super) fn sync_authored_rig(&self, world: &mut World, entity: Entity) -> bool {
        let row = world.entity(entity);
        let previous = row.get::<RigSnapshot>().zip(row.get::<AuthoredRigPlayback3D>());
        let authored = row.get::<SerializedRig3D>();
        if previous.is_some_and(|(snapshot, _)| authored == Some(&snapshot.authored)) || authored.is_none() && !row.contains::<RigSnapshot>() { return false; }
        let assembly = row.get::<Assembly>().unwrap();
        let compiled = authored.zip(row.get::<Skeleton>()).and_then(|(authored, skeleton)| {
            let binding = row.get::<SkinnedMesh3D>()?;
            let skin = assembled_skin(self, assembly, binding)?;
            let compiled_rig = compile_rig(skeleton, skin, authored, binding.looping, previous, &mut HashMap::new());
            Some((RigSnapshot { authored: authored.clone(), layer_indices: compiled_rig.layer_indices, constraint_indices: compiled_rig.constraint_indices }, compiled_rig.rig, compiled_rig.diagnostics))
        });
        let stable_id = crate::record_keys::record_id(world, entity);
        let mut row = world.entity_mut(entity);
        if let Some((snapshot, rig, diagnostics)) = compiled {
            update_binding_issues(&mut row, stable_id, diagnostics);
            row.insert((snapshot, rig));
        } else if row.contains::<RigSnapshot>() {
            clear_authored_rig(&mut row);
            update_binding_issues(&mut row, stable_id, Vec::new());
        } else { return false; }
        resample_modifiers(world, entity);
        true
    }
}

fn update_binding_issues(row: &mut EntityWorldMut<'_>, stable_id: u64, diagnostics: Vec<RigBindingDiagnostic3D>) {
    let mut assembly = row.get_mut::<Assembly>().unwrap();
    assembly.issues.retain(|issue| !issue.code.starts_with("RigBinding:"));
    for diagnostic in diagnostics {
        assembly.issue(stable_id, format!("RigBinding:{}", diagnostic.field), diagnostic.message, false);
    }
}

pub(super) fn clear_authored_rig(row: &mut EntityWorldMut<'_>) {
    if row.contains::<RigSnapshot>() { row.remove::<(RigSnapshot, AuthoredRigPlayback3D)>(); }
    if row.contains::<FootGroundingHits3D>() { row.remove::<FootGroundingHits3D>(); }
}

pub(super) fn clear_detached_skins(world: &mut World) -> bool {
    let detached: Vec<_> = world.query_filtered::<Entity, (Without<SkinnedMesh3D>, Or<(With<RigSnapshot>, (With<Assembly>, With<AimConstraint3D>))>)>().iter(world).collect();
    for &entity in &detached {
        let mut row = world.entity_mut(entity);
        clear_authored_rig(&mut row);
        row.remove::<(Assembly, Skeleton, SkinMatrices, AnimatorStateMachine, SkinPlayback3D, SkinBindPose3D, AimConstraint3D, FootGroundingHits3D)>();
    }
    !detached.is_empty()
}

pub(super) fn resample_modifiers(world: &mut World, entity: Entity) {
    if world.get::<SkinBindPose3D>(entity).is_some() { return; }
    let Ok((skeleton, mut matrices, mut animator, controller, mut rig, mut layers, root, ik, aim, mut foot_hits)) = world.query::<(
        &Skeleton, &mut SkinMatrices, &mut AnimatorStateMachine, Option<&AnimatorController>, Option<&mut AuthoredRigPlayback3D>, Option<&mut AnimationLayers3D>, Option<&RootMotion3D>, Option<&TwoBoneIk3D>, Option<&AimConstraint3D>, Option<&mut FootGroundingHits3D>,
    )>().get_mut(world, entity) else { return; };
    let anim_layers = controller.map_or(&[][..], |c| c.layers_3d.as_slice());
    if let Some(rig) = rig.as_deref_mut() {
        animator.sample_skin_with_rig_and_aim(
            skeleton, &mut matrices, anim_layers, Some(&mut rig.layers),
            rig.root_motion.as_ref(), rig.two_bone_ik.as_ref(),
            &rig.constraints, rig.foot_grounding.as_ref(), foot_hits.as_deref_mut(),
            aim, 0.0,
        );
    } else {
        animator.sample_skin_with_aim(skeleton, &mut matrices, anim_layers, layers.as_deref_mut(), root, ik, aim, 0.0);
    }
}
