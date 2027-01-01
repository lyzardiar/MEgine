//! Shader Graph v4 & commercial Shader Inspector unit tests.
use super::*;
use crate::{controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_asset::{
    MaterialAsset,
    surface_shader::{BlendMode, CullMode, DepthCompare, QUEUE_OVERLAY, QUEUE_TRANSPARENT, graph::{GraphPropertyKind, compile_graph}},
};
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

fn press(state: &mut EditorState, code: KeyCode, mods: ModifiersState, text: Option<&str>) {
    input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, mods, state);
}

fn click(state: &mut EditorState, name: &str, size: [f32; 2], button: MouseButton) {
    let tree = workspace(state, size[0], size[1]).unwrap();
    let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
    let pt = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    for edge in [ElementState::Pressed, ElementState::Released] {
        input::pointer(&tree, pt, button, edge, state);
    }
}

#[test]
fn v4_node_drag_and_group_drag_do_not_trigger_recompile() {
    let (_stage, mut state, _) = super::tests::fixture();
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert!(!doc(&mut state).pending);
    let compiles_before = doc(&mut state).compile_count;

    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    let n1 = find_rect(&tree, "GraphNode_1").unwrap();
    let start = [n1.x + n1.width * 0.5, n1.y + n1.height * 0.5];
    let end = [start[0] + 48.0, start[1] + 24.0];
    input::pointer(&tree, start, MouseButton::Left, ElementState::Pressed, &mut state);
    input::motion(Some(&tree), end, &mut state);
    input::pointer(&tree, end, MouseButton::Left, ElementState::Released, &mut state);

    assert!(!doc(&mut state).pending, "node move must NOT trigger shader recompile");
    assert_eq!(doc(&mut state).compile_count, compiles_before);
    assert!(doc(&mut state).dirty());
    assert_eq!(doc(&mut state).undo.len(), 1);

    // Undo layout-only edit must also keep pending == false.
    press(&mut state, KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert!(!doc(&mut state).pending, "undoing pure layout edit must NOT recompile");
    assert!(!doc(&mut state).dirty());
}

#[test]
fn v4_fuzzy_search_menu_filters_creates_and_auto_wires_on_wire_drop() {
    let (_stage, mut state, _) = super::tests::fixture();
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    let canvas_rect = find_rect(&tree, "GraphCanvas").unwrap();

    // 1. Space opens fuzzy search popup; typing filters 100+ catalog nodes.
    press(&mut state, KeyCode::Space, ModifiersState::empty(), None);
    assert!(doc(&mut state).search_menu.is_some());
    input::text(&mut state, "voronoi");
    let d = doc(&mut state);
    let matches = d.search_menu.as_ref().unwrap().results(d);
    assert!(!matches.is_empty());
    assert!(matches.iter().any(|m| m.label() == "Voronoi"));
    press(&mut state, KeyCode::Enter, ModifiersState::empty(), None);
    assert!(doc(&mut state).search_menu.is_none());
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Voronoi));

    // 2. Drag wire from Color (node 1, RGB) and release on blank canvas -> auto-connects on create!
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    let out1 = find_rect(&tree, "GraphOut_1").unwrap();
    let start = [out1.x + out1.width * 0.5, out1.y + out1.height * 0.5];
    let drop_pt = [canvas_rect.x + canvas_rect.width * 0.80, canvas_rect.y + canvas_rect.height * 0.72];
    assert_eq!(hover_name(&tree, drop_pt[0], drop_pt[1]), "GraphCanvas");
    input::pointer(&tree, start, MouseButton::Left, ElementState::Pressed, &mut state);
    input::motion(Some(&tree), drop_pt, &mut state);
    input::pointer(&tree, drop_pt, MouseButton::Left, ElementState::Released, &mut state);
    assert_eq!(doc(&mut state).search_menu.as_ref().unwrap().auto_link_from, Some(1));

    input::text(&mut state, "hue shift");
    press(&mut state, KeyCode::Enter, ModifiersState::empty(), None);
    let hue_id = doc(&mut state).selection.unwrap();
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::HueShift));
    assert!(doc(&mut state).graph.links.iter().any(|l| l.from == 1 && l.to == hue_id && l.input == 0));

    // 3. Right-click blank canvas opens search menu; Esc closes it.
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    input::pointer(&tree, drop_pt, MouseButton::Right, ElementState::Pressed, &mut state);
    assert!(doc(&mut state).search_menu.is_some());
    press(&mut state, KeyCode::Escape, ModifiersState::empty(), None);
    assert!(doc(&mut state).search_menu.is_none());
}

