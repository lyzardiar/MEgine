//! MEngine v2 Layer-4 Animation crate (`me-anim`): GPU skinning matrix palettes,
//! `AnimatorStateMachine` with cross-fading, `AnimatorController` state-machine graphs, and `TimelinePlayer`.

pub mod anim2d;
pub mod clip;
pub mod controller;
pub mod humanoid;
pub mod ik2d;
pub mod ik3d;
pub mod ik3d_constraints;
pub mod morph;
pub mod skeleton;
pub mod timeline_asset;

pub use me_base::JointPose2D;

pub use anim2d::{
    AnimationClip2D, AnimatorBlendFrame2D, AnimatorClock2D, AnimatorError2D, AnimatorFrame2D, AnimatorStepPolicy2D,
    BlendCurve2D, BonePoseKey2D, ClipError2D, ClipRef, ClipTiming2D, ControllerRef, FixedClock2D,
    GenericDomain, GenericProperty, GenericValueKind, Key2D, KeyCurve2D, KeyCurveEntry2D,
    MAX_BLEND_DURATION_2D, MAX_CURVE_AXES_2D, SpriteFrameRef, Track2D, TrackDiagnostic2D, TrackError2D,
    TrackKind2D, TrackProperty2D, TrackSample2D, TrackValue2D, TransitionBlend2D, WrapMode2D,
    shortest_angle_delta_deg, supports_key_curves, supports_tangent_axis, track_axis_count,
};
pub use clip::{upsert_key, AnimationClip, AnimatorStateMachine, CurveInterpMode, JointChannel, JointTrack, SkinBindPose3D, SkinPlayback3D, TimelinePlayer};
pub use clip::{TimelineKeyCurve, TimelineKeyCurveEntry, TimelineKeyCurves};
pub use clip::{AnimationLayer3D, AnimationLayers3D, AuthoredRigPlayback3D, AvatarMask, RootMotion3D, RootMotionDelta, additive_blend};
pub use clip::{SkinAnimationEvents3D, SkinEvent3D, SkinPlaybackSet3D};
pub use controller::{
    AnimatorController, AnimatorLayer3D, AnimatorMask3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    ANIMATION_TICKS_3D, AnimationEvent3D, BlendTree3D, ConditionOp, LayerBlendMode3D, ParamCondition, validate_layers_3d,
    GraphEdge3D, GraphEntry3D, GraphGroup3D, GraphId3D, GraphIssue3D, GraphLeaf3D, GraphScope3D, GraphSource3D,
    GraphTarget3D, MAX_GROUP_DEPTH_3D, ResolvedGraph3D, ResolvedGraphEdge3D, SubStateMachine3D,
};
pub use skeleton::{Joint, JointPose, Skeleton, SkinMatrices, SkinMatrixGpu};
pub use ik3d::{AimConstraint3D, TwoBoneIk3D};
pub use ik3d_constraints::{
    BoneConstraint3D, FootChain3D, FootGroundHit3D, FootGroundingHits3D, FootGroundingIk3D, FootGroundingState3D,
    ParentConstraint3D, PositionConstraint3D, RotationConstraint3D,
};
pub use humanoid::{HumanoidAvatar, HumanoidBone, RetargetScratch, retarget_clip, retarget_pose, retarget_pose_with_scratch};
pub use morph::{MorphTargets3D, MorphWeightTrack};
pub use timeline_asset::{
    TIMELINE_ASSET_VERSION, TIMELINE_BIN_MAGIC, TimelineActivationClip, TimelineAnimClip, TimelineAsset,
    TimelineAudioClip, TimelineBinding, TimelineCameraClip, TimelineEventMarker, TimelinePropertyKey,
    TimelineQuatKey, TimelineTrack, TimelineTrackKind, TimelineTransformKey, TimelineWrapMode,
};

use me_app::{App, Plugin, Stage, Time};
use me_ecs::{DetectChanges, DetectChangesMut, Entity, LocalTransform, Query, Ref, Res, SceneHierarchy, Without};

