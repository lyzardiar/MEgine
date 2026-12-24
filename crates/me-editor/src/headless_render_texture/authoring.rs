//! GPU-free replay of the real Inspector, commands, and history.

use super::Result;
use crate::{render_texture_actions as actions, render_texture_ui::RT_PREVIEW_VIEW_ID, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, RenderTextureAsset};
use me_ecs::{Entity, LocalTransform};
use me_scene::{CameraTargetTexture, RectTransform, RenderTextureFrameState, RenderTextureState, RenderTextureStatus, SceneName, TransactionLog, UiImage};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn verify(output: &Path) -> Result {
    let temp = output.join(format!("authoring-project-{}", std::process::id()));
    fs::create_dir(&temp)?;
    let mut checks = Vec::new();
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| replay(&temp, &mut checks)));
    let cleanup = fs::remove_dir_all(&temp);
    let error = match run {
        Ok(result) => result.err().map(|error| error.to_string()),
        Err(error) => Some(error.downcast_ref::<String>().map(String::as_str).or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("authoring assertion panicked").to_owned()),
    }.or_else(|| cleanup.err().map(|e| e.to_string()));
    let report = json!({ "passed": error.is_none(), "error": error, "checks": checks });
    fs::write(output.join("authoring-report.json"), serde_json::to_vec_pretty(&report)?)?;
    if let Some(error) = error { return Err(error.into()); }
    println!("Render Texture authoring passed · {} check groups", checks.len());
    Ok(())
}

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "unhandled {id}");
}

fn field(state: &mut EditorState, app: &mut App, field: &str, text: &str) {
    command(state, app, field);
    crate::keyboard::push_text(state, text);
    crate::inspector_2d_actions::commit_field(state, app);
}

fn tx(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn inspector(app: &App, state: &EditorState, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let node = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, h);
    tree.set_root(node);
    tree.compute_layout(200.0, h);
    tree
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a me_ui::UiNode {
    tree.iter().find_map(|(_, n)| (n.name == id).then_some(n)).unwrap_or_else(|| panic!("missing {id}"))
}

fn centre(rect: UiRect) -> [f32; 2] { [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0] }

fn geometry(app: &mut App, state: &mut EditorState, size: [f32; 2], controls: &[&str], labels: &mut Vec<Value>) -> usize {
    let [w, h] = size;
    let previous_scroll = state.insp_scroll;
    state.insp_scroll = 0.0;
    let initial = crate::workspace::layout_published_workspace(app, state, w, h);
    let body = node(&initial, "InspectorBody").computed_rect;
    let (path, host) = state.dock_split_rects.borrow().iter()
        .filter(|(_, axis, r)| *axis == me_ui::dock::SplitAxis::Horizontal && r.x < body.x && r.x + r.width >= body.x + body.width - 1.0)
        .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, r)| (path.clone(), *r)).expect("Inspector dock split");
    let available = host.width - crate::dock_host::DOCK_SPLIT_PX;
    // The Dock floors the left pane width, so target the interior of its pixel interval.
    state.dock.set_split_ratio(&path, (available - 199.5) / available);
    let layout = crate::workspace::layout_published_workspace(app, state, w, h);
    let outer = node(&layout, "InspectorBody").computed_rect;
    assert!((outer.width - 200.0).abs() <= 0.5, "Inspector width {}", outer.width);
    let mut rects = Vec::new();
    for id in controls {
        let cell = node(&layout, id).computed_rect;
        assert!(cell.width >= 20.0 && cell.x >= outer.x - 0.5 && cell.x + cell.width <= outer.x + outer.width + 0.5, "horizontal clip {id}: {cell:?} / {outer:?}");
        assert!(rects.iter().all(|other: &UiRect| {
            cell.x + cell.width <= other.x + 0.5 || other.x + other.width <= cell.x + 0.5
                || cell.y + cell.height <= other.y + 0.5 || other.y + other.height <= cell.y + 0.5
        }), "{id} overlaps another button");
        rects.push(cell);
        state.insp_scroll = (cell.y - outer.y - outer.height * 0.5).max(0.0);
        let scrolled = crate::workspace::layout_published_workspace(app, state, w, h);
        let rect = node(&scrolled, id).computed_rect;
        assert!(rect.height > 0.0 && rect.y >= outer.y - 0.5 && rect.y + rect.height <= outer.y + outer.height + 0.5, "vertical clip {id}: {rect:?} / {outer:?}");
        let [x, y] = centre(node(&scrolled, id).computed_rect);
        let enabled = matches!(node(&scrolled, id).kind, WidgetKind::Button { .. });
        if enabled {
            assert_eq!(crate::controls_ctx::hover_name(&scrolled, x, y), *id, "unreachable {id}");
        }
        let label_id = format!("{id}::label");
        if let Some((_, label)) = scrolled.iter().find(|(_, n)| n.name == label_id) {
            let WidgetKind::Label { text, font_size } = &label.kind else { panic!("missing text for {id}"); };
            let ink_width = crate::kit::measure(text, *font_size, label.style.font);
            let r = label.computed_rect;
            assert!(ink_width > 0.0 && r.width >= ink_width && r.height >= (*font_size * 1.5).ceil(), "truncated text for {id}: {text} / {r:?}");
            assert!(r.x >= rect.x && r.y >= rect.y && r.x + r.width <= rect.x + rect.width && r.y + r.height <= rect.y + rect.height, "label outside {id}: {r:?} / {rect:?}");
            labels.push(json!({"id": id, "text": text, "enabled": enabled, "rect": [cell.x, cell.y, cell.width, cell.height], "scroll": state.insp_scroll}));
        }
    }
    if controls.contains(&"RtPreset_128") {
        let presets = [128, 256, 512, 1024, 2048].map(|n| node(&layout, &format!("RtPreset_{n}")).computed_rect);
        assert!(presets.iter().all(|r| r.width >= 36.0));
        assert!(presets[..3].iter().all(|r| r.y == presets[0].y) && presets[3].y > presets[0].y && presets[4].y == presets[3].y, "presets must wrap 3 + 2");
    }
    state.insp_scroll = previous_scroll;
    rects.len()
}

