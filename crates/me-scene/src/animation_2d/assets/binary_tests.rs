use super::{LoadedController2D, encode_controller_bin};
use me_anim::controller::{
    AnimationEvent3D, AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode,
    BlendTree1D, BlendTree2DFreeformCartesian, BlendTree3D, BlendTreeDirection2D,
    OverrideLayer2D,
};

#[test]
fn mebin02_controller_round_trips_2d_override_and_3d_extensions() {
    let mut controller = AnimatorController::idle();
    controller.controller_name = "CurrentController".into();
    controller.parameters.push(AnimatorParam {
        name: "Speed".into(),
        value: AnimatorParamValue::Float(0.25),
    });
    controller.parameters.push(AnimatorParam {
        name: "AxisY".into(),
        value: AnimatorParamValue::Float(0.0),
    });
    controller.states.push(AnimatorStateNode::empty("Run".into(), [120.0, 92.0]));
    controller.states[0].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian {
        parameter_x: "Speed".into(),
        parameter_y: "AxisY".into(),
        points: vec![
            BlendTreeDirection2D {
                x: 0.0,
                y: 0.0,
                clip: me_anim::anim2d::ClipRef { guid: Default::default(), path: "a.anim2d.ron".into() },
            },
            BlendTreeDirection2D {
                x: 1.0,
                y: 0.0,
                clip: me_anim::anim2d::ClipRef { guid: Default::default(), path: "b.anim2d.ron".into() },
            },
        ],
    });
    controller.override_layer_2d = Some(OverrideLayer2D {
        weight: 0.625,
        default_state: "Idle".into(),
        states: vec![AnimatorStateNode::empty("Idle".into(), [0.0; 2])],
        transitions: Vec::new(),
    });
    let bytes = encode_controller_bin(&controller).unwrap();
    assert!(bytes.starts_with(b"MEBIN02\0"));
    assert_eq!(LoadedController2D::parse_bytes(&bytes).unwrap().value, controller);
    assert!(LoadedController2D::parse_bytes(&bytes[..bytes.len() / 2]).is_err());

    let mut ctrl_3d = AnimatorController::idle();
    ctrl_3d.states[0].events_3d.push(AnimationEvent3D {
        tick: 2,
        slot: 0,
        function: "Footstep".into(),
        param: Default::default(),
    });
    ctrl_3d.states[0].blend_tree_3d = Some(Box::new(BlendTree3D::Linear(BlendTree1D {
        parameter: "Speed".into(),
        children: Vec::new(),
    })));
    let bytes_3d = encode_controller_bin(&ctrl_3d).unwrap();
    assert!(bytes_3d.starts_with(b"MEBIN02\0"));
    assert_eq!(LoadedController2D::parse_bytes(&bytes_3d).unwrap().value, ctrl_3d);
}

#[test]
fn controller_binary_rejects_legacy_mebin01_header() {
    assert!(LoadedController2D::parse_bytes(b"MEBIN01\0").is_err());
}
