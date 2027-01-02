use super::*;
use me_ecs::LocalTransform;
use me_scene::{SceneActive, SceneLayer, SceneName, SceneTag};
use me_ui::{UiTree, WidgetKind};

fn collect_text(tree: &UiTree, root: me_ui::UiNodeId) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(n) = tree.get(id) else { continue };
        if let WidgetKind::Label { text, .. } = &n.kind {
            out.push(text.clone());
        }
        stack.extend_from_slice(&n.children);
    }
    out
}

#[test]
fn secondary_locked_inspector_shows_own_values_is_readonly_and_prunes_when_closed() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let e_a = app.world.spawn((
        SceneName("PrimaryA".into()),
        SceneActive(true),
        SceneTag("Player".into()),
        SceneLayer(1),
        LocalTransform { translation: [1.0, 2.0, 3.0], ..LocalTransform::IDENTITY },
        me_ecs::WorldTransform::IDENTITY,
    )).id();
    let e_b = app.world.spawn((
        SceneName("SecondaryB".into()),
        SceneActive(false),
        SceneTag("Enemy".into()),
        SceneLayer(2),
        LocalTransform { translation: [9.0, 8.0, 7.0], ..LocalTransform::IDENTITY },
        me_ecs::WorldTransform::IDENTITY,
        me_render::PointLight::default(),
    )).id();
    state.select_entity(Some(e_b), &app);
    let tab_id = state.dock.add_secondary_inspector("").unwrap();
    assert_eq!(tab_id, "inspector#2");
    assert!(command("InspSecondaryLockBtn_inspector#2", &mut state, &mut app));

    // Change primary selection away from e_b so secondary tab becomes read-only.
    state.select_entity(Some(e_a), &app);
    let mut tree = UiTree::new_reusing_layout();
    let root = crate::inspector_panel::build_inspector_for_tab(&mut tree, &app, &state, "inspector#2", 320.0, 720.0);
    tree.set_root(root);
    tree.compute_layout(320.0, 720.0);

    assert!(tree.find_by_name("InspectorBody_inspector#2").is_some());
    let texts = collect_text(&tree, root);
    assert!(texts.iter().any(|t| t == "SecondaryB"));
    assert!(texts.iter().any(|t| t == "Enemy"));
    assert!(texts.iter().any(|t| t == "Locked Secondary Inspector (read-only)"));
    // Mutating controls inside a locked secondary tab must be neutralized to Panel.
    let add_btn = tree.find_by_name("OpenAddCompBtn").unwrap();
    assert!(matches!(tree.get(add_btn).unwrap().kind, WidgetKind::Panel));
    let name_box = tree.find_by_name("InspEntityName").unwrap();
    assert!(matches!(tree.get(name_box).unwrap().kind, WidgetKind::Panel));

    // Closing the tab prunes stale state.
    let (path, idx) = state.dock.tab_location("inspector#2").unwrap();
    state.dock.close_tab(&path, idx);
    state.inspector_pro.prune_closed(&state.dock);
    assert!(state.inspector_pro.with_secondary("inspector#2", |_| ()).is_none());
}