pub fn update_animators_system(
    time: Res<Time>,
    hierarchy: SceneHierarchy,
    mut q: Query<(Entity, Ref<Skeleton>, &mut AnimatorStateMachine, &mut SkinMatrices, Option<&mut AnimationLayers3D>, Option<&mut RootMotion3D>, Option<&TwoBoneIk3D>, Option<&AimConstraint3D>, Option<&mut LocalTransform>), Without<SkinPlayback3D>>,
) {
    let dt = time.delta_seconds;
    let mut rest = Vec::new();
    for (entity, skeleton, mut animator, mut skin, mut layers, root, ik, aim, transform) in &mut q {
        if !hierarchy.is_active(entity) {
            clip::publish_root_motion(root, None, RootMotionDelta::default());
            continue;
        }
        let any_changed = skeleton.is_changed() || animator.is_changed() || skin.is_changed();
        if animator.set_has_skin_modifiers(layers.is_some() || root.is_some() || ik.is_some() || aim.is_some()) {
            let dt = f64::from(dt).max(0.0);
            let (_, delta) = animator.update_skin_playback(dt, None, root.as_deref().and_then(|root| root.source(&skeleton)), &skeleton);
            animator.sample_skin_with_aim(&skeleton, &mut skin, &[], layers.as_deref_mut(), root.as_deref(), ik, aim, dt);
            clip::publish_root_motion(root, transform, delta);
            continue;
        }
        let idle = !any_changed
            && (dt == 0.0 || animator.speed == 0.0 || !animator.speed.is_finite())
            && !animator.is_blending()
            && skin.palette.len() == skeleton.joints.len()
            && !animator.needs_resample(skeleton.joints.len());
        if idle {
            continue;
        }
        rest.clear();
        rest.extend(skeleton.joints.iter().map(|j| j.rest_pose));
        animator.advance(dt, skeleton.joints.len(), &rest);
        skin.evaluate(&skeleton, &animator.sampled_poses);
    }
}

pub fn update_animator_controllers_system(
    time: Res<Time>,
    hierarchy: SceneHierarchy,
    mut q: Query<(
        Entity,
        &mut AnimatorController,
        Option<&mut LocalTransform>,
        Option<&mut AnimatorStateMachine>,
    ), Without<SkinPlayback3D>>,
) {
    let dt = time.delta_seconds;
    for (entity, mut ctrl, tr_opt, mut sm_opt) in &mut q {
        if !hierarchy.is_active(entity) { continue; }
        let mut pose = tr_opt.as_deref().copied();
        if let Some((next_state, fade_dur)) = ctrl.advance(dt, pose.as_mut())
            && let Some(sm) = sm_opt.as_deref_mut()
        {
            sm.transition_to(next_state, fade_dur);
        }
        if let (Some(mut tr), Some(pose)) = (tr_opt, pose) { tr.set_if_neq(pose); }
    }
}

pub fn update_morph_targets_system(
    mut q: Query<(&AnimatorStateMachine, &mut MorphTargets3D)>,
) {
    for (animator, mut morph) in &mut q {
        if animator.sampled_morph_weights.is_empty() {
            continue;
        }
        if morph.weights.len() < animator.sampled_morph_weights.len() {
            morph.weights.resize(animator.sampled_morph_weights.len(), 0.0);
        }
        for (slot, &w) in morph.weights.iter_mut().zip(&animator.sampled_morph_weights) {
            if *slot != w {
                *slot = w;
            }
        }
    }
}

pub fn update_timelines_system(
    time: Res<Time>,
    hierarchy: SceneHierarchy,
    mut q: Query<(Entity, &mut TimelinePlayer, &mut LocalTransform)>,
) {
    let dt = time.delta_seconds;
    for (entity, mut timeline, mut tr) in &mut q {
        if !hierarchy.is_active(entity) { continue; }
        timeline.advance(dt);
        let mut pose = *tr;
        timeline.apply_to_transform(&mut pose);
        tr.set_if_neq(pose);
    }
}

pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn name(&self) -> &'static str {
        "me.anim"
    }

    fn build(&self, app: &mut App) {
        use me_ecs::bevy_ecs::schedule::IntoScheduleConfigs;
        app.world.init_resource::<SkinAnimationEvents3D>();
        app.add_systems(Stage::FixedUpdate, clip::update_skin_playback_system.in_set(SkinPlaybackSet3D));
        app.add_systems(
            Stage::Animation,
            (
                update_animator_controllers_system,
                update_animators_system,
                update_morph_targets_system.after(update_animators_system),
                update_timelines_system,
            ),
        );
    }
}

#[cfg(test)]
mod animation3d_tests;

#[cfg(test)]
mod skin_playback_tests;

#[cfg(test)]
mod skin_blend_tests;

#[cfg(test)]
mod skin_event_tests;

#[cfg(test)]
mod ik3d_constraints_tests;

