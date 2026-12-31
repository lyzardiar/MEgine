use super::*;
use crate::{animator_panel, control_actions, controls::EditorInputController, controls_ctx::hover_name, workspace::find_rect};
use me_anim::AnimatorStateNode;
use me_ecs::{LocalTransform, WorldTransform};
use me_scene::{SceneName, SerializedSkinnedMesh3D, TransactionLog};
use winit::event::{ElementState, MouseButton};

fn model(project: &Path, name: &str, weight: f32) -> PathBuf {
    let assets = project.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let mut bytes = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bytes.extend(value.to_le_bytes()); }
    bytes.extend([0; 12]);
    for value in [weight, 0.0, 0.0, 0.0].repeat(3).into_iter().chain([0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]) { bytes.extend(value.to_le_bytes()); }
    std::fs::write(assets.join(format!("{name}.bin")), &bytes).unwrap();
    let path = assets.join(format!("{name}.gltf"));
    std::fs::write(&path, format!(r#"{{
        "asset":{{"version":"2.0"}},
        "buffers":[{{"uri":"{name}.bin","byteLength":128}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":12}},
            {{"buffer":0,"byteOffset":48,"byteLength":48}},{{"buffer":0,"byteOffset":96,"byteLength":8}},{{"buffer":0,"byteOffset":104,"byteLength":24}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
            {{"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}},
            {{"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]}},{{"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"}}],
        "nodes":[{{"mesh":0,"skin":0}},{{"name":"Root"}}],"scenes":[{{"nodes":[0,1]}}],"scene":0,
        "skins":[{{"joints":[1]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}},"material":0}}]}}],
        "animations":[{{"name":"Move","samplers":[{{"input":3,"output":4}}],"channels":[{{"sampler":0,"target":{{"node":1,"path":"translation"}}}}]}}],
        "materials":[{{"name":"Fixture","pbrMetallicRoughness":{{"baseColorFactor":[0.4,0.2,0.5,1],"metallicFactor":0.25,"roughnessFactor":0.8}}}}]
    }}"#)).unwrap();
    path
}

fn stage() -> me_project::StagingDir {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&path).unwrap();
    me_project::StagingDir::new(&path).unwrap()
}

fn inspector(app: &App, state: &EditorState, w: f32, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    tree
}

fn rect(tree: &UiTree, id: &str) -> me_ui::UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing node {id}")) }

fn reveal(app: &mut App, state: &mut EditorState, id: &str, width: f32, height: f32) -> UiTree {
    let tree = inspector(app, state, width, height);
    let body = rect(&tree, "InspectorBody");
    let content = rect(&tree, "InspectorContent");
    crate::panels::set_scroll_max(state, 3, content.height - body.height + 16.0);
    let target = rect(&tree, id);
    let offset = target.y + target.height * 0.5 - (body.y + body.height * 0.6);
    crate::controls_ctx::route_wheel_scroll([body.x + body.width * 0.5, body.y + body.height * 0.5],
        winit::event::MouseScrollDelta::LineDelta(0.0, -offset / 66.0), Some(&tree), state, app);
    inspector(app, state, width, height)
}

fn click(tree: &UiTree, input: &mut EditorInputController, state: &mut EditorState, app: &mut App, id: &str, t: f32) {
    let r = rect(tree, id);
    input.cursor_px = [r.x + r.width * t, r.y + r.height * 0.5];
    assert_eq!(hover_name(tree, input.cursor_px[0], input.cursor_px[1]), id);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

mod scene_surface;
mod animator_3d;

#[test]
fn skin3d_importer_samples_each_duplicate_clip_name_by_source_index() {
    let stage = stage();
    let path = model(stage.path(), "Duplicate", 1.0);
    let mut doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut other = doc["animations"][0].clone();
    other["samplers"][0]["interpolation"] = serde_json::json!("STEP");
    doc["animations"].as_array_mut().unwrap().push(other);
    std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path);
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let tree = inspector(&app, &state, 380.0, 1000.0);
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_2", 0.5);
    for (row, expected) in [(0, 0.5), (1, 0.0), (0, 0.5)] {
        let tree = inspector(&app, &state, 380.0, 1000.0);
        click(&tree, &mut input, &mut state, &mut app, &format!("GlbClipRow_{row}"), 0.5);
        click(&tree, &mut input, &mut state, &mut app, "Slider_GlbPrevTime", 0.5);
        let mut scene = ExtractedScene::material_preview(None, 1.0);
        apply_preview_model(&state, &mut scene);
        let x = scene.skin_matrices[1].cols[3][0];
        assert!((x - expected).abs() < 1e-4, "Move[{row}] x={x}, expected {expected}");
    }
}