#[test]
fn debug_and_toolbar_ids_target_explicit_tabs_and_reset_order_works_from_panel_menu() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let tab_id = state.dock.add_secondary_inspector("").unwrap();
    assert_eq!(tab_id, "inspector#2");

    // Primary button toggles primary even when active_tab points at secondary.
    state.inspector_pro.active_tab = "inspector#2".into();
    assert!(command("InspDebugModeBtn", &mut state, &mut app));
    assert!(state.inspector_pro.debug_mode_for("inspector"));
    assert!(!state.inspector_pro.debug_mode_for("inspector#2"));

    assert!(command("InspToolbarDebug_inspector#2", &mut state, &mut app));
    assert!(state.inspector_pro.debug_mode_for("inspector#2"));

    assert!(command("InspSearchBox_inspector#2", &mut state, &mut app));
    assert_eq!(state.inspector_pro.active_tab, "inspector#2");
    state.inspector_pro.search_query_mut("inspector#2").push_str("light");
    assert!(command("InspSearchClear_inspector#2", &mut state, &mut app));
    assert!(state.inspector_pro.search_query_for("inspector#2").is_empty());

    // P1-1: Reset order works directly from panel menu without context_comp.
    let tmp = std::env::temp_dir().join(format!("me_reset_order_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    state.project_root = tmp.clone();
    state.context_comp = None;
    assert!(command("InspPanelMenu_ResetOrder", &mut state, &mut app));
    assert!(state.status_message.contains("reset"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn set_all_folds_updates_legacy_canvas_camera_script_particle_and_line_folds() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let e = app.world.spawn((
        LocalTransform::IDENTITY,
        me_script::ScriptComponents {
            slots: vec![me_script::ScriptSlot { slot_id: 7, ..Default::default() }],
            ..Default::default()
        },
    )).id();
    state.select_entity(Some(e), &app);

    set_all_folds(&mut state, &app, true);
    assert!(state.fold_transform);
    assert!(state.canvas_fields_folded.contains("Fold_UiImage"));
    assert!(state.camera_follow.folded.contains(crate::inspector_camera_follow_2d::FOLD));
    assert!(state.script_ui.folded_slots.contains(&(e, 7)));
    assert!(!state.particle_3d_inspector.folds[0]);
    assert_eq!(state.line_renderer_2d.collapsed_for, Some(e));

    set_all_folds(&mut state, &app, false);
    assert!(!state.fold_transform);
    assert!(CANVAS_FOLD_IDS.iter().all(|id| !state.canvas_fields_folded.contains(id)));
    assert!(state.camera_follow.folded.is_empty());
    assert!(state.script_ui.folded_slots.is_empty());
    assert!(state.particle_3d_inspector.folds[0]);
    assert_eq!(state.line_renderer_2d.collapsed_for, None);
}

#[test]
fn field_context_allows_both_slider_rail_and_val_box_and_vcam_reset_skips_rig_only() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let e = app.world.spawn((
        LocalTransform::IDENTITY,
        me_render::PointLight::default(),
        me_render::VirtualCameraRig2D::default(),
    )).id();
    state.select_entity(Some(e), &app);

    assert!(open_field_context(&mut state, &app, "Slider_LightIntensity", [10.0, 20.0]));
    assert_eq!(
        state.inspector_pro.field_context_target.as_ref().unwrap().property_path,
        "pointLight.intensity"
    );
    assert!(open_field_context(&mut state, &app, "Slider_LightIntensity_Val", [10.0, 20.0]));
    assert_eq!(
        state.inspector_pro.field_context_target.as_ref().unwrap().property_path,
        "pointLight.intensity"
    );

    // P1-5: rig-only entity must not gain a spurious VirtualCamera2D on Reset, nor expose CompMenu_VirtualCamera2D.
    let mut tree = UiTree::new();
    let content = tree.spawn("Content", WidgetKind::Panel, me_ui::UiStyle::default());
    crate::inspector_virtual_camera_2d::build(&mut tree, &app, &state, content, e, 300.0);
    assert!(tree.find_by_name("CompMenu_VirtualCamera2D").is_none());
    assert!(extended_menu::context_action("CompCtx_Reset", &mut state, &mut app, e, CompKind::VirtualCamera2D));
    assert!(app.world.get::<me_render::VirtualCamera2D>(e).is_none());
}

#[test]
fn inspector_ux_overhaul_axis_caps_fields_o1_scroll_and_reorder() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let e = app.world.spawn((
        SceneName("UxHero".into()),
        SceneActive(true),
        LocalTransform::IDENTITY,
        me_ecs::WorldTransform::IDENTITY,
        me_render::MeshRenderer::default(),
        me_render::PointLight::default(),
        me_render::Camera3D::default(),
    )).id();
    state.select_entity(Some(e), &app);

    // 1. Axis cap & property row right-click open FieldContext cleanly.
    assert!(open_field_context(&mut state, &app, "Scrub_Pos_X::ax", [10.0, 20.0]));
    assert_eq!(state.inspector_pro.field_context_target.as_ref().unwrap().property_path, "transform.localPosition.x");
    assert!(open_field_context(&mut state, &app, "Pos_Row", [10.0, 20.0]));
    assert_eq!(state.inspector_pro.field_context_target.as_ref().unwrap().property_path, "transform.localPosition.x");
    assert!(open_field_context(&mut state, &app, "InspTagPick", [10.0, 20.0]));
    assert_eq!(state.inspector_pro.field_context_target.as_ref().unwrap().property_path, "gameObject.tag");
    state.close_menus();

    // 2. Extended slider_row_editable & Wave 12 fields are supported with sensible scrub steps.
    assert!(crate::inspector_actions::fields::supports("W12BtTickInterval_Val"));
    assert!(crate::inspector_actions::fields::supports("Slider_MatAssetAdv_Clearcoat_Val"));
    assert!(crate::inspector_actions::fields::supports("Slider_TerrainMaxLod_Val"));
    assert!(crate::inspector_actions::fields::scrub_step("Slider_CamFar") <= 2.0);
    assert!(crate::insp_widgets::number_control("W12BtTickInterval_Val").is_some());

    // 3. Layout emits RGB X/Y/Z axis caps, overlay scrollbar, real material label, and non-overlapping label split strips.
    crate::inspector_pro::cache::reset_stats();
    let mut tree1 = UiTree::new_reusing_layout();
    let root1 = crate::inspector_panel::build_inspector(&mut tree1, &app, &state, 360.0, 520.0);
    tree1.set_root(root1);
    tree1.compute_layout(360.0, 520.0);
    assert!(tree1.find_by_name("Scrub_Pos_X::ax").is_some());
    assert!(!tree1.get(tree1.find_by_name("Scrub_Pos_X::ax").unwrap()).unwrap().style.hit_test_transparent);
    assert!(tree1.find_by_name("InspectorScrollbar").is_some());
    assert!(tree1.find_by_name("PreviewResizeGrip").is_some());
    let texts = collect_text(&tree1, root1);
    assert!(texts.iter().any(|t| t == "Default Lit (Inline)"));
    assert!(!texts.iter().any(|t| t == "Copy from..."));
    // InspLabelSplit strips must not cover Fold_Transform header.
    let fold_rect = tree1.get(tree1.find_by_name("Fold_Transform").unwrap()).unwrap().computed_rect;
    for (_, node) in tree1.iter() {
        if node.name == crate::panels::inspector_scroll::LABEL_SPLIT_ID {
            let r = node.computed_rect;
            let overlap_y = r.y < fold_rect.y + fold_rect.height && r.y + r.height > fold_rect.y;
            assert!(!overlap_y, "InspLabelSplit must not overlap Fold_Transform header");
        }
    }

    // 4. O(1) scroll updates InspectorContent Y without busting the subtree cache!
    crate::inspector_pro::cache::seal_built_tick(&mut app, "inspector");
    let (hits0, misses0) = crate::inspector_pro::cache::cache_stats();
    state.insp_scroll = 96.0;
    let mut tree2 = UiTree::new_reusing_layout();
    let root2 = crate::inspector_panel::build_inspector(&mut tree2, &app, &state, 360.0, 520.0);
    tree2.set_root(root2);
    tree2.compute_layout(360.0, 520.0);
    let (hits1, misses1) = crate::inspector_pro::cache::cache_stats();
    assert_eq!(hits1, hits0 + 1, "scrolling must hit the subtree cache in O(1)");
    assert_eq!(misses1, misses0, "scrolling must not cause a cache miss");
    let content_y = tree2.get(tree2.find_by_name("InspectorContent").unwrap()).unwrap().style.absolute_pos.unwrap()[1];
    assert!((content_y + 96.0).abs() < 0.01);

    // 5. Component drag-reorder updates in-memory order cleanly.
    assert!(apply_comp_reorder(&mut state, &mut app, "Fold_PointLight", Some("Fold_MeshFilter")));
}
