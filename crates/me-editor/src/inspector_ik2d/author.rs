//! Sprite IK Inspector authoring operations and the sibling-target request.
use super::*;
use me_asset::sprite_rig::Joint2DDef;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, World, WorldTransform};
use me_render::{SpriteRenderer, sprite_ik::{SpriteIkReadout2D, validate_ik_chain}, sprite_skin::{ResolvedSpriteRig2D, SpriteRigAssets2D, SpriteSkinPose2D}};
use me_scene::{SceneName, SceneOp, SerializedSpriteIk2D, TransactionBatch};

pub(super) enum Upstream<'a> { MissingSkin, Shared, Disabled, Unassigned, Suspended, Ready(&'a std::sync::Arc<ResolvedSpriteRig2D>) }

pub(super) fn can_add(ik: &SpriteIk2D) -> bool {
    ik.solvers.len() < MAX_IK_SOLVERS_PER_SKIN && ik.next_solver_id < u32::MAX && ik.solvers.iter().all(|chain| chain.id < u32::MAX - 1)
}

pub(super) fn upstream(world: &World, host: Entity) -> Upstream<'_> {
    let Some(skin) = world.get::<SpriteSkin2D>(host) else { return Upstream::MissingSkin };
    if skin.shared_member.is_some() { return Upstream::Shared; }
    if !skin.enabled { return Upstream::Disabled; }
    if skin.rig_guid.is_none() && skin.rig_path.is_empty() { return Upstream::Unassigned; }
    world.get_resource::<SpriteRigAssets2D>().and_then(|assets| assets.resolve(skin).ok())
        .map_or(Upstream::Suspended, |rig| Upstream::Ready(rig))
}

pub(super) fn rig(world: &World, host: Entity) -> Option<&ResolvedSpriteRig2D> {
    if let Upstream::Ready(rig) = upstream(world, host) { Some(rig) } else { None }
}

pub(super) fn snapshot(world: &World, ik: &SpriteIk2D) -> SerializedSpriteIk2D {
    SerializedSpriteIk2D::capture(ik, |entity| me_scene::scene_record_id(world, entity))
}

pub(super) fn editable(state: &EditorState, entity: Entity) -> bool {
    crate::inspector_actions::components::edit_lock(state, entity).is_empty()
}

pub(super) fn set(state: &mut EditorState, app: &mut App, host: Entity, value: Option<SerializedSpriteIk2D>, label: &str) -> bool {
    editable(state, host) && state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetSpriteIk2D { entity_bits: host.to_bits(), value }] }).is_some()
}

pub(super) fn save(state: &mut EditorState, app: &mut App, host: Entity, ik: &SpriteIk2D, label: &str) -> bool {
    set(state, app, host, Some(snapshot(&app.world, ik)), label)
}

pub(super) fn name(world: &World, entity: Entity) -> &str {
    world.get::<SceneName>(entity).map_or("Entity", |name| name.0.as_str())
}

pub(super) fn joint(rig: &ResolvedSpriteRig2D, id: u32) -> Option<&Joint2DDef> {
    rig.joint_index(id).map(|index| &rig.asset().skeleton.joints[index])
}

pub(super) fn children(rig: &ResolvedSpriteRig2D, id: u32) -> impl Iterator<Item = &Joint2DDef> {
    rig.asset().skeleton.joints.iter().filter(move |joint| joint.parent_id == Some(id))
}

fn joint_local(joint: &Joint2DDef, pose: Option<&SpriteSkinPose2D>) -> me_base::JointPose2D {
    pose.and_then(|pose| pose.overrides.get(&joint.id)).copied().filter(|local| local.is_finite()).unwrap_or(joint.bind_pose)
}

pub(super) fn tip_offset(rig: &ResolvedSpriteRig2D, pose: &SpriteSkinPose2D, mid: u32, tip: u32) -> [f32; 2] {
    joint(rig, tip).filter(|tip| tip.parent_id == Some(mid)).map(|tip| joint_local(tip, Some(pose)).translation)
        .filter(|[x, y]| x.hypot(*y) >= me_anim::ik2d::IK_BONE_EPS).unwrap_or([1.0, 0.0])
}

pub(super) fn matching_tip(rig: &ResolvedSpriteRig2D, pose: &SpriteSkinPose2D, mid: u32, offset: [f32; 2]) -> Option<u32> {
    let mut tips = children(rig, mid);
    let first = tips.next()?;
    if tips.next().is_none() { return Some(first.id); }
    let mut matches = children(rig, mid).filter(|tip| {
        let [x, y] = joint_local(tip, Some(pose)).translation;
        (x - offset[0]).hypot(y - offset[1]) < me_anim::ik2d::IK_BONE_EPS
    });
    let matched = matches.next()?;
    matches.next().is_none().then_some(matched.id)
}

