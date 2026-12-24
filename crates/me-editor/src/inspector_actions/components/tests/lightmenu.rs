use super::*;
use crate::control_actions::apply_slider_value;
use me_ui::UiTree;

fn inspector(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, 420.0, 1800.0);
    tree.set_root(root);
    tree.compute_layout(420.0, 1800.0);
    tree
}

fn shows(tree: &UiTree, id: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == id)
}

#[test]
fn lightmenu_three_independent_headers_and_context_targets() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((
        LocalTransform::IDENTITY,
        DirectionalLight::default(),
        PointLight::default(),
        SpotLight::default(),
    )).id();
    state.select_entity(Some(owner), &app);
    let rows = [
        ("DirLight", "InspDirLightBody", CompKind::DirectionalLight, "dir_light"),
        ("PointLight", "InspPtLightBody", CompKind::PointLight, "point_light"),
        ("SpotLight", "InspSpotLightBody", CompKind::SpotLight, "spot_light"),
    ];
    let tree = inspector(&state, &app);
    for (suffix, body, kind, key) in rows {
        let title = format!("Fold_{suffix}");
        let menu = format!("CompMenu_{suffix}");
        assert!(shows(&tree, &title) && shows(&tree, &menu) && shows(&tree, body), "{suffix}");
        crate::controls_ctx::dispatch_right_click([32.0, 32.0], &title, &tree, &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::CompContext);
        assert_eq!(state.context_comp, Some(kind));
        assert_eq!(crate::inspector_panel::prefab::component_context_key(&state).as_deref(), Some(key));
        state.close_menus();
        press(&mut state, &mut app, &menu);
        assert_eq!(state.context_comp, Some(kind));
        state.close_menus();
        press(&mut state, &mut app, &title);
        let folded = inspector(&state, &app);
        for (_, other, _, _) in rows {
            assert_eq!(shows(&folded, other), body != other, "{body} vs {other}");
        }
        press(&mut state, &mut app, &title);
    }
}

#[test]
fn lightmenu_spot_commands_respect_pinned_owner_clipboard_and_stale_clicks() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let original = SpotLight { intensity: 9.0, ..Default::default() };
    let pasted = SpotLight { intensity: 36.0, cast_shadows: false, ..Default::default() };
    let target = app.world.spawn((LocalTransform::IDENTITY, original, DirectionalLight::default(), PointLight::default())).id();
    let source = app.world.spawn((LocalTransform::IDENTITY, pasted)).id();
    state.select_entity(Some(target), &app);
    press(&mut state, &mut app, "CompMenu_SpotLight");
    state.select_entity(Some(source), &app);
    let count = history(&app);
    press(&mut state, &mut app, "CompCtx_Remove");
    assert_eq!(app.world.get::<SpotLight>(source), Some(&pasted));
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_Copy");
    assert!(can_paste(&state, CompKind::SpotLight));
    assert!(!can_paste(&state, CompKind::PointLight));
    state.inspector_locked = true;
    state.locked_entity = Some(target);
    press(&mut state, &mut app, "CompMenu_PointLight");
    press(&mut state, &mut app, "CompCtx_Paste");
    assert_eq!(history(&app), count);
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_Paste");
    assert_eq!(history(&app), count + 1);
    assert_eq!(app.world.get::<SpotLight>(target), Some(&pasted));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<SpotLight>(target), Some(&original));
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_Reset");
    assert_eq!(app.world.get::<SpotLight>(target), Some(&SpotLight::default()));
    state.undo(&mut app).unwrap();
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_Remove");
    assert!(app.world.get::<SpotLight>(target).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<SpotLight>(target), Some(&original));
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<SpotLight>(target).is_none());
    assert_eq!(app.world.get::<SpotLight>(source), Some(&pasted));
    assert_eq!(app.world.get::<DirectionalLight>(target).unwrap().intensity, DirectionalLight::default().intensity);
    assert_eq!(app.world.get::<PointLight>(target).unwrap().intensity, PointLight::default().intensity);
}

#[test]
fn lightmenu_spot_slider_releases_over_game_stats_and_cancels_on_escape_or_blur() {
    use crate::controls::{ActiveDrag, EditorInputController};
    use crate::controls_ctx::{find_named_rect, hover_name};
    use me_ui::{FlexDir, UiStyle, WidgetKind};
    use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

    for end in ["release", "escape", "blur", "modal"] {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let original = SpotLight::default();
        let entity = app.world.spawn((LocalTransform::IDENTITY, original)).id();
        state.select_entity(Some(entity), &app);
        state.game_show_stats = true;
        let mut tree = UiTree::new();
        let root = tree.spawn("Workspace", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, ..Default::default() });
        let inspector = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 420.0, 1800.0);
        let game = crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, 500.0, 430.0);
        tree.add_child(root, inspector);
        tree.add_child(root, game);
        tree.set_root(root);
        tree.compute_layout(920.0, 1800.0);

        let slider = find_named_rect(&tree, "Slider_SpotIntensity").unwrap();
        let stats = find_named_rect(&tree, "GameStatsOverlay").unwrap();
        let game = find_named_rect(&tree, "game_view").unwrap();
        let hud = [(stats.x + 10.0).max(game.x + 1.0), (stats.y + 10.0).max(game.y + 1.0)];
        let y = slider.y + slider.height * 0.5;
        let mut input = EditorInputController::default();
        let count = history(&app);
        input.handle_cursor_moved(slider.x + slider.width * 0.25, y, Some(&tree), &mut state, &mut app);
        assert_eq!(hover_name(&tree, input.cursor_px[0], y), "Slider_SpotIntensity");
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        input.handle_cursor_moved(slider.x + slider.width * 0.75, y, Some(&tree), &mut state, &mut app);
        assert_ne!(app.world.get::<SpotLight>(entity).unwrap().intensity, original.intensity);
        assert_eq!(history(&app), count);

        if end == "release" {
            for button in [MouseButton::Right, MouseButton::Middle] {
                input.handle_mouse_button(button, ElementState::Released, &tree, &mut state, &mut app, None);
                assert!(matches!(input.active_drag, Some(ActiveDrag::Slider { .. })));
                assert!(state.prefab_drag.is_some());
                assert_eq!(history(&app), count);
            }
            input.handle_cursor_moved(hud[0], hud[1], Some(&tree), &mut state, &mut app);
            assert_eq!(hover_name(&tree, hud[0], hud[1]), "GameStatsOverlay");
        } else if end == "escape" {
            input.route_key(crate::keyboard::EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
        } else if end == "blur" {
            input.handle_window_focus_lost(&mut state, &mut app);
        } else {
            state.active_modal = crate::state::ActiveModal::SceneSaveAs;
        }
        let preview = *app.world.get::<SpotLight>(entity).unwrap();
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(input.active_drag.is_none() && state.prefab_drag.is_none(), "{end}");
        assert_eq!(history(&app), count + usize::from(end == "release"), "{end}");
        if end == "release" {
            assert_eq!(app.world.get::<SpotLight>(entity), Some(&preview));
            state.undo(&mut app).unwrap();
        }
        assert_eq!(app.world.get::<SpotLight>(entity), Some(&original), "{end}");
    }
}

