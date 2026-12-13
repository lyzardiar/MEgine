use super::*;

fn pinned_menu() -> (Probe, Entity) {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(p.entity);
    let target = p.app.world.spawn((me_scene::SceneName("Hierarchy Owner".into()), LocalTransform::IDENTITY)).id();
    p.state.select_entity(Some(target), &p.app);
    (p, target)
}

#[test]
fn component_top_menu_pinned_inspector_pointer_and_keyboard_use_the_hierarchy_selection() {
    use me_render::{Light2D, ShadowCaster2D, SortingGroup, SpriteIk2D};
    use crate::state::OpenMenu;

    let (mut p, target) = pinned_menu();
    let pinned = p.entity;
    assert!(p.app.world.get::<me_scene::UiImage>(pinned).is_some());
    let before = p.history().0;
    p.click("Menu_Component");
    p.click("MenuSub_comp-ui");
    p.click("Add2D_Image");
    assert_eq!(p.state.open_menu, OpenMenu::None);
    assert!(p.app.world.get::<me_scene::UiImage>(target).is_some());
    assert_eq!(p.state.inspected_entity(), Some(pinned));
    assert_eq!(p.history().0, before + 1);
    assert!(p.state.undo(&mut p.app).is_some());
    assert!(p.app.world.get::<me_scene::UiImage>(target).is_none());
    assert!(p.app.world.get::<me_scene::UiImage>(pinned).is_some());

    macro_rules! add {
        ($id:expr, $component:ty, $key:expr) => {{
            p.click("Menu_Component");
            p.click("MenuSub_comp-render-2d");
            let tree = p.tree();
            let point = center(rect(&tree, $id));
            if $key {
                p.state.menu_navigation.focus = Some($id.into());
                p.tap(KeyCode::Enter);
            } else {
                p.click_point(&tree, point, $id);
            }
            assert!(p.app.world.get::<$component>(target).is_some(), "{}", $id);
            assert!(p.app.world.get::<$component>(pinned).is_none(), "{}", $id);
            assert_eq!(p.history().0, before + 1);
            assert_eq!(p.state.inspected_entity(), Some(pinned));
            assert!(p.state.undo(&mut p.app).is_some());
            assert!(p.app.world.get::<$component>(target).is_none());
        }};
    }
    add!("AddComp_Light2D", Light2D, false);
    add!("AddComp_ShadowCaster2D", ShadowCaster2D, true);
    add!("AddComp_SpriteIk2D", SpriteIk2D, true);
    add!("Add2D_SortingGroup", SortingGroup, false);

    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyL, ModifiersState::empty(), Some("Light 2D"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some("AddComp_Light2D"));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<Light2D>(pinned).is_some());
    assert!(p.app.world.get::<Light2D>(target).is_none());
    assert_eq!(p.state.inspected_entity(), Some(pinned));
}

#[test]
fn component_top_menu_script_picker_freezes_its_target_and_rechecks_the_lock() {
    use crate::state::OpenMenu;
    use me_script::ScriptComponents;

    let (mut p, target) = pinned_menu();
    let before = p.history();
    p.state.select_entity(None, &p.app);
    p.state.open_menu = OpenMenu::Component;
    assert!(crate::control_actions::handle_unity_command("AddComp_Light2D", &mut p.state, &mut p.app, None));
    assert!(p.app.world.get::<me_render::Light2D>(p.entity).is_none());
    assert_eq!(p.history(), before);
    p.state.select_entity(Some(target), &p.app);
    for locked in [true, false] {
        p.click("Menu_Component");
        p.click("ScriptAddMenu");
        assert_eq!(p.state.open_menu, OpenMenu::ScriptAssetPick);
        assert_eq!(p.state.inspected_entity(), Some(p.entity));
        if locked { p.state.locked_entities.insert(target.to_bits()); }
        p.click("AddScript_Empty");
        assert!(p.app.world.get::<ScriptComponents>(p.entity).is_none());
        if locked {
            assert!(p.app.world.get::<ScriptComponents>(target).is_none());
            assert_eq!(p.history(), before);
            p.state.locked_entities.remove(&target.to_bits());
        } else {
            assert_eq!(p.app.world.get::<ScriptComponents>(target).unwrap().slots.len(), 1);
            assert_eq!(p.history().0, before.0 + 1);
        }
    }
}

#[test]
fn component_top_menu_rejects_previous_tree_new_lock_and_reselected_object() {
    use me_render::Light2D;
    let (mut p, target) = pinned_menu();
    let other = p.app.world.spawn((me_scene::SceneName("Changed Selection".into()), LocalTransform::IDENTITY)).id();
    let history = p.history();
    let item = "AddComp_Light2D";
    p.click("Menu_Component");
    p.click("MenuSub_comp-render-2d");
    let old = p.tree();
    let point = center(rect(&old, item));
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.open_menu, crate::state::OpenMenu::None);
    p.click_point(&old, point, item);
    p.click("Menu_Component");
    p.click("MenuSub_comp-render-2d");
    p.click_point(&old, point, item);
    assert_eq!(p.history(), history);
    let latest = p.tree();
    p.state.locked_entities.insert(other.to_bits());
    p.click_point(&latest, center(rect(&latest, item)), item);
    for e in [target, other, p.entity] { assert!(p.app.world.get::<Light2D>(e).is_none()); }
    assert_eq!(p.history(), history);
    assert_eq!(p.state.inspected_entity(), Some(p.entity));
}

