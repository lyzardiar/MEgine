//! Tests for CustomFunction nodes, SubGraph assets (`.mgraph.ron`), text input, Sync, and project_refs.
use super::*;
use crate::{controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_asset::{AssetMeta, ImporterKind, surface_shader::graph::{CustomFunctionSpec, CustomPort, SubGraphAsset}};
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

fn click_at(state: &mut EditorState, name: &str, size: [f32; 2], button: MouseButton) {
    let tree = workspace(state, size[0], size[1]).unwrap();
    let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
    let pt = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&tree, pt[0], pt[1]), name, "hit mismatch for {name}");
    for edge in [ElementState::Pressed, ElementState::Released] {
        input::pointer(&tree, pt, button, edge, state);
    }
}

fn click(state: &mut EditorState, name: &str) {
    click_at(state, name, [1180.0, 760.0], MouseButton::Left);
}

fn press(state: &mut EditorState, code: KeyCode, mods: ModifiersState) {
    input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, mods, state);
}

fn type_str(state: &mut EditorState, text: &str) {
    input::text(state, text);
}

fn create_subgraph_file(stage: &me_project::StagingDir, name: &str, asset: &SubGraphAsset) -> (PathBuf, AssetGuid) {
    let path = stage.path().join("assets").join(name);
    fs::write(&path, asset.to_ron().unwrap()).unwrap();
    let guid = AssetGuid::from_hash(name.as_bytes());
    let meta = AssetMeta { guid, ..AssetMeta::for_path(&format!("assets/{name}"), ImporterKind::Shader) };
    let meta_ron = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).unwrap();
    fs::write(AssetMeta::sidecar_path(&path), meta_ron).unwrap();
    (path, guid)
}

#[test]
fn create_material_subgraph_asset_and_inspector_omits_wgsl_preview() {
    let stage = super::super::tests::stage();
    let assets = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().into(), assets.clone());
    let mut app = me_app::App::new();

    state.is_playing = true;
    state.create_asset_file("material_subgraph");
    assert!(!assets.join("SubGraph.mgraph.ron").exists());

    state.is_playing = false;
    assert!(crate::control_actions::handle_unity_command("AssetCreate_MaterialSubGraph", &mut state, &mut app, None));
    let path = state.selected_asset.clone().unwrap();
    assert_eq!(path.file_name().unwrap(), "SubGraph.mgraph.ron");
    assert!(AssetMeta::sidecar_path(&path).is_file());
    let parsed = SubGraphAsset::from_ron(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(parsed, SubGraphAsset::default());

    let mut tree = UiTree::new();
    let root = super::super::build(&mut tree, &state, &path, 360.0, 420.0);
    tree.set_root(root);
    tree.compute_layout(360.0, 420.0);
    let labels: Vec<String> = tree.iter().filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.clone()),
        _ => None,
    }).collect();
    assert!(labels.iter().any(|l| l == "Open SubGraph"));
    assert!(labels.iter().any(|l| l == "Edit RON"));
    assert!(!labels.iter().any(|l| l.contains("Compile Preview")));
    assert!(!labels.iter().any(|l| l.contains("Live Reload")));
    assert!(find_rect(&tree, "SurfacePreviewViewport").is_none());

    let open_cmd = super::super::control("Graph", &path);
    assert!(super::super::command(&open_cmd, &mut state, &mut app));
    assert!(active(&state));
    assert!(doc(&mut state).is_subgraph());
}