pub(super) fn set_mid(rig: &ResolvedSpriteRig2D, chain: &mut TwoBoneIkChain2D, mid: u32) {
    let Some(root) = joint(rig, mid).and_then(|joint| joint.parent_id) else { return };
    let changed_mid = chain.mid_joint_id != mid;
    chain.root_joint_id = root;
    chain.mid_joint_id = mid;
    if let IkEffector2D::Joint { tip_joint_id } = chain.effector
        && !children(rig, mid).any(|joint| joint.id == tip_joint_id) {
        let mut tips = children(rig, mid);
        if let Some(tip) = tips.next().filter(|_| tips.next().is_none()) { chain.effector = IkEffector2D::Joint { tip_joint_id: tip.id }; }
        else { set_offset(chain, [1.0, 0.0]); }
    }
    if children(rig, mid).next().is_none() {
        if changed_mid { set_offset(chain, [1.0, 0.0]); }
        chain.constrain_effector_rotation = false;
    }
}

pub(super) fn set_root(rig: &ResolvedSpriteRig2D, chain: &mut TwoBoneIkChain2D, root: u32) {
    let mut mids = children(rig, root);
    let first = mids.next();
    if let Some(only) = first.filter(|_| mids.next().is_none()) { set_mid(rig, chain, only.id); }
    else if joint(rig, chain.mid_joint_id).and_then(|joint| joint.parent_id) != Some(root) { chain.mid_joint_id = 0; }
    chain.root_joint_id = root;
}

pub(super) fn set_offset(chain: &mut TwoBoneIkChain2D, offset: [f32; 2]) {
    chain.effector = IkEffector2D::LocalOffset { offset };
    chain.constrain_effector_rotation = false;
}

pub(crate) fn target_lock(state: &EditorState, app: &App, host: Entity, target: Entity, translate: bool) -> Option<&'static str> {
    if !editable(state, host) || !editable(state, target) { return Some("Host or target is read-only"); }
    if state.hidden_entities.contains(&host.to_bits()) || state.hidden_entities.contains(&target.to_bits()) { return Some("Host or target is hidden"); }
    if rig(&app.world, host).is_none() || diagnostics::pause(app, host).is_some() { return Some("IK is suspended"); }
    if crate::inspector_canvas_control_actions::is_descendant(&app.world, host, target) { return Some("Target would move the rig"); }
    if state.anim2d.preview.is_some_and(|preview| preview.playing) { return Some("Pause the Timeline first"); }
    if translate && crate::timeline_2d_actions::driven(state, &app.world, target, &[me_anim::TrackProperty2D::LocalTranslation]) {
        return Some("Timeline drives this target");
    }
    None
}

pub(super) fn target_ok(world: &World, host: Entity, target: Entity) -> bool {
    target != host && world.get::<SceneName>(target).is_some() && world.get::<LocalTransform>(target).is_some()
        && world.get::<me_scene::TransientSceneEntity>(target).is_none()
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, host: Entity, cid: u32, target: Option<Entity>) -> bool {
    if !editable(state, host) || target.is_some_and(|target| !target_ok(&app.world, host, target)) { return false; }
    let Some(mut ik) = app.world.get::<SpriteIk2D>(host).map(|ik| snapshot(&app.world, ik)) else { return false };
    let Some(chain) = ik.solvers.iter_mut().find(|chain| chain.id == cid) else { return false };
    let Ok(binding) = me_scene::transaction::bind_sprite_ik_target(&mut app.world, target) else { return false };
    chain.target = binding;
    set(state, app, host, Some(ik), if target.is_some() { "Bind IK Target" } else { "Clear IK Target" })
}

pub(super) fn host_plane(world: &World, host: Entity) -> Option<Mat4> {
    let sprite = world.get::<SpriteRenderer>(host)?;
    let world = world.get::<WorldTransform>(host)?.to_mat4();
    Some(world * Mat4::from_scale(Vec3::new(if sprite.flip_x { -1.0 } else { 1.0 }, if sprite.flip_y { -1.0 } else { 1.0 }, 1.0)))
}

pub(super) fn determinant(plane: Mat4) -> f32 { plane.x_axis.x * plane.y_axis.y - plane.x_axis.y * plane.y_axis.x }

fn joint_model(rig: &ResolvedSpriteRig2D, pose: Option<&SpriteSkinPose2D>, id: u32) -> Option<Mat4> {
    let mut current = joint(rig, id)?;
    let mut model = Mat4::IDENTITY;
    loop {
        let local = joint_local(current, pose);
        model = local.to_mat4() * model;
        match current.parent_id {
            Some(parent) => current = joint(rig, parent)?,
            None => return Some(model),
        }
    }
}

