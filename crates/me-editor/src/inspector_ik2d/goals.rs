//! Place a new sibling at the solved tip or move the existing goal to the animation pose.
use super::{author::*, *};
use crate::scene_ik2d_overlay::{animated_pose, preview_model, preview_target};
use me_anim::ik2d::{IK_SINGULAR_DET_EPS, Plane2D};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_render::{SpriteRenderer, sprite_ik::{SpriteIkReadout2D, evaluate_sprite_ik_2d, validate_ik_chain}, sprite_skin::SpriteSkinPose2D};
use me_scene::{SceneOp, TransactionBatch};

pub(super) const ALIGN: &str = "Btn_IkMatchPose";

pub(super) struct GoalPose {
    pub joints: SpriteSkinPose2D,
    plane: Mat4,
    parent: Mat4,
    inverse: Mat4,
}

impl GoalPose {
    pub fn sample(app: &App, state: &EditorState, host: Entity, sibling: Entity, solved: bool) -> Option<Self> {
        let world = &app.world;
        let preview = crate::timeline_2d_actions::pose(state, app);
        let model = preview_model(app, state, preview.as_ref(), host)?;
        let sprite = world.get::<SpriteRenderer>(host)?;
        let plane = sprite_plane(sprite, model);
        let parent = match world.get::<ParentEntity>(sibling) {
            Some(p) => preview_model(app, state, preview.as_ref(), p.0)?,
            None => Mat4::IDENTITY,
        };
        if !valid_plane(plane) || !valid_parent(parent) { return None; }
        let mut joints = animated_pose(world, host, preview.as_ref());
        if solved {
            let sampled;
            let result = if preview.is_some() {
                sampled = evaluate_sprite_ik_2d(rig(world, host)?, world.get::<SpriteIk2D>(host)?, sprite, model, Some(&joints),
                    |binding| preview_target(app, state, preview.as_ref(), binding));
                Some(&sampled)
            } else { world.get::<SpriteIkReadout2D>(host) };
            if let Some(pose) = result.and_then(SpriteIkReadout2D::pose) { joints = pose.clone(); }
        }
        Some(Self { joints, plane, parent, inverse: parent.inverse() })
    }

    pub fn local(&self, tip: Mat4, scale: Vec3) -> Option<LocalTransform> {
        let tip = self.plane * tip;
        let position = self.inverse.transform_point3(tip.w_axis.truncate());
        // A reflected target points along local -X. Keep its scale and match the projected world +X.
        let axis = Plane2D::from(self.parent).inverse_vector(Plane2D::from(tip).x)? * scale.x.signum();
        if !position.is_finite() || !scale.is_finite() || scale.x.abs() < 1e-6 || axis.length_squared() < 1e-12 { return None; }
        Some(LocalTransform::from_trs(position, Quat::from_rotation_z(axis.y.atan2(axis.x)), scale))
    }
}

fn valid_plane(matrix: Mat4) -> bool { matrix.is_finite() && determinant(matrix).abs() >= IK_SINGULAR_DET_EPS }

fn valid_parent(matrix: Mat4) -> bool {
    let det = matrix.determinant();
    valid_plane(matrix) && det.is_finite() && det.abs() >= IK_SINGULAR_DET_EPS
}

pub(super) fn parent_ready(world: &World, entity: Entity) -> bool {
    world.get::<ParentEntity>(entity).is_none_or(|p| world.get::<WorldTransform>(p.0).is_some_and(|t| valid_parent(t.to_mat4())))
}

pub(super) fn can_place(world: &World, host: Entity, rig: &ResolvedSpriteRig2D, chain: &TwoBoneIkChain2D) -> bool {
    host_plane(world, host).is_some_and(valid_plane) && validate_ik_chain(rig, chain).is_ok()
}

pub(super) fn alignment_lock(state: &EditorState, app: &App, host: Entity, target: Entity) -> Option<&'static str> {
    target_lock(state, app, host, target, true).or_else(|| {
        let valid = app.world.get::<LocalTransform>(target).is_some_and(|t| t.scale[0].abs() >= 1e-6 && t.to_affine().is_finite());
        (!valid || !parent_ready(&app.world, target)).then_some("Invalid target transform")
    })
}

pub(super) fn align(state: &mut EditorState, app: &mut App, host: Entity, chain: &TwoBoneIkChain2D) {
    let Some(target) = chain.target.resolve_target(&app.world) else { return };
    if alignment_lock(state, app, host, target).is_some() { return; }
    let Some(rig) = rig(&app.world, host) else { return };
    let Some(frame) = GoalPose::sample(app, state, host, target, false) else { return };
    let Some([_, _, tip]) = matrices(rig, chain, Some(&frame.joints)) else { return };
    let Some(before) = app.world.get::<LocalTransform>(target) else { return };
    let Some(local) = frame.local(tip, Vec3::from_array(before.scale)) else { return };
    if before.to_affine().abs_diff_eq(local.to_affine(), 1e-6) { return; }
    let op = SceneOp::SetTransform { entity_bits: target.to_bits(), translation: local.translation, rotation: local.rotation, scale: before.scale };
    state.commit_tx(app, TransactionBatch { label: "Match IK Target to Animation Pose".into(), ops: vec![op] });
}

pub(super) fn create(world: &World, host: Entity, chain: &TwoBoneIkChain2D, local: LocalTransform) -> SceneOp {
    SceneOp::CreateSpriteIkTarget2D { host_bits: host.to_bits(), solver_id: chain.id, name: format!("{}_{}_Target", name(world, host), chain.name), local }
}

pub(super) fn target_request(app: &App, state: &EditorState, host: Entity, chain: &TwoBoneIkChain2D) -> Option<SceneOp> {
    let frame = GoalPose::sample(app, state, host, host, true)?;
    let [_, _, tip] = matrices(rig(&app.world, host)?, chain, Some(&frame.joints))?;
    Some(create(&app.world, host, chain, frame.local(tip, Vec3::ONE)?))
}