#[test]
fn subgraph_editor_edits_interface_undo_redo_preview_and_save_reload() {
    let stage = super::super::tests::stage();
    let (sub_path, _) = create_subgraph_file(&stage, "TintScale.mgraph.ron", &SubGraphAsset::default());
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(sub_path.clone());
    open(&mut state, &sub_path).unwrap();

    // No PBR toggle or RenderState bar in SubGraph editor.
    let tree = workspace(&state, 1180.0, 760.0).unwrap();
    assert!(find_rect(&tree, "GraphOutput").is_none());
    assert!(find_rect(&tree, "GraphRenderStateBar").is_none());
    assert!(find_rect(&tree, "GraphSubInterfaceBar").is_some());
    // Default SubGraphInput(0) shows interface port name "Base".
    let title = tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == "GraphNodeTitle" && text == "Base" => Some(text.clone()),
        _ => None,
    });
    assert_eq!(title.as_deref(), Some("Base"));

    // Rename SubGraph via TextField.
    click(&mut state, "GraphSubName");
    type_str(&mut state, "ScaledTint");
    press(&mut state, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().name, "ScaledTint");
    assert!(doc(&mut state).dirty());

    // Add input, rename it, cycle its type, add matching SubGraphInput node.
    click(&mut state, "GraphSubAddInput");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs.len(), 3);
    click(&mut state, "GraphSubInName_2");
    type_str(&mut state, "Gain");
    press(&mut state, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs[2].name, "Gain");
    click(&mut state, "GraphSubInType_2");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs[2].port, Port::Vec2);
    click(&mut state, "GraphAddSubIn_2");
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::SubGraphInput(2)));

    // Undo / Redo restores interface metadata and graph together.
    let before_undo = doc(&mut state).snapshot();
    click(&mut state, "GraphUndo");
    assert_ne!(doc(&mut state).snapshot(), before_undo);
    click(&mut state, "GraphRedo");
    assert_eq!(doc(&mut state).snapshot(), before_undo);

    // Deleting SubGraphOutput is forbidden.
    let out_id = doc(&mut state).graph.nodes.iter().find(|n| n.kind == Kind::SubGraphOutput).unwrap().id;
    doc(&mut state).select(Some(out_id));
    click(&mut state, "GraphDelete");
    assert!(doc(&mut state).graph.nodes.iter().any(|n| n.id == out_id));

    // Delete input 1 -> removes SubGraphInput(1) node & shifts SubGraphInput(2) down to (1).
    click(&mut state, "GraphSubInDel_1");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs.len(), 2);
    assert!(doc(&mut state).graph.nodes.iter().any(|n| n.kind == Kind::SubGraphInput(1)));
    assert!(!doc(&mut state).graph.nodes.iter().any(|n| n.kind == Kind::SubGraphInput(2)));

    // Restore input 1 via Undo so Scale.Factor stays connected, then compile preview and save/reload.
    click(&mut state, "GraphUndo");
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert!(doc(&mut state).error.is_none(), "{:?}", doc(&mut state).error);
    assert!(preview_state(&state).is_some());

    // Save & reload.
    click(&mut state, "GraphSave");
    assert!(!doc(&mut state).dirty());
    action(&mut state, "GraphReload");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().name, "ScaledTint");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs[2].name, "Gain");
    assert_eq!(doc(&mut state).subgraph.as_ref().unwrap().inputs[2].port, Port::Vec2);
}

