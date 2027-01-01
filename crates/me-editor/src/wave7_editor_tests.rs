//! Targeted unit tests for Wave 7 (`v108`) editor authoring, undo/redo, gizmos, and asset refs.

use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_ecs::{LocalTransform, WorldTransform};
use me_render::{
    DECAL_CHANNEL_ALBEDO, DECAL_CHANNEL_METALLIC, DECAL_CHANNEL_NORMAL, DECAL_CHANNEL_ROUGHNESS,
    DecalBlendMode, DecalProjector, Light2D, Light2DKind, ReflectionProbe3D,
    ReflectionProbeMode, ReflectionProbeRefreshMode, ReflectionProbeTimeSlicing,
};
use me_scene::{
    CanvasComponentEdit, PendingReflectionProbeRenders, TransactionLog, UiShadow, UiText,
    UiTextRenderMode, format::capture_scene_document,
};

fn setup_editor() -> (EditorState, App) {
    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    (state, app)
}

#[test]
fn reflection_probe_transactional_edits_undo_redo_and_render_now() {
    let (mut state, mut app) = setup_editor();
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);
    let bits = entity.to_bits();
    let before = app.world.resource::<TransactionLog>().undo_len();

    crate::inspector_reflection_probe::edit(
        &mut state, &mut app, entity, Some(ReflectionProbe3D::default()), "Add Reflection Probe",
    );
    assert_eq!(app.world.get::<ReflectionProbe3D>(entity), Some(&ReflectionProbe3D::default()));

    assert!(crate::inspector_reflection_probe::command(&format!("ProbeModeRealtime@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeRefreshFrame@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeSliceFace@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeRes128@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeBoxProjToggle@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeSlot2@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::slider(&mut state, &mut app, &format!("Slider_ProbeRadius@{bits}"), 0.5));

    let probe = *app.world.get::<ReflectionProbe3D>(entity).unwrap();
    assert_eq!(probe.mode, ReflectionProbeMode::Realtime);
    assert_eq!(probe.refresh_mode, ReflectionProbeRefreshMode::EveryFrame);
    assert_eq!(probe.time_slicing, ReflectionProbeTimeSlicing::IndividualFaces);
    assert_eq!(probe.resolution, 128);
    assert!(probe.box_projection);
    assert_eq!(probe.slot, 2);
    assert!(probe.radius > 40.0 && probe.radius < 60.0);

    // Undo and redo the last edit (radius slider).
    let after_undo_len = app.world.resource::<TransactionLog>().undo_len();
    assert!(after_undo_len > before + 6);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<ReflectionProbe3D>(entity).unwrap().radius, 10.0);
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<ReflectionProbe3D>(entity).unwrap().radius, probe.radius);

    // Render Now queues entity into PendingReflectionProbeRenders without duplicating.
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeRenderNowBtn@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_reflection_probe::command(&format!("ProbeRenderNowBtn@{bits}"), &mut state, &mut app));
    let queued = app.world.resource_mut::<PendingReflectionProbeRenders>().take();
    assert_eq!(queued, vec![entity]);

    // Remove & undo restore.
    assert!(crate::inspector_reflection_probe::command(&format!("RemoveProbeBtn@{bits}"), &mut state, &mut app));
    assert!(app.world.get::<ReflectionProbe3D>(entity).is_none());
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<ReflectionProbe3D>(entity).is_some());
}

