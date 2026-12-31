use super::{LoadedController2D, encode_controller_bin};
use me_anim::controller::{AnimationEvent3D, AnimatorParamValue, BlendTree1D, BlendTree3D, OverrideLayer2D};

// Written by the pre-B7 MEBIN01 encoder on 07ddb9a7.
const LEGACY: &[u8] = include_bytes!("fixtures/mebin01-animator-original.bin");

#[test]
fn mebin01_preserves_existing_2d_controller_bytes_and_override() {
    let mut controller = LoadedController2D::parse_bytes(LEGACY).unwrap().value;
    assert_eq!(controller.controller_name, "Legacy2DController");
    assert_eq!(controller.default_state, "Idle");
    assert_eq!(controller.parameters[0].value, AnimatorParamValue::Float(0.25));
    assert_eq!(controller.parameters[1].value, AnimatorParamValue::Bool(true));
    assert_eq!(controller.transitions[0].condition.as_ref().unwrap().param, "LegacySpeed");
    assert_eq!(controller.states.iter().map(|state| state.motion_2d.as_ref().unwrap().path.as_str()).collect::<Vec<_>>(),
        ["assets/LegacyIdle.anim2d.ron", "assets/LegacyRun.anim2d.ron"]);
    assert!(controller.states.iter().all(|state| state.blend_tree_2d_cartesian.is_none() && state.blend_tree_3d.is_none() && state.events_3d.is_empty()));
    assert_eq!(encode_controller_bin(&controller).unwrap().as_slice(), LEGACY);
    assert!(LoadedController2D::parse_bytes(&LEGACY[..LEGACY.len() / 2]).is_err());

    controller.override_layer_2d = Some(OverrideLayer2D { weight: 0.625, default_state: controller.default_state.clone(),
        states: controller.states.clone(), transitions: controller.transitions.clone() });
    controller.current_state = "Run".into();
    controller.state_time = 0.4;
    controller.normalized_time = 0.5;
    controller.active_transition = Some((0, 0.75));
    let bytes = encode_controller_bin(&controller).unwrap();
    assert_eq!(LoadedController2D::parse_bytes(&bytes).unwrap().value, controller);
}

#[test]
fn cartesian_mebin02_controller_loads_through_packaged_path() {
    use me_anim::controller::{AnimatorParam, BlendTree2DFreeformCartesian, BlendTreeDirection2D};
    let mut controller = LoadedController2D::parse_bytes(LEGACY).unwrap().value;
    controller.parameters.push(AnimatorParam { name: "LegacyY".into(), value: AnimatorParamValue::Float(0.0) });
    let points = controller.states.iter().enumerate().map(|(index, state)| BlendTreeDirection2D {
        x: index as f32, y: 0.0, clip: state.motion_2d.clone().unwrap(),
    }).collect();
    controller.states[0].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian {
        parameter_x: "LegacySpeed".into(), parameter_y: "LegacyY".into(), points,
    });
    let bytes = encode_controller_bin(&controller).unwrap();
    assert!(bytes.starts_with(b"MEBIN02\0"));
    assert_eq!(LoadedController2D::parse_bytes(&bytes).unwrap().value, controller);
    assert!(LoadedController2D::parse_bytes(&bytes[..bytes.len() / 2]).is_err());
    controller.states[0].blend_tree_2d_cartesian = None;
    controller.parameters.pop();
    assert_eq!(encode_controller_bin(&controller).unwrap(), LEGACY);
}

#[test]
fn mebin01_rejects_3d_extensions_in_base_and_override_states() {
    let mut controller = LoadedController2D::parse_bytes(LEGACY).unwrap().value;
    controller.states[0].events_3d.push(AnimationEvent3D { tick: 2, slot: 0, function: "Footstep".into(), param: Default::default() });
    assert!(encode_controller_bin(&controller).unwrap_err().contains("state \"Idle\""));
    controller.states[0].events_3d.clear();

    let mut state = controller.states[0].clone();
    state.blend_tree_3d = Some(Box::new(BlendTree3D::Linear(BlendTree1D { parameter: "LegacySpeed".into(), children: Vec::new() })));
    controller.override_layer_2d = Some(OverrideLayer2D { weight: 0.5, default_state: "Idle".into(), states: vec![state], transitions: Vec::new() });
    assert!(encode_controller_bin(&controller).unwrap_err().contains("override_layer_2d"));
}
