use super::*;
use me_physics::{Collider2D, OneWayPlatform2D, RigidBody2D, RigidBodyInterpolation2D};
use me_render::{Light2D, Light2DKind, LineRenderer2D};
use me_vfx::{ParticleCollision2D, ParticleSystem2D};

fn editor(kind: Light2DKind) -> Editor {
    let mut app = crate::build_editor_app(true);
    let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("2D Template".into()))).id();
    app.world.spawn((LocalTransform::IDENTITY, ParentEntity(template), SceneName("2D Member".into()),
        Light2D { kind, ..Default::default() }, RigidBody2D::default(), Collider2D::default(), OneWayPlatform2D::default(),
        ParticleSystem2D::default(), LineRenderer2D::default()));
    let mut e = Editor::with_template(app, template);
    e.state.scene_is_2d = true;
    e
}

fn jump_from_member(e: &mut Editor, key: &str, control: &str) -> UiTree {
    assert_eq!(e.state.inspected_entity(), Some(e.member));
    e.click("PrefabOverridesBtn");
    e.tree(360.0);
    let id = inspector_prefab_popup::item_id(&e.app, e.member, key);
    assert!(e.state.prefab_ui.popup_rows.borrow().iter().any(|(item, _)| item == &id));
    focus(&mut e.state, id);
    e.press(KeyCode::Enter, false);
    let tree = e.tree(230.0);
    assert_eq!(prefab_ops::keyboard_target(&e.state).as_deref(), Some(control), "{key}");
    let rect = find_rect(&tree, control).unwrap();
    let body = find_rect(&tree, "InspectorBody").unwrap();
    assert!(rect.y >= body.y - 1.0 && rect.y + rect.height <= body.y + body.height + 1.0, "{key} not revealed");
    tree
}

#[test]
fn prefab_locates_light_height_and_body_interpolation_when_editable_or_readonly() {
    const HEIGHT: &str = "light_2d.height";
    const INTERPOLATION: &str = "rigid_body_2d.interpolation";
    let mut e = editor(Light2DKind::Point);
    e.edit(HEIGHT, &2.0_f32);
    e.edit(INTERPOLATION, &RigidBodyInterpolation2D::Interpolate);
    e.state.canvas_fields_folded.insert("Fold_Light2D".into());
    e.jump(HEIGHT, "Slider_Light2dHeight");
    assert!(!e.state.canvas_fields_folded.contains("Fold_Light2D"));
    e.state.canvas_fields_folded.insert("P2FoldBody".into());
    let tree = e.jump(INTERPOLATION, "P2Interpolation");
    assert!(!e.state.canvas_fields_folded.contains("P2FoldBody"));
    e.click_control(&tree, "P2Interpolation", MouseButton::Right);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some(INTERPOLATION));
    let before = e.history();
    e.press(KeyCode::Enter, false);
    assert_eq!(e.history(), before + 1);
    assert_eq!(e.app.world.get::<RigidBody2D>(e.member).unwrap().interpolation, RigidBodyInterpolation2D::None);
    assert_eq!(e.app.world.get::<Light2D>(e.member).unwrap().height, 2.0);

    e.edit(INTERPOLATION, &RigidBodyInterpolation2D::Interpolate);
    e.edit("rigid_body_2d.enabled", &false);
    let tree = e.jump(INTERPOLATION, "RevertField_rigid_body_2d.interpolation");
    assert!(find_rect(&tree, "P2Interpolation::readonly").is_some());
    e.press(KeyCode::Enter, false);
    assert!(!e.app.world.get::<RigidBody2D>(e.member).unwrap().enabled);
    assert_eq!(e.app.world.get::<RigidBody2D>(e.member).unwrap().interpolation, RigidBodyInterpolation2D::None);

    let mut e = editor(Light2DKind::Global);
    e.edit(HEIGHT, &2.0_f32);
    let tree = e.jump(HEIGHT, "RevertField_light_2d.height");
    assert!(find_rect(&tree, "Light2dHeightReadonly").is_some());
    assert!(find_rect(&tree, "Slider_Light2dHeight").is_none());
    e.press(KeyCode::Enter, false);
    let light = e.app.world.get::<Light2D>(e.member).unwrap();
    assert_eq!(light.kind, Light2DKind::Global);
    assert_eq!(light.height, Light2D::default().height);
}