#[test]
fn decal_multichannel_edits_undo_redo_and_gizmo_lines() {
    let (mut state, mut app) = setup_editor();
    state.scene_is_2d = false;
    state.show_gizmos = true;
    let decal = DecalProjector {
        albedo_path: "assets/decals/albedo.png".into(),
        normal_path: "assets/decals/normal.png".into(),
        orm_path: "assets/decals/orm.png".into(),
        ..Default::default()
    };
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, decal)).id();
    let bits = entity.to_bits();

    assert!(crate::inspector_decal::command(&format!("DecalBlendMultiply@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_decal::command(&format!("DecalChanNormalToggle@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_decal::command(&format!("DecalChanRoughnessToggle@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_decal::command(&format!("DecalChanMetallicToggle@{bits}"), &mut state, &mut app));
    assert!(crate::inspector_decal::slider(&mut state, &mut app, &format!("Slider_DecalNormalStrength@{bits}"), 0.75));
    assert!(crate::inspector_decal::slider(&mut state, &mut app, &format!("Slider_DecalRoughness@{bits}"), 0.5));
    assert!(crate::inspector_decal::slider(&mut state, &mut app, &format!("Slider_DecalMetallic@{bits}"), 1.0));

    let edited = app.world.get::<DecalProjector>(entity).unwrap().clone();
    assert_eq!(edited.blend_mode, DecalBlendMode::Multiply);
    assert_eq!(
        edited.channel_mask,
        DECAL_CHANNEL_ALBEDO | DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_ROUGHNESS | DECAL_CHANNEL_METALLIC
    );
    assert!((edited.normal_strength - 1.5).abs() < 1e-4);
    assert!((edited.roughness - 0.52).abs() < 1e-4);
    assert_eq!(edited.metallic, 1.0);

    // Clear normal path & verify undo restores it.
    assert!(crate::inspector_decal::command(&format!("DecalClearNormal@{bits}"), &mut state, &mut app));
    assert!(app.world.get::<DecalProjector>(entity).unwrap().normal_path.is_empty());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<DecalProjector>(entity).unwrap().normal_path, "assets/decals/normal.png");

    // Verify Decal & ReflectionProbe gizmos emit lines.
    app.world.entity_mut(entity).insert(ReflectionProbe3D::default());
    let wt = *app.world.get::<WorldTransform>(entity).unwrap();
    let mut lines = Vec::new();
    crate::gizmo_wave7::append_lines(&mut lines, &app, &state, Some(entity), Some(&wt));
    assert!(lines.len() > 17); // 12 decal box + 5 arrow + probe sphere circles
}

#[test]
fn project_refs_tracks_decal_normal_and_orm_paths() {
    let mut app = crate::build_editor_app(true);
    app.world.spawn((
        me_scene::SceneName("Decal".into()),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        DecalProjector {
            albedo_path: "assets/d_albedo.png".into(),
            normal_path: "assets/d_normal.png".into(),
            orm_path: "assets/d_orm.png".into(),
            ..Default::default()
        },
    ));
    let doc = capture_scene_document(&mut app.world, "Wave7Refs");
    let mut seen = Vec::new();
    crate::asset_db::project_refs::visit_records_for_test(&doc.entities, &mut |label, _guid, path, _slice| {
        seen.push((label.to_owned(), path.to_owned()));
    });
    assert!(seen.iter().any(|(l, p)| l.contains("Decal albedo") && p == "assets/d_albedo.png"));
    assert!(seen.iter().any(|(l, p)| l.contains("Decal normal") && p == "assets/d_normal.png"));
    assert!(seen.iter().any(|(l, p)| l.contains("Decal ORM") && p == "assets/d_orm.png"));
}

#[test]
fn light2d_spot_freeform_and_soft_shadows_undo_redo() {
    let (mut state, mut app) = setup_editor();
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Light2D::default())).id();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);

    assert!(crate::lighting_2d_actions::command("Seg_Light2dKind_Spot", &mut state, &mut app));
    assert_eq!(app.world.get::<Light2D>(entity).unwrap().kind, Light2DKind::Spot);

    state.numeric_draft = "120".into();
    assert!(crate::lighting_2d_actions::commit_field(&mut state, &mut app, "Light2dOuterAngle"));
    state.numeric_draft = "45".into();
    assert!(crate::lighting_2d_actions::commit_field(&mut state, &mut app, "Light2dInnerAngle"));
    state.numeric_draft = "0.75".into();
    assert!(crate::lighting_2d_actions::commit_field(&mut state, &mut app, "Light2dShadowSoftness"));
    let spot = app.world.get::<Light2D>(entity).unwrap();
    assert_eq!((spot.inner_angle_deg, spot.outer_angle_deg, spot.shadow_softness), (45.0, 120.0, 0.75));

    // Switch to Freeform auto-initializes default square vertices.
    assert!(crate::lighting_2d_actions::command("Seg_Light2dKind_Freeform", &mut state, &mut app));
    let freeform = app.world.get::<Light2D>(entity).unwrap();
    assert_eq!(freeform.kind, Light2DKind::Freeform);
    assert_eq!(freeform.shape_vertices, Light2D::default_freeform_vertices());

    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Light2D>(entity).unwrap().kind, Light2DKind::Spot);
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<Light2D>(entity).unwrap().kind, Light2DKind::Freeform);
}