#[test]
fn custom_function_node_supports_ports_multiline_expr_presets_and_error_recovery() {
    let (_stage, mut state, path) = super::tests::fixture();
    click(&mut state, "GraphAdd_23");
    let custom_id = doc(&mut state).selection.unwrap();
    assert!(matches!(doc(&mut state).selected_kind(), Some(Kind::Custom(_))));

    // Rename node.
    click(&mut state, "GraphCustomName");
    type_str(&mut state, "MyMath");
    press(&mut state, KeyCode::Enter, ModifiersState::empty());
    let Kind::Custom(spec) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(spec.name, "MyMath");

    // Add 3rd input, connect Float(0.5) to input 2, then delete input 1 -> link index shifts 2 -> 1!
    click(&mut state, "GraphCustomAddInput");
    let draft = doc(&mut state);
    let f_id = draft.graph.nodes.iter().map(|n| n.id).max().unwrap() + 1;
    draft.graph.nodes.push(Node { id: f_id, at: [0.0, 200.0], kind: Kind::Float(0.25) });
    draft.graph.connect(Link { from: f_id, to: custom_id, input: 2 }).unwrap();
    draft.select(Some(custom_id));
    click(&mut state, "GraphCustomInDel_1");
    assert!(doc(&mut state).graph.links.iter().any(|l| l.from == f_id && l.to == custom_id && l.input == 1));
    let Kind::Custom(spec) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(spec.inputs.len(), 2);

    // Multi-line WGSL expression with Enter newline + Ctrl+Enter commit.
    click(&mut state, "GraphCustomExpr");
    type_str(&mut state, "let k = a + in_0;");
    press(&mut state, KeyCode::Enter, ModifiersState::empty());
    type_str(&mut state, "clamp(k, 0.0, 1.0)");
    press(&mut state, KeyCode::Enter, ModifiersState::CONTROL);
    let Kind::Custom(spec) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(spec.expr, "let k = a + in_0;\nclamp(k, 0.0, 1.0)");

    // Apply Grayscale preset (Float output), verify compile works & save persists v3 WGSL.
    click(&mut state, "GraphCustomPreset_2");
    let Kind::Custom(spec) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(spec, CustomFunctionSpec::grayscale_preset());
    let draft = doc(&mut state);
    draft.graph.connect(Link { from: 1, to: custom_id, input: 0 }).unwrap();
    draft.refresh(false, |_, _| Ok(()));
    assert!(doc(&mut state).error.is_none(), "{:?}", doc(&mut state).error);
    let good_key = preview_state(&state).unwrap();

    // Invalid WGSL reports error without overwriting last good preview.
    click(&mut state, "GraphCustomExpr");
    type_str(&mut state, "unknown_ident + 1.0");
    click(&mut state, "GraphCustomApply");
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert!(doc(&mut state).error.is_some());
    assert_eq!(preview_state(&state), Some(good_key));

    // Undo restores valid preset, then cycle output type cleans mismatched outgoing link.
    click(&mut state, "GraphUndo");
    let draft = doc(&mut state);
    draft.select(Some(custom_id));
    let rgb_id = draft.graph.nodes.iter().map(|n| n.id).max().unwrap() + 1;
    draft.graph.nodes.push(Node { id: rgb_id, at: [220.0, 160.0], kind: Kind::Rgb });
    draft.graph.connect(Link { from: custom_id, to: rgb_id, input: 0 }).unwrap();
    click(&mut state, "GraphCustomOutput"); // Float -> Vec2 prunes Float link to Rgb!
    assert!(!doc(&mut state).graph.links.iter().any(|l| l.from == custom_id && l.to == rgb_id));

    // Apply Posterize preset (RGB -> RGB), wire to Tint, save & reload as v3.
    click(&mut state, "GraphCustomPreset_1");
    let draft = doc(&mut state);
    draft.graph.nodes.retain(|n| n.id != rgb_id);
    draft.graph.links.clear();
    draft.graph.connect(Link { from: 1, to: custom_id, input: 0 }).unwrap();
    draft.graph.connect(Link { from: f_id, to: custom_id, input: 1 }).unwrap();
    draft.graph.connect(Link { from: custom_id, to: 2, input: 0 }).unwrap();
    click(&mut state, "GraphSave");
    assert!(!doc(&mut state).dirty());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("// me-surface-graph v3 "), "{saved}");
    action(&mut state, "GraphReload");
    assert!(doc(&mut state).graph.nodes.iter().any(|n| matches!(&n.kind, Kind::Custom(s) if s.name == "Posterize")));
}