#[test]
fn prefab_locates_particle_collision_and_one_way_platform_fields() {
    const COLLISION: &str = "particle_system_2d.collision";
    let mut e = editor(Light2DKind::Point);
    e.edit(COLLISION, &ParticleCollision2D { restitution: 0.8, ..Default::default() });
    e.state.particle_inspector.set_component_open(false);
    let tree = jump_from_member(&mut e, COLLISION, "Particle2DCollisionEnabled");
    assert!(find_rect(&tree, "Particle2DFoldCollision::body").is_some());
    assert!(find_rect(&tree, "Particle2DFoldSubEmitters::body").is_none());
    e.click_control(&tree, "Particle2DCollisionEnabled", MouseButton::Right);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some(COLLISION));
    e.press(KeyCode::Enter, false);
    assert_eq!(e.app.world.get::<ParticleSystem2D>(e.member).unwrap().collision, ParticleCollision2D::default());

    let up = "one_way_platform_2d.local_up";
    let arc = "one_way_platform_2d.surface_arc_deg";
    let penetration = "one_way_platform_2d.max_penetration";
    let enabled = "one_way_platform_2d.enabled";
    e.edit(up, &[1.0_f32, 0.0]);
    e.edit(arc, &90.0_f32);
    e.edit(penetration, &0.25_f32);
    e.state.canvas_fields_folded.insert("P2FoldOneWay".into());
    e.jump(up, "CanvasEdit_P2_OneWayUp_0");
    e.jump(arc, "CanvasEdit_P2_OneWayArc_0");
    e.jump(penetration, "CanvasEdit_P2_OneWayPenetration_0");

    e.edit(enabled, &false);
    e.jump(enabled, "P2OneWayEnabled");
    e.jump(arc, "RevertField_one_way_platform_2d.surface_arc_deg");
    e.press(KeyCode::Enter, false);
    let value = e.app.world.get::<OneWayPlatform2D>(e.member).unwrap();
    assert_eq!((value.enabled, value.local_up, value.max_penetration), (false, [1.0, 0.0], 0.25));
    assert_eq!(value.surface_arc_deg, OneWayPlatform2D::default().surface_arc_deg);
    assert_eq!(e.app.world.get::<OneWayPlatform2D>(e.peer), Some(&OneWayPlatform2D::default()));
}

#[test]
fn prefab_locates_all_line_renderer_fields_and_reverts_empty_points_only() {
    let mut e = editor(Light2DKind::Point);
    e.edit("line_renderer_2d.enabled", &false);
    e.edit("line_renderer_2d.closed", &true);
    e.edit("line_renderer_2d.width", &0.75_f32);
    e.edit("line_renderer_2d.color", &[0.5_f32, 0.4, 0.3, 0.2]);
    e.edit("line_renderer_2d.sorting_layer", &"Foreground");
    e.edit("line_renderer_2d.order_in_layer", &3_i32);
    e.edit("line_renderer_2d.points", &Vec::<[f32; 2]>::new());
    for (field, control) in [
        ("enabled", "Line2DEnabled"), ("closed", "Line2DClosed"), ("width", "Line2DWidth"), ("color", "Line2DColor"),
        ("sorting_layer", "Line2DLayer"), ("order_in_layer", "Line2DOrder"),
    ] {
        e.state.line_renderer_2d.collapsed_for = Some(e.member);
        let key = format!("line_renderer_2d.{field}");
        let tree = jump_from_member(&mut e, &key, control);
        assert_eq!(e.state.line_renderer_2d.collapsed_for, None);
        assert!(find_rect(&tree, &format!("RevertField_{key}")).is_some(), "{key}");
    }
    e.state.line_renderer_2d.collapsed_for = Some(e.member);
    let tree = jump_from_member(&mut e, "line_renderer_2d.points", "Line2DEditPoints");
    assert!(find_rect(&tree, "Line2DNoPoints").is_some());
    assert!(find_rect(&tree, "RevertField_line_renderer_2d.points").is_some());
    e.click_control(&tree, "Line2DEditPoints", MouseButton::Right);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some("line_renderer_2d.points"));
    let before = e.history();
    e.press(KeyCode::Enter, false);
    assert_eq!(e.history(), before + 1);
    let line = e.app.world.get::<LineRenderer2D>(e.member).unwrap();
    assert_eq!(line.points, LineRenderer2D::default().points);
    assert_eq!((line.enabled, line.closed, line.width, line.color, line.sorting_layer.as_str(), line.order_in_layer),
        (false, true, 0.75, [0.5, 0.4, 0.3, 0.2], "Foreground", 3));
    assert_eq!(e.app.world.get::<LineRenderer2D>(e.peer), Some(&LineRenderer2D::default()));
}