#[test]
fn ui_text_sdf_and_ui_shadow_softness_undo_redo() {
    let (mut state, mut app) = setup_editor();
    let entity = app.world.spawn((
        me_scene::RectTransform::default(),
        UiText::default(),
        UiShadow::default(),
    )).id();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);
    let bits = entity.to_bits();

    assert!(crate::inspector_2d::text_style::command(&format!("UiTextRenderSdf_{bits}"), &mut state, &mut app));
    assert_eq!(app.world.get::<UiText>(entity).unwrap().render_mode, UiTextRenderMode::Sdf);

    state.numeric_draft = "0.2".into();
    assert!(crate::inspector_2d::text_style::commit(&mut state, &mut app, &format!("UiTextSdfDilation_{bits}")));
    state.numeric_draft = "0.15".into();
    assert!(crate::inspector_2d::text_style::commit(&mut state, &mut app, &format!("UiTextSdfSoftness_{bits}")));

    let text = app.world.get::<UiText>(entity).unwrap();
    assert!((text.sdf_dilation - 0.2).abs() < 1e-6);
    assert!((text.sdf_softness - 0.15).abs() < 1e-6);

    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiText>(entity).unwrap().sdf_softness, 0.0);
    state.redo(&mut app).unwrap();
    assert!((app.world.get::<UiText>(entity).unwrap().sdf_softness - 0.15).abs() < 1e-6);

    let soft_shadow = UiShadow { softness: 6.5, ..Default::default() };
    crate::canvas_ops::edit_components(&mut state, &mut app, entity, "Edit Shadow Softness", [CanvasComponentEdit::Shadow(Some(soft_shadow))]);
    assert_eq!(app.world.get::<UiShadow>(entity).unwrap().softness, 6.5);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiShadow>(entity).unwrap().softness, 0.0);
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiShadow>(entity).unwrap().softness, 6.5);
}

#[test]
fn decal_multiedit_normal_strength_preview_commit_and_typed_entry() {
    use crate::controls::EditorInputController;
    use crate::controls_ctx::hover_name;
    use crate::keyboard::EditorKeyInput;
    use crate::workspace::{build_editor_ui_tree, find_rect};
    use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

    let mut state = EditorState::default();
    state.apply_layout(crate::state::EditorLayout::Default);
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    let mut input = EditorInputController::default();

    let first = state.selected.unwrap();
    let initial = [
        DecalProjector { normal_strength: 0.5, roughness: 0.2, metallic: 0.1, ..Default::default() },
        DecalProjector { normal_strength: 1.0, roughness: 0.6, metallic: 0.4, ..Default::default() },
    ];
    app.world.entity_mut(first).insert(initial[0].clone());
    let second = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, initial[1].clone())).id();
    let read = |app: &App| [first, second].map(|e| app.world.get::<DecalProjector>(e).unwrap().clone());
    let build_tree = |app: &mut App, state: &EditorState| {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 1600.0, 1000.0)
    };

    state.pick_object(&mut app, Some(first), FocusPanel::Hierarchy, false, false);
    state.pick_object(&mut app, Some(second), FocusPanel::Hierarchy, true, false);
    let before = app.world.resource::<TransactionLog>().undo_len();

    // Drag Slider_MultiDecalNormalStrength to max (2.0): verify live preview then commit.
    let tree = build_tree(&mut app, &state);
    let rect = find_rect(&tree, "Slider_MultiDecalNormalStrength").expect("missing Slider_MultiDecalNormalStrength");
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&tree, point[0], point[1]), "Slider_MultiDecalNormalStrength");
    input.handle_cursor_moved(point[0], point[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_cursor_moved(point[0] + 800.0, point[1], Some(&tree), &mut state, &mut app);
    assert_eq!(read(&app).map(|d| d.normal_strength), [2.0; 2]);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(read(&app).map(|d| d.normal_strength), [2.0; 2]);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app), initial);

    // Typed numeric entry 1.5 (> 1.0, <= 2.0) succeeds and persists across both decals.
    let tree = build_tree(&mut app, &state);
    let val_rect = find_rect(&tree, "Slider_MultiDecalNormalStrength_Val").expect("missing Slider_MultiDecalNormalStrength_Val");
    let vp = [val_rect.x + val_rect.width * 0.5, val_rect.y + val_rect.height * 0.5];
    assert_eq!(hover_name(&tree, vp[0], vp[1]), "Slider_MultiDecalNormalStrength_Val");
    input.handle_cursor_moved(vp[0], vp[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    input.handle_ime_commit("1.5", &mut state);
    input.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(read(&app).map(|d| d.normal_strength), [1.5; 2]);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app), initial);
}

