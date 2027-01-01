use super::*;
use me_anim::{
    AnimationEvent3D, AnimatorLayer3D, AnimatorMask3D, AnimatorStateNode, LayerBlendMode3D, SkinAnimationEvents3D,
};
use me_asset::gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedJoint, CookedJointTrack};
use me_script::{ScriptHostAdapter, ScriptRuntimeCommand};

fn assert_mat4(actual: Mat4, expected: Mat4) {
    for (a, e) in actual.to_cols_array().into_iter().zip(expected.to_cols_array()) {
        assert!((a - e).abs() < 1e-4, "matrix mismatch: {actual:?} vs {expected:?}");
    }
}

fn translation_track(joint_index: usize, value: [f32; 3]) -> CookedJointTrack {
    CookedJointTrack {
        joint_index,
        translation: Some(CookedAnimChannel {
            interpolation: CookedAnimInterpolation::Linear,
            times: vec![0.0, 1.0],
            values: vec![value, value],
        }),
        rotation: None,
        scale: None,
    }
}

fn clip(index: usize, name: &str, tracks: Vec<CookedJointTrack>) -> CookedAnimClip {
    CookedAnimClip { source_animation_index: index, name: name.into(), duration: 1.0, tracks, cubic_spline_downgraded: false, morph_tracks: Vec::new() }
}