fn camera_target(app: &App, e: Entity) -> Option<me_asset::RenderTextureRef> {
    app.world.get::<CameraTargetTexture>(e).map(CameraTargetTexture::target)
}

fn select(state: &mut EditorState, app: &App, e: Entity) {
    state.focus_panel = FocusPanel::Hierarchy;
    state.select_entity(Some(e), app);
}

fn replay(project: &Path, checks: &mut Vec<Value>) -> Result {
    let assets = project.join("assets");
    fs::create_dir_all(assets.join("sub"))?;
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(TransactionLog::default());
    let mut state = EditorState::default();
    state.project_root = project.into();
    state.assets_root = assets.clone();
    state.current_dir = assets.clone();
    command(&mut state, &mut app, "AssetCreate_RenderTexture");
    let path = state.selected_asset.clone().unwrap();
    let original = fs::read(&path)?;
    let sidecar = AssetMeta::read(&path, &state.rel_path(&path), ImporterKind::RenderTexture)?;
    assert_eq!(sidecar.importer, ImporterKind::RenderTexture);
    assert_eq!(sidecar.schema_version, 2);
    let other = assets.join("sub");
    state.current_dir = other.clone();
    command(&mut state, &mut app, "AssetCreate_RenderTexture");
    let second = state.selected_asset.clone().unwrap();
    assert!(second.starts_with(other) && second.ends_with("New Render Texture 1.rendertexture.ron"));
    crate::control_actions::inspect_asset(&mut state, path.clone());
    let check_draft = |state: &EditorState, expect_valid: bool| {
        let (asset, name_error, size_error) = state.render_texture.draft.as_ref().unwrap().candidate(state);
        assert_eq!(name_error.is_none() && !size_error, expect_valid);
        asset
    };
    field(&mut state, &mut app, "CanvasEdit_RtName", "New Render Texture 1");
    assert!(check_draft(&state, false).name.ends_with('1'));
    command(&mut state, &mut app, "RtApplyBtn");
    assert_eq!(fs::read(&path)?, original);
    command(&mut state, &mut app, "RtRevertBtn");
    for bad in ["0", "-1", "3.5", "4097", "x"] {
        field(&mut state, &mut app, "CanvasEdit_RtWidth", bad);
        check_draft(&state, false);
        command(&mut state, &mut app, "RtApplyBtn");
        assert_eq!(fs::read(&path)?, original);
    }
    command(&mut state, &mut app, "RtPreset_512");
    field(&mut state, &mut app, "CanvasEdit_RtHeight", "256");
    command(&mut state, &mut app, "RtFilterPickBtn");
    command(&mut state, &mut app, "RtDepthToggle");
    assert_eq!(fs::read(&path)?, original);
    command(&mut state, &mut app, "RtApplyBtn");
    let bytes = fs::read(&path)?;
    let asset: RenderTextureAsset = ron::de::from_bytes(&bytes)?;
    assert_eq!([asset.width, asset.height], [512, 256]);
    assert!(!asset.has_depth);
    assert_eq!(asset.filter_mode, me_asset::SpriteFilterMode::Nearest);
    assert_eq!(AssetMeta::read(&path, &state.rel_path(&path), ImporterKind::RenderTexture)?.guid, sidecar.guid);
    let metrics = crate::game_input::game_viewport_metrics(&app.world);
    app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: 256, ..metrics });
    let clamped = inspector(&app, &state, 640.0);
    assert!(matches!(&node(&clamped, "RtVramSummary").kind, WidgetKind::Label { text, .. } if text.starts_with("VRAM Estimate · 512.0 KiB")));
    assert_eq!(node(&clamped, "RtDeviceClampWarn").style.text_color, crate::theme_ext::pk::WARN);
    assert_eq!(fs::read(&path)?, bytes);
    app.world.insert_resource(metrics);
    let asset_tree = inspector(&app, &state, 640.0);
    assert!(matches!(node(&asset_tree, "RtLivePreview").kind, WidgetKind::ViewportSlot { view_id: RT_PREVIEW_VIEW_ID, .. }));
    assert_eq!(crate::render_texture_ui::preview_request(&state, &app), Some((sidecar.guid, None)));
    let fit = node(&asset_tree, "RtLivePreview").computed_rect;
    assert!((fit.width / fit.height - 2.0).abs() < 0.01);
    command(&mut state, &mut app, "RtPreviewOneToOneBtn");
    let natural = inspector(&app, &state, 640.0);
    assert_eq!(node(&natural, "RtLivePreview").computed_rect.width, 512.0);
    state.insp_scroll = (node(&natural, "RtLivePreview::background").computed_rect.y - 300.0).max(0.0);
    let natural = inspector(&app, &state, 640.0);
    let at = centre(node(&natural, "RtLivePreview::background").computed_rect);
    assert!(crate::render_texture_ui::preview_wheel(&natural, &mut state, at, 1.0));
    assert_eq!(crate::render_texture_ui::preview_request(&state, &app), Some((sidecar.guid, Some(1.15))));
    command(&mut state, &mut app, "RtPreviewFitBtn");
    state.insp_scroll = 0.0;
    checks.push(json!({ "case": "CRTU-02", "paired_assets": 2, "rejected_dimensions": 5, "applied_size": [512, 256], "preview_view_id": RT_PREVIEW_VIEW_ID, "clamped_vram_kib": 512 }));

    let cam = app.world.spawn((LocalTransform::default(), crate::canvas_ops::orthographic_camera(), SceneName("AuxCam".into()))).id();
    let winner = app.world.spawn((LocalTransform::default(), crate::canvas_ops::orthographic_camera(), SceneName("Winner".into()))).id();
    let original_image = UiImage { sprite_guid: Some(sidecar.guid), sprite_path: "assets/preserved.png".into(), sprite_slice_id: 7, draw_mode: me_base::SpriteDrawMode::Sliced, preserve_aspect: true, ..Default::default() };
    let image = app.world.spawn((LocalTransform::default(), SceneName("Image".into()), RectTransform { size_delta: [200.0, 200.0], ..Default::default() }, original_image.clone())).id();
    let mut count = tx(&app);
    select(&mut state, &app, cam);
    let camera_tree = inspector(&app, &state, 1200.0);
    let at = centre(node(&camera_tree, actions::CAMERA).computed_rect);
    let not_rt = assets.join("not-rt.png");
    actions::drag_hover(&mut state, Some(&camera_tree), at, Some(&not_rt));
    assert_eq!(state.render_texture.hover, Some((actions::CAMERA, false)));
    assert_eq!(node(&inspector(&app, &state, 640.0), actions::CAMERA).style.border_color, crate::theme_ext::pk::ERR);
    assert!(actions::drop_asset(&mut state, &mut app, &camera_tree, at, &not_rt));
    assert_eq!(tx(&app), count);
    assert!(camera_target(&app, cam).is_none());
    actions::drag_hover(&mut state, Some(&camera_tree), at, Some(&path));
    assert_eq!(state.render_texture.hover, Some((actions::CAMERA, true)));
    assert_eq!(node(&inspector(&app, &state, 640.0), actions::CAMERA).style.border_color, crate::theme_ext::pk::OK);
    let mut controller = crate::controls::EditorInputController::default();
    controller.active_drag = Some(crate::controls::ActiveDrag::SpriteAsset { source: None, path: path.clone(), key: None, folder: false, deferred_click: None, inspector: None, start: [0.0; 2], moved: true });
    assert!(controller.cancel_sprite_asset_drag(&mut state));
    assert_eq!(state.render_texture.hover, None);
    assert_eq!(tx(&app), count);
    assert!(actions::drop_asset(&mut state, &mut app, &camera_tree, at, &path));
    count += 1;
    assert_eq!(tx(&app), count);
    assert_eq!(camera_target(&app, cam).unwrap().guid, Some(sidecar.guid));
    assert!(state.undo(&mut app).is_some()); assert!(camera_target(&app, cam).is_none());
    assert!(state.redo(&mut app).is_some()); assert_eq!(tx(&app), count);
    for (id, exists) in [("CamUnbindRtRefBtn", true), ("CamRemoveTargetCompBtn", false)] {
        command(&mut state, &mut app, id);
        count += 1;
        assert_eq!(tx(&app), count);
        let after = camera_target(&app, cam);
        assert_eq!(after.is_some(), exists);
        assert!(after.as_ref().is_none_or(|target| target.is_unbound()));
        assert!(state.undo(&mut app).is_some());
        assert!(camera_target(&app, cam).is_some());
        assert!(state.redo(&mut app).is_some());
        assert_eq!(camera_target(&app, cam), after);
    }
    command(&mut state, &mut app, actions::CAMERA);
    actions::text(&mut state, "No match");
    let mut picker = inspector(&app, &state, 640.0);
    let root = picker.root().unwrap();
    actions::attach(&mut picker, root, &state, [880.0, 640.0]);
    assert!(!picker.iter().any(|(_, n)| n.name == format!("RtPick_{}", sidecar.guid)));
    assert!(actions::key(&mut state, Some(winit::keyboard::KeyCode::KeyA), true));
    actions::text(&mut state, &asset.name);
    command(&mut state, &mut app, &format!("RtPick_{}", sidecar.guid));
    count += 1;
    assert_eq!(tx(&app), count);
    command(&mut state, &mut app, "CamPingRtBtn");
    assert_eq!(state.selected_asset.as_deref(), Some(path.as_path()));
    assert_eq!(state.current_dir, assets);
    select(&mut state, &app, cam);
    checks.push(json!({ "case": "CRTU-03/10", "reject_transactions": 0, "cancel_transactions": 0, "bind_clear_remove_transactions_each": 1 }));

    for exceeded in [false, true] {
        let mut frame = RenderTextureFrameState::new(1);
        frame.set_camera(cam, RenderTextureState { status: RenderTextureStatus::IdleCleared, guid: Some(sidecar.guid), producer: Some(winner), auxiliary_limit_exceeded: exceeded, ..Default::default() });
        app.world.insert_resource(frame);
        let tree = inspector(&app, &state, 640.0);
        let expected = if exceeded { "AuxiliaryCameraLimitExceeded" } else { "DuplicateRenderTextureProducer" };
        let banner: String = tree.iter().filter_map(|(_, v)| match &v.kind {
            WidgetKind::Label { text, .. } if v.name.starts_with("CamRtStatusBanner") => Some(text.as_str()),
            _ => None,
        }).collect();
        assert!(banner.contains(expected), "missing {expected} in {banner}");
        command(&mut state, &mut app, "CamSelectWinnerBtn");
        assert_eq!(state.selected, Some(winner));
        select(&mut state, &app, cam);
    }
    let competition = app.world.remove_resource::<RenderTextureFrameState>().unwrap();
    app.world.entity_mut(cam).insert(me_ecs::WorldTransform::default());
    let mut camera = app.world.get_mut::<me_render::Camera3D>(cam).unwrap();
    camera.pixel_perfect_2d = Some(me_render::PixelPerfectCamera2D { reference_resolution: [128, 64], ..Default::default() });
    let mut frame = RenderTextureFrameState::new(2);
    frame.set_camera(cam, RenderTextureState { status: RenderTextureStatus::LiveProduced, guid: Some(sidecar.guid), producer: Some(cam), effective_size: Some([512, 192]), ..Default::default() });
    app.world.insert_resource(frame);
    let camera = app.world.get::<me_render::Camera3D>(cam).unwrap();
    assert!(matches!(crate::render_texture_ui::pixel_status(&app, &state, camera, cam), crate::game_input::GamePixelStatus::Active(layout) if layout.scale == 3));
    app.world.insert_resource(competition);
    checks.push(json!({ "case": "CRTU-04", "competition_banners": 2, "winner_navigation": true, "pixel_perfect_scale": 3 }));

    let camera_controls = [actions::CAMERA, "CamPingRtBtn", "CamUnbindRtRefBtn", "CamRemoveTargetCompBtn", "CamSelectWinnerBtn", "Fold_CamRtPreview"];
    select(&mut state, &app, image);
    let image_tree = inspector(&app, &state, 1200.0);
    let at = centre(node(&image_tree, actions::IMAGE).computed_rect);
    assert!(actions::drop_asset(&mut state, &mut app, &image_tree, at, &not_rt));
    assert_eq!(tx(&app), count);
    assert!(actions::drop_asset(&mut state, &mut app, &image_tree, at, &path));
    count += 1;
    assert_eq!(tx(&app), count);
    assert!(state.undo(&mut app).is_some());
    assert!(!app.world.get::<UiImage>(image).unwrap().has_render_texture());
    assert!(state.redo(&mut app).is_some());
    assert!(app.world.get::<UiImage>(image).unwrap().has_render_texture());
    let preserved = inspector(&app, &state, 640.0);
    node(&preserved, "UiImgSpritePickBtn::preserved");
    node(&preserved, "UiImgDrawModePickBtn::preserved");
    let image_fields = |app: &App| {
        let i = app.world.get::<UiImage>(image).unwrap();
        (i.sprite_guid, i.sprite_path.clone(), i.sprite_slice_id, i.draw_mode)
    };
    let original_fields = (original_image.sprite_guid, original_image.sprite_path, 7, me_base::SpriteDrawMode::Sliced);
    assert_eq!(image_fields(&app), original_fields);
    let frame = app.world.resource_mut::<RenderTextureFrameState>().into_inner();
    frame.set_consumer(image, RenderTextureState { status: RenderTextureStatus::CycleTruncated, guid: Some(sidecar.guid), producer: Some(cam), ..Default::default() });
    let cycle = inspector(&app, &state, 640.0);
    assert_eq!(node(&cycle, "UiImgCycleBanner").style.text_color, crate::theme_ext::pk::WARN);
    let mut bound_image_labels = Vec::new();
    geometry(&mut app, &mut state, [880.0, 640.0], &["UiImgPingRtBtn", "UiImgClearRtBtn", "UiImgLocateProducerBtn"], &mut bound_image_labels);
    assert_eq!(bound_image_labels.len(), 3, "missing bound UiImage labels");
    command(&mut state, &mut app, "UiImgClearRtBtn");
    count += 1;
    assert_eq!(tx(&app), count);
    assert!(!app.world.get::<UiImage>(image).unwrap().has_render_texture());
    assert_eq!(image_fields(&app), original_fields);
    let restored = inspector(&app, &state, 640.0);
    node(&restored, "UiImgSpritePickBtn");
    assert!(!restored.iter().any(|(_, n)| n.name == "UiImgCycleBanner"));
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<UiImage>(image).unwrap().has_render_texture());
    assert!(state.redo(&mut app).is_some());
    assert!(!app.world.get::<UiImage>(image).unwrap().has_render_texture());
    assert_eq!(image_fields(&app), original_fields);
    checks.push(json!({ "case": "CRTU-05", "preserved_slice": 7, "preserved_mode": "Sliced", "clear_undo_redo": true }));

    app.world.get_mut::<UiImage>(image).unwrap().render_texture_path = "assets/MissingRT.rendertexture.ron".into();
    let missing = inspector(&app, &state, 640.0);
    assert_eq!(node(&missing, actions::IMAGE).style.border_color, crate::theme_ext::pk::ERR);
    node(&missing, "UiImgRtRebindBtn");
    command(&mut state, &mut app, "UiImgRtRebindBtn");
    assert!(actions::is_open(&state));
    assert!(actions::key(&mut state, Some(winit::keyboard::KeyCode::Escape), false));
    assert_eq!(tx(&app), count);
    command(&mut state, &mut app, "UiImgRtRebindBtn");
    command(&mut state, &mut app, &format!("RtPick_{}", sidecar.guid));
    assert_eq!(tx(&app), count + 1);
    assert_eq!(app.world.get::<UiImage>(image).unwrap().render_texture().guid, Some(sidecar.guid));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(tx(&app), count);
    assert_eq!(app.world.get::<UiImage>(image).unwrap().render_texture().path, "assets/MissingRT.rendertexture.ron");
    checks.push(json!({ "case": "CRTU-09", "invalid_target_error_border": true, "rebind_cancel_transactions": 0, "rebind_undo_transactions": 1 }));

    state.is_playing = true;
    assert!(!actions::drop_on(&mut state, &mut app, actions::IMAGE, &path));
    command(&mut state, &mut app, "AssetCreate_RenderTexture");
    command(&mut state, &mut app, "UiImgClearRtBtn");
    crate::control_actions::inspect_asset(&mut state, path.clone());
    command(&mut state, &mut app, "CanvasEdit_RtWidth");
    command(&mut state, &mut app, "RtApplyBtn");
    assert_eq!(fs::read(&path)?, bytes);
    assert_eq!(tx(&app), count);
    assert_eq!(state.render_texture.index.sources().count(), 2);
    state.is_playing = false;
    checks.push(json!({ "case": "CRTU-10", "play_blocks_disk_and_transactions": true }));

    let mut layouts = Vec::new();
    for [w, h] in [[1600, 900], [1024, 720], [880, 640]] {
        let size = [w as f32, h as f32];
        let mut labels = Vec::new();
        state.focus_panel = FocusPanel::Project;
        crate::control_actions::inspect_asset(&mut state, path.clone());
        field(&mut state, &mut app, "CanvasEdit_RtWidth", "513");
        let asset_count = geometry(&mut app, &mut state, size, &["CanvasEdit_RtName", "CanvasEdit_RtWidth", "CanvasEdit_RtHeight", "RtPreset_128", "RtPreset_256", "RtPreset_512", "RtPreset_1024", "RtPreset_2048", "RtFilterPickBtn", "RtDepthToggle", "RtRevertBtn", "RtApplyBtn", "RtPreviewFitBtn", "RtPreviewOneToOneBtn"], &mut labels);
        select(&mut state, &app, cam);
        let cam_count = geometry(&mut app, &mut state, size, &camera_controls, &mut labels);
        select(&mut state, &app, image);
        let image_count = geometry(&mut app, &mut state, size, &[actions::IMAGE, "UiImgClearRtBtn", "UiImgRtRebindBtn", "UiImgPreserveAspectToggle"], &mut labels);
        assert_eq!(labels.len(), 18, "missing button labels");
        layouts.push(json!({"window": [w, h], "inspector_width": 200, "controls": asset_count + cam_count + image_count, "preset_rows": [3, 2], "labels": labels, "clips": 0, "overlaps": 0}));
    }
    checks.push(json!({ "case": "CRTU-11", "geometry": layouts, "bound_image_labels_880x640": bound_image_labels }));
    Ok(())
}