pub(super) fn matrices(world: &World, host: Entity, rig: &ResolvedSpriteRig2D, chain: &TwoBoneIkChain2D, final_pose: bool) -> Option<[Mat4; 3]> {
    validate_ik_chain(rig, chain).ok()?;
    let pose = final_pose.then(|| world.get::<SpriteIkReadout2D>(host).and_then(SpriteIkReadout2D::pose)).flatten()
        .or_else(|| world.get::<SpriteSkinPose2D>(host));
    let root = joint_model(rig, pose, chain.root_joint_id)?;
    let mid = joint_model(rig, pose, chain.mid_joint_id)?;
    let tip = match chain.effector {
        IkEffector2D::Joint { tip_joint_id } => joint_model(rig, pose, tip_joint_id)?,
        IkEffector2D::LocalOffset { offset: [x, y] } => mid * Mat4::from_translation(Vec3::new(x, y, 0.0)),
    };
    Some([root, mid, tip])
}

#[derive(Debug)]
pub(crate) struct TargetRequest {
    pub host: Entity,
    pub cid: u32,
    #[cfg(test)]
    pub parent: Option<Entity>,
    pub name: String,
    pub local: LocalTransform,
}

/// Sample the current post-IK effector and pull its world +X direction through
/// the parent inverse before computing local Z rotation (including reflections).
pub(crate) fn target_request(world: &World, host: Entity, cid: u32) -> Option<TargetRequest> {
    let chain = world.get::<SpriteIk2D>(host)?.solvers.iter().find(|chain| chain.id == cid)?;
    let [_, _, tip] = matrices(world, host, rig(world, host)?, chain, true)?;
    target_at(world, host, chain, tip)
}

impl TargetRequest {
    pub(super) fn create(self) -> SceneOp {
        SceneOp::CreateSpriteIkTarget2D { host_bits: self.host.to_bits(), solver_id: self.cid, name: self.name, local: self.local }
    }
}

pub(super) fn target_at(world: &World, host: Entity, chain: &TwoBoneIkChain2D, tip: Mat4) -> Option<TargetRequest> {
    let plane = host_plane(world, host)?;
    if !plane.is_finite() || determinant(plane).abs() < 1e-8 { return None; }
    let tip = plane * tip;
    let parent = world.get::<ParentEntity>(host).map(|parent| parent.0);
    let inverse = match parent {
        Some(parent) => world.get::<WorldTransform>(parent)?.to_mat4().inverse(),
        None => Mat4::IDENTITY,
    };
    let position = inverse.transform_point3(tip.w_axis.truncate());
    let axis = inverse.transform_vector3(tip.x_axis.truncate()).truncate();
    if !position.is_finite() || !axis.is_finite() || axis.length_squared() < 1e-12 { return None; }
    Some(TargetRequest { host, cid: chain.id, #[cfg(test)] parent, name: format!("{}_{}_Target", name(world, host), chain.name),
        local: LocalTransform::from_trs(position, Quat::from_rotation_z(axis.y.atan2(axis.x)), Vec3::ONE) })
}

pub(super) fn degenerate_source(world: &World, host: Entity) -> Entity {
    let mut current = host;
    for _ in 0..world.entities().len() {
        if world.get::<LocalTransform>(current).is_some_and(|local| !Mat4::from(local.to_affine()).is_finite() || determinant(Mat4::from(local.to_affine())).abs() < 1e-8) { return current; }
        let Some(parent) = world.get::<ParentEntity>(current) else { break };
        current = parent.0;
    }
    host
}

pub(super) fn fix_pose(state: &mut EditorState, app: &mut App, host: Entity) {
    let entity = degenerate_source(&app.world, host);
    if !editable(state, host) || !editable(state, entity) { return; }
    let Some(mut local) = app.world.get::<LocalTransform>(entity).copied() else { return };
    let before = local;
    for x in &mut local.translation { if !x.is_finite() { *x = 0.0; } }
    for x in &mut local.scale { if !x.is_finite() || x.abs() < 1e-4 { *x = 1.0; } }
    let rotation = Quat::from_array(local.rotation);
    if !rotation.is_finite() || rotation.length_squared() < 1e-8 || determinant(Mat4::from(local.to_affine())).abs() < 1e-8 { local.rotation = Quat::IDENTITY.to_array(); }
    if determinant(Mat4::from(local.to_affine())).abs() < 1e-8 { local.scale = [1.0; 3]; }
    let mut ops = Vec::new();
    if local != before {
        ops.push(SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: local.translation, rotation: local.rotation, scale: local.scale });
    }
    if let Some(mut ik) = app.world.get::<SpriteIk2D>(host).cloned() {
        let mut changed = false;
        for chain in &mut ik.solvers {
            if matches!(chain.effector, IkEffector2D::LocalOffset { offset } if offset.iter().any(|axis| !axis.is_finite())) {
                set_offset(chain, [1.0, 0.0]);
                changed = true;
            }
        }
        if changed { ops.push(SceneOp::SetSpriteIk2D { entity_bits: host.to_bits(), value: Some(snapshot(&app.world, &ik)) }); }
    }
    if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: "Restore Valid 2D Scale/Pose".into(), ops }); }
}