#[test]
fn v4_multiselect_copy_paste_group_and_auto_layout() {
    let (_stage, mut state, _) = super::tests::fixture();
    let draft = doc(&mut state);
    let orig_n1 = draft.graph.nodes[0].at;
    let orig_n2 = draft.graph.nodes[1].at;

    // Shift+Click both nodes to multi-select.
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    let r1 = find_rect(&tree, "GraphNode_1").unwrap();
    let r2 = find_rect(&tree, "GraphNode_2").unwrap();
    input::pointer_with_shift(&tree, [r1.x + 20.0, r1.y + 10.0], MouseButton::Left, ElementState::Pressed, false, &mut state);
    input::pointer_with_shift(&tree, [r1.x + 20.0, r1.y + 10.0], MouseButton::Left, ElementState::Released, false, &mut state);
    input::pointer_with_shift(&tree, [r2.x + 20.0, r2.y + 10.0], MouseButton::Left, ElementState::Pressed, true, &mut state);
    input::pointer_with_shift(&tree, [r2.x + 20.0, r2.y + 10.0], MouseButton::Left, ElementState::Released, true, &mut state);
    assert_eq!(doc(&mut state).selected_nodes.len(), 2);

    // Drag node 1 moves both selected nodes with zero recompile.
    doc(&mut state).pending = false;
    let drag_start = [r1.x + r1.width * 0.5, r1.y + r1.height * 0.5];
    let drag_end = [drag_start[0] + 40.0, drag_start[1] + 20.0];
    input::pointer(&tree, drag_start, MouseButton::Left, ElementState::Pressed, &mut state);
    input::motion(Some(&tree), drag_end, &mut state);
    input::pointer(&tree, drag_end, MouseButton::Left, ElementState::Released, &mut state);
    assert!(!doc(&mut state).pending);
    assert_eq!(doc(&mut state).graph.nodes[0].at, [orig_n1[0] + 40.0, orig_n1[1] + 20.0]);
    assert_eq!(doc(&mut state).graph.nodes[1].at, [orig_n2[0] + 40.0, orig_n2[1] + 20.0]);

    // Copy & Paste preserves internal link with remapped node IDs.
    press(&mut state, KeyCode::KeyC, ModifiersState::CONTROL, None);
    press(&mut state, KeyCode::KeyV, ModifiersState::CONTROL, None);
    let draft = doc(&mut state);
    assert_eq!(draft.graph.nodes.len(), 4);
    assert!(draft.graph.links.iter().any(|l| l.from > 2 && l.to > 2));

    // Ctrl+G creates a colored Group frame without recompiling.
    draft.pending = false;
    press(&mut state, KeyCode::KeyG, ModifiersState::CONTROL, None);
    assert_eq!(doc(&mut state).graph.groups.len(), 1);
    assert!(!doc(&mut state).pending);

    // L runs layered auto-layout without recompiling.
    doc(&mut state).graph.nodes[0].at = [600.0, 400.0];
    doc(&mut state).graph.nodes[1].at = [20.0, 400.0];
    press(&mut state, KeyCode::KeyL, ModifiersState::empty(), None);
    let draft = doc(&mut state);
    assert!(!draft.pending);
    let n1_x = draft.graph.nodes.iter().find(|n| n.id == 1).unwrap().at[0];
    let n2_x = draft.graph.nodes.iter().find(|n| n.id == 2).unwrap().at[0];
    assert!(n1_x < n2_x, "source node should be left of output after auto-layout");

    // G toggles 16px grid snap.
    assert!(!draft.snap_to_grid);
    press(&mut state, KeyCode::KeyG, ModifiersState::empty(), None);
    assert!(doc(&mut state).snap_to_grid);
}

