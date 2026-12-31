use super::*;

fn cartesian_fixture(edit: impl FnOnce(&mut AnimatorController)) -> Fixture {
    use me_anim::controller::{AnimatorParam, BlendTree2DFreeformCartesian, BlendTreeDirection2D};
    Fixture::new(true, Some(0.0), |graph| {
        graph.parameters.push(AnimatorParam { name: "MoveY".into(), value: AnimatorParamValue::Float(0.0) });
        let mut clips: Vec<_> = graph.states[0].blend_tree_1d.take().unwrap().children.into_iter().map(|child| child.clip).collect();
        clips.push(graph.states[1].motion_2d.clone().unwrap());
        graph.states[0].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian {
            parameter_x: "MoveX".into(), parameter_y: "MoveY".into(),
            points: [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().zip(clips)
                .map(|((x, y), clip)| BlendTreeDirection2D { x, y, clip }).collect(),
        });
        graph.transitions[0].exit_time = 0.5;
        edit(graph);
    })
}

#[test]
fn cartesian_runtime_blends_four_positive_points_and_uses_first_reference_clock() {
    let mut fixture = cartesian_fixture(|_| {});
    fixture.initial();
    fixture.split_pose(50.0, 0.625, 1, 0.6875, 1);
    fixture.events(&["A0"]);
    let tree = &fixture.frame().trees[0];
    assert_eq!(tree.children.iter().map(|point| (point.index, point.direction, point.weight, point.dominant)).collect::<Vec<_>>(),
        [(0, Some([-1.0, -1.0]), 0.25, true), (1, Some([1.0, -1.0]), 0.25, false),
            (2, Some([-1.0, 1.0]), 0.25, false), (3, Some([1.0, 1.0]), 0.25, false)]);

    fixture.set(|graph| { graph.set_float("MoveX", f32::NAN); graph.parameters.retain(|param| param.name != "MoveY"); });
    fixture.tick();
    fixture.split_pose(50.75, 0.625, 1, 0.6875, 1);
    let xy = fixture.frame().trees[0].directional.as_ref().unwrap();
    assert_eq!(xy.effective, [0.0, 0.0]);
    assert_eq!(xy.fallback, [true, true]);
    fixture.tick();
    fixture.events(&["A2"]);

    fixture.set(|graph| {
        graph.set_float("MoveX", 1.0);
        graph.parameters.push(me_anim::controller::AnimatorParam { name: "MoveY".into(), value: AnimatorParamValue::Float(-1.0) });
        graph.set_bool("Go", true);
    });
    fixture.tick();
    fixture.pose(23.0, 0.5, 2);
    near(f64::from(fixture.frame().normalized_time), 3.0 / 8.0);
    assert!(fixture.frame().trees[0].children[1].dominant);
    fixture.tick();
    assert_eq!(fixture.frame().state, "StopClip");
    assert_eq!(fixture.frame().transition.started, Some(0));
    assert_eq!(fixture.frame().trees[0].role, BlendTreeRole2D::Source);
    fixture.events(&["B4", "D0"]);
}

#[test]
fn cartesian_runtime_preflights_all_reachable_points_and_reports_missing_clip() {
    let fixture = cartesian_fixture(|_| {});
    let assets = fixture.runtime().assets();
    let AnimationDriver2D::Animator(reference) = &fixture.app.world.get::<AnimationPlayer2D>(fixture.player).unwrap().driver else { unreachable!() };
    let clips = reachable_clips(assets.controller(reference).unwrap());
    assert_eq!(clips.iter().take(4).map(|clip| clip.path.as_str()).collect::<Vec<_>>(),
        ["assets/A.anim2d.ron", "assets/B.anim2d.ron", "assets/C.anim2d.ron", "assets/D.anim2d.ron"]);
    assert!(assets.validate_packaged_motions().is_ok());
    let fourth_sprite = assets.sprite_references().iter().find(|reference| reference.slice_id == 4).unwrap();
    let error = assets.sprite_preflight_error(fourth_sprite, "test failure");
    assert!(error.contains("blend_tree_2d_cartesian.points[3].clip"), "{error}");

    let mut fixture = cartesian_fixture(|graph| {
        let state = &mut graph.states[0];
        let points = &mut state.blend_tree_2d_cartesian.as_mut().unwrap().points;
        state.motion_2d = Some(points[1].clip.clone());
        points[3].clip.guid = AssetGuid::from_hash(b"missing-cartesian-clip");
    });
    fixture.initial();
    fixture.events(&["B0"]);
    fixture.pose(20.0, 0.5, 2);
    assert!(fixture.frame().trees.is_empty());
    let error = fixture.runtime().assets().validate_packaged_motions().unwrap_err();
    assert!(error.contains("blend_tree_2d_cartesian: points[3].clip") && error.contains("assets/D.anim2d.ron")
        && error.contains(&AssetGuid::from_hash(b"missing-cartesian-clip").to_string()), "{error}");
}