#[test]
fn lightmenu_spot_cancels_preview_and_rejects_locked_or_playing_edits() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn((LocalTransform::IDENTITY, SpotLight::default())).id();
    state.select_entity(Some(entity), &app);
    let count = history(&app);
    crate::prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_SpotIntensity", 0.33, &mut state, &mut app);
    assert_ne!(app.world.get::<SpotLight>(entity), Some(&SpotLight::default()));
    assert!(crate::prefab_input::finish(&mut app, &mut state, false));
    for playing in [false, true] {
        state.is_playing = playing;
        if playing { state.locked_entities.clear(); } else { state.locked_entities.insert(entity.to_bits()); }
        press(&mut state, &mut app, "CompMenu_SpotLight");
        press(&mut state, &mut app, "CompCtx_Remove");
        press(&mut state, &mut app, "SpotEnabledToggle");
        apply_slider_value("Slider_SpotIntensity", 0.8, &mut state, &mut app);
        assert_eq!(app.world.get::<SpotLight>(entity), Some(&SpotLight::default()));
        assert_eq!(history(&app), count);
    }
}

#[test]
fn lightmenu_linked_spot_drag_revert_and_remove_do_not_touch_peer_or_source() {
    use me_scene::PrefabInstanceNode;
    use std::{fs, path::Path};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let ron = r#"(
        schema_version: 25, name: "Mixed", entities: [(
            stable_id: 10, name: "Mixed", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            dir_light: Some((color: (1.0, 1.0, 1.0), intensity: 2.0, cast_shadows: true)),
            spot_light: Some((intensity: 8.0)),
        )],
    )"#;
    let source = me_asset::create_prefab_asset(project.path(), "assets/Mixed.prefab.ron", ron.as_bytes()).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.path().to_owned(), assets);
    state.new_2d_scene(&mut app);
    state.open_asset(&source.path, &mut app, None);
    let peer = state.selected.unwrap();
    state.open_asset(&source.path, &mut app, None);
    let owner = state.selected.unwrap();
    assert_ne!(peer, owner);
    let marked = |app: &App, key: &str| app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(key);
    let spot = |app: &App, entity| app.world.get::<SpotLight>(entity).map(|light| light.intensity);
    apply_slider_value("Slider_DirLightIntensity", 0.5, &mut state, &mut app);
    assert!(marked(&app, "dir_light.intensity"));
    let count = history(&app);
    crate::prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_SpotIntensity", 0.5, &mut state, &mut app);
    apply_slider_value("Slider_SpotIntensity", 0.75, &mut state, &mut app);
    assert_eq!(spot(&app, owner), Some(75.0));
    assert_eq!(history(&app), count);
    assert!(crate::prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(history(&app), count + 1);
    assert!(marked(&app, "spot_light.intensity"));
    state.undo(&mut app).unwrap();
    assert_eq!(spot(&app, owner), Some(8.0));
    assert!(!marked(&app, "spot_light.intensity"));
    state.redo(&mut app).unwrap();
    assert_eq!(spot(&app, owner), Some(75.0));
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_RevertComp");
    assert_eq!(spot(&app, owner), Some(8.0));
    assert!(marked(&app, "dir_light.intensity"));
    assert!(!marked(&app, "spot_light.intensity"));
    press(&mut state, &mut app, "CompMenu_SpotLight");
    press(&mut state, &mut app, "CompCtx_Remove");
    assert!(marked(&app, "spot_light"));
    assert_eq!(spot(&app, owner), None);
    assert!(shows(&inspector(&state, &app), "PrefabRemovedComp_spot_light"));
    state.undo(&mut app).unwrap();
    assert_eq!(spot(&app, owner), Some(8.0));
    assert!(!marked(&app, "spot_light"));
    assert_eq!(app.world.get::<DirectionalLight>(owner).unwrap().intensity, 5.0);
    assert_eq!(app.world.get::<DirectionalLight>(peer).unwrap().intensity, 2.0);
    assert_eq!(spot(&app, peer), Some(8.0));
    assert_eq!(fs::read_to_string(&source.path).unwrap(), ron);
}
