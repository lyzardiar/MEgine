use super::*;
use crate::control_actions::handle_unity_command;
use me_scene::SceneName;
use me_scene::{SceneAsset, TransactionLog, capture_scene_document, prefab_diff::{PrefabFieldId, read_prefab_field}};

#[test]
fn dynamic_occlusion_edits_round_trip_history_scene_and_prefab_fields() {
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(TransactionLog::default());
    let mut state = EditorState::default();
    let field: PrefabFieldId = "mesh.dynamic_occlusion".parse().unwrap();
    let on = app.world.spawn((MeshRenderer { dynamic_occlusion: true, ..Default::default() },
        me_ecs::LocalTransform::default(), WorldTransform::IDENTITY, SceneName("Retained On".into()))).id();
    let off = app.world.spawn((MeshRenderer { dynamic_occlusion: false, ..Default::default() },
        me_ecs::LocalTransform::default(), WorldTransform::IDENTITY, SceneName("Retained Off".into()))).id();

    for (entity, width, expected) in [(on, 200.0, true), (off, 320.0, false)] {
        state.select_entity(Some(entity), &app);
        state.scene_dirty = false;
        let mut tree = UiTree::new();
        let content = tree.spawn("MeshInspector", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
        build_unity_mesh_sections(&mut tree, &app, &state, content, entity, mesh);
        tree.set_root(content);
        tree.compute_layout(width, 600.0);
        let (_, toggle) = tree.iter().find(|(_, node)| node.name == "MrDynOccToggle").unwrap();
        assert!(matches!(toggle.kind, WidgetKind::Button { .. }));
        assert_eq!(tree.iter().any(|(_, node)| node.name == "MrDynOccToggle::ck"), expected);
        assert!(toggle.computed_rect.width > 0.0 && toggle.computed_rect.x + toggle.computed_rect.width <= width);
        let undo = app.world.resource::<TransactionLog>().undo_len();
        assert!(handle_unity_command("MrDynOccToggle", &mut state, &mut app, None));
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, !expected);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo + 1);
        assert!(state.scene_dirty);
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, expected);
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, !expected);
    }

    app.tick_edit_only();
    let extracted = &app.world.resource::<me_render::ExtractedScene>().draws;
    assert!(!extracted.iter().find(|draw| draw.entity == on).unwrap().dynamic_occlusion);
    assert!(extracted.iter().find(|draw| draw.entity == off).unwrap().dynamic_occlusion);
    app.world.entity_mut(off).insert(me_scene::SceneStatic(true));
    app.tick_edit_only();
    assert!(!app.world.resource::<me_render::ExtractedScene>().draws.iter().find(|draw| draw.entity == off).unwrap().dynamic_occlusion);

    let saved = capture_scene_document(&mut app.world, "Dynamic Occlusion Compatibility");
    let encoded = ron::to_string(&saved).unwrap();
    let decoded: SceneAsset = ron::from_str(&encoded).unwrap();
    for (name, expected) in [("Retained On", false), ("Retained Off", true)] {
        let record = decoded.entities.iter().find(|record| record.name == name).unwrap();
        assert_eq!(record.mesh.as_ref().unwrap().dynamic_occlusion, expected);
        let saved_prefab_field = read_prefab_field(record, &field).unwrap().unwrap();
        assert_eq!(saved_prefab_field.decode::<bool>().unwrap(), expected);
    }
}

