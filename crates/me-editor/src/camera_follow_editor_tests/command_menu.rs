use super::*;

#[test]
fn camera_follow_menu_pins_aligns_resets_and_removes_only_its_owner() {
    use crate::inspector_camera_follow_2d::{MENU, picker::menu_entries};
    let mut ed = Editor::new();
    let camera = ed.named("Follow camera", [1.0, 2.0, 9.0]);
    let other = ed.named("Other camera", [-1.0, -2.0, 4.0]);
    let target = ed.named("Follow target", [10.0, 5.0, 0.0]);
    ed.app.world.entity_mut(target).insert(me_ecs::SceneRecordId(76012));
    let authored = CameraFollow2D { target: RuntimeEntityBinding::Entity { entity: target, stable_id: 76012 },
        offset: [3.0, -2.0], bounds_enabled: false, ..Default::default() };
    for e in [camera, other] {
        ed.app.world.entity_mut(e).insert((crate::canvas_ops::orthographic_camera(), authored.clone()));
    }
    ed.select(Some(camera));
    let dispatch = |ed: &mut Editor, id: &str| {
        assert!(crate::control_actions::handle_unity_command(id, &mut ed.state, &mut ed.app, None), "{id}");
    };
    let before = ed.count();
    dispatch(&mut ed, MENU);
    ed.select(Some(other));
    dispatch(&mut ed, "CamFollow2DCtx_Remove");
    assert_eq!(ed.follow(other), authored);
    assert_eq!(ed.count(), before);
    ed.select(Some(camera));
    dispatch(&mut ed, MENU);
    dispatch(&mut ed, "CamFollow2DCtx_Pin");
    assert_eq!(ed.state.camera_follow.pinned, Some(camera));
    ed.select(Some(other));
    assert_eq!(ed.state.camera_follow.pinned, Some(camera));
    ed.select(Some(camera));
    dispatch(&mut ed, MENU);
    assert!(menu_entries(&ed.state, &ed.app).iter().any(|row| matches!(row,
        crate::menu_engine::MenuEntry::Item { id, checked: true, .. } if id == "CamFollow2DCtx_Pin")));
    dispatch(&mut ed, "CamFollow2DCtx_Pin");
    assert!(ed.state.camera_follow.pinned.is_none());
    assert_eq!(ed.count(), before);
    dispatch(&mut ed, MENU);
    dispatch(&mut ed, "CamFollow2DCtx_AlignNow");
    assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [13.0, 3.0, 9.0]);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Align Camera to Target"));
    assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [1.0, 2.0, 9.0]);
    dispatch(&mut ed, MENU);
    ed.state.locked_entities.insert(camera.to_bits());
    dispatch(&mut ed, "CamFollow2DCtx_Reset");
    assert_eq!(ed.follow(camera), authored);
    ed.state.locked_entities.remove(&camera.to_bits());
    dispatch(&mut ed, MENU);
    dispatch(&mut ed, "CamFollow2DCtx_Reset");
    assert_eq!(ed.follow(camera), CameraFollow2D::default());
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Reset Camera Follow 2D"));
    assert_eq!(ed.follow(camera), authored);
    dispatch(&mut ed, MENU);
    dispatch(&mut ed, "CamFollow2DCtx_Remove");
    assert!(ed.app.world.get::<CameraFollow2D>(camera).is_none());
    assert!(ed.app.world.get::<Camera3D>(camera).is_some());
    assert_eq!(ed.follow(other), authored);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Remove Camera Follow 2D"));
    assert_eq!(ed.follow(camera), authored);
}
