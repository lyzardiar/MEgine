use super::*;
use crate::inspector_2d::rect_scale::LINK;
use crate::state::FocusedInput;
use me_scene::{PrefabInstanceNode, RectTransform};

const X: &str = "CanvasEdit_RectScaleX";
const Y: &str = "CanvasEdit_RectScaleY";

fn scale(p: &Probe) -> [f32; 3] {
    p.app.world.get::<LocalTransform>(p.entity).unwrap().scale
}

fn enter(p: &mut Probe, field: &str, draft: &str) {
    p.click(field);
    assert_eq!(p.state.focused_input, FocusedInput::InspectorCanvas);
    p.replace_number(draft);
    p.tap(KeyCode::Enter);
}

#[test]
fn rect_scale_click_tab_link_history_and_scene_reopen() {
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let original_rect = *p.app.world.get::<RectTransform>(p.entity).unwrap();
        let initial = [2.0, -3.0, 7.0];
        p.app.world.get_mut::<LocalTransform>(p.entity).unwrap().scale = initial;
        let tree = p.tree();
        let (x, y, link) = (rect(&tree, X), rect(&tree, Y), rect(&tree, LINK));
        let body = rect(&tree, "InspectorBody");
        let rotation = rect(&tree, "CanvasEdit_RectRotZ");
        assert!(x.y >= bottom(rotation) && x.width >= 45.0 && y.width >= 45.0);
        near(x.y, y.y);
        near(center(x)[1], center(link)[1]);
        assert!(x.x >= body.x && x.x + x.width <= y.x && y.x + y.width <= link.x);
        assert!(link.x + link.width <= body.x + body.width);
        let history = p.history().0;
        p.click(X);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("RectScaleY"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some(LINK));
        p.tap(KeyCode::Space);
        assert!(p.state.uniform_scale_lock);
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some("RectScaleY"));
        p.replace_number("6");
        p.tap(KeyCode::Enter);
        assert_eq!(scale(&p), [-4.0, 6.0, 7.0]);
        enter(&mut p, Y, "6.00");
        assert_eq!(p.history().0, history + 1);
        p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
        assert_eq!(scale(&p), initial);
        p.key(KeyCode::KeyY, ModifiersState::CONTROL, None);
        assert_eq!(scale(&p), [-4.0, 6.0, 7.0]);
        assert_eq!(p.app.world.get::<RectTransform>(p.entity), Some(&original_rect));

        let scratch = p.state.project_root.join("tmp/docs-artifacts/editor-wave2/rect-scale");
        std::fs::create_dir_all(&scratch).unwrap();
        let stage = me_project::StagingDir::new(&scratch).unwrap();
        let path = stage.path().join("Scale.mscene.ron");
        p.state.active_scene_path = Some(path.clone());
        p.key(KeyCode::KeyS, ModifiersState::CONTROL, None);
        assert!(path.is_file() && !p.state.scene_dirty, "{}", p.state.status_message);
        p.state.new_2d_scene(&mut p.app);
        p.state.open_scene_document(&path, &mut p.app).unwrap();
        p.state.select_by_name(&mut p.app, "Header_TitleText");
        p.entity = p.state.inspected_entity().unwrap();
        assert_eq!(scale(&p), [-4.0, 6.0, 7.0]);
        assert_eq!(p.app.world.get::<RectTransform>(p.entity), Some(&original_rect));
        p.state.select_by_name(&mut p.app, "HUD_Canvas");
        assert!(p.app.world.get::<me_scene::UiCanvas>(p.state.inspected_entity().unwrap()).is_some());
        assert!(crate::workspace::find_rect(&p.tree(), X).is_none());
    }
}

#[test]
fn rect_scale_invalid_zero_stale_and_locked_drafts_leave_history_clean() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let history = p.history().0;
    enter(&mut p, X, "NaN");
    assert!(crate::workspace::find_rect(&p.tree(), "RectScaleError").is_some());
    p.tap(KeyCode::Tab);
    assert_eq!(p.state.numeric_field.as_deref(), Some("RectScaleX"));
    p.tap(KeyCode::Escape);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    assert_eq!(p.history().0, history);
    p.click(LINK);
    enter(&mut p, X, "0");
    assert!(crate::workspace::find_rect(&p.tree(), "RectScaleError").is_some());
    p.tap(KeyCode::Escape);
    assert_eq!(p.history().0, history);
    p.click(LINK);
    enter(&mut p, X, "0");
    assert_eq!(scale(&p), [0.0, 1.0, 1.0]);
    assert!(crate::workspace::find_rect(&p.tree(), "RectScaleZero").is_some());
    p.click(LINK);
    enter(&mut p, X, "-2");
    assert!(crate::workspace::find_rect(&p.tree(), "RectScaleError").is_some());
    p.tap(KeyCode::Escape);
    p.click(LINK);
    enter(&mut p, X, "-2");
    assert_eq!(scale(&p), [-2.0, 1.0, 1.0]);
    let parent = p.app.world.get::<me_ecs::ParentEntity>(p.entity).unwrap().0;
    p.click(Y);
    p.replace_number("48");
    p.state.locked_entities.insert(parent.to_bits());
    p.tap(KeyCode::Enter);
    assert_eq!(scale(&p), [-2.0, 1.0, 1.0]);
    assert!(matches!(node(&p.tree(), X).kind, WidgetKind::Panel));
    p.state.locked_entities.remove(&parent.to_bits());
    p.click(Y);
    p.replace_number("48");
    p.app.world.get_mut::<LocalTransform>(p.entity).unwrap().scale[1] = 8.0;
    p.tap(KeyCode::Enter);
    assert_eq!(scale(&p), [-2.0, 8.0, 1.0]);
    assert_eq!(p.history().0, history + 2);
}

#[test]
fn rect_scale_creates_revertible_prefab_override_and_native_animation_key() {
    let mut p = Probe::new(368.0, "ActionBtn", Some("assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron"));
    let initial = scale(&p);
    assert_eq!(initial, [1.0; 3]);
    let history = p.history().0;
    enter(&mut p, X, "-2");
    let has_override = |p: &Probe| p.app.world.get::<PrefabInstanceNode>(p.entity).unwrap().overridden_fields.contains("transform.scale");
    assert!(has_override(&p));
    p.click("RevertField_transform.scale");
    assert_eq!(scale(&p), initial);
    assert!(!has_override(&p));
    assert_eq!(p.history().0, history + 2);

    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    let history = p.history().0;
    p.state.tools.tl_auto_key = true;
    enter(&mut p, Y, "-3.5");
    let keys = &p.app.world.get::<me_anim::TimelinePlayer>(p.entity).unwrap().scale_keys;
    assert!(keys.iter().any(|(_, key)| key.to_array() == [1.0, -3.5, 1.0]));
    assert_eq!(p.history().0, history + 1);
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(scale(&p), [1.0; 3]);
    assert!(p.app.world.get::<me_anim::TimelinePlayer>(p.entity).is_none());
}