#[test]
fn skin3d_ui_importer_tabs_diagnostics_and_shared_preview_sample() {
    let stage = stage();
    let path = model(stage.path(), "Bar", 1.0);
    let bad = model(stage.path(), "Bad", 1.6);
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path);
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let w = 200.0;
    let h = 600.0;
    let tree = inspector(&app, &state, w, h);
    let tabs: Vec<_> = (0..4).map(|i| rect(&tree, &format!("GlbTab_{i}"))).collect();
    assert!(tabs.iter().all(|tab| tab.width >= 42.0 && tab.x + tab.width <= w));
    assert!(tabs.windows(2).all(|pair| pair[0].x + pair[0].width <= pair[1].x));
    assert!({ let button = rect(&tree, "AssetOpenSelectedBtn"); button.y + button.height <= rect(&tree, "AssetRevealBtn").y });
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_1", 0.5);
    let tree = inspector(&app, &state, w, h);
    assert!(find_rect(&tree, "GlbJointList").is_some());
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_2", 0.5);
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbClipRow_0", 0.5);
    click(&tree, &mut input, &mut state, &mut app, "Slider_GlbPrevTime", 0.5);
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    scene.set_preview_skin_palette(&importer_palette(&state).unwrap());
    assert!((scene.skin_matrices[1].cols[3][0] - 0.5).abs() < 1e-4);
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_3", 0.5);
    assert!(find_rect(&inspector(&app, &state, w, h), "GlbMatSummary").is_some());
    let preview = preview_material(&state, 17).unwrap();
    assert_eq!(preview.mesh_id, 17);
    assert_eq!(preview.base_color, [0.4, 0.2, 0.5, 1.0]);
    assert_eq!((preview.metallic, preview.roughness), (0.25, 0.8));
    assert!(find_rect(&tree, "MaterialPreviewViewport").is_some());
    state.selected_asset = Some(bad);
    let tree = inspector(&app, &state, w, h);
    let labels: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("GlbImportFault::") => {
            assert!(!node.style.ellipsis && node.computed_rect.x + node.computed_rect.width <= w);
            Some(text.as_str())
        }
        _ => None,
    }).collect();
    assert!(labels.join(" ").contains("UnnormalizedWeights"));
    assert!(labels.join(" ").contains("vertex_index: Some(0)"));
    assert!(rect(&tree, "Btn_GlbReimportFault").width >= 20.0);
    let tree = reveal(&mut app, &mut state, "AssetRevealBtn", w, 340.0);
    let action = rect(&tree, "AssetRevealBtn");
    assert_eq!(hover_name(&tree, action.x + action.width * 0.5, action.y + action.height * 0.5), "AssetRevealBtn");
}

#[test]
fn skin3d_ui_material_slot_preview_and_factor_export_are_independent_of_mesh_and_scene() {
    let stage = stage();
    let path = model(stage.path(), "Robot", 1.0);
    let mut data: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    data["materials"].as_array_mut().unwrap().push(serde_json::json!({
        "name": "Body/Metal", "pbrMetallicRoughness": {"baseColorFactor": [0.1,0.8,0.2,0.7], "metallicFactor": 0.9, "roughnessFactor": 0.2},
        "emissiveFactor": [0.2,0.1,0.0], "alphaMode":"MASK", "alphaCutoff":0.6, "doubleSided":true
    }));
    data["materials"][0]["alphaMode"] = "BLEND".into();
    std::fs::write(&path, data.to_string()).unwrap();
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.open_project_assets_dir(stage.path().join("assets"));
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let (w, h) = (200.0, 880.0);
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_3", 0.5);
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "PreviewMode_Mat", 0.5);
    let blend = material_preview(&state).unwrap();
    assert_eq!(blend.base_color, [0.4,0.2,0.5,1.0]);
    assert!(blend.transparent && blend.alpha_cutoff == 0.0 && blend.normal_scale == 1.0);
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbPreviewMat_1", 0.5);
    let scene = crate::viewport_scene::build_preview_scene(&app, &state, 1.4);
    assert_eq!((scene.draws[0].mesh_id, scene.draws[0].base_color), (1, [0.1,0.8,0.2,0.7]));
    assert!(scene.draws[0].skin.is_none());
    let mesh = material_preview(&state).unwrap();
    assert_eq!((mesh.metallic, mesh.roughness, mesh.emissive), (0.9, 0.2, [0.2,0.1,0.0]));
    assert_eq!((mesh.alpha_cutoff, mesh.transparent, mesh.double_sided), (0.6, false, true));
    let tree = inspector(&app, &state, w, h);
    assert!(rect(&tree, "GlbSaveMat_1").x + rect(&tree, "GlbSaveMat_1").width <= w);
    click(&tree, &mut input, &mut state, &mut app, "PreviewMode_Mesh", 0.5);
    assert!(material_preview(&state).is_none());
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbSaveMat_1", 0.5);
    assert!(state.show_material_preview && state.preview_mode == crate::state::PreviewMode::Material);
    let saved = state.selected_asset.as_ref().unwrap();
    assert!(saved.ends_with("Materials/Body_Metal.mat.ron") && me_asset::AssetMeta::sidecar_path(saved).is_file(), "{saved:?}");
    let restored = crate::asset_db::material_inspector::preview(&state).unwrap();
    assert_eq!(restored, mesh);
    assert!(me_scene::MaterialMap::ALL.into_iter().all(|map| crate::asset_db::material_inspector::preserve(&state, map)));
    let first = saved.clone();
    let bytes = std::fs::read(&first).unwrap();
    state.selected_asset = Some(path.clone());
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbSaveMat_1", 0.5);
    let next = state.selected_asset.as_ref().unwrap();
    assert!(next.ends_with("Materials/Body_Metal 2.mat.ron") && me_asset::AssetMeta::sidecar_path(next).is_file());
    assert_eq!(std::fs::read(&first).unwrap(), bytes);
    assert_eq!(std::fs::read(next).unwrap(), bytes);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).unwrap()).unwrap(), data);
}

#[test]
fn skin3d_ui_implicit_material_previews_and_saves_only_the_default_slot() {
    let stage = stage();
    let path = model(stage.path(), "Plain", 1.0);
    let mut data: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    data.as_object_mut().unwrap().remove("materials");
    data["meshes"][0]["primitives"][0].as_object_mut().unwrap().remove("material");
    std::fs::write(&path, data.to_string()).unwrap();
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.open_project_assets_dir(stage.path().join("assets"));
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let (w, h) = (200.0, 680.0);
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_3", 0.5);
    let tree = inspector(&app, &state, w, h);
    assert!(find_rect(&tree, "GlbSaveMat_1").is_none());
    assert!(preview_command(&mut state, "GlbSaveMat_1"));
    assert_eq!(state.selected_asset.as_ref(), Some(&path));
    click(&tree, &mut input, &mut state, &mut app, "GlbPreviewMat_0", 0.5);
    let mesh = material_preview(&state).unwrap();
    assert_eq!((mesh.base_color, mesh.metallic, mesh.roughness), ([1.0; 4], 1.0, 1.0));
    assert!(!stage.path().join("assets/Materials").exists());
    let tree = inspector(&app, &state, w, h);
    click(&tree, &mut input, &mut state, &mut app, "GlbSaveMat_0", 0.5);
    let saved = state.selected_asset.as_ref().unwrap();
    assert!(saved.ends_with("Materials/Plain Material.mat.ron") && me_asset::AssetMeta::sidecar_path(saved).is_file(), "{saved:?}");
    assert_eq!(crate::asset_db::material_inspector::preview(&state), Some(mesh));
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).unwrap()).unwrap(), data);
}