#[cfg(test)]
mod m4_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Mat4, Quat, Vec3};
    use me_ecs::WorldTransform;

    #[test]
    fn idle_graph_and_empty_timeline_leave_external_pose_and_change_tick_alone() {
        use me_ecs::DetectChanges;
        let mut app = App::new();
        app.add_plugin(AnimPlugin);
        let graph = AnimatorController::idle();
        graph.validate_asset().unwrap();
        assert!(graph.parameters.is_empty() && graph.transitions.is_empty());
        assert!(graph.states[0].motion.is_empty());
        let owner = app.world.spawn((graph, TimelinePlayer { duration: 1.0, playing: true, looping: true, ..Default::default() }, LocalTransform::IDENTITY)).id();
        app.tick(0.125);
        let moved = LocalTransform::from_trs(Vec3::new(2.0, 42.0, 1.0), Quat::from_rotation_z(0.75), Vec3::splat(0.25));
        app.world.entity_mut(owner).insert(moved);
        let changed = app.world.entity(owner).get_ref::<LocalTransform>().unwrap().last_changed();
        for _ in 0..12 { app.tick(0.125); }
        let entity = app.world.entity(owner);
        let pose = entity.get_ref::<LocalTransform>().unwrap();
        assert_eq!(*pose, moved);
        assert_eq!(pose.last_changed(), changed);
    }

    #[test]
    fn animator_bob_releases_only_its_own_last_offset() {
        let mut ctrl = AnimatorController::idle();
        let mut pose = LocalTransform::from_translation(Vec3::Y * 5.0);
        ctrl.states[0].bob_amp = 2.0;
        ctrl.advance(0.25, Some(&mut pose));
        assert_eq!(pose.translation[1], 7.0);
        ctrl.states[0].bob_amp = 0.0;
        ctrl.advance(0.125, Some(&mut pose));
        assert_eq!(pose.translation[1], 5.0);
        pose.translation[1] = 10.0;
        ctrl.advance(0.125, Some(&mut pose));
        assert_eq!(pose.translation[1], 10.0);
        ctrl.states[0].bob_amp = 2.0;
        ctrl.advance(0.25, Some(&mut pose));
        assert_eq!(pose.translation[1], 12.0);
        pose.translation[1] = 32.0;
        ctrl.states[0].bob_amp = 0.0;
        ctrl.advance(0.125, Some(&mut pose));
        assert_eq!(pose.translation[1], 32.0);
        assert_eq!(ctrl.base_y, None);
    }

    #[test]
    fn animator_transition_releases_bob_after_external_repositioning() {
        let mut ctrl = AnimatorController::default_locomotion();
        ctrl.states[0].bob_amp = 1.0;
        ctrl.states[1].bob_amp = 0.0;
        let mut pose = LocalTransform::from_translation(Vec3::Y * 2.0);
        ctrl.advance(0.25, Some(&mut pose));
        assert!(pose.translation[1] > 2.0);
        pose.translation[1] = 9.0;
        ctrl.advance(0.25, Some(&mut pose));
        assert_eq!(pose.translation[1], 10.0);
        ctrl.set_float("Speed", 0.5);
        assert!(ctrl.advance(0.1, Some(&mut pose)).is_some());
        assert_eq!(ctrl.current_state, "Walk");
        assert_eq!(pose.translation[1], 9.0);
        assert_eq!(ctrl.base_y, None);
    }

    #[test]
    fn inactive_hierarchy_freezes_timelines_and_pending_animator_transitions() {
        use me_ecs::{ParentEntity, SceneActive};
        let mut app = App::new();
        app.add_plugin(AnimPlugin);
        let parent = app.world.spawn(SceneActive(false)).id();
        let group = app.world.spawn(ParentEntity(parent)).id();
        let initial = LocalTransform::from_translation(Vec3::Z * 3.0);
        let timeline = app.world.spawn((ParentEntity(group), initial, TimelinePlayer {
            playing: true, duration: 1.0, translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::X)], ..Default::default()
        })).id();
        let mut graph = AnimatorController::default_locomotion();
        graph.fire_trigger("Jump");
        let actor = app.world.spawn((ParentEntity(group), initial, graph.clone())).id();
        app.tick(0.1);
        assert_eq!(app.world.get::<TimelinePlayer>(timeline).unwrap().time, 0.0);
        assert_eq!(app.world.get::<AnimatorController>(actor), Some(&graph));
        for e in [timeline, actor] { assert_eq!(app.world.get::<LocalTransform>(e), Some(&initial)); }

        app.world.entity_mut(parent).insert(SceneActive(true));
        app.tick(0.1);
        assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().current_state, "Jump");
        let time = app.world.get::<TimelinePlayer>(timeline).unwrap().time;
        assert!((time - 0.1).abs() < 1e-6);
        app.world.entity_mut(timeline).insert((SceneActive(false), initial));
        app.tick(0.1);
        assert_eq!(app.world.get::<TimelinePlayer>(timeline).unwrap().time, time);
        assert_eq!(app.world.get::<LocalTransform>(timeline), Some(&initial));
        assert!(app.world.get::<AnimatorController>(actor).unwrap().state_time > 0.0);
        app.world.entity_mut(timeline).insert(SceneActive(true));
        app.tick(0.1);
        assert!((app.world.get::<TimelinePlayer>(timeline).unwrap().time - time * 2.0).abs() < 1e-6);
    }

    #[test]
    fn skeleton_crossfade_and_timeline_evaluate_correctly() {
        let mut app = App::new();
        app.add_plugin(AnimPlugin);

        let skeleton = Skeleton {
            joints: vec![
                Joint {
                    name: "root".into(),
                    parent: None,
                    inverse_bind_matrix: Mat4::IDENTITY,
                    rest_pose: JointPose::default(),
                },
                Joint {
                    name: "arm".into(),
                    parent: Some(0),
                    inverse_bind_matrix: Mat4::IDENTITY,
                    rest_pose: JointPose {
                        translation: Vec3::new(0.0, 1.0, 0.0),
                        ..Default::default()
                    },
                },
            ],
        };

        let mut sm = AnimatorStateMachine::new("idle");
        sm.add_clip(AnimationClip {
            name: "idle".into(),
            duration: 1.0,
            looping: true,
            tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose::default()])],
            morph_tracks: Vec::new(),
        });
        sm.add_clip(AnimationClip {
            name: "walk".into(),
            duration: 1.0,
            looping: true,
            tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![
                    JointPose { translation: Vec3::new(2.0, 0.0, 0.0), ..Default::default() },
                    JointPose { translation: Vec3::new(4.0, 0.0, 0.0), ..Default::default() },
            ])],
            morph_tracks: Vec::new(),
        });
        sm.transition_to("walk", 0.2);

        let skinned = app.world.spawn((skeleton, sm, SkinMatrices::default())).id();

        let tl_entity = app
            .world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                TimelinePlayer {
                    duration: 1.0,
                    time: 0.0,
                    playing: true,
                    looping: false,
                    translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::new(10.0, 0.0, 0.0))],
                    rotation_keys: vec![(0.0, Quat::IDENTITY), (1.0, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))],
                    scale_keys: vec![(0.0, Vec3::ONE), (1.0, Vec3::splat(2.0))],
                    curve_mode: CurveInterpMode::Linear,
                    key_curves: TimelineKeyCurves::default(),
                },
            ))
            .id();

        app.tick(0.1);
        let skin = app.world.get::<SkinMatrices>(skinned).unwrap();
        assert_eq!(skin.palette.len(), 2);
        assert_eq!(skin.as_gpu_bytes().len(), 128);
        assert!(skin.model_space[1].w_axis.x > 0.9 && skin.model_space[1].w_axis.x < 1.3);
        assert!((skin.model_space[1].w_axis.y - 1.0).abs() < 1e-4);

        let tr = app.world.get::<LocalTransform>(tl_entity).unwrap();
        assert!((tr.translation[0] - 1.0).abs() < 1e-4);
        assert!((tr.scale[0] - 1.1).abs() < 1e-4);
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn timeline_asset_validation_accepts_legacy_tracks_and_rejects_ambiguous_data() {
        let mut timeline: TimelinePlayer = ron::from_str(include_str!("../../../assets/sprite-canvas-animation/Legacy/Frozen.timeline.ron")).unwrap();
        timeline.validate_asset().unwrap();
        timeline.duration = 0.5;
        timeline.validate_asset().unwrap();
        let valid = timeline.clone();
        for key in [0.0, -0.1, f32::NAN, f32::INFINITY] {
            timeline.translation_keys[1].0 = key;
            assert!(timeline.validate_asset().is_err());
        }
        timeline = valid.clone();
        timeline.rotation_keys[0].1 = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        assert!(timeline.validate_asset().is_err());
        timeline = valid;
        timeline.scale_keys.push((10.0, Vec3::splat(f32::INFINITY)));
        assert!(timeline.validate_asset().is_err());
        assert!(ron::from_str::<TimelinePlayer>("(controller_name: \"Idle\")").is_err());
        ron::from_str::<TimelinePlayer>("(duration: 1.0)").unwrap().validate_asset().unwrap();
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn animator_asset_validation_rejects_broken_graphs_before_use() {
        let original: AnimatorController = ron::from_str(include_str!("../../../assets/sprite-canvas-animation/Legacy/HeroLocomotion.controller.ron")).unwrap();
        original.validate_asset().unwrap();
        let mut graph = original.clone();
        graph.transitions[0].to_state = "Missing".into();
        assert!(graph.validate_asset().is_err());
        graph = original.clone();
        graph.parameters.push(graph.parameters[0].clone());
        assert!(graph.validate_asset().is_err());
        graph = original.clone();
        graph.states[0].position[0] = f32::NAN;
        assert!(graph.validate_asset().is_err());
        graph = original.clone();
        graph.active_transition = Some((graph.transitions.len(), 0.0));
        assert!(graph.validate_asset().is_err());
        graph = original;
        graph.transitions.iter_mut().find_map(|t| t.condition.as_mut()).unwrap().param = "Missing".into();
        assert!(graph.validate_asset().is_err());
    }

    #[test]
    fn animator_exit_time_catches_skipped_boundaries_and_keeps_long_exits() {
        for (exit, step) in [(0.95, 1.02), (1.0, 1.0), (2.5, 2.5), (3.75, 4.2)] {
            let mut ctrl = AnimatorController::default();
            ctrl.states[0].duration = 1.0;
            let edge = &mut ctrl.transitions[0];
            edge.condition = None;
            edge.has_exit_time = true;
            edge.exit_time = exit;
            edge.duration = 0.0;
            assert_eq!(ctrl.advance(0.25, None), None);
            assert_eq!(ctrl.advance(step - 0.25, None), Some(("Walk".into(), 0.0)));
            assert_eq!(ctrl.active_transition, None);
            assert_eq!(ctrl.state_time, 0.0);
        }
    }

    #[test]
    fn animator_exit_on_a_sixtieth_frame_does_not_arrive_one_frame_late() {
        for (exit, frames) in [(1.0, 60), (2.5, 150), (5.0, 300)] {
            let mut ctrl = AnimatorController::default();
            ctrl.states[0].duration = 1.0;
            let edge = &mut ctrl.transitions[0];
            edge.condition = None;
            edge.has_exit_time = true;
            edge.exit_time = exit;
            for _ in 1..frames { assert_eq!(ctrl.advance(1.0 / 60.0, None), None); }
            assert!(ctrl.advance(1.0 / 60.0, None).is_some(), "exit={exit} elapsed={}", ctrl.state_time);
        }
    }

    #[test]
    fn animator_short_blend_and_integer_conditions_do_not_round_to_a_neighbour() {
        use crate::controller::ParamCondition;
        let mut ctrl = AnimatorController::default();
        ctrl.parameters[3].value = AnimatorParamValue::Int(16_777_217);
        let edge = &mut ctrl.transitions[0];
        edge.duration = 0.01;
        edge.condition = Some(ParamCondition { param: "ComboStep".into(), op: ConditionOp::Greater, threshold: 16_777_216.0 });
        assert_eq!(ctrl.advance(0.125, None), Some(("Walk".into(), 0.01)));
        ctrl.set_float("Speed", 0.5);
        ctrl.advance(0.005, None);
        assert_eq!(ctrl.active_transition, Some((0, 0.5)));
        ctrl.advance(0.005, None);
        assert_eq!(ctrl.active_transition, None);
        let before = ctrl.clone();
        ctrl.advance(f32::NAN, None);
        assert_eq!(ctrl, before);
        let condition = ParamCondition { param: "Speed".into(), op: ConditionOp::Equals, threshold: 0.0078125 };
        assert_eq!(condition.summary(), "Speed == 0.0078125");
    }

    #[test]
    fn animator_controller_evaluates_parameter_and_trigger_transitions() {
        let mut ctrl = AnimatorController::default_locomotion();
        let mut tr = LocalTransform::IDENTITY;
        assert_eq!(ctrl.current_state, "Idle");

        ctrl.set_float("Speed", 0.5);
        ctrl.advance(0.05, Some(&mut tr));
        assert_eq!(ctrl.current_state, "Walk");
        assert!(ctrl.active_transition.is_some());

        ctrl.set_bool("IsRunning", true);
        ctrl.advance(0.05, Some(&mut tr));
        assert_eq!(ctrl.current_state, "Run");

        // Any State -> Jump trigger consumes trigger automatically
        ctrl.fire_trigger("Jump");
        ctrl.advance(0.05, Some(&mut tr));
        assert_eq!(ctrl.current_state, "Jump");

        // Advance past Jump exit_time (0.92 of 0.90s) -> returns to Idle
        ctrl.advance(0.90, Some(&mut tr));
        assert_eq!(ctrl.current_state, "Idle");
    }
}