#[test]
fn reflection_probe_baked_does_not_queue_render_now_or_show_button() {
    let (mut state, mut app) = setup_editor();
    state.apply_layout(crate::state::EditorLayout::Default);
    let entity = app.world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        ReflectionProbe3D { mode: ReflectionProbeMode::Baked, ..Default::default() },
    )).id();
    let bits = entity.to_bits();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);

    let tree = crate::workspace::build_editor_ui_tree(
        &crate::theme_ext::build_ide_theme(), &mut app, &state, 1600.0, 1000.0,
    );
    assert!(crate::workspace::find_rect(&tree, &format!("ProbeRenderNowBtn@{bits}")).is_none());

    assert!(crate::inspector_reflection_probe::command(&format!("ProbeRenderNowBtn@{bits}"), &mut state, &mut app));
    let queued = app.world.get_resource_mut::<PendingReflectionProbeRenders>()
        .map(|mut r| r.take())
        .unwrap_or_default();
    assert!(queued.is_empty());
}

#[test]
fn light2d_repair_fixes_self_intersecting_freeform_polygon() {
    let (mut state, mut app) = setup_editor();
    let bowtie = vec![[-1.0, -1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, 1.0]];
    let entity = app.world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        Light2D { kind: Light2DKind::Freeform, shape_vertices: bowtie, ..Default::default() },
    )).id();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);
    assert!(app.world.get::<Light2D>(entity).unwrap().validate().is_err());

    assert!(crate::lighting_2d_actions::command("Btn_Light2dRepair", &mut state, &mut app));
    let repaired = app.world.get::<Light2D>(entity).unwrap();
    assert_eq!(repaired.shape_vertices, Light2D::default_freeform_vertices());
    assert!(repaired.validate().is_ok());
}

#[test]
fn light2d_freeform_height_edit_commits_and_undoes() {
    let (mut state, mut app) = setup_editor();
    let entity = app.world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        Light2D {
            kind: Light2DKind::Freeform,
            shape_vertices: Light2D::default_freeform_vertices(),
            height: 1.0,
            ..Default::default()
        },
    )).id();
    state.pick_object(&mut app, Some(entity), FocusPanel::Hierarchy, false, false);
    assert!(crate::lighting_2d_actions::focus_field(&mut state, &app, "Light2dHeight"));

    state.numeric_draft = "3.25".into();
    assert!(crate::lighting_2d_actions::commit_field(&mut state, &mut app, "Light2dHeight"));
    assert!((app.world.get::<Light2D>(entity).unwrap().height - 3.25).abs() < 1e-6);

    state.undo(&mut app).unwrap();
    assert!((app.world.get::<Light2D>(entity).unwrap().height - 1.0).abs() < 1e-6);
    state.redo(&mut app).unwrap();
    assert!((app.world.get::<Light2D>(entity).unwrap().height - 3.25).abs() < 1e-6);
}