#[test]
fn mesh_info_reports_uploaded_builtin_geometry_and_omits_unknown_slot_values() {
    let state = EditorState::default();
    let geometry = me_render::create_sphere_mesh(0.5, 24, 32);
    let sphere = resolve_mesh_meta(&state, 1).unwrap();
    assert_eq!(sphere.vertex_count as usize, geometry.vertices.len());
    assert_eq!(sphere.triangle_count as usize, geometry.indices.len() / 3);
    assert_eq!(sphere.aabb_min, geometry.aabb_min);
    assert_eq!(sphere.aabb_max, geometry.aabb_max);
    assert_eq!(sphere.vram_bytes as usize,
        geometry.vertices.len() * std::mem::size_of::<me_asset::CookedVertex>() + geometry.indices.len() * 4);
    assert!(resolve_mesh_meta(&state, 500).is_none());

    let mut tree = UiTree::new();
    let real = build_mesh_telemetry_card(&mut tree, "Real", Some(&sphere));
    let absent = build_mesh_telemetry_card(&mut tree, "Absent", None);
    let labels = |id| tree.get(id).unwrap().children.iter().filter_map(|child| match &tree.get(*child)?.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>();
    let real = labels(real);
    assert!(real.iter().any(|line| line.starts_with("Mesh payload:")));
    assert!(real.iter().all(|line| !line.contains("Submeshes") && !line.contains("R/W") && !line.contains("VRAM")));
    assert_eq!(labels(absent), ["Mesh statistics unavailable"]);
}

#[test]
fn mesh_info_preview_footer_follows_the_actual_entity_material_sphere() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn(MeshRenderer::default()).id();
    state.select_entity(Some(entity), &app);
    state.show_material_preview = true;
    assert!(handle_unity_command("PreviewMode_Mat", &mut state, &mut app, None));
    assert!(handle_unity_command("PrevShade_Albedo", &mut state, &mut app, None));
    let scene = crate::viewport_scene::build_preview_scene(&app, &state, 1.0);
    assert_eq!(scene.debug_mode, DebugViewMode::Albedo);
    assert_eq!(scene.draws[0].mesh_id, 1);

    let mut tree = UiTree::new();
    let rect = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    let cube = resolve_mesh_meta(&state, 0).unwrap();
    let preview = PreviewDrawerLayout::new(&state, 200.0, 360.0, false);
    attach_dual_preview_drawer(&mut tree, rect, &state, Some(&cube), preview);
    tree.set_root(rect);
    tree.compute_layout(200.0, 360.0);
    for id in ["PreviewMode_Mesh", "PreviewMode_Mat", "PrevShade_Albedo"] {
        let button = crate::workspace::find_rect(&tree, id).unwrap();
        assert!(button.width > 15.0 && button.x + button.width <= 200.0);
    }
    let sphere = resolve_mesh_meta(&state, 1).unwrap();
    let stats = format!("{}v · {}t · {:.1} KiB", sphere.vertex_count, sphere.triangle_count, sphere.vram_bytes as f32 / 1024.0);
    let footer = tree.iter().find_map(|(_, node)| (node.name == "PreviewFooter::lbl").then_some(node)).unwrap();
    assert_eq!(footer.accessible_label.as_deref(), Some(format!("Material sphere │ {stats}").as_str()));
    assert!(matches!(&footer.kind, WidgetKind::Label { text, .. } if text == &stats));
    assert!(kit::measure(&stats, 10.0, FontKind::Mono) <= footer.computed_rect.width);
}

#[test]
fn narrowpreview_drawer_keeps_both_wire_modes_and_reset_inside_entity_and_importer_panes() {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((me_ecs::LocalTransform::IDENTITY, MeshRenderer::default())).id();
    let mut state = EditorState::default();
    state.select_entity(Some(entity), &app);
    state.show_material_preview = true;
    for asset_model in [false, true] {
        for (width, height) in [(144.0, 180.0), (180.0, 240.0), (200.0, 360.0), (300.0, 360.0), (560.0, 420.0)] {
            let mut tree = UiTree::new();
            let root = if asset_model {
                build_glb_model_inspector(&mut tree, &state, std::path::Path::new("Preview.glb"), width, height)
            } else {
                crate::inspector_panel::build_inspector(&mut tree, &app, &state, width, height)
            };
            tree.set_root(root);
            tree.compute_layout(width, height);
            for (id, label) in [
                ("PrevResetOrbitBtn", "Reset preview orbit and zoom"),
                ("PrevShade_ShadedWire", "Shaded wire"),
                ("PrevShade_Wire", "Wireframe"),
                ("PrevShade_Lit", "Lit"),
                ("PrevShade_Norm", "Normals"),
                ("PrevShade_Albedo", "Albedo"),
            ] {
                let (_, node) = tree.iter().find(|(_, node)| node.name == id).unwrap();
                let r = node.computed_rect;
                assert!(r.width >= 24.0 && r.height >= 20.0, "{id} {asset_model} {width}: {r:?}");
                assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= width + 0.01 && r.y + r.height <= height + 0.01, "{id} {asset_model} {width}: {r:?}");
                assert_eq!(node.accessible_label.as_deref(), Some(label));
                assert_eq!(crate::controls_ctx::hover_name(&tree, r.x + r.width / 2.0, r.y + r.height / 2.0), id);
            }
            let has = |id| crate::workspace::find_rect(&tree, id).is_some();
            assert_eq!(has("PreviewMode_Mesh"), !asset_model);
            assert_eq!(has("PreviewMode_Mat"), !asset_model);
            if let Some(r) = crate::workspace::find_rect(&tree, "MaterialPreviewViewport") {
                assert!(r.y + r.height <= height + 0.01);
            }
        }
    }
}