#[test]
fn event_trigger_component_search_click_and_enter_each_add_one_undoable_component() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    for keyboard in [true, false] {
        assert!(p.app.world.get::<me_scene::UiEventTrigger>(p.entity).is_none());
        let before = p.history().0;
        p.click("OpenAddCompBtn");
        p.key(KeyCode::KeyE, ModifiersState::empty(), Some("EventTrigger"));
        assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some("Add2D_EventTrigger"));
        if keyboard { p.tap(KeyCode::Enter); } else { p.click("Add2D_EventTrigger"); }
        assert_eq!(p.state.open_menu, crate::state::OpenMenu::None);
        assert!(p.app.world.get::<me_scene::UiEventTrigger>(p.entity).is_some());
        assert_eq!(p.history().0, before + 1);
        assert_eq!(p.state.undo(&mut p.app).as_deref(), Some("Add EventTrigger"));
    }
}

#[test]
fn add_component_native_search_ime_keyboard_and_mouse_share_results() {
    use winit::event::Ime;
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    p.state.game_window_focus(&mut p.app, true);
    p.click("OpenAddCompBtn");
    let tree = p.tree();
    assert!(rect(&tree, "ActivePopoverMenu").width <= rect(&tree, "InspectorBody").width);
    assert_eq!(rect(&tree, crate::component_search::INPUT).height, 24.0);
    p.key(KeyCode::KeyT, ModifiersState::empty(), Some("Trail"));
    p.state.sync_replay_ime(&mut p.app);
    p.state.route_native_ime(&mut p.app, Ime::Preedit(" Renderer 2D".into(), Some((5, 5))));
    p.tap(KeyCode::Enter);
    assert!(crate::workspace::find_rect(&p.tree(), "AddCompSearchInput::preedit").is_some());
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_none());
    p.state.route_native_ime(&mut p.app, Ime::Commit(" Renderer 2D!".into()));
    p.tap(KeyCode::Backspace);
    let tree = p.tree();
    assert!(matches!(&node(&tree, "AddCompSearchInput::value").kind,
        WidgetKind::TextInput { value, .. } if value == "Trail Renderer 2D"));
    assert!(rect(&tree, crate::inspector_panel::trail::ADD).width > 0.0);
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_some());
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_none());

    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyQ, ModifiersState::empty(), Some("old query"));
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert!(crate::workspace::find_rect(&p.tree(), "AddCompSearchInput::selection").is_some());
    p.key(KeyCode::KeyL, ModifiersState::empty(), Some("Line Renderer 2D"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some(crate::inspector_panel::line_renderer_2d::ADD));
    p.click(crate::inspector_panel::line_renderer_2d::ADD);
    assert_ne!(p.state.canvas_controls.focus.as_deref(), Some(crate::component_search::INPUT));
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_some());
}

#[test]
fn add_component_native_search_spot_undo_and_stale_target_guard() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    let other = p.state.selected.unwrap();
    assert_ne!(owner, other);
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("Spot Light"));
    let tree = p.tree();
    let spot = center(rect(&tree, "AddComp_SpotLight"));
    let history = p.history();
    p.state.locked_entities.insert(owner.to_bits());
    p.click_point(&tree, spot, "AddComp_SpotLight");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<me_render::SpotLight>(owner).is_none());
    p.state.locked_entities.remove(&owner.to_bits());
    p.state.inspector_locked = false;
    p.click_point(&tree, spot, "AddComp_SpotLight");
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<me_render::SpotLight>(other).is_none());
    p.state.inspector_locked = true;
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<me_render::SpotLight>(owner), Some(&me_render::SpotLight::default()));
    assert!(p.app.world.get::<me_render::SpotLight>(other).is_none());
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<me_render::SpotLight>(owner).is_none());
    p.state.redo(&mut p.app).unwrap();
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some("Point Light"));
    assert!(crate::component_search::focused(&p.state, &p.app).is_none());
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::PointLight>(owner).is_none());
}

#[test]
fn add_component_native_search_animation_read_only_and_top_menu_target() {
    use me_scene::animation_2d::AnimationPlayer2D;
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    let selected = p.state.selected.unwrap();
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("Animation Player 2D"));
    let tree = p.tree();
    let row = center(rect(&tree, "AddComp_AnimationPlayer2D"));
    let history = p.history();
    p.state.is_paused = true;
    p.click_point(&tree, row, "AddComp_AnimationPlayer2D");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    p.state.is_paused = false;
    p.state.is_playing = true;
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    p.state.is_playing = false;
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<AnimationPlayer2D>(owner).is_some());
    assert!(p.app.world.get::<AnimationPlayer2D>(selected).is_none());
    p.state.open_menu = crate::state::OpenMenu::Component;
    assert!(crate::control_actions::handle_unity_command("AddComp_AnimationPlayer2D", &mut p.state, &mut p.app, None));
    assert!(p.app.world.get::<AnimationPlayer2D>(selected).is_some());
}

#[test]
fn add_component_native_search_stale_highlight_does_not_choose_another_renderer() {
    use crate::inspector_panel::{line_renderer_2d as line, trail};
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyR, ModifiersState::empty(), Some("renderer 2d"));
    for _ in 0..24 {
        if crate::component_search::focused(&p.state, &p.app).as_deref() == Some(trail::ADD) { break; }
        p.tap(KeyCode::ArrowDown);
    }
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some(trail::ADD));
    let tree = p.tree();
    assert!(rect(&tree, trail::ADD).width > 0.0);
    p.app.world.entity_mut(p.entity).insert(me_render::TrailRenderer2D::default());
    let before = p.history();
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), before);
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_none());
    assert!(crate::workspace::find_rect(&p.tree(), line::ADD).is_some());
}