fn rig_fixture() -> (Fixture, ModelSource, App) {
    let fixture = Fixture::new();
    let source = fixture.model("MultiLayerRig", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
    let mut cooked = load_gltf_import(&mut app.world, &fixture.0, &source, 0).unwrap();
    let skin = Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap();
    let base_joint = skin.joints[0].clone();
    skin.joints[0].name = "Root".into();
    skin.joints.push(CookedJoint { name: "Arm".into(), parent: Some(0), ..base_joint.clone() });
    skin.joints.push(CookedJoint { name: "Leg".into(), parent: Some(0), ..base_joint });
    skin.clips = vec![
        clip(0, "Base", vec![translation_track(1, [1.0, 0.0, 0.0]), translation_track(2, [0.0, 0.0, 3.0])]),
        clip(1, "Wave", vec![translation_track(1, [5.0, 0.0, 0.0]), translation_track(2, [9.0, 9.0, 9.0])]),
        clip(2, "Pulse", vec![translation_track(1, [0.0, 2.0, 0.0])]),
    ];
    stage_gltf_import(&mut app.world, &fixture.0, &source, 0, cooked);
    (fixture, source, app)
}

fn multi_layer_controller(override_weight: f32, additive_weight: f32) -> AnimatorController {
    let mut ctrl = AnimatorController::idle();
    ctrl.states[0].motion = "Base".into();
    ctrl.states[0].events_3d = vec![AnimationEvent3D { tick: 250, slot: 0, function: "base_step".into(), param: Default::default() }];

    let mut wave = AnimatorStateNode::empty("WaveState".into(), [0.0; 2]);
    wave.motion = "Wave".into();
    wave.events_3d = vec![AnimationEvent3D { tick: 250, slot: 0, function: "wave_step".into(), param: Default::default() }];

    let mut pulse = AnimatorStateNode::empty("PulseState".into(), [0.0; 2]);
    pulse.motion = "Pulse".into();
    pulse.events_3d = vec![AnimationEvent3D { tick: 250, slot: 0, function: "pulse_step".into(), param: Default::default() }];

    ctrl.layers_3d = vec![
        AnimatorLayer3D {
            name: "Upper".into(),
            weight: override_weight,
            blend_mode: LayerBlendMode3D::Override,
            mask: Some(AnimatorMask3D { roots: vec!["Root/Arm".into()], inverted: false }),
            default_state: "WaveState".into(),
            states: vec![wave],
            transitions: Vec::new(),
            sub_state_machine_3d: None,
        },
        AnimatorLayer3D {
            name: "AdditivePulse".into(),
            weight: additive_weight,
            blend_mode: LayerBlendMode3D::Additive,
            mask: None,
            default_state: "PulseState".into(),
            states: vec![pulse],
            transitions: Vec::new(),
            sub_state_machine_3d: None,
        },
    ];
    ctrl
}

#[test]
fn headless_skin_matrices_match_override_mask_additive_and_script_weights() {
    let (fixture, source, mut app) = rig_fixture();
    let baseline_ent = app.world.spawn((LocalTransform::IDENTITY, binding(&source, 0.0), multi_layer_controller(0.0, 0.0))).id();
    let layered_ent = app.world.spawn((LocalTransform::IDENTITY, binding(&source, 0.0), multi_layer_controller(0.5, 1.0))).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));

    // Compare against base-only entity after a fixed step.
    app.tick_fixed_once();
    let base_skin = app.world.get::<SkinMatrices>(baseline_ent).unwrap();
    let layered_skin = app.world.get::<SkinMatrices>(layered_ent).unwrap();
    // Root and masked-out Leg must match base matrices identically.
    assert_mat4(layered_skin.model_space[0], base_skin.model_space[0]);
    assert_mat4(layered_skin.model_space[2], base_skin.model_space[2]);
    assert_eq!(layered_skin.palette[2].cols, base_skin.palette[2].cols);
    // Arm: lerp(1.0, 5.0, 0.5) = 3.0 on X, plus additive +2.0 on Y.
    assert_mat4(layered_skin.model_space[1], Mat4::from_translation(Vec3::new(3.0, 2.0, 0.0)));
    assert_mat4(Mat4::from_cols_array_2d(&layered_skin.palette[1].cols), Mat4::from_translation(Vec3::new(3.0, 2.0, 0.0)));

    // Events emitted from every layer arrive in deterministic layer order (0, 1, 2).
    let events: Vec<(Entity, usize, &str)> = app.world.resource::<SkinAnimationEvents3D>().0.iter()
        .map(|ev| (ev.player, ev.layer_index, ev.marker.function.as_str())).collect();
    assert!(events.contains(&(layered_ent, 0, "base_step")));
    assert!(events.contains(&(layered_ent, 1, "wave_step")));
    assert!(events.contains(&(layered_ent, 2, "pulse_step")));
    let layered_order: Vec<(usize, &str)> = events.into_iter().filter(|(e, _, _)| *e == layered_ent).map(|(_, l, f)| (l, f)).collect();
    assert_eq!(layered_order, vec![(0, "base_step"), (1, "wave_step"), (2, "pulse_step")]);

    // Script setLayerWeight overrides runtime weight without changing authored asset weight.
    crate::SceneScriptHost.apply_runtime_command(&mut app.world, layered_ent, ScriptRuntimeCommand::AnimatorControllerLayerWeight { layer_index: 0, weight: 0.0 });
    crate::SceneScriptHost.apply_runtime_command(&mut app.world, layered_ent, ScriptRuntimeCommand::AnimatorControllerLayerWeight { layer_index: 1, weight: 1.0 });
    crate::SceneScriptHost.apply_runtime_command(&mut app.world, layered_ent, ScriptRuntimeCommand::AnimatorControllerLayerWeight { layer_index: 2, weight: 0.25 });
    app.tick_fixed_once();
    let updated = app.world.get::<SkinMatrices>(layered_ent).unwrap();
    // Arm: full Wave (5.0 X) + 0.25 * Pulse (0.5 Y).
    assert_mat4(updated.model_space[1], Mat4::from_translation(Vec3::new(5.0, 0.5, 0.0)));
    let authored = app.world.get::<AnimatorController>(layered_ent).unwrap();
    assert_eq!(authored.layers_3d[0].weight, 0.5);
    assert_eq!(authored.layers_3d[1].weight, 1.0);

    // Scene RON & binary round-trip preserves layers_3d.
    let doc = capture_scene_document(&mut app.world, "MultiLayer");
    let ron_text = ron::to_string(&doc).unwrap();
    assert!(ron_text.contains("layers_3d"));
    let ron_loaded = crate::format::decode_scene_ron(&ron_text).unwrap();
    assert_eq!(ron_loaded, doc);
    let bin = crate::format::encode_scene_bin(&doc).unwrap();
    assert!(bin.starts_with(crate::format::SCENE_BIN_MAGIC));
    assert_eq!(crate::format::decode_scene_bin(&bin).unwrap(), doc);
}