#[test]
fn narrowpreview_modes_and_orbit_reset_dispatch_through_real_inspector_controls() {
    use crate::controls::EditorInputController;
    use winit::event::{ElementState, MouseButton};

    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((me_ecs::LocalTransform::IDENTITY, MeshRenderer::default())).id();
    let mut state = EditorState::default();
    state.select_entity(Some(entity), &app);
    state.show_material_preview = true;
    app.world.resource_mut::<me_render::ExtractedScene>().debug_mode = DebugViewMode::Albedo;
    let mut input = EditorInputController::default();

    fn click(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, id: &str) {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, 460.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 460.0);
        let r = crate::workspace::find_rect(&tree, id).unwrap();
        input.cursor_px = [r.x + r.width / 2.0, r.y + r.height / 2.0];
        assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), id);
        for phase in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, phase, &tree, state, app, None);
        }
    }

    for (id, mode) in [
        ("PrevShade_ShadedWire", DebugViewMode::ShadedWireframe),
        ("PrevShade_Wire", DebugViewMode::Wireframe),
        ("PrevShade_Wire", DebugViewMode::Wireframe),
        ("PrevShade_ShadedWire", DebugViewMode::ShadedWireframe),
    ] {
        click(&mut input, &mut state, &mut app, id);
        let preview = crate::viewport_scene::build_preview_scene(&app, &state, 1.0);
        assert_eq!(preview.debug_mode, mode);
        let mut tree = UiTree::new();
        crate::inspector_panel::build_inspector(&mut tree, &app, &state, 200.0, 460.0);
        for (wire, label) in [("PrevShade_ShadedWire", "PrevShade_ShadedWire::lbl"), ("PrevShade_Wire", "PrevShade_Wire::lbl")] {
            let color = tree.iter().find(|(_, node)| node.name == label).unwrap().1.style.text_color;
            assert_eq!(color, if wire == id { pk::INFO } else { pk::MUTED });
        }
        assert_eq!(app.world.resource::<me_render::ExtractedScene>().debug_mode, DebugViewMode::Albedo);
    }
    state.preview_yaw = -0.8;
    state.preview_pitch = 0.5;
    state.preview_zoom = 2.0;
    click(&mut input, &mut state, &mut app, "PrevResetOrbitBtn");
    assert_eq!([state.preview_yaw, state.preview_pitch, state.preview_zoom], [0.42, 0.4, 1.0]);
    assert_eq!(state.preview_debug, DebugViewMode::ShadedWireframe);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn mesh_group_headers_toggle_real_controls_and_bulk_fold_keeps_subgroups() {
    use crate::{controls::EditorInputController, workspace::find_rect};
    use me_ecs::LocalTransform;
    use winit::event::{ElementState, MouseButton};

    fn inspector(app: &App, state: &EditorState) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, app, state, 230.0, 900.0);
        tree.set_root(root);
        tree.compute_layout(230.0, 900.0);
        tree
    }

    fn click(id: &str, input: &mut EditorInputController, app: &mut App, state: &mut EditorState) {
        let tree = inspector(app, state);
        let r = find_rect(&tree, id).unwrap();
        input.cursor_px = [r.x + r.width / 2.0, r.y + r.height / 2.0];
        assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), id);
        for phase in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, phase, &tree, state, app, None);
        }
    }

    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY,
        MeshRenderer { mesh_id: 0, ..Default::default() })).id();
    let mut state = EditorState::default();
    state.select_entity(Some(entity), &app);
    state.locked_entities.insert(entity.to_bits());
    let mut input = EditorInputController::default();
    let undo = app.world.resource::<TransactionLog>().undo_len();
    let shows = |tree: &UiTree, id: &str| find_rect(tree, id).is_some();
    let groups: [(&str, &[&str]); 3] = [
        (MATERIALS_GROUP, &["SaveMatAssetBtn"]),
        (LIGHTING_GROUP, &["ShadowModePickBtn", "MrRecvShadowsToggle"]),
        (ADDITIONAL_GROUP, &["MrDynOccToggle", "MrWorldBounds"]),
    ];
    for (header, fields) in groups {
        let tree = inspector(&app, &state);
        assert!(fields.iter().all(|id| shows(&tree, id)), "{header}");
        click(header, &mut input, &mut app, &mut state);
        let tree = inspector(&app, &state);
        assert!(shows(&tree, header));
        assert!(fields.iter().all(|id| !shows(&tree, id)), "{header}");
    }
    click(LIGHTING_GROUP, &mut input, &mut app, &mut state);

    for (command, folded) in [("CompCtx_CollapseAll", true), ("CompCtx_ExpandAll", false)] {
        let tree = inspector(&app, &state);
        assert!(shows(&tree, "CompMenu_MeshRenderer"));
        assert!(handle_unity_command("CompMenu_MeshRenderer", &mut state, &mut app, None));
        assert!(handle_unity_command(command, &mut state, &mut app, None));
        assert_eq!(state.fold_mesh, folded);
    }
    let reopened = inspector(&app, &state);
    assert!(shows(&reopened, "MrRecvShadowsToggle"));
    assert!(!shows(&reopened, "SaveMatAssetBtn"));
    assert!(!shows(&reopened, "MrDynOccToggle"));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo);
    assert!(!state.scene_dirty);
}