#[test]
fn camera_main_display_popup_requires_its_owner_but_inline_action_does_not() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let [first, second] = [0, 1].map(|_| app.world.spawn((
        LocalTransform::IDENTITY, crate::canvas_ops::orthographic_camera(), CameraTargetTexture::default(),
    )).id());
    select(&mut state, &app, first);
    command(&mut state, &mut app, "CompMenu_Camera");
    select(&mut state, &app, second);
    let before = tx(&app);
    command(&mut state, &mut app, actions::CAMERA_MENU_MAIN_DISPLAY);
    assert_eq!(tx(&app), before);
    assert!(camera_target(&app, first).is_some() && camera_target(&app, second).is_some());

    command(&mut state, &mut app, "CompMenu_Camera");
    command(&mut state, &mut app, actions::CAMERA_MENU_MAIN_DISPLAY);
    state.close_menus();
    assert_eq!(tx(&app), before + 1);
    assert!(camera_target(&app, first).is_some() && camera_target(&app, second).is_none());
    state.undo(&mut app).unwrap();
    assert!(camera_target(&app, second).is_some());
    command(&mut state, &mut app, "CamRemoveTargetCompBtn");
    assert_eq!(tx(&app), before + 1);
    assert!(camera_target(&app, first).is_some() && camera_target(&app, second).is_none());
}

#[test]
fn render_texture_authoring() {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_3802ac45");
    let flag = "--verify-camera-render-texture".to_owned();
    assert!(super::run_if_requested(std::slice::from_ref(&flag)).unwrap().is_err());
    let args = ["--nographics".into(), flag, output.to_string_lossy().into_owned(), "--authoring-only".into()];
    super::run_if_requested(&args).unwrap().unwrap();
}