#[test]
fn v4_blackboard_hot_update_and_structured_error_highlight() {
    let (_stage, mut state, _) = super::tests::fixture();
    click(&mut state, "GraphToggleBB", [1280.0, 800.0], MouseButton::Left);
    assert!(doc(&mut state).show_blackboard);

    // Add Float property, spawn Property node, connect to PBR Metallic, verify hot-update shares PSO key!
    click(&mut state, "GraphBBAdd_0", [1280.0, 800.0], MouseButton::Left);
    assert_eq!(doc(&mut state).graph.properties.len(), 1);
    let prop_name = doc(&mut state).graph.properties[0].name.clone();
    click(&mut state, "GraphBBSpawn_0", [1280.0, 800.0], MouseButton::Left);
    let prop_node_id = doc(&mut state).selection.unwrap();
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Property(prop_name)));

    click(&mut state, "GraphOutput", [1280.0, 800.0], MouseButton::Left);
    doc(&mut state).graph.connect(Link { from: prop_node_id, to: 2, input: 1 }).unwrap();
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert!(doc(&mut state).error.is_none(), "{:?}", doc(&mut state).error);
    let rebuilds_initial = doc(&mut state).pipeline_rebuilds;
    let hot_initial = doc(&mut state).param_hot_updates;

    // Modify Blackboard default value -> pipeline_key MUST stay identical (0 extra PSO rebuild)!
    click(&mut state, "GraphBBInc_0_0", [1280.0, 800.0], MouseButton::Left);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(doc(&mut state).pipeline_rebuilds, rebuilds_initial, "default tweak must NOT rebuild PSO");
    assert_eq!(doc(&mut state).param_hot_updates, hot_initial + 1);

    // RenderState DepthCompare & Queue cycle buttons work.
    click(&mut state, "GraphDepthCompare", [1280.0, 800.0], MouseButton::Left);
    assert_eq!(doc(&mut state).graph.render_state.depth_compare, DepthCompare::LessEqual);
    click(&mut state, "GraphQueue", [1280.0, 800.0], MouseButton::Left);
    click(&mut state, "GraphQueue", [1280.0, 800.0], MouseButton::Left);
    assert_eq!(doc(&mut state).graph.render_state.render_queue, QUEUE_TRANSPARENT);
    click(&mut state, "GraphQueue", [1280.0, 800.0], MouseButton::Left);
    assert_eq!(doc(&mut state).graph.render_state.render_queue, QUEUE_OVERLAY);

    // Deleting the property cleans up the spawned node.
    click(&mut state, "GraphBBDel_0", [1280.0, 800.0], MouseButton::Left);
    assert!(doc(&mut state).graph.properties.is_empty());
    assert!(!doc(&mut state).graph.nodes.iter().any(|n| n.id == prop_node_id));

    // Structured error diagnostic highlights exact node_id with pk::ERR border & focuses on click.
    doc(&mut state).graph.nodes.push(Node { id: 99, at: [1400.0, 900.0], kind: Kind::Property("MissingProp".into()) });
    doc(&mut state).queue();
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(doc(&mut state).diagnostic.as_ref().and_then(|d| d.node_id), Some(99));
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    let err_node = tree.iter().find(|(_, n)| n.name == "GraphNode_99").unwrap().1;
    assert_eq!(err_node.style.border_color, crate::theme_ext::pk::ERR);
    click(&mut state, "GraphStatus", [1280.0, 800.0], MouseButton::Left);
    assert_eq!(doc(&mut state).selection, Some(99));

    // WGSL drawer displays live stats & generated source.
    click(&mut state, "GraphToggleWgsl", [1280.0, 800.0], MouseButton::Left);
    let tree = workspace(&state, 1280.0, 800.0).unwrap();
    assert!(find_rect(&tree, "GraphWgslDrawer").is_some());
}

#[test]
fn v4_shader_inspector_shows_summary_blackboard_stats_and_creates_material() {
    let stage = super::super::tests::stage();
    let assets = stage.path().join("assets");
    assert!(super::super::supports(Path::new("Foo.wgsl")));
    assert!(super::super::supports(Path::new("Foo.mgraph.ron")));
    assert!(super::super::supports(Path::new("Foo.mshader")));
    assert!(super::super::supports(Path::new("Foo.sgraph")));

    let mut graph = Graph::default();
    graph.nodes[1].kind = Kind::Pbr;
    graph.render_state.blend = BlendMode::AlphaBlend;
    graph.render_state.cull = CullMode::None;
    graph.render_state.depth_write = false;
    graph.render_state.render_queue = QUEUE_TRANSPARENT;
    graph.properties.push(me_asset::surface_shader::GraphProperty {
        name: "RoughVal".into(),
        display_name: "Roughness".into(),
        group: "Surface".into(),
        tooltip: String::new(),
        exposed: true,
        kind: GraphPropertyKind::Float(0.35),
    });
    graph.nodes.push(Node { id: 3, at: [20.0, 180.0], kind: Kind::Property("RoughVal".into()) });
    graph.connect(Link { from: 3, to: 2, input: 2 }).unwrap();
    let compiled = compile_graph(&graph).unwrap();
    let path = assets.join("Hero.wgsl");
    fs::write(&path, &compiled.source).unwrap();

    let mut state = EditorState::for_project(stage.path().into(), assets.clone());
    state.selected_asset = Some(path.clone());
    let mut tree = UiTree::new();
    let root = super::super::build(&mut tree, &state, &path, 380.0, 620.0);
    tree.set_root(root);
    tree.compute_layout(380.0, 620.0);

    let summary_text = tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == "SurfacePreviewSummaryText" => Some(text.as_str()),
        _ => None,
    }).expect("missing summary card");
    assert!(summary_text.contains("PBR Lit"), "{summary_text}");
    assert!(summary_text.contains("AlphaBlend"), "{summary_text}");
    assert!(summary_text.contains("Q3000"), "{summary_text}");
    assert!(summary_text.contains("RoughVal"), "{summary_text}");
    assert!(summary_text.contains("ALU"), "{summary_text}");

    // Create Material writes a valid `.mmat.ron` referencing Hero.wgsl with reflected property & state.
    let mat_cmd = super::super::control("Material", &path);
    assert!(super::super::command(&mat_cmd, &mut state, &mut me_app::App::new()));
    let mat_path = assets.join("Hero.mmat.ron");
    assert!(mat_path.is_file());
    let mat = MaterialAsset::from_ron(&fs::read_to_string(&mat_path).unwrap()).unwrap();
    assert_eq!(mat.surface_shader.as_deref(), Some("assets/Hero.wgsl"));
    assert_eq!(mat.render_queue, QUEUE_TRANSPARENT);
    assert!(mat.properties.contains_key("RoughVal"));
}
