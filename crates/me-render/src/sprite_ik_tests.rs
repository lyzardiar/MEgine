use super::*;
use crate::sprite_ik::{IkEffector2D, IkFault2D, RuntimeIkTargetBinding, SpriteIk2D, SpriteIkReadout2D, TwoBoneIkChain2D, evaluate_sprite_ik_2d};

fn rig_with_tip(extra: usize) -> std::sync::Arc<ResolvedSpriteRig2D> {
    let mut asset = SpriteRig2DAsset::default();
    let mut parent = 2;
    for _ in 0..extra {
        parent = asset.skeleton.add_joint(format!("Joint {parent}"), Some(parent), JointPose2D { translation: [1.0, 0.0], ..Default::default() }).unwrap();
    }
    ResolvedSpriteRig2D::from_shared_part(asset).unwrap()
}

fn chain(id: u32, root: u32, mid: u32, tip: u32, target: u64) -> TwoBoneIkChain2D {
    TwoBoneIkChain2D { id, root_joint_id: root, mid_joint_id: mid, effector: IkEffector2D::Joint { tip_joint_id: tip },
        target: RuntimeIkTargetBinding::Missing(target), ..Default::default() }
}

fn point(rig: &ResolvedSpriteRig2D, result: &SpriteIkReadout2D, joint: u32) -> Mat4 {
    rig.evaluate_pose(result.pose().unwrap()).model_space[rig.joint_index(joint).unwrap()]
}

#[test]
fn sprite_ik_2d_updates_fk_for_child_chain_and_constrains_reflected_tip() {
    let rig = rig_with_tip(3);
    let first = chain(1, 1, 2, 3, 10);
    let mut second = chain(2, 3, 4, 5, 20);
    second.constrain_effector_rotation = true;
    let ik = SpriteIk2D { solvers: vec![first, second], ..Default::default() };
    let host = Mat4::from_scale(Vec3::new(2.0, 3.0, 1.0));
    let sprite = SpriteRenderer { flip_x: true, ..Default::default() };
    let axes = host * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let target_a = axes.transform_point3(Vec3::new(1.0, 1.0, 0.0));
    let target_b = axes.transform_point3(Vec3::new(0.0, 2.0, 0.0));
    let target_angle = 0.63;
    let pose = evaluate_sprite_ik_2d(&rig, &ik, &sprite, host, None, |binding| Ok(Some(match binding {
        RuntimeIkTargetBinding::Missing(10) => Mat4::from_translation(target_a),
        _ => Mat4::from_translation(target_b) * Mat4::from_rotation_z(target_angle),
    })));
    assert!(pose.diagnostics.is_empty());
    let tip = axes * point(&rig, &pose, 5);
    let elbow = axes * point(&rig, &pose, 3);
    assert!(elbow.w_axis.truncate().abs_diff_eq(target_a, 1e-4));
    assert!(tip.w_axis.truncate().abs_diff_eq(target_b, 1e-4));
    let direction = tip.x_axis.truncate().normalize();
    assert!(direction.abs_diff_eq(Vec3::new(target_angle.cos(), target_angle.sin(), 0.0), 1e-4));
}

#[test]
fn sprite_ik_2d_fallback_zero_weight_and_overlap() {
    let rig = rig_with_tip(1);
    let mut ik = SpriteIk2D { solvers: vec![chain(1, 1, 2, 3, 10), chain(2, 1, 2, 3, 10)], ..Default::default() };
    let sprite = SpriteRenderer::default();
    let animated = SpriteSkinPose2D { overrides: [(1, JointPose2D { rotation_deg: -0.0, ..Default::default() })].into() };
    let evaluate = |ik: &SpriteIk2D, missing| evaluate_sprite_ik_2d(&rig, ik, &sprite, Mat4::IDENTITY, Some(&animated), |_| {
        if missing { Err(IkFault2D::TargetMissing) } else { Ok(Some(Mat4::from_translation(Vec3::ONE))) }
    });
    let output = evaluate(&ik, false);
    assert_eq!(output.diagnostics.iter().filter(|entry| entry.fault == IkFault2D::OverlappingJointChain).count(), 2);
    assert!(point(&rig, &output, 3).w_axis.truncate().truncate().abs_diff_eq(Vec2::ONE, 1e-4));
    let missing = evaluate(&ik, true);
    assert!(missing.pose().is_none());
    assert!(missing.diagnostics.iter().all(|entry| entry.fault == IkFault2D::TargetMissing));
    ik.weight = 0.0;
    let output = evaluate(&ik, false);
    assert_eq!(output.pose().unwrap_or(&animated).overrides[&1].rotation_deg.to_bits(), (-0.0_f32).to_bits());
}