#[test]
fn material_inspector_alpha_bar_presets_preview_modes_and_blackboard_mpb() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn((
        me_ecs::LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        MeshRenderer { base_color: [0.8, 0.4, 0.2, 0.5], ..Default::default() },
    )).id();
    state.select_entity(Some(entity), &app);
    state.fold_material = false;
    state.show_material_preview = true;
    assert!(handle_unity_command("PreviewMode_Mat", &mut state, &mut app, None));

    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 340.0, 900.0);
    tree.set_root(root);
    tree.compute_layout(340.0, 900.0);
    assert!(tree.iter().any(|(_, n)| n.name == "OpenColor_Base::alpha"));

    // Verify all 5 primitives & 4 light presets cycle cleanly and match builtin_mesh_metadata.
    assert_eq!(state.preview_primitive, 1);
    let mut seen_prims = vec![state.preview_primitive];
    for _ in 0..4 {
        assert!(handle_unity_command("PrevPrimBtn", &mut state, &mut app, None));
        seen_prims.push(state.preview_primitive);
    }
    assert_eq!(seen_prims, [1, 0, 2, 4, 3]);
    assert!(handle_unity_command("PrevLightBtn", &mut state, &mut app, None));
    assert_eq!(state.preview_light_preset, me_render::PreviewLightPreset::Outdoor);
    for (id, mode) in [
        ("PrevShade_Rough", DebugViewMode::Roughness),
        ("PrevShade_Metal", DebugViewMode::Metallic),
        ("PrevShade_AO", DebugViewMode::AmbientOcclusion),
        ("PrevShade_Emis", DebugViewMode::Emission),
    ] {
        assert!(handle_unity_command(id, &mut state, &mut app, None));
        assert_eq!(state.preview_debug, mode);
    }
    assert!(handle_unity_command("MatPreset_CarPaint", &mut state, &mut app, None));
    assert_eq!(app.world.get::<me_render::AdvancedPbr3D>(entity).unwrap().clearcoat, 1.0);
    assert!((app.world.get::<MeshRenderer>(entity).unwrap().metallic - 0.85).abs() < 1e-4);

    // Verify Blackboard property reflection updates MaterialPropertyBlock O(1).
    let mut graph = me_asset::surface_shader::graph::Graph::default();
    graph.properties.push(me_asset::surface_shader::GraphProperty {
        name: "Glow".into(),
        display_name: "Glow".into(),
        group: "FX".into(),
        tooltip: "Glow amount".into(),
        exposed: true,
        kind: me_asset::surface_shader::GraphPropertyKind::Range { value: 0.25, min: 0.0, max: 2.0, power: 1.0 },
    });
    let prog = std::sync::Arc::new(me_asset::surface_shader::graph::compile_graph(&graph).unwrap().program);
    app.world.resource_mut::<me_render::ExtractedScene>().surface_shaders =
        Some(std::sync::Arc::new([(entity, prog)].into_iter().collect()));
    assert!(crate::mesh_inspector::shader_props::slider("Slider_ShdProp_Glow", 0.5, &mut state, &mut app));
    let mpb = app.world.get::<me_render::MaterialPropertyBlock>(entity).unwrap();
    assert!(!mpb.is_empty());
}
