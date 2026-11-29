//! MEngine v2 Layer-4 Animation crate (`me-anim`): GPU skinning matrix palettes,
//! `AnimatorStateMachine` with cross-fading, and `TimelinePlayer`.

pub mod clip;
pub mod skeleton;

pub use clip::{AnimationClip, AnimatorStateMachine, JointTrack, TimelinePlayer};
pub use skeleton::{Joint, JointPose, Skeleton, SkinMatrices, SkinMatrixGpu};

use me_app::{App, Plugin, Stage, Time};
use me_ecs::{LocalTransform, Query, Res};

pub fn update_animators_system(
    time: Res<Time>,
    mut q: Query<(&Skeleton, &mut AnimatorStateMachine, &mut SkinMatrices)>,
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

pub fn update_timelines_system(
    time: Res<Time>,
    mut q: Query<(&mut TimelinePlayer, &mut LocalTransform)>,
) {
    let dt = time.delta_seconds;
    for (mut timeline, mut tr) in &mut q {
        timeline.advance(dt);
        if let Some(pos) = timeline.evaluate_translation() {
            tr.translation = pos.to_array();
        }
        if let Some(rot) = timeline.evaluate_rotation() {
            tr.rotation = rot.to_array();
        }
    }
}

pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn name(&self) -> &'static str {
        "me.anim"
    }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::Animation, (update_animators_system, update_timelines_system));
    }
}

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
            tracks: vec![JointTrack {
                joint_index: 0,
                times: vec![0.0, 1.0],
                poses: vec![
                    JointPose::default(),
                    JointPose {
                        translation: Vec3::new(0.0, 0.0, 0.0),
                        ..Default::default()
                    },
                ],
            }],
        });
        sm.add_clip(AnimationClip {
            name: "walk".into(),
            duration: 1.0,
            looping: true,
            tracks: vec![JointTrack {
                joint_index: 0,
                times: vec![0.0, 1.0],
                poses: vec![
                    JointPose {
                        translation: Vec3::new(2.0, 0.0, 0.0),
                        ..Default::default()
                    },
                    JointPose {
                        translation: Vec3::new(4.0, 0.0, 0.0),
                        ..Default::default()
                    },
                ],
            }],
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
                    translation_keys: vec![
                        (0.0, Vec3::ZERO),
                        (1.0, Vec3::new(10.0, 0.0, 0.0)),
                    ],
                    rotation_keys: vec![
                        (0.0, Quat::IDENTITY),
                        (1.0, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                    ],
                },
            ))
            .id();

        // Tick 0.1s: halfway through 0.2s cross-fade, timeline at 0.1s -> x = 1.0
        app.tick(0.1);
        let skin = app.world.get::<SkinMatrices>(skinned).unwrap();
        assert_eq!(skin.palette.len(), 2);
        assert_eq!(skin.as_gpu_bytes().len(), 128);
        // Root blended halfway between idle(0) and walk(2.2) => ~1.1; arm inherits root.x + y=1.0
        assert!(skin.model_space[1].w_axis.x > 0.9 && skin.model_space[1].w_axis.x < 1.3);
        assert!((skin.model_space[1].w_axis.y - 1.0).abs() < 1e-4);

        let tl_pos = app.world.get::<LocalTransform>(tl_entity).unwrap().translation;
        assert!((tl_pos[0] - 1.0).abs() < 1e-4);
    }
}