#[test]
fn animator_attachment_preserves_each_mesh_clip_and_explicit_bind_pose() {
    let stage = stage();
    let source = ModelSource::from_file(stage.path(), &model(stage.path(), "Actor", 1.0)).unwrap();
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    let mut app = crate::build_editor_app(true);
    let entities = ["Move", ""].map(|clip| {
        let binding = SerializedSkinnedMesh3D { model_path: source.relative.clone(), clip_name: clip.into(), initial_time: 0.5, ..Default::default() };
        app.world.spawn((SkinnedMesh3D::from(&binding), MeshRenderer::default(), SceneName(format!("Actor {clip}")), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id()
    });
    state.select_entities(crate::selection::Selection::group(entities.to_vec()), &app);
    state.sync_after_scene_edit(&mut app);
    let sample = |app: &App| entities.map(|e| app.world.get::<SkinMatrices>(e).unwrap().palette[0].cols[3][0]);
    assert_eq!(sample(&app), [0.5, 0.0]);
    control_actions::handle_unity_command("AddComp_Animator", &mut state, &mut app, None);
    let verify = |app: &App| {
        for (entity, clip) in entities.into_iter().zip(["Move", ""]) {
            let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
            assert_eq!(ctrl.states.len(), 1);
            assert_eq!(ctrl.states[0].motion, clip);
            assert!(ctrl.parameters.is_empty() && ctrl.transitions.is_empty());
        }
        assert_eq!(sample(app), [0.5, 0.0]);
    };
    verify(&app);
    state.undo(&mut app).unwrap();
    assert!(entities.iter().all(|&e| app.world.get::<AnimatorController>(e).is_none()));
    assert_eq!(sample(&app), [0.5, 0.0]);
    state.redo(&mut app).unwrap();
    verify(&app);
    for e in entities { app.world.get_mut::<AnimatorController>(e).unwrap().states[0].motion = "Other".into(); }
    for command in ["CompMenu_Animator", "CompCtx_Reset"] {
        assert!(control_actions::handle_unity_command(command, &mut state, &mut app, None), "{command}");
    }
    verify(&app);
    state.undo(&mut app).unwrap();
    for e in entities { assert_eq!(app.world.get::<AnimatorController>(e).unwrap().states[0].motion, "Other"); }
}

#[test]
fn skin3d_ui_entity_scrub_enable_clip_and_animator_motion_are_undoable() {
    let stage = stage();
    let path = model(stage.path(), "Bar", 1.0);
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.focus_panel = FocusPanel::Hierarchy;
    let mut app = crate::build_editor_app(true);
    let source = ModelSource::from_file(stage.path(), &path).unwrap();
    let binding = SerializedSkinnedMesh3D { model_path: source.relative, clip_name: "Move".into(), ..Default::default() };
    let entity = app.world.spawn((SkinnedMesh3D::from(&binding), MeshRenderer::default(), SceneName("Bar".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);
    state.sync_after_scene_edit(&mut app);
    let mut input = EditorInputController::default();
    let tree = reveal(&mut app, &mut state, "Chk_Skin3dEnabled", 200.0, 780.0);
    assert!({ let label = rect(&tree, "Skin3dModel::label"); label.y + label.height <= rect(&tree, "Slot_Skin3dModel").y });
    click(&tree, &mut input, &mut state, &mut app, "Chk_Skin3dEnabled", 0.5);
    assert!(!app.world.get::<SkinnedMesh3D>(entity).unwrap().enabled);
    let meta = crate::mesh_inspector::resolve_mesh_meta(&state, 1).unwrap().with_skin_stream();
    assert!(instance_palette(&app, &state, entity, &meta).is_none());
    state.undo(&mut app).unwrap();
    assert!(instance_palette(&app, &state, entity, &meta).is_some());
    let tree = reveal(&mut app, &mut state, "Slider_Skin3dTime", 200.0, 640.0);
    let time = rect(&tree, "Slider_Skin3dTime");
    input.cursor_px = [time.x + time.width * 0.1, time.y + 10.0];
    assert_eq!(hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "Slider_Skin3dTime");
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    for t in [0.2, 0.4, 0.6] { input.handle_cursor_moved(time.x + time.width * t, input.cursor_px[1], Some(&tree), &mut state, &mut app); }
    assert_eq!(app.world.get::<SkinnedMesh3D>(entity).unwrap().initial_time, 0.0);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0] - 0.6).abs() < 1e-4);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert!((app.world.get::<SkinnedMesh3D>(entity).unwrap().initial_time - 0.6).abs() < 1e-4);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<SkinnedMesh3D>(entity).unwrap().initial_time, 0.0);
    state.redo(&mut app).unwrap();
    assert!((app.world.get::<SkinnedMesh3D>(entity).unwrap().initial_time - 0.6).abs() < 1e-4);
    let tree = reveal(&mut app, &mut state, "Pick_Skin3dClip", 200.0, 640.0);
    click(&tree, &mut input, &mut state, &mut app, "Pick_Skin3dClip", 0.5);
    assert_eq!(state.open_menu, OpenMenu::Skin3dPicker);
    control_actions::handle_unity_command("SkinClip_0", &mut state, &mut app, None);
    assert!(app.world.get::<SkinnedMesh3D>(entity).unwrap().clip_name.is_empty());
    state.undo(&mut app).unwrap();

    let mut controller = AnimatorController::default();
    controller.states = vec![AnimatorStateNode { name: "Idle".into(), motion: String::new(), motion_2d: None, blend_tree_1d: None, blend_tree_2d_directional: None, blend_tree_2d_cartesian: None, blend_tree_3d: None, events_3d: vec![], speed: 1.0, looping: true, duration: 1.0, position: [0.0; 2], bob_amp: 12.0, spin_deg: 90.0 }];
    controller.default_state = "Idle".into();
    controller.current_state = "Idle".into();
    app.world.entity_mut(entity).insert(controller);
    state.tools.anim_selected = crate::tool_state::AnimatorSelection::State(0);
    let graph = |state: &EditorState, app: &App, width: f32| {
        let mut tree = UiTree::new();
        let root = animator_panel::build_animator_body(&mut tree, app, state, width, 410.0);
        tree.set_root(root);
        tree.compute_layout(width, 410.0);
        tree
    };
    let narrow = graph(&state, &app, 440.0);
    assert!(find_rect(&narrow, "AnimatorSidebar").is_none());
    click(&narrow, &mut input, &mut state, &mut app, "Btn_AnimatorSkin3dSidebar", 0.5);
    for width in [200.0, 320.0, 440.0, 600.0] {
        let mut tree = graph(&state, &app, width);
        crate::inspector_anim2d::blend::layout(&mut tree, &state);
        let picker = rect(&tree, "Pick_AnimStateMotion3D");
        let view = rect(&tree, "AnimatorSidebar");
        assert!(picker.x >= view.x && picker.x + picker.width <= view.x + view.width && picker.y >= view.y && picker.y + picker.height <= view.y + view.height);
        assert_eq!(hover_name(&tree, picker.x + picker.width * 0.5, picker.y + picker.height * 0.5), "Pick_AnimStateMotion3D");
    }
    let key = |state: &mut EditorState, app: &mut App, code| crate::inspector_anim2d::blend::navigate(state, app, code, false);
    use winit::keyboard::KeyCode;
    for _ in 0..3 { assert!(key(&mut state, &mut app, KeyCode::Tab)); }
    assert_eq!(state.animator2d.blend.focus(), Some("Pick_AnimStateMotion3D"));
    assert!(key(&mut state, &mut app, KeyCode::Enter));
    assert_eq!(state.open_menu, OpenMenu::Skin3dPicker);
    state.close_menus();
    let narrow = graph(&state, &app, 440.0);
    click(&narrow, &mut input, &mut state, &mut app, "Pick_AnimStateMotion3D", 0.5);
    control_actions::handle_unity_command("SkinClip_1", &mut state, &mut app, None);
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().states[0].motion, "Move");
    let wide = graph(&state, &app, 600.0);
    assert!(find_rect(&wide, "Pick_AnimStateMotion3D").is_some(),
        "motion after change: selected={:?}, sidebar={:?}, entity={:?}", state.tools.anim_selected, state.tools.anim_sidebar, state.inspected_entity());
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<AnimatorController>(entity).unwrap().states[0].motion.is_empty());
    let wide = graph(&state, &app, 600.0);
    assert!(find_rect(&wide, "Pick_AnimStateMotion3D").is_some(),
        "motion after undo: selected={:?}, sidebar={:?}, entity={:?}", state.tools.anim_selected, state.tools.anim_sidebar, state.inspected_entity());
    state.redo(&mut app).unwrap();
    assert_eq!(crate::animator_skin3d_ext::motion(&state, &app, entity), Some("Move"));
    assert!(find_rect(&graph(&state, &app, 600.0), "Pick_AnimStateMotion3D").is_some());

    // Replacing the graph can put a different state at exactly the same index.
    let mut changed = app.world.get::<AnimatorController>(entity).unwrap().clone();
    changed.states[0].name = "Run".into();
    changed.default_state = "Run".into();
    changed.current_state = "Run".into();
    state.commit_tx(&mut app, me_scene::TransactionBatch {
        label: "Replace graph".into(),
        ops: vec![me_scene::SceneOp::SetAnimatorController {
            entity_bits: entity.to_bits(), controller: Some(Box::new((&changed).into())),
        }],
    }).unwrap();
    state.tools.anim_selected = crate::tool_state::AnimatorSelection::State(0);
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().states[0].name, "Run");
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().states[0].name, "Idle");
    assert_eq!(state.tools.anim_selected, crate::tool_state::AnimatorSelection::None);
}

