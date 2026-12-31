use super::*;
use me_anim::anim2d::{AnimationEventMarker2D, AnimationEventParam2D, ClipRef};
use me_anim::controller::{AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode, BlendTree2DDirectional, BlendTree2DFreeformCartesian, BlendTreeDirection2D, OverrideLayer2D};

fn clip(path: &str) -> ClipRef {
    ClipRef { guid: AssetGuid::ZERO, path: path.into() }
}

fn point(x: f32, y: f32, path: &str) -> BlendTreeDirection2D {
    BlendTreeDirection2D { x, y, clip: clip(path) }
}

fn controller_fixture() -> SerializedAnimatorController {
    let mut controller = AnimatorController::idle();
    controller.parameters = ["MoveX", "MoveY"].into_iter().map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).collect();
    SerializedAnimatorController::from(&controller)
}

fn nested_controller_fixtures() -> [SerializedAnimatorController; 2] {
    let mut graph_2d = controller_fixture();
    graph_2d.states[0].blend_tree_2d_directional = Some(BlendTree2DDirectional { parameter_x: "MoveX".into(), parameter_y: "MoveY".into(),
        directions: vec![point(1.0, 0.0, "assets/WalkEast.anim2d.ron"), point(0.0, 1.0, "assets/WalkNorth.anim2d.ron")], center: None });
    let mut blink = AnimatorStateNode::empty("Blink".into(), [4.0, 8.0]);
    blink.motion_2d = Some(clip("assets/Blink.anim2d.ron"));
    graph_2d.override_layer_2d = Some(OverrideLayer2D { weight: 0.75, default_state: blink.name.clone(), states: vec![blink], transitions: Vec::new() });

    let mut graph_3d = controller_fixture();
    let mut wave = AnimatorStateNode::empty("Wave".into(), [8.0, 12.0]);
    wave.motion = "WaveClip".into();
    wave.events_3d.push(AnimationEventMarker2D { tick: 200, slot: 0, function: "onWave".into(), param: AnimationEventParam2D::Int(3) });
    graph_3d.layers_3d.push(AnimatorLayer3D { name: "Upper body".into(), weight: 0.625, default_state: wave.name.clone(), states: vec![wave], ..Default::default() });
    [graph_2d, graph_3d]
}

fn scene_with_controllers(schema_version: u32, controllers: impl IntoIterator<Item = SerializedAnimatorController>) -> SceneAsset {
    let entities = controllers.into_iter().enumerate().map(|(index, controller)| {
        let mut row: EntityRecord = ron::from_str(r#"(stable_id: 1, name: "Animator", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#).unwrap();
        row.stable_id = index as u64 + 1;
        row.animator_controller = Some(controller);
        row
    }).collect();
    SceneAsset { schema_version, name: "Animator archive".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities }
}

fn assert_upgraded_graphs(scene: &SceneAsset, diagnostics: &SceneLoadDiagnostics, expected: &[SerializedAnimatorController; 2]) {
    assert_eq!((diagnostics.source_schema_version, scene.schema_version), (103, SCENE_SCHEMA_VERSION));
    assert!(diagnostics.upgraded_from_legacy());
    assert_eq!(scene.entities.len(), expected.len());
    for (row, controller) in scene.entities.iter().zip(expected) {
        assert_eq!(row.animator_controller.as_ref(), Some(controller));
    }
}

#[test]
fn animator_v103_binary_migrates_base_override_and_3d_layer_states() {
    let expected = nested_controller_fixtures();
    let old = SceneV103 { schema_version: 103, name: "Legacy Animator".into(), entities: expected.iter().enumerate().map(|(index, controller)| {
        EntityV103 { stable_id: index as u64 + 1, active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            animator_controller: Some(controller.clone().try_into().unwrap()), ..Default::default() }
    }).collect(), ..Default::default() };
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    let bytes = [binary::SCENE_BIN_MAGIC_V103.as_slice(), payload.as_slice()].concat();
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
    assert_upgraded_graphs(&scene, &diagnostics, &expected);
    assert_eq!(read_binary_scene_preview(&bytes, 2, || false).unwrap().len(), 2);
    let current = encode_scene_bin(&scene).unwrap();
    assert!(current.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&current).unwrap(), scene);
}

#[test]
fn animator_v103_ron_defaults_cartesian_fields_in_nested_states() {
    let expected = nested_controller_fixtures();
    let old = scene_with_controllers(103, expected.clone());
    let text = ron::to_string(&old).unwrap();
    assert!(!text.contains("blend_tree_2d_cartesian"));
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_ron_with_diagnostics(&text, &mut diagnostics).unwrap();
    assert_upgraded_graphs(&scene, &diagnostics, &expected);
}

#[test]
fn animator_v103_cartesian_requires_current_binary_layout() {
    let tree = BlendTree2DFreeformCartesian { parameter_x: "MoveX".into(), parameter_y: "MoveY".into(),
        points: vec![point(0.0, 0.0, "assets/Idle.anim2d.ron"), point(1.0, 0.0, "assets/Walk.anim2d.ron")] };
    let mut graph = controller_fixture();
    graph.states[0].blend_tree_2d_cartesian = Some(tree.clone());
    assert!(SerializedAnimatorControllerV98::try_from(graph.clone()).is_err());
    assert!(SerializedAnimatorControllerV99::try_from(graph.clone()).is_err());
    assert!(SerializedAnimatorControllerV101::try_from(graph.clone()).is_err());
    let scene = scene_with_controllers(SCENE_SCHEMA_VERSION, [graph]);
    let current = encode_scene_bin(&scene).unwrap();
    assert!(current.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&current).unwrap().entities[0].animator_controller, scene.entities[0].animator_controller);

    let [mut graph_2d, mut graph_3d] = nested_controller_fixtures();
    graph_2d.override_layer_2d.as_mut().unwrap().states[0].blend_tree_2d_cartesian = Some(tree.clone());
    assert!(SerializedAnimatorControllerV99::try_from(graph_2d.clone()).is_err());
    assert!(SerializedAnimatorControllerV101::try_from(graph_2d).is_err());
    graph_3d.layers_3d[0].states[0].blend_tree_2d_cartesian = Some(tree);
    assert!(SerializedAnimatorControllerV101::try_from(graph_3d).is_err());
}
