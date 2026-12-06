//! MEngine v2 Layer-4 Animation crate (`me-anim`): GPU skinning matrix palettes,
//! `AnimatorStateMachine` with cross-fading, `AnimatorController` state-machine graphs, and `TimelinePlayer`.

pub mod anim2d;
pub mod clip;
pub mod controller;
pub mod ik2d;
pub mod skeleton;

pub use me_base::JointPose2D;

pub use anim2d::{
    AnimationClip2D, AnimatorBlendFrame2D, AnimatorClock2D, AnimatorError2D, AnimatorFrame2D, AnimatorStepPolicy2D,
    BlendCurve2D, BonePoseKey2D, ClipError2D, ClipRef, ClipTiming2D, ControllerRef, FixedClock2D, Key2D, MAX_BLEND_DURATION_2D,
    SpriteFrameRef, Track2D, TrackDiagnostic2D, TrackError2D, TrackKind2D, TrackProperty2D, TrackSample2D,
    TrackValue2D, TransitionBlend2D, WrapMode2D, shortest_angle_delta_deg,
};
pub use clip::{upsert_key, AnimationClip, AnimatorStateMachine, CurveInterpMode, JointChannel, JointTrack, SkinBindPose3D, SkinPlayback3D, TimelinePlayer};
pub use controller::{
    AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    ConditionOp, ParamCondition,
};
pub use skeleton::{Joint, JointPose, Skeleton, SkinMatrices, SkinMatrixGpu};

use me_app::{App, Plugin, Stage, Time};
use me_ecs::{LocalTransform, Query, Res, Without};

pub fn update_animators_system(
    time: Res<Time>,
    mut q: Query<(&Skeleton, &mut AnimatorStateMachine, &mut SkinMatrices), Without<SkinPlayback3D>>,
) {
    let dt = time.delta_seconds;
    let mut rest = Vec::new();
    for (skeleton, mut animator, mut skin) in &mut q {
        rest.clear();
        rest.extend(skeleton.joints.iter().map(|j| j.rest_pose));
        animator.advance(dt, skeleton.joints.len(), &rest);
        skin.evaluate(skeleton, &animator.sampled_poses);
    }
}

pub fn update_animator_controllers_system(
    time: Res<Time>,
    mut q: Query<(
        &mut AnimatorController,
        Option<&mut LocalTransform>,
        Option<&mut AnimatorStateMachine>,
    ), Without<SkinPlayback3D>>,
) {
    let dt = time.delta_seconds;
    for (mut ctrl, mut tr_opt, mut sm_opt) in &mut q {
        if let Some((next_state, fade_dur)) = ctrl.advance(dt, tr_opt.as_deref_mut())
            && let Some(sm) = sm_opt.as_deref_mut()
        {
            sm.transition_to(next_state, fade_dur);
        }
    }
}

pub fn update_timelines_system(
    time: Res<Time>,
    mut q: Query<(&mut TimelinePlayer, &mut LocalTransform)>,
) {
    let dt = time.delta_seconds;
    for (mut timeline, mut tr) in &mut q {
        timeline.advance(dt);
        timeline.apply_to_transform(&mut tr);
    }
}

pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn name(&self) -> &'static str {
        "me.anim"
    }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, clip::update_skin_playback_system);
        app.add_systems(
            Stage::Animation,
            (
                update_animator_controllers_system,
                update_animators_system,
                update_timelines_system,
            ),
        );
    }
}

#[cfg(test)]
mod skin_playback_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Mat4, Quat, Vec3};
    use me_ecs::WorldTransform;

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
        });
        sm.add_clip(AnimationClip {
            name: "walk".into(),
            duration: 1.0,
            looping: true,
            tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![
                    JointPose { translation: Vec3::new(2.0, 0.0, 0.0), ..Default::default() },
                    JointPose { translation: Vec3::new(4.0, 0.0, 0.0), ..Default::default() },
            ])],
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