#[test]
fn skin3d_mesh_filter_search_rebind_preserves_material_clip_and_persisted_guid() {
    use crate::{component_search, menu_engine::MenuEntry, state::CompKind};
    use winit::keyboard::KeyCode;
    let stage = stage();
    let path = model(stage.path(), "Runner", 1.0);
    let guid = me_asset::AssetMeta::load_or_create(&path, "assets/Runner.gltf", me_asset::ImporterKind::GltfMesh).unwrap().guid;
    model(stage.path(), "Broken", 0.2);
    let mut state = EditorState::default();
    state.project_root = stage.path().into();
    state.open_project_assets_dir(stage.path().join("assets"));
    let mut app = crate::build_editor_app(true);
    let original = SerializedSkinnedMesh3D { model_path: "assets/Removed.gltf".into(), clip_name: "Move".into(), initial_time: 0.4, ..Default::default() };
    let color = [0.7, 0.1, 0.2, 1.0];
    let mesh = MeshRenderer { base_color: color, roughness: 0.3, ..Default::default() };
    let entity = app.world.spawn((SkinnedMesh3D::from(&original), mesh, SceneName("Target".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let other = app.world.spawn((MeshRenderer::default(), SceneName("Other".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    state.select_entity(Some(other), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(entity);
    state.sync_after_scene_edit(&mut app);
    let mut input = EditorInputController::default();
    let enter = |state: &mut EditorState, app: &mut App| assert!(component_search::key(Some(KeyCode::Enter), None, false, false, false, state, app, None));
    let binding = |app: &App| SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(entity).unwrap());
    let tree = reveal(&mut app, &mut state, "InspMeshField", 200.0, 720.0);
    click(&tree, &mut input, &mut state, &mut app, "InspMeshField", 0.5);
    assert_eq!(state.open_menu, OpenMenu::MeshPick);
    let entries = component_search::entries(&state, &app).0;
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|item| matches!(item, MenuEntry::Item { id, .. } if id.starts_with("SkinMesh_Asset_"))));
    assert!(component_search::text(&mut state, "broken"));
    enter(&mut state, &mut app);
    assert!(state.status_message.contains("UnnormalizedWeights"), "{}", state.status_message);
    assert_eq!(binding(&app), original);
    let old_mesh = *app.world.get::<MeshRenderer>(entity).unwrap();
    for kind in [CompKind::MeshFilter, CompKind::MeshRenderer] {
        state.context_comp = Some(kind);
        let menu = crate::context_menus::build_component_context_menu(&state, &app);
        assert!(!menu.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: true, .. } if id == "CompCtx_Remove")));
        if kind == CompKind::MeshFilter {
            assert!(menu.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: true, .. } if id == "SkinFilter_Rebind")));
            for id in ["MatMesh_2", "CompCtx_Reset", "CompCtx_Paste"] { control_actions::handle_unity_command(id, &mut state, &mut app, None); }
        }
        control_actions::handle_unity_command("CompCtx_Remove", &mut state, &mut app, None);
    }
    assert_eq!(app.world.get::<MeshRenderer>(entity), Some(&old_mesh));
    let index = state.asset_index.iter().position(|asset| asset.path == path).unwrap();
    let id = format!("SkinMesh_Asset_{index}");
    for (locked, playing, paused) in [(true, false, false), (false, true, false), (false, false, true)] {
        if locked { state.locked_entities.insert(entity.to_bits()); } else { state.locked_entities.remove(&entity.to_bits()); }
        state.is_playing = playing;
        state.is_paused = paused;
        control_actions::handle_unity_command(&id, &mut state, &mut app, None);
        assert!(crate::skinning_3d::drop_gltf_model(&tree, &mut state, &mut app, None, [0.0; 2], "InspMeshField", &path));
        assert_eq!(binding(&app), original);
    }
    state.is_paused = false;
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    control_actions::handle_unity_command("SkinFilter_Rebind", &mut state, &mut app, None);
    assert_eq!(state.component_search.model_anchor, Some("CompMenu_MeshFilter"));
    state.refresh_assets();
    assert_eq!(state.open_menu, OpenMenu::None);
    let tree = reveal(&mut app, &mut state, "InspMeshField", 200.0, 720.0);
    click(&tree, &mut input, &mut state, &mut app, "InspMeshField", 0.5);
    assert_eq!(state.open_menu, OpenMenu::MeshPick);
    assert!(component_search::text(&mut state, "assets RUNN"));
    assert_eq!(component_search::focused(&state, &app), Some(id));
    enter(&mut state, &mut app);
    let expected = SerializedSkinnedMesh3D { model_path: "assets/Runner.gltf".into(), model_guid: Some(guid), ..original.clone() };
    assert_eq!(binding(&app), expected);
    assert_eq!(app.world.get::<MeshRenderer>(other).unwrap(), &MeshRenderer::default());
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().base_color, color);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Rebind Skinned Mesh 3D"));
    assert_eq!(binding(&app), original);
    state.redo(&mut app).unwrap();
    assert_eq!(binding(&app), expected);
    let file = stage.path().join("assets/Rebound.mscene.bin");
    me_scene::save_scene_bin(&file, &me_scene::capture_scene_document(&mut app.world, "Rebound")).unwrap();
    state.open_scene_document(&file, &mut app).unwrap();
    state.select_by_name(&mut app, "Target");
    let restored = state.selected.unwrap();
    assert_eq!(SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(restored).unwrap()), expected);
    assert_eq!(app.world.get::<MeshRenderer>(restored).unwrap().base_color, color);
    assert!((app.world.get::<SkinMatrices>(restored).unwrap().palette[0].cols[3][0] - 0.4).abs() < 1e-4);
}