#[test]
fn subgraph_node_pick_wire_save_sync_and_project_refs() {
    let stage = super::super::tests::stage();
    let (sub_path, sub_guid) = create_subgraph_file(&stage, "MySub.mgraph.ron", &SubGraphAsset::default());
    let mat_path = stage.path().join("assets").join("Main.wgsl");
    fs::write(&mat_path, me_asset::surface_shader::graph::compile_graph(&Graph::default()).unwrap().source).unwrap();

    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(mat_path.clone());
    open(&mut state, &mat_path).unwrap();

    // Add SubGraph node (auto-binds first available .mgraph.ron).
    click(&mut state, "GraphAdd_24");
    let sg_id = doc(&mut state).selection.unwrap();
    click(&mut state, "GraphSubPick_0");
    let Kind::SubGraph(r) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(r.guid, Some(sub_guid));
    assert_eq!(r.path, "assets/MySub.mgraph.ron");

    // Wire inputs & output, compile preview, save v3 with hash and clean dirty state.
    let draft = doc(&mut state);
    let f_id = draft.graph.nodes.iter().map(|n| n.id).max().unwrap() + 1;
    draft.graph.nodes.push(Node { id: f_id, at: [20.0, 200.0], kind: Kind::Float(0.5) });
    draft.graph.connect(Link { from: 1, to: sg_id, input: 0 }).unwrap();
    draft.graph.connect(Link { from: f_id, to: sg_id, input: 1 }).unwrap();
    draft.graph.connect(Link { from: sg_id, to: 2, input: 0 }).unwrap();
    draft.refresh(false, |_, _| Ok(()));
    assert!(doc(&mut state).error.is_none(), "{:?}", doc(&mut state).error);
    click(&mut state, "GraphSave");
    assert!(!doc(&mut state).dirty());
    let saved_wgsl = fs::read_to_string(&mat_path).unwrap();
    assert!(saved_wgsl.starts_with("// me-surface-graph v3 "));
    let saved_graph = read_graph(&saved_wgsl).unwrap().unwrap();
    let saved_ref = saved_graph.nodes.iter().find_map(|n| match &n.kind { Kind::SubGraph(r) => Some(r), _ => None }).unwrap();
    assert!(!saved_ref.hash.is_empty());

    // Modify SubGraph on disk (add 3rd input) and click Sync.
    let mut updated = SubGraphAsset::default();
    updated.inputs.push(CustomPort { name: "Extra".into(), port: Port::Float });
    fs::write(&sub_path, updated.to_ron().unwrap()).unwrap();
    click(&mut state, "GraphSubRefSync");
    let Kind::SubGraph(synced) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(synced.inputs.len(), 3);
    assert_eq!(synced.inputs[2].name, "Extra");

    // Verify project_refs::media reports .wgsl -> .mgraph.ron and ignores plain hand-written .wgsl.
    let mut refs = Vec::new();
    crate::asset_db::project_refs::media::visit("assets/Main.wgsl", saved_wgsl.as_bytes(), &mut |label, guid, p, _| {
        refs.push((label.to_owned(), guid, p.to_owned()));
    }).unwrap();
    assert_eq!(refs, vec![("Material SubGraph".into(), Some(sub_guid), "assets/MySub.mgraph.ron".into())]);

    let mut plain_refs = Vec::new();
    let plain_wgsl = "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4(uv, 0.0, 1.0); }";
    crate::asset_db::project_refs::media::visit("assets/Plain.wgsl", plain_wgsl.as_bytes(), &mut |label, guid, p, _| {
        plain_refs.push((label.to_owned(), guid, p.to_owned()));
    }).unwrap();
    assert!(plain_refs.is_empty());

    // Nested .mgraph.ron -> .mgraph.ron dependency.
    let mut parent_sub = SubGraphAsset::default();
    let (inner_path, inner_guid) = create_subgraph_file(&stage, "Inner.mgraph.ron", &SubGraphAsset::default());
    let _ = inner_path;
    let inner_ref = SubGraphAsset::default().reference(Some(inner_guid), "assets/Inner.mgraph.ron", String::new());
    parent_sub.nodes.push(Node { id: 10, at: [200.0, 200.0], kind: Kind::SubGraph(inner_ref) });
    let mut nested_refs = Vec::new();
    crate::asset_db::project_refs::media::visit("assets/Parent.mgraph.ron", parent_sub.to_ron().unwrap().as_bytes(), &mut |label, guid, p, _| {
        nested_refs.push((label.to_owned(), guid, p.to_owned()));
    }).unwrap();
    assert_eq!(nested_refs, vec![("Material SubGraph".into(), Some(inner_guid), "assets/Inner.mgraph.ron".into())]);
}
