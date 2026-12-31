use super::*;
use me_anim::controller::{AnimatorController, AnimatorParamValue, OverrideLayer2D};

#[test]
fn mscene98_original_preserves_controller_and_rig() {
    // Cooked by the pre-B7 scene writer with a populated Animator and Rig3D.
    let bytes = include_bytes!("fixtures/mscene98-original.bin");
    assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC_V98));
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, scene.schema_version), (98, SCENE_SCHEMA_VERSION));
    let [record] = scene.entities.as_slice() else { panic!("expected one authored entity") };
    assert_eq!((record.stable_id, record.name.as_str()), (1, "LegacyRig"));
    let graph = record.animator_controller.as_ref().unwrap();
    assert_eq!(graph.controller_name, "Baseline3DController");
    assert_eq!(graph.states.iter().map(|state| state.motion.as_str()).collect::<Vec<_>>(), ["LegacyIdle", "LegacyRun"]);
    assert!(graph.states.iter().all(|state| state.blend_tree_2d_cartesian.is_none() && state.blend_tree_3d.is_none() && state.events_3d.is_empty()));
    assert_eq!(graph.parameters[0].value, AnimatorParamValue::Float(0.25));
    assert_eq!(graph.parameters[1].value, AnimatorParamValue::Bool(true));
    assert_eq!(graph.transitions.iter().map(|edge| (edge.from_state.as_str(), edge.to_state.as_str())).collect::<Vec<_>>(), [("Idle", "Run"), ("Run", "Idle")]);
    let rig = record.rig_3d.as_ref().unwrap();
    assert_eq!((rig.layers[0].clip_key.as_str(), rig.layers[0].weight), ("LegacyRun", 0.75));
    assert!(rig.root_motion.as_ref().unwrap().apply_to_transform);
    assert_eq!(rig.two_bone_ik.as_ref().unwrap().weight, 0.625);

    let preview = read_binary_scene_preview(bytes, 1, || false).unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].stable_id, record.stable_id);
    assert!(preview[0].unsupported_mesh_components);
    assert!(read_binary_scene_preview(bytes, 0, || false).is_err());
    let truncated = &bytes[..bytes.len() / 2];
    assert!(decode_scene_bin(truncated).is_err());
    assert!(read_binary_scene_preview(truncated, 1, || false).is_err());
    let upgraded = encode_scene_bin(&scene).unwrap();
    assert!(upgraded.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&upgraded).unwrap(), scene);
}

#[test]
fn mscene98_migrates_nonempty_override_with_empty_3d_extensions() {
    let mut controller = AnimatorController::idle();
    controller.override_layer_2d = Some(OverrideLayer2D { weight: 0.625, default_state: controller.default_state.clone(),
        states: controller.states.clone(), transitions: controller.transitions.clone() });
    let expected = SerializedAnimatorController::from(&controller);
    let mut old = SceneV98 { schema_version: 98, entities: vec![EntityV98 { stable_id: 1,
        animator_controller: Some(expected.clone().try_into().unwrap()), ..Default::default() }], ..Default::default() };
    let encode = |old: &SceneV98| {
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(old).unwrap();
        [binary::SCENE_BIN_MAGIC_V98.as_slice(), payload.as_slice()].concat()
    };
    let upgraded = decode_scene_bin(&encode(&old)).unwrap();
    assert_eq!(upgraded.entities[0].animator_controller.as_ref(), Some(&expected));
    old.schema_version = 97;
    let wrong_version = encode(&old);
    assert!(decode_scene_bin(&wrong_version).is_err());
    assert!(matches!(read_binary_scene_preview(&wrong_version, 1, || false), Err(SceneFormatError::UnsupportedVersion(97))));
}