#[test]
fn skin3d_ui_missing_model_drag_rebind_restores_and_undoes_binding() {
    for field in ["Slot_Skin3dModel", "InspMeshField"] { drag_rebind(field); }
}

fn drag_rebind(field: &str) {
    let stage = stage();
    let replacement = model(stage.path(), "Replacement", 1.0);
    let mut state = EditorState::for_project(stage.path().to_owned(), stage.path().join("assets"));
    state.focus_panel = FocusPanel::Hierarchy;
    let mut app = crate::build_editor_app(true);
    let missing = SerializedSkinnedMesh3D { model_path: "assets/Missing.gltf".into(), clip_name: "Move".into(), initial_time: 0.4, ..Default::default() };
    let entity = app.world.spawn((SkinnedMesh3D::from(&missing), MeshRenderer::default(), SceneName("Bar".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);
    state.sync_after_scene_edit(&mut app);
    let mut tree = reveal(&mut app, &mut state, field, 200.0, 640.0);
    assert!(tree.iter().any(|(_, node)| node.name.starts_with("MeshFilterCard::missing")));
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with("MrWorldBounds")));
    assert!(find_rect(&tree, "Btn_Skin3dRebind").is_some());
    assert_eq!(badge(&app, &state, entity).unwrap().1, pk::ERR);
    let index = state.project_items().iter().position(|entry| entry.path == replacement)
        .expect("the mounted test project must expose the replacement model");
    let source_id = format!("ProjItem_{index}");
    // A real Project grid carries the generation used by the stale-row guard.
    let inspector_root = tree.root().unwrap();
    let panes = tree.spawn("SkinTestPanes", WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, width: Some(760.0), height: Some(640.0), ..Default::default()
    });
    let project = crate::project_panel::build_project_body(&mut tree, &state, 560.0, 640.0);
    tree.add_child(panes, inspector_root);
    tree.add_child(panes, project);
    tree.set_root(panes);
    tree.compute_layout(760.0, 640.0);
    let source = rect(&tree, &source_id);
    let cursor = [source.x + source.width * 0.5, source.y + source.height * 0.5];
    assert_eq!(hover_name(&tree, cursor[0], cursor[1]), source_id);
    assert!(crate::project_panel::hit::current(&tree, cursor, &source_id, &state));
    let mut input = EditorInputController::default();
    input.cursor_px = cursor;
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    assert_eq!(state.focus_panel, FocusPanel::Hierarchy);
    let slot = rect(&tree, field);
    input.handle_cursor_moved(slot.x + slot.width * 0.5, slot.y + slot.height * 0.5, Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let skin = app.world.get::<SkinnedMesh3D>(entity).unwrap();
    assert_eq!(skin.model_path, "assets/Replacement.gltf");
    assert_eq!(skin.initial_time, 0.4);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0] - 0.4).abs() < 1e-4);
    assert_eq!(badge(&app, &state, entity).unwrap().1, pk::IC_PHYSICS);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Rebind Skinned Mesh 3D"));
    assert_eq!(SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(entity).unwrap()), missing);
}

