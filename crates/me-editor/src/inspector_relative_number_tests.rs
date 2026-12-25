use super::*;

#[test]
fn mixed_positions_keep_offsets_and_undo_as_one_edit() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    p.app.world.get_mut::<LocalTransform>(a).unwrap().translation = [-3.0, 7.0, 1.0];
    p.app.world.get_mut::<LocalTransform>(b).unwrap().translation = [5.0, 8.0, 2.0];
    select(&mut p, &[a, b]);
    let positions = |p: &Probe| [a, b].map(|e| p.transform(e).translation);
    let before = positions(&p);
    enter(&mut p, "Scrub_Pos_X", "+=2");
    assert_eq!(positions(&p), [[-1.0, 7.0, 1.0], [7.0, 8.0, 2.0]]);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(positions(&p), before);
    p.redo();
    enter(&mut p, "Scrub_Pos_X", "*=1.5");
    enter(&mut p, "Scrub_Pos_X", "-=0.5");
    enter(&mut p, "Scrub_Pos_X", "/=2");
    assert_eq!(positions(&p), [[-1.0, 7.0, 1.0], [5.0, 8.0, 2.0]]);
    enter(&mut p, "Scrub_Pos_X", "-2.5e-1");
    assert_eq!(positions(&p), [[-0.25, 7.0, 1.0], [-0.25, 8.0, 2.0]]);
}

#[test]
fn invalid_operands_and_partial_overflow_never_commit() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    for (e, intensity) in [(a, 1.0), (b, 8.0)] {
        p.app.world.entity_mut(e).insert(PointLight { intensity, ..Default::default() });
    }
    select(&mut p, &[a, b]);
    let id = "Slider_LightIntensity_Val";
    let lights = |p: &Probe| [a, b].map(|e| p.app.world.get::<PointLight>(e).unwrap().intensity);
    for expr in ["/=0", "/=-0", "*=2x3", "+=1e999", "*=1e38"] {
        enter(&mut p, id, expr);
        assert_eq!(lights(&p), [1.0, 8.0], "{expr}");
        assert_eq!(p.history(), (0, 0));
        if p.state.focused_input == crate::state::FocusedInput::InspectorNumber { p.tap(KeyCode::Escape); }
        assert_eq!(p.state.inspected_entities(), &[a, b], "{expr}");
    }
    enter(&mut p, id, "*=1e1");
    assert_eq!(lights(&p), [10.0, 80.0]);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(lights(&p), [1.0, 8.0]);
}

#[test]
fn material_and_clip_planes_apply_each_objects_own_limits() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    for (e, metallic, far) in [(a, 0.25, 1.0), (b, 0.75, 20.0)] {
        p.app.world.entity_mut(e).insert((MeshRenderer { metallic, ..Default::default() }, Camera3D { near: 0.5, far, ..Default::default() }));
    }
    select(&mut p, &[a, b]);
    enter(&mut p, "Slider_Metallic_Val", "*=2");
    assert_eq!([a, b].map(|e| p.app.world.get::<MeshRenderer>(e).unwrap().metallic), [0.5, 1.0]);
    enter(&mut p, "Slider_CamNear_Val", "+=2");
    assert_eq!([a, b].map(|e| p.app.world.get::<Camera3D>(e).unwrap().near), [0.99, 2.5]);
    assert_eq!(p.history(), (2, 0));
}

#[test]
fn single_collider_uses_the_same_operand_rules_and_allows_correction() {
    for flat in [false, true] {
        let mut p = Probe::empty(320.0);
        let e = p.entity;
        let id = if flat {
            p.app.world.entity_mut(e).insert(Collider2D { shape: ColliderShape2D::Ball { radius: 1.5 }, ..Default::default() });
            "CanvasEdit_P2_Radius_0"
        } else {
            p.app.world.entity_mut(e).insert(Collider3D { shape: ColliderShape3D::Ball { radius: 1.5 }, ..Default::default() });
            "Input_Col3dRadius"
        };
        enter(&mut p, id, "-=2");
        assert_eq!(p.history(), (0, 0));
        p.replace_number("/=2");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        if flat { assert_eq!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::Ball { radius: 0.75 }); }
        else { assert_eq!(p.app.world.get::<Collider3D>(e).unwrap().shape, ColliderShape3D::Ball { radius: 0.75 }); }
    }
}

#[test]
fn collider_radius_rejects_entire_selection_if_one_result_is_invalid() {
    for flat in [false, true] {
        let mut p = Probe::empty(320.0);
        let (a, b) = (p.entity, p.object("Other"));
        for (e, radius) in [(a, 3.0), (b, 0.5)] {
            if flat { p.app.world.entity_mut(e).insert(Collider2D { shape: ColliderShape2D::Ball { radius }, ..Default::default() }); }
            else { p.app.world.entity_mut(e).insert(Collider3D { shape: ColliderShape3D::Ball { radius }, ..Default::default() }); }
        }
        select(&mut p, &[a, b]);
        let id = if flat { "Scrub_Multi_P2_Radius_0_Val" } else { "Scrub_Multi_Input_Col3dRadius_Val" };
        let radii = |p: &Probe| [a, b].map(|e| {
            if flat {
                let ColliderShape2D::Ball { radius } = p.app.world.get::<Collider2D>(e).unwrap().shape else { panic!() };
                radius
            } else {
                let ColliderShape3D::Ball { radius } = p.app.world.get::<Collider3D>(e).unwrap().shape else { panic!() };
                radius
            }
        });
        enter(&mut p, id, "-=1");
        assert_eq!(radii(&p), [3.0, 0.5]);
        assert_eq!(p.history(), (0, 0));
        enter(&mut p, id, "/=2");
        assert_eq!(radii(&p), [1.5, 0.25]);
        assert_eq!(p.history(), (1, 0));
        p.undo();
        assert_eq!(radii(&p), [3.0, 0.5]);
    }
}
