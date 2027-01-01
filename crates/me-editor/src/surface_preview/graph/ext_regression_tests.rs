//! Regression tests for SubGraph wiring, drift checks, validation, short-window layout, pagination, and Sync.
use super::*;
use crate::{controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_asset::{AssetMeta, ImporterKind, surface_shader::graph::{SubGraphAsset, compile_graph, compile_graph_with}};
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

fn drag_port(state: &mut EditorState, from: &str, to: &str) {
    let tree = workspace(state, 1180.0, 760.0).unwrap();
    let a = find_rect(&tree, from).unwrap_or_else(|| panic!("missing {from}"));
    let b = find_rect(&tree, to).unwrap_or_else(|| panic!("missing {to}"));
    let start = [a.x + a.width * 0.5, a.y + a.height * 0.5];
    let end = [b.x + b.width * 0.5, b.y + b.height * 0.5];
    assert_eq!(hover_name(&tree, start[0], start[1]), from, "start hit mismatch for {from}");
    assert_eq!(hover_name(&tree, end[0], end[1]), to, "end hit mismatch for {to}");
    input::pointer(&tree, start, MouseButton::Left, ElementState::Pressed, state);
    input::motion(Some(&tree), end, state);
    input::pointer(&tree, end, MouseButton::Left, ElementState::Released, state);
}

fn press(state: &mut EditorState, code: KeyCode, mods: ModifiersState) {
    input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, mods, state);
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
fn p0_1_subgraph_editor_drag_to_connect_undo_redo_and_rejects_bad_links() {
    let stage = super::super::tests::stage();
    let mut asset = SubGraphAsset::default();
    asset.links.clear();
    let (sub_path, _) = create_subgraph_file(&stage, "Wire.mgraph.ron", &asset);
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(sub_path.clone());
    open(&mut state, &sub_path).unwrap();

    // Add OneMinus (Float -> Float) node and space nodes cleanly before fitting.
    let one_minus_idx = ADD.iter().position(|k| *k == Kind::OneMinus).unwrap();
    click(&mut state, &format!("GraphAdd_{one_minus_idx}"));
    let om_id = doc(&mut state).selection.unwrap();
    let draft = doc(&mut state);
    draft.graph.nodes.iter_mut().find(|n| n.id == 1).unwrap().at = [20.0, 20.0];
    draft.graph.nodes.iter_mut().find(|n| n.id == 2).unwrap().at = [20.0, 140.0];
    draft.graph.nodes.iter_mut().find(|n| n.id == om_id).unwrap().at = [240.0, 140.0];
    draft.graph.nodes.iter_mut().find(|n| n.id == 3).unwrap().at = [460.0, 60.0];
    draft.graph.nodes.iter_mut().find(|n| n.id == 4).unwrap().at = [680.0, 60.0];
    draft.select(None);
    click(&mut state, "GraphFit");

    // Drag Input(1) -> OneMinus -> Scale.Factor, Input(0) -> Scale.RGB, Scale -> Output.
    drag_port(&mut state, "GraphOut_2", &format!("GraphIn_{om_id}_0"));
    assert!(doc(&mut state).error.is_none(), "{:?}", doc(&mut state).error);
    drag_port(&mut state, &format!("GraphOut_{om_id}"), "GraphIn_3_1");
    drag_port(&mut state, "GraphOut_1", "GraphIn_3_0");
    drag_port(&mut state, "GraphOut_3", "GraphIn_4_0");
    assert_eq!(doc(&mut state).graph.links.len(), 4);
    assert!(doc(&mut state).graph.links.iter().any(|l| l.from == om_id && l.to == 3 && l.input == 1));
    assert!(doc(&mut state).graph.links.iter().any(|l| l.from == 3 && l.to == 4 && l.input == 0));

    // Undo / Redo works for drag-created links.
    let undo_count = doc(&mut state).undo.len();
    click(&mut state, "GraphUndo");
    assert_eq!(doc(&mut state).graph.links.len(), 3);
    assert_eq!(doc(&mut state).undo.len(), undo_count - 1);
    click(&mut state, "GraphRedo");
    assert_eq!(doc(&mut state).graph.links.len(), 4);

    // Type mismatch (RGB -> Float) is rejected without altering links.
    let before = doc(&mut state).graph.links.clone();
    drag_port(&mut state, "GraphOut_1", &format!("GraphIn_{om_id}_0"));
    assert!(doc(&mut state).error.is_some());
    assert_eq!(doc(&mut state).graph.links, before);

    // Cycle (self-loop on Scale.RGB) is rejected without altering links.
    drag_port(&mut state, "GraphOut_3", "GraphIn_3_0");
    assert!(doc(&mut state).error.is_some());
    assert_eq!(doc(&mut state).graph.links, before);
}

#[test]
fn p1_1_main_graph_with_subgraph_rejects_wgsl_drift_without_overwriting() {
    let stage = super::super::tests::stage();
    let (sub_path, sub_guid) = create_subgraph_file(&stage, "Sub.mgraph.ron", &SubGraphAsset::default());
    let index = me_asset::surface_shader::Index::scan(stage.path()).unwrap();
    let sub_ref = SubGraphAsset::default().reference(Some(sub_guid), "assets/Sub.mgraph.ron", String::new());
    let mut graph = Graph::default();
    graph.nodes.push(Node { id: 3, at: [180.0, 72.0], kind: Kind::SubGraph(sub_ref) });
    graph.nodes.push(Node { id: 4, at: [40.0, 180.0], kind: Kind::Float(0.5) });
    graph.links = vec![
        Link { from: 1, to: 3, input: 0 },
        Link { from: 4, to: 3, input: 1 },
        Link { from: 3, to: 2, input: 0 },
    ];
    let compiled = compile_graph_with(&graph, Some(&index)).unwrap();
    let mat_path = stage.path().join("assets").join("Main.wgsl");
    fs::write(&mat_path, &compiled.source).unwrap();

    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(mat_path.clone());
    open(&mut state, &mat_path).unwrap();
    action(&mut state, "GraphClose");

    // Tamper WGSL body while SubGraph on disk is unchanged -> must reject with "differs".
    let tampered = format!("{}// hand edit\n", compiled.source);
    fs::write(&mat_path, &tampered).unwrap();
    let err = open(&mut state, &mat_path).unwrap_err();
    assert!(err.contains("differs"), "unexpected error: {err}");
    assert_eq!(fs::read_to_string(&mat_path).unwrap(), tampered);

    // Restoring original and updating SubGraph internal logic on disk -> still opens cleanly.
    fs::write(&mat_path, &compiled.source).unwrap();
    let mut updated = SubGraphAsset::default();
    updated.name = "UpdatedSub".into();
    fs::write(&sub_path, updated.to_ron().unwrap()).unwrap();
    open(&mut state, &mat_path).unwrap();
    action(&mut state, "GraphClose");

    // Removing the referenced SubGraph lets the user open the graph to fix/re-bind it.
    fs::remove_file(&sub_path).unwrap();
    open(&mut state, &mat_path).unwrap();
}

#[test]
fn p1_5_empty_custom_name_keeps_focus_dirty_and_notice() {
    let (_stage, mut state, _) = super::tests::fixture();
    click(&mut state, "GraphAdd_23");
    click(&mut state, "GraphCustomName");
    press(&mut state, KeyCode::Backspace, ModifiersState::empty());
    press(&mut state, KeyCode::Enter, ModifiersState::empty());
    let draft = doc(&mut state);
    assert!(draft.text_field.is_some());
    assert_eq!(draft.text_field.as_ref().unwrap().target, TextTarget::CustomName);
    assert!(draft.dirty());
    assert!(!draft.notice.is_empty());

    // Clicking another text box must not swallow the invalid empty name.
    click(&mut state, "GraphCustomExpr");
    let draft = doc(&mut state);
    assert_eq!(draft.text_field.as_ref().unwrap().target, TextTarget::CustomName);
    assert!(!draft.notice.is_empty());
}

#[test]
fn p1_6_clicking_subgraph_action_commits_pending_number_first() {
    let stage = super::super::tests::stage();
    let (sub_path, _) = create_subgraph_file(&stage, "NumTest.mgraph.ron", &SubGraphAsset::default());
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(sub_path.clone());
    open(&mut state, &sub_path).unwrap();

    let float_idx = ADD.iter().position(|k| matches!(k, Kind::Float(_))).unwrap();
    click(&mut state, &format!("GraphAdd_{float_idx}"));
    let f_id = doc(&mut state).selection.unwrap();
    let undo_before = doc(&mut state).undo.len();
    doc(&mut state).number = Some(Number { axis: 0, text: "0.75".into(), replace: false });

    click(&mut state, "GraphSubAddInput");
    let draft = doc(&mut state);
    assert!(draft.number.is_none());
    let val = draft.graph.nodes.iter().find(|n| n.id == f_id).map(|n| &n.kind);
    assert_eq!(val, Some(&Kind::Float(0.75)));
    assert_eq!(draft.subgraph.as_ref().unwrap().inputs.len(), 3);
    assert_eq!(draft.undo.len(), undo_before + 2);
}

#[test]
fn p1_7_subgraph_open_error_survives_renderer_prepare_check() {
    let stage = super::super::tests::stage();
    let (sub_path, _) = create_subgraph_file(&stage, "PlayErr.mgraph.ron", &SubGraphAsset::default());
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    let mut app = me_app::App::new();
    state.selected_asset = Some(sub_path.clone());
    state.is_playing = true;

    let cmd = super::super::control("Graph", &sub_path);
    assert!(super::super::command(&cmd, &mut state, &mut app));
    assert!(state.surface_preview.session.as_ref().unwrap().error.is_some());

    let mut renderer = super::super::Renderer::default();
    renderer.clear_inactive_subgraph_session(&mut state);
    assert!(state.surface_preview.session.as_ref().unwrap().error.is_some());

    // Switching to another asset clears the stale session.
    state.selected_asset = Some(stage.path().join("assets").join("Other.mgraph.ron"));
    renderer.clear_inactive_subgraph_session(&mut state);
    assert!(state.surface_preview.session.is_none());
}

#[test]
fn p1_8_project_refs_media_skips_large_plain_wgsl() {
    let mut big = String::from("@compute @workgroup_size(64) fn main() {}\n");
    while big.len() <= 20 * 1024 {
        big.push_str("// hand-written compute shader padding line for testing size skip\n");
    }
    let mut refs = Vec::new();
    crate::asset_db::project_refs::media::visit("assets/BigCompute.wgsl", big.as_bytes(), &mut |l, g, p, _| {
        refs.push((l.to_owned(), g, p.to_owned()));
    }).unwrap();
    assert!(refs.is_empty());

    let prefixed = format!("// me-surface-graph-note\n{big}");
    crate::asset_db::project_refs::media::visit("assets/Note.wgsl", prefixed.as_bytes(), &mut |l, g, p, _| {
        refs.push((l.to_owned(), g, p.to_owned()));
    }).unwrap();
    assert!(refs.is_empty());
}

#[test]
fn p2_4_subgraph_editor_blocks_direct_and_indirect_cycles_on_save() {
    let stage = super::super::tests::stage();
    let (a_path, a_guid) = create_subgraph_file(&stage, "A.mgraph.ron", &SubGraphAsset::default());
    let (b_path, b_guid) = create_subgraph_file(&stage, "B.mgraph.ron", &SubGraphAsset::default());
    let orig_a = fs::read_to_string(&a_path).unwrap();

    // Direct self-cycle: A -> A.
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(a_path.clone());
    open(&mut state, &a_path).unwrap();
    let self_ref = SubGraphAsset::default().reference(Some(a_guid), "assets/A.mgraph.ron", String::new());
    let draft = doc(&mut state);
    draft.graph.nodes.push(Node { id: 10, at: [240.0, 200.0], kind: Kind::SubGraph(self_ref) });
    draft.graph.links.retain(|l| l.to != 4);
    draft.graph.links.extend([
        Link { from: 1, to: 10, input: 0 },
        Link { from: 2, to: 10, input: 1 },
        Link { from: 10, to: 4, input: 0 },
    ]);
    click(&mut state, "GraphSave");
    assert!(doc(&mut state).error.as_deref().unwrap().to_ascii_lowercase().contains("cycle"));
    assert_eq!(fs::read_to_string(&a_path).unwrap(), orig_a);

    // Indirect cycle: A -> B -> A.
    let mut b_asset = SubGraphAsset::default();
    let a_ref = SubGraphAsset::default().reference(Some(a_guid), "assets/A.mgraph.ron", String::new());
    b_asset.nodes.push(Node { id: 10, at: [240.0, 200.0], kind: Kind::SubGraph(a_ref) });
    b_asset.links.retain(|l| l.to != 4);
    b_asset.links.extend([
        Link { from: 1, to: 10, input: 0 },
        Link { from: 2, to: 10, input: 1 },
        Link { from: 10, to: 4, input: 0 },
    ]);
    fs::write(&b_path, b_asset.to_ron().unwrap()).unwrap();

    let b_ref = b_asset.reference(Some(b_guid), "assets/B.mgraph.ron", String::new());
    doc(&mut state).graph.nodes.iter_mut().find(|n| n.id == 10).unwrap().kind = Kind::SubGraph(b_ref);
    click(&mut state, "GraphSave");
    assert!(doc(&mut state).error.as_deref().unwrap().to_ascii_lowercase().contains("cycle"));
    assert_eq!(fs::read_to_string(&a_path).unwrap(), orig_a);
}

#[test]
fn p2_6_and_p2_7_short_window_pagination_sync_and_inspector_cache() {
    let stage = super::super::tests::stage();
    let mut sub_paths = Vec::new();
    for i in 0..8 {
        sub_paths.push(create_subgraph_file(&stage, &format!("Sub{i}.mgraph.ron"), &SubGraphAsset::default()));
    }
    let mat_path = stage.path().join("assets").join("Main.wgsl");
    fs::write(&mat_path, compile_graph(&Graph::default()).unwrap().source).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.selected_asset = Some(mat_path.clone());
    open(&mut state, &mat_path).unwrap();

    // P2-6a: short window (height 560px) with 6-input Custom node + compile error keeps Expr & Apply visible.
    click(&mut state, "GraphAdd_23");
    for _ in 0..4 { click(&mut state, "GraphCustomAddInput"); }
    doc(&mut state).fail("Shader compile failed: unknown identifier 'foo' in custom expression line 1.");
    let tree = workspace(&state, 1180.0, 560.0).unwrap();
    let side = find_rect(&tree, "GraphSidebar").unwrap();
    for name in ["GraphCustomApply", "GraphCustomExpr"] {
        let r = find_rect(&tree, name).unwrap();
        assert!(r.height > 0.0, "{name} collapsed");
        assert!(r.y >= side.y && r.y + r.height <= side.y + side.height, "{name} clipped: {r:?} vs {side:?}");
    }

    // P2-6b: 8 SubGraphs paginate 6 per page; Next flips to 2/2 and picks index 6.
    click(&mut state, "GraphAdd_24");
    let tree = workspace(&state, 1180.0, 760.0).unwrap();
    assert!(find_rect(&tree, "GraphSubPickNext").is_some());
    assert!(find_rect(&tree, "GraphSubPick_6").is_none());
    click(&mut state, "GraphSubPickNext");
    let tree = workspace(&state, 1180.0, 760.0).unwrap();
    let page_lbl = tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == "GraphSubPickPage" => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(page_lbl, Some("2/2"));
    click(&mut state, "GraphSubPick_6");
    let Kind::SubGraph(picked) = doc(&mut state).selected_kind().unwrap() else { panic!() };
    assert_eq!(picked.path, "assets/Sub6.mgraph.ron");

    // P2-7: Sync always sets pending = true and refreshes available_subgraphs.
    doc(&mut state).pending = false;
    let mut changed_internal = SubGraphAsset::default();
    changed_internal.name = "ChangedInternal".into();
    fs::write(&sub_paths[6].0, changed_internal.to_ron().unwrap()).unwrap();
    create_subgraph_file(&stage, "Z_NewLate.mgraph.ron", &SubGraphAsset::default());
    click(&mut state, "GraphSubRefSync");
    let draft = doc(&mut state);
    assert!(draft.pending);
    assert!(draft.available_subgraphs.iter().any(|(_, p)| p == "assets/Z_NewLate.mgraph.ron"));

    // P2-5: SubGraph Inspector summary caches and rejects >256 KiB files.
    let mut big = sub_paths[0].0.clone();
    big.set_file_name("Huge.mgraph.ron");
    let mut padded = SubGraphAsset::default().to_ron().unwrap();
    padded.push_str(&" ".repeat(me_asset::surface_shader::MAX_BYTES + 1024));
    fs::write(&big, padded).unwrap();
    let mut insp = UiTree::new();
    let root = super::super::build(&mut insp, &state, &big, 360.0, 420.0);
    insp.set_root(root);
    let diag = insp.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == "SurfacePreviewDiagnostic" => Some(text.as_str()),
        _ => None,
    }).unwrap();
    assert!(diag.contains("256 KiB"), "{diag}");
}