#[test]
fn mesh_info_project_model_uses_its_mesh_in_lit_and_albedo_without_a_material_tab() {
    use crate::state::PreviewMode;
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    use me_render::{DebugViewMode, FrameTarget};

    let project = stage();
    let path = model(project.path(), "Preview", 1.0);
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.path().to_owned(), project.path().join("assets"));
    state.selected_asset = Some(path.clone());
    state.focus_panel = FocusPanel::Project;
    state.show_material_preview = true;
    // Material was selected previously for a different Inspector target.
    state.preview_mode = PreviewMode::Material;
    let ui = inspector(&app, &state, 200.0, 500.0);
    assert!(find_rect(&ui, "PreviewMode_Mesh").is_none());
    assert!(find_rect(&ui, "PreviewMode_Mat").is_none());
    assert!(ui.iter().any(|(_, node)| node.name == "PreviewFooter::lbl"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Mesh preview unavailable")));
    let albedo_button = rect(&ui, "PrevShade_Albedo");
    assert!(albedo_button.width > 20.0 && albedo_button.x + albedo_button.width <= 200.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let output = OffscreenCaptureTarget::new(&gpu, 96, 96);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    sync_preview(&state, &mut renderer);
    let mesh = metadata(&state, &path).unwrap();
    assert_ne!(mesh.mesh_id, 1);
    assert_eq!(mesh.vertex_count, 3);

    let lit = crate::viewport_scene::build_preview_scene(&app, &state, 1.0);
    assert_eq!(lit.draws[0].mesh_id, mesh.mesh_id);
    assert!(control_actions::handle_unity_command("PrevShade_Albedo", &mut state, &mut app, None));
    let albedo = crate::viewport_scene::build_preview_scene(&app, &state, 1.0);
    assert_eq!(albedo.debug_mode, DebugViewMode::Albedo);
    assert_eq!(albedo.draws[0].mesh_id, mesh.mesh_id);
    assert_eq!(albedo.draws[0].base_color, [0.4, 0.2, 0.5, 1.0]);
    let mut capture = |scene: &ExtractedScene| {
        renderer.render_urp_with_debug(scene, FrameTarget {
            color: &output.view, depth: None, size: [96, 96], format: output.format
        }, None);
        output.readback_rgba8(&gpu).unwrap()
    };
    let lit_pixels = capture(&lit);
    let albedo_pixels = capture(&albedo);
    assert!(lit_pixels.chunks_exact(4).zip(albedo_pixels.chunks_exact(4)).any(|(a, b)|
        a.iter().zip(b).take(3).any(|(a, b)| a.abs_diff(*b) > 5)));
}

#[cfg(test)]
#[path = "skin3d_picker_entry_tests.rs"]
mod picker_entry_tests;

#[path = "model_refresh_tests.rs"]
mod model_refresh_tests;

#[test]
fn skin3d_importer_reimport_is_disabled_in_play_and_failure_retains_the_previous_model() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};

    let project = stage();
    let path = model(project.path(), "Arm", 1.0);
    let assets = project.path().join("assets");
    let mut state = EditorState::for_project(project.path().to_owned(), assets);
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    let mut app = crate::build_editor_app(true);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let output = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut renderer = SceneRenderer::new(gpu, output.format);
    state.instantiate_model_3d(&mut app, &mut renderer, &path, None);
    let entity = state.selected.expect("instantiated model");
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    sync_preview(&state, &mut renderer);
    let original = metadata(&state, &path).unwrap().mesh_id;
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);

    state.is_playing = true;
    for paused in [false, true] {
        state.is_paused = paused;
        let tree = inspector(&app, &state, 320.0, 640.0);
        assert!(find_rect(&tree, "Btn_GlbReimport").is_none());
        let disabled = rect(&tree, "Btn_GlbReimport::disabled");
        assert_ne!(hover_name(&tree, disabled.x + disabled.width * 0.5, disabled.y + disabled.height * 0.5), "Btn_GlbReimport");
        assert!(control_actions::handle_unity_command("Btn_GlbReimport", &mut state, &mut app, Some(&mut renderer)));
        assert!(state.status_message.contains("Stop Play mode"));
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);
    }
    state.is_playing = false;
    state.is_paused = false;
    assert!(find_rect(&inspector(&app, &state, 320.0, 640.0), "Btn_GlbReimport").is_some());

    std::fs::write(&path, "{}").unwrap();
    assert!(control_actions::handle_unity_command("Btn_GlbReimport", &mut state, &mut app, Some(&mut renderer)));
    assert!(state.status_message.contains("Model reimport failed"), "{}", state.status_message);
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);
    sync_preview(&state, &mut renderer);
    assert_eq!(metadata(&state, &path).unwrap().mesh_id, original);

    model(project.path(), "Arm", 1.0);
    // Restore the source with a real geometry change. Reimporting identical
    // bytes must keep the old GPU slot, even after a failed attempt.
    let buffer = project.path().join("assets/Arm.bin");
    let mut vertices = std::fs::read(&buffer).unwrap();
    vertices[12..16].copy_from_slice(&0.75f32.to_le_bytes());
    std::fs::write(&buffer, vertices).unwrap();
    let tree = inspector(&app, &state, 320.0, 640.0);
    let button = rect(&tree, "Btn_GlbReimport");
    let mut input = EditorInputController::default();
    input.cursor_px = [button.x + button.width * 0.5, button.y + button.height * 0.5];
    assert_eq!(hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "Btn_GlbReimport");
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, Some(&mut renderer));
    }
    assert!(state.status_message.contains("Reimported"), "{}", state.status_message);
    let updated = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    assert_ne!(updated, original);
    sync_preview(&state, &mut renderer);
    assert_eq!(metadata(&state, &path).unwrap().mesh_id, updated);
    let slots = renderer.all_meshes().len();
    assert!(control_actions::handle_unity_command("Btn_GlbReimport", &mut state, &mut app, Some(&mut renderer)));
    assert!(state.status_message.contains("Reimported"), "{}", state.status_message);
    sync_preview(&state, &mut renderer);
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, updated);
    assert_eq!(metadata(&state, &path).unwrap().mesh_id, updated);
    assert_eq!(renderer.all_meshes().len(), slots);
}

