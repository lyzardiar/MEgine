use super::*;
use me_anim::{AnimatorLayer3D, AnimatorStateNode};

#[test]
fn mscene100_and_101_preserve_obstacle_emitter_and_animator_through_upgrade() {
    let obstacle = NavMeshObstacle3DV100 { enabled: false, center: [0.5, 1.0, -0.5], size: [2.0, 3.0, 4.0] };
    let particle = shaped_emitter_fixture();
    let controller = SerializedAnimatorController {
        controller_name: "Character locomotion".into(), entry_pos: [5.0, 9.0], any_state_pos: [10.0, 7.0], exit_pos: [30.0, 12.0],
        default_state: "Idle".into(), states: vec![AnimatorStateNode::empty("Idle".into(), [15.0, 3.0])],
        transitions: Vec::new(), parameters: Vec::new(), sub_state_machine_2d: None, override_layer_2d: None, layers_3d: Vec::new(), sub_state_machine_3d: None,
    };
    let mut layered = controller.clone();
    layered.layers_3d.push(AnimatorLayer3D {
        name: "Upper body".into(), weight: 0.75, default_state: "Wave".into(),
        states: vec![AnimatorStateNode::empty("Wave".into(), [4.0, 1.0])], ..Default::default()
    });
    let scene_v100 = SceneV100 {
        schema_version: 100, name: "Before Animator layers".into(),
        entities: vec![
            EntityV100 {
                stable_id: 20, name: "Root".into(), active: true, translation: [1.0, 2.0, 3.0],
                animator_controller: Some(controller.clone().try_into().unwrap()), navmesh_obstacle_3d: Some(obstacle),
                particle_system_3d: Some(particle.clone()), ..Default::default()
            },
            EntityV100 { stable_id: 21, name: "Child".into(), active: true, parent_id: Some(20), sibling_index: 2, ..Default::default() },
        ],
        ..Default::default()
    };
    let scene_v101 = SceneV101 {
        schema_version: 101, name: "With Animator layers".into(),
        entities: vec![
            EntityV101 {
                stable_id: 20, name: "Root".into(), active: true, translation: [1.0, 2.0, 3.0],
                animator_controller: Some(layered.clone().try_into().unwrap()), navmesh_obstacle_3d: Some(obstacle),
                particle_system_3d: Some(particle), ..Default::default()
            },
            EntityV101 { stable_id: 21, name: "Child".into(), active: true, parent_id: Some(20), sibling_index: 2, ..Default::default() },
        ],
        ..Default::default()
    };
    let payload_v100 = rkyv::to_bytes::<rkyv::rancor::Error>(&scene_v100).unwrap();
    let payload_v101 = rkyv::to_bytes::<rkyv::rancor::Error>(&scene_v101).unwrap();
    for (version, magic, payload, expected_controller) in [
        (100, binary::SCENE_BIN_MAGIC_V100, payload_v100, &controller),
        (101, binary::SCENE_BIN_MAGIC_V101, payload_v101, &layered),
    ] {
        let bytes = [magic.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (version, SCENE_SCHEMA_VERSION));
        let root = &scene.entities[0];
        assert_eq!(root.animator_controller.as_ref(), Some(expected_controller));
        assert_eq!(root.navmesh_obstacle_3d, Some(me_scene::NavMeshObstacle3D {
            enabled: false, center: [0.5, 1.0, -0.5], size: [2.0, 3.0, 4.0], ..Default::default()
        }));
        let emitter = root.particle_system_3d.as_ref().unwrap();
        assert_eq!(emitter.shape, ParticleShape3D::Box { half_extents: [1.0, 2.0, 3.0] });
        assert_eq!(emitter.simulation_space, ParticleSimulationSpace::Local);
        assert_eq!(emitter.simulation_backend, me_vfx::ParticleSimulationBackend3D::Auto);
        assert_eq!((emitter.gravity, emitter.max_particles, emitter.bursts[0].count), ([0.0, -9.5, 0.0], 80, 7));
        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!((preview[0].stable_id, preview[0].translation), (20, [1.0, 2.0, 3.0]));
        assert!(preview[0].unsupported_mesh_components);
        assert_eq!((preview[1].stable_id, preview[1].parent_id, preview[1].sibling_index), (21, Some(20), 2));
        assert!(read_binary_scene_preview(&bytes, 1, || false).is_err());
        let current = encode_scene_bin(&scene).unwrap();
        assert!(current.starts_with(SCENE_BIN_MAGIC));
        assert_eq!(me_scene::format::decode_scene_bin(&current).unwrap(), scene);
    }
}
