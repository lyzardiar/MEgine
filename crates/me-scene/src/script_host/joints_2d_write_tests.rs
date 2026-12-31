use super::*;
use crate::scene_switch::SceneInstance;
use me_base::{Quat, Vec3};
use me_ecs::LocalTransform;
use ScriptRuntimeCommand::*;

#[test]
fn native_joint_2d_writes_update_scene_components() {
    let mut world = World::new();
    let host = SceneScriptHost;
    let scene = |generation, local_id| SceneInstance { generation, local_id };
    let body = world.spawn((SceneRecordId(42), RigidBody2D::default(), LocalTransform::default(), scene(1, 42))).id();
    let cross_scene = world.spawn((SceneRecordId(43), RigidBody2D::default(), LocalTransform::default(), scene(2, 43))).id();
    let owner = world.spawn((
        SceneRecordId(1), scene(1, 1), FixedJoint2D::default(), HingeJoint2D { reference_angle_deg: 17.0, ..Default::default() },
        LocalTransform::from_trs(Vec3::X, Quat::from_rotation_z(0.5), Vec3::ONE),
    )).id();

    for target in [(owner, 1), (body, 99), (cross_scene, 43)] {
        for fixed in [false, true] { host.apply_runtime_command(&mut world, owner, JointBody2D { fixed, body: Some(target) }); }
        assert_eq!(world.get::<FixedJoint2D>(owner).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
        assert_eq!(world.get::<HingeJoint2D>(owner).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
    }
    for fixed in [false, true] {
        host.apply_runtime_command(&mut world, owner, JointBody2D { fixed, body: Some((body, 42)) });
        host.apply_runtime_command(&mut world, owner, JointCollision2D { fixed, collide: true });
    }
    let fixed = world.get::<FixedJoint2D>(owner).unwrap();
    let hinge = world.get::<HingeJoint2D>(owner).unwrap();
    let expected = RuntimeBodyBinding::Entity { entity: body, stable_id: 42 };
    assert_eq!((fixed.connected_body, hinge.connected_body), (expected, expected));
    assert!(fixed.collide_connected && hinge.collide_connected);
    assert!((fixed.local_anchor_b[0] - 1.0).abs() < 1e-5 && (hinge.local_anchor_b[0] - 1.0).abs() < 1e-5);
    assert!((fixed.reference_angle_deg - 0.5_f32.to_degrees()).abs() < 1e-4);
    assert_eq!(hinge.reference_angle_deg, 17.0);

    assert!(world.despawn(body));
    for fixed in [false, true] {
        host.apply_runtime_command(&mut world, owner, JointBody2D { fixed, body: None });
        host.apply_runtime_command(&mut world, owner, JointBody2D { fixed, body: Some((body, 42)) });
    }
    assert_eq!(world.get::<FixedJoint2D>(owner).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
    assert_eq!(world.get::<HingeJoint2D>(owner).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
}