#[test]
fn skin3d_drawer_switches_targets_and_keeps_mesh_pose_separate_from_material() {
    use crate::state::PreviewMode;
    use crate::viewport_scene::build_preview_scene;
    let project = stage();
    let path = model(project.path(), "Motion", 1.0);
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.path().to_owned();
    let mesh = MeshRenderer { mesh_id: 3, enabled: false, base_color: [0.7, 0.4, 0.2, 1.0], ..Default::default() };
    let mut palette = SkinMatrices::default();
    palette.palette.push(me_anim::SkinMatrixGpu::IDENTITY);
    palette.palette[0].cols[3][0] = 0.375;
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, mesh, SkinnedMesh3D::default(), palette)).id();
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Hierarchy;
    state.preview_mode = PreviewMode::Mesh;
    let mut input = EditorInputController::default();
    let ui = |app: &App, state: &EditorState| inspector(app, state, 320.0, 720.0);
    let footer = |tree: &UiTree, prefix: &str| tree.iter().any(|(_, node)| node.name == "PreviewFooter::lbl"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.starts_with(prefix)));

    let tree = ui(&app, &state);
    assert!(footer(&tree, "Renderer off"));
    let preview = build_preview_scene(&app, &state, 1.0);
    assert_eq!(preview.draws[0].mesh_id, 3);
    assert_eq!(preview.skin_matrices[1].cols[3][0], 0.375);
    click(&tree, &mut input, &mut state, &mut app, "PreviewMode_Mat", 0.5);
    let sphere = build_preview_scene(&app, &state, 1.0);
    assert_eq!(sphere.draws[0].mesh_id, 1);
    assert_eq!(sphere.draws[0].base_color, mesh.base_color);
    assert!(sphere.draws[0].skin.is_none());
    let tree = ui(&app, &state);
    assert!(footer(&tree, "Material sphere"));
    click(&tree, &mut input, &mut state, &mut app, "PreviewMode_Mesh", 0.5);
    app.world.get_mut::<MeshRenderer>(entity).unwrap().enabled = true;
    app.world.get_mut::<SkinnedMesh3D>(entity).unwrap().enabled = false;
    let bind = build_preview_scene(&app, &state, 1.0);
    assert_eq!(bind.draws[0].mesh_id, 3);
    assert!(bind.draws[0].skin.is_none());
    let tree = ui(&app, &state);
    assert!(footer(&tree, "Skin off"));
    click(&tree, &mut input, &mut state, &mut app, "ToggleMatPreviewBtn", 0.5);
    assert!(find_rect(&ui(&app, &state), "MaterialPreviewViewport").is_none());
    state.selected_asset = Some(path);
    state.focus_panel = FocusPanel::Project;
    let tree = ui(&app, &state);
    assert!(find_rect(&tree, "GlbTab_2").is_some());
    assert!(find_rect(&tree, "MaterialPreviewViewport").is_none());
    click(&tree, &mut input, &mut state, &mut app, "PreviewHeaderBar", 0.75);
    assert!(find_rect(&ui(&app, &state), "MaterialPreviewViewport").is_some());
    state.focus_panel = FocusPanel::Hierarchy;
    assert!(find_rect(&ui(&app, &state), "PreviewMode_Mesh").is_some());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn skin3d_animation_transport_survives_scroll_drags_wraps_and_pauses_on_hide() {
    let project = stage();
    let path = model(project.path(), "Motion", 1.0);
    let mut doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let clip = doc["animations"][0].clone();
    for _ in 0..14 { doc["animations"].as_array_mut().unwrap().push(clip.clone()); }
    std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.path().to_owned();
    state.selected_asset = Some(path);
    state.focus_panel = FocusPanel::Project;
    let mut input = EditorInputController::default();
    let ui = |app: &App, state: &EditorState| inspector(app, state, 200.0, 610.0);
    let read = |state: &EditorState| {
        let cache = state.skin_ui.importer.borrow();
        let (_, _, Ok(model)) = cache.as_ref().unwrap() else { panic!("failed to import") };
        (model.clip, model.time(), model.playing_since.is_some())
    };
    click(&ui(&app, &state), &mut input, &mut state, &mut app, "GlbTab_2", 0.5);
    let original = rect(&ui(&app, &state), "Slider_GlbPrevTime");
    assert!(original.width >= 100.0);
    let tree = reveal(&mut app, &mut state, "GlbClipRow_13", 200.0, 610.0);
    assert!(state.insp_scroll > 0.0);
    assert_eq!(rect(&tree, "Slider_GlbPrevTime").y, original.y);
    click(&tree, &mut input, &mut state, &mut app, "GlbClipRow_13", 0.5);
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    assert_eq!(read(&state), (13, 0.0, true));
    let tree = ui(&app, &state);
    assert!(tree.iter().any(|(_, node)| node.name == "Btn_GlbPrevPlay::lbl"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Pause")));
    let thumb = rect(&tree, "Slider_GlbPrevTime::Thumb");
    input.cursor_px = [thumb.x + 6.0, thumb.y + 6.0];
    assert_eq!(hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "Slider_GlbPrevTime");
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, None);
        assert_eq!(read(&state), (13, 0.0, true));
    }
    {
        let mut cache = state.skin_ui.importer.borrow_mut();
        let (_, _, Ok(model)) = cache.as_mut().unwrap() else { unreachable!() };
        let (start, _) = model.playing_since.unwrap();
        model.advance(start + std::time::Duration::from_millis(2250));
        assert_eq!(model.time(), 0.25);
        assert_eq!(model.pose.as_ref().unwrap().1.palette[0].cols[3][0], 0.25);
    }
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    assert_eq!(read(&state), (13, 0.25, false));
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    input.cursor_px = [original.x + 2.0, original.y + 11.0];
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    for fraction in [0.45, 1.1, 0.75] {
        input.handle_cursor_moved(original.x + original.width * fraction, original.y + 11.0, Some(&tree), &mut state, &mut app);
        let (_, time, playing) = read(&state);
        assert!(!playing);
        assert!((time - fraction.min(1.0)).abs() < 1e-5);
    }
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    click(&tree, &mut input, &mut state, &mut app, "ToggleMatPreviewBtn", 0.5);
    let (_, time, playing) = read(&state);
    assert!(!playing && (time - 0.75).abs() < 1e-5);
    state.insp_scroll = 0.0;
    let tree = ui(&app, &state);
    assert!(find_rect(&tree, "Btn_GlbPrevPlay").is_none());
    click(&tree, &mut input, &mut state, &mut app, "GlbExpandPreview", 0.5);
    let tree = ui(&app, &state);
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    assert!(read(&state).2);
    advance_preview(&state, false);
    assert!(!read(&state).2);
    click(&tree, &mut input, &mut state, &mut app, "Btn_GlbPrevPlay", 0.5);
    click(&tree, &mut input, &mut state, &mut app, "GlbClipRow_1", 0.5);
    assert_eq!(read(&state), (1, 0.0, false));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn skin3d_playback_labels_and_signed_speed_edit_once_and_cancel_on_target_change() {
    let project = stage();
    let path = model(project.path(), "Motion", 1.0);
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.path().to_owned();
    state.focus_panel = FocusPanel::Hierarchy;
    let binding = SkinnedMesh3D { model_path: "assets/Motion.gltf".into(), clip_name: "Move".into(), ..Default::default() };
    let entity = app.world.spawn((binding, MeshRenderer::default(), SceneName("Motion".into()),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);
    state.sync_after_scene_edit(&mut app);
    let mut input = EditorInputController::default();
    let authored = |app: &App| app.world.get::<SkinnedMesh3D>(entity).unwrap().clone();
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    for id in ["Chk_Skin3dPlaying", "Chk_Skin3dLoop"] {
        let tree = reveal(&mut app, &mut state, id, 200.0, 640.0);
        click(&tree, &mut input, &mut state, &mut app, id, 0.6);
    }
    assert!(!authored(&app).playing && !authored(&app).looping);
    assert_eq!(history(&app), 2);
    for (fraction, expected) in [(0.25, -2.0), (0.75, 2.0)] {
        let tree = reveal(&mut app, &mut state, "Slider_Skin3dSpeed", 200.0, 640.0);
        let speed = rect(&tree, "Slider_Skin3dSpeed");
        let old = authored(&app);
        let count = history(&app);
        input.cursor_px = [speed.x + 1.0, speed.y + 11.0];
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        for t in [0.45, fraction, fraction] {
            input.handle_cursor_moved(speed.x + speed.width * t, speed.y + 11.0, Some(&tree), &mut state, &mut app);
        }
        assert_eq!(authored(&app), old);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!((authored(&app).speed - expected).abs() < 1e-4);
        assert_eq!(history(&app), count + 1);
        state.undo(&mut app).unwrap();
        assert_eq!(authored(&app), old);
        state.redo(&mut app).unwrap();
        assert!((authored(&app).speed - expected).abs() < 1e-4);
    }
    let before = history(&app);
    let tree = reveal(&mut app, &mut state, "Slider_Skin3dTime", 200.0, 640.0);
    let track = rect(&tree, "Slider_Skin3dTime");
    let thumb = rect(&tree, "Slider_Skin3dTime::Thumb");
    input.cursor_px = [thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.5];
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, None);
        assert_eq!(authored(&app).initial_time, 0.0);
        assert_eq!(history(&app), before);
    }
    input.cursor_px = [track.x + track.width * 0.5, track.y + 11.0];
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    let sampled = |app: &App| app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0];
    assert!((sampled(&app) - 0.5).abs() < 1e-4);
    state.select_entity(None, &app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(history(&app), before);
    assert_eq!(authored(&app).initial_time, 0.0);
    assert_eq!(sampled(&app), 0.0);

    state.selected_asset = Some(path);
    state.focus_panel = FocusPanel::Project;
    state.insp_scroll = 0.0;
    let tree = inspector(&app, &state, 320.0, 720.0);
    click(&tree, &mut input, &mut state, &mut app, "GlbTab_2", 0.5);
    let tree = inspector(&app, &state, 320.0, 720.0);
    click(&tree, &mut input, &mut state, &mut app, "Slider_GlbPrevTime", 0.75);
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    apply_preview_model(&state, &mut scene);
    assert!((scene.skin_matrices[1].cols[3][0] - 0.75).abs() < 1e-4);
    assert_eq!(sampled(&app), 0.0);
    assert_eq!(history(&app), before);
}
