use super::*;
use me_asset::surface_shader::graph::compile_graph;
use std::fs;
use winit::event::{ElementState, MouseButton};

pub(super) fn fixture() -> (me_project::StagingDir, EditorState, PathBuf) {
    let stage = super::super::tests::stage();
    let assets = stage.path().join("assets");
    let path = assets.join("Graph.wgsl");
    fs::write(&path, compile_graph(&Graph::default()).unwrap().source).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.selected_asset = Some(path.clone());
    open(&mut state, &path).unwrap();
    (stage, state, path)
}

fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

fn number(state: &mut EditorState, text: &str) {
    doc(state).number = Some(Number { axis: 0, text: text.into(), replace: false });
}

fn click(state: &mut EditorState, name: &str) {
    click_at(state, name, [960.0, 600.0], MouseButton::Left);
}

fn click_at(state: &mut EditorState, name: &str, [width, height]: [f32; 2], button: MouseButton) {
    let tree = workspace(state, width, height).unwrap();
    let rect = crate::workspace::find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::controls_ctx::hover_name(&tree, point[0], point[1]), name);
    for event in [ElementState::Pressed, ElementState::Released] { input::pointer(&tree, point, button, event, state); }
}

#[test]
fn material_graph_math_add_controls_are_clickable_and_undoable_in_a_narrow_workspace() {
    let (_stage, mut state, path) = fixture();
    let size = [420.0, 520.0];
    for (index, kind) in [Kind::TilingAndOffset, Kind::OneMinus, Kind::Saturate, Kind::Subtract, Kind::ValueNoise, Kind::Fresnel].into_iter().enumerate() {
        let entry = ADD.iter().position(|choice| *choice == kind).unwrap();
        click_at(&mut state, &format!("GraphAdd_{entry}"), size, MouseButton::Left);
        let draft = doc(&mut state);
        assert_eq!(draft.selected_kind(), Some(kind));
        assert_eq!(draft.undo.len(), index + 1);
    }
    let complete = doc(&mut state).graph.clone();
    click_at(&mut state, "GraphUndo", size, MouseButton::Left);
    assert!(doc(&mut state).graph.nodes.iter().all(|node| node.kind != Kind::Fresnel));
    click_at(&mut state, "GraphRedo", size, MouseButton::Left);
    assert_eq!(doc(&mut state).graph, complete);
    click_at(&mut state, "GraphSave", size, MouseButton::Left);
    assert!(!doc(&mut state).dirty());
    click_at(&mut state, "GraphReload", size, MouseButton::Left);
    let saved = fs::read_to_string(path).unwrap();
    assert!(saved.starts_with("// me-surface-graph v2 "));
    assert_eq!(read_graph(&saved).unwrap(), Some(complete.clone()));
    assert_eq!(doc(&mut state).graph, complete);
}

#[test]
fn material_graph_math_disconnect_keeps_last_preview_and_can_be_undone() {
    let (_stage, mut state, path) = fixture();
    action(&mut state, "GraphClose");
    let mut graph = Graph::default();
    graph.nodes[0] = Node { id: 1, at: [400.0, 20.0], kind: Kind::Sample(Slot::Albedo) };
    graph.nodes[1].at = [400.0, 150.0];
    graph.nodes.extend([Node { id: 3, at: [200.0, 150.0], kind: Kind::TilingAndOffset }, Node { id: 4, at: [0.0, 20.0], kind: Kind::Uv },
        Node { id: 5, at: [0.0, 150.0], kind: Kind::Vec2 }, Node { id: 6, at: [0.0, 270.0], kind: Kind::Float(0.25) }]);
    graph.links.extend([Link { from: 3, to: 1, input: 0 }, Link { from: 4, to: 3, input: 0 }, Link { from: 5, to: 3, input: 1 },
        Link { from: 5, to: 3, input: 2 }, Link { from: 6, to: 5, input: 0 }, Link { from: 6, to: 5, input: 1 }]);
    let source = compile_graph(&graph).unwrap().source;
    let graph = read_graph(&source).unwrap().unwrap();
    fs::write(&path, &source).unwrap();
    open(&mut state, &path).unwrap();
    let size = [520.0, 590.0];
    click_at(&mut state, "GraphFit", size, MouseButton::Left);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let good = preview_state(&state).unwrap();

    click_at(&mut state, "GraphIn_3_2", size, MouseButton::Right);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(doc(&mut state).undo.len(), 1);
    assert!(doc(&mut state).error.as_deref().unwrap().contains("Connect Offset on UV Tiling and Offset"));
    assert_eq!(preview_state(&state), Some(good));
    click_at(&mut state, "GraphSave", size, MouseButton::Left);
    assert_eq!(fs::read_to_string(path).unwrap(), source);

    click_at(&mut state, "GraphUndo", size, MouseButton::Left);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(doc(&mut state).graph, graph);
    assert!(doc(&mut state).error.is_none());
    assert_eq!(preview_state(&state), Some(good));
    click_at(&mut state, "GraphRedo", size, MouseButton::Left);
    assert!(doc(&mut state).graph.links.iter().all(|link| link.to != 3 || link.input != 2));
}

#[test]
fn surface_graph_opens_v2_windows_files_and_rejects_body_drift_without_overwriting() {
    let (_stage, mut state, path) = fixture();
    action(&mut state, "GraphClose");
    let mut graph = Graph::default();
    graph.nodes[1].kind = Kind::Pbr;
    graph.nodes.push(Node { id: 3, kind: Kind::Sample(Slot::Orm), at: [0.0, 256.0] });
    graph.nodes.push(Node { id: 4, kind: Kind::Channel(Channel::G), at: [192.0, 256.0] });
    graph.connect(Link { from: 3, to: 4, input: 0 }).unwrap();
    graph.connect(Link { from: 4, to: 2, input: 2 }).unwrap();
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    let windows = format!("\u{feff}{}", compiled.source.replace('\n', "\r\n"));
    fs::write(&path, &windows).unwrap();
    open(&mut state, &path).unwrap();
    let draft = doc(&mut state);
    assert!(!draft.dirty());
    assert_eq!(compile_graph(&draft.graph).unwrap().source, compiled.source);
    draft.refresh(false, |_, _| Ok(()));
    assert_eq!(preview_state(&state), Some(("uv", compiled.program.key())));
    action(&mut state, "GraphClose");
    let edited = windows.replace("me_roughness", "manual");
    fs::write(&path, &edited).unwrap();
    assert!(open(&mut state, &path).unwrap_err().contains("differs"));
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
}

#[test]
fn surface_graph_pbr_controls_keep_links_and_support_undo_save_reload() {
    let (_stage, mut state, path) = fixture();
    click(&mut state, "GraphOutput");
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Pbr));
    assert_eq!(doc(&mut state).graph.links, Graph::default().links);
    for input in 0..6 {
        let tree = workspace(&state, 960.0, 600.0).unwrap();
        assert!(crate::workspace::find_rect(&tree, &format!("GraphIn_2_{input}")).is_some());
    }
    click(&mut state, "GraphDelete");
    assert_eq!(doc(&mut state).graph.nodes.len(), 2);
    click(&mut state, "GraphAdd_12");
    click(&mut state, "GraphSlot_2");
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Sample(Slot::Orm)));
    click(&mut state, "GraphUndo");
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Sample(Slot::Albedo)));
    click(&mut state, "GraphRedo");
    click(&mut state, "GraphAdd_13");
    click(&mut state, "GraphChannel_2");
    assert_eq!(doc(&mut state).selected_kind(), Some(Kind::Channel(Channel::B)));
    let draft = doc(&mut state);
    let before = draft.graph.clone();
    draft.graph.connect(Link { from: 3, to: 4, input: 0 }).unwrap();
    draft.graph.connect(Link { from: 4, to: 2, input: 1 }).unwrap();
    draft.changed(before);
    let expected = draft.graph.clone();
    click(&mut state, "GraphOutput");
    assert_eq!(doc(&mut state).graph, expected);
    assert!(doc(&mut state).notice.contains("Disconnect"));
    click(&mut state, "GraphSave");
    assert!(!doc(&mut state).dirty());
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, compile_graph(&expected).unwrap().source);
    action(&mut state, "GraphReload");
    assert_eq!(compile_graph(&doc(&mut state).graph).unwrap().source, saved);
    assert_eq!(doc(&mut state).mode, PreviewMode::Uv);
}

#[test]
fn surface_graph_preview_time_is_transient_and_preserves_the_program() {
    let (_stage, mut state, path) = fixture();
    click(&mut state, "GraphOutput");
    click(&mut state, "GraphAdd_14");
    let draft = doc(&mut state);
    let before = draft.graph.clone();
    draft.graph.connect(Link { from: 3, to: 2, input: 2 }).unwrap();
    draft.changed(before);
    action(&mut state, "GraphSave");
    let saved = fs::read(&path).unwrap();
    let draft = doc(&mut state);
    draft.refresh(false, |_, _| Ok(()));
    let initial = preview_state(&state).unwrap();
    let history = doc(&mut state).undo.len();
    click(&mut state, "GraphPreviewPlay");
    assert!(doc(&mut state).playing_since.is_some());
    click(&mut state, "GraphPreviewPlay");
    assert!(doc(&mut state).playing_since.is_none());
    click(&mut state, "GraphPreviewPlay");
    blur(&mut state);
    assert!(doc(&mut state).playing_since.is_none());
    number(&mut state, "-1");
    assert!(!input::commit_number(doc(&mut state)));
    number(&mut state, "1.25");
    assert!(!doc(&mut state).dirty());
    let draft = doc(&mut state);
    assert!(input::commit_number(draft));
    assert_eq!(draft.seconds, 1.25);
    assert!(!draft.pending && draft.busy());
    assert!(!draft.dirty() && draft.undo.len() == history);
    draft.set_mode(PreviewMode::Lit);
    draft.refresh(false, |_, _| Ok(()));
    assert!(!draft.busy());
    assert_eq!(preview_state(&state), Some(("lit", initial.1)));
    assert_eq!(fs::read(&path).unwrap(), saved);
    action(&mut state, "GraphReload");
    assert_eq!(doc(&mut state).seconds, 0.0);
}

#[test]
fn protect_hand_written_wgsl_and_reject_stale_commands() {
    let (_stage, mut state, path) = fixture();
    action(&mut state, "GraphClose");
    assert!(!active(&state));
    let original = fs::read_to_string(&path).unwrap();
    let handwritten = original.split_once('\n').unwrap().1;
    fs::write(&path, handwritten).unwrap();
    assert!(open(&mut state, &path).unwrap_err().contains("Edit WGSL"));
    let session = super::super::preview_session(&mut state, path.clone());
    session.live = true;
    session.successful = true;
    session.attempted = Some(Ok(handwritten.to_owned()));
    let command = super::super::control("Graph", &path);
    assert!(super::super::command(&command, &mut state, &mut me_app::App::new()));
    let session = state.surface_preview.session.as_ref().unwrap();
    assert!(session.live && session.successful && session.error.as_ref().unwrap().contains("Edit WGSL"));
    assert_eq!(session.attempted.as_ref().unwrap().as_deref().unwrap(), handwritten);
    assert_eq!(fs::read_to_string(&path).unwrap(), handwritten);
    fs::write(&path, format!("{original}// manual edits\n")).unwrap();
    assert!(open(&mut state, &path).unwrap_err().contains("differs"));
    fs::write(&path, &original).unwrap();
    state.is_playing = true;
    assert!(open(&mut state, &path).is_err());
    state.is_playing = false;
    state.inspector_locked = true;
    assert!(open(&mut state, &path).is_err());
    state.inspector_locked = false;
    let other = state.assets_root.join("Other.wgsl");
    state.selected_asset = Some(other);
    assert!(open(&mut state, &path).is_err());
    assert!(!active(&state));
}

#[test]
fn save_or_discard_before_reload_close_or_quit_including_uncommitted_numbers() {
    let (_stage, mut state, path) = fixture();
    number(&mut state, "0.67");
    blur(&mut state);
    assert_eq!(doc(&mut state).number.as_ref().unwrap().text, "0.67");
    assert!(intercept_quit(&mut state));
    assert_eq!(doc(&mut state).confirm, Some(Confirm::Quit));
    blur(&mut state);
    action(&mut state, "GraphCancel");
    assert!(doc(&mut state).dirty());
    action(&mut state, "GraphReload");
    assert_eq!(doc(&mut state).confirm, Some(Confirm::Reload));
    action(&mut state, "GraphDiscard");
    assert_eq!(doc(&mut state).graph, Graph::default());
    number(&mut state, "0.67");
    action(&mut state, "GraphClose");
    action(&mut state, "GraphSaveChanges");
    assert!(!active(&state));
    open(&mut state, &path).unwrap();
    assert_eq!(doc(&mut state).value(0), Some(0.67));
    number(&mut state, "NaN");
    action(&mut state, "GraphQuit");
    action(&mut state, "GraphSaveChanges");
    assert!(doc(&mut state).dirty());
    assert!(state.window_action.is_none());
    action(&mut state, "GraphQuit");
    action(&mut state, "GraphDiscard");
    assert!(!active(&state));
    assert_eq!(state.window_action, Some(WindowAction::Close));
    assert!(!intercept_quit(&mut state));
}

#[test]
fn leaving_the_window_rolls_back_an_unfinished_drag_without_history() {
    let (_stage, mut state, _) = fixture();
    let original = doc(&mut state).graph.nodes[0].clone();
    doc(&mut state).drag = Some(Drag::Move { primary: original.id, origins: vec![(original.id, original.at)], start: [0.0; 2] });
    doc(&mut state).graph.nodes[0].at[1] += 64.0;
    blur(&mut state);
    let doc = doc(&mut state);
    assert_eq!(doc.graph.nodes[0], original);
    assert!(doc.drag.is_none() && !doc.dirty() && doc.undo.is_empty());
}

#[test]
fn stale_owner_conflict_and_invalid_reload_preserve_the_draft() {
    let (_stage, mut state, path) = fixture();
    let original = fs::read_to_string(&path).unwrap();
    number(&mut state, "0.7");
    assert!(input::commit_number(doc(&mut state)));
    state.selected_asset = None;
    assert!(!editable(&state));
    action(&mut state, "GraphSave");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    state.selected_asset = Some(path.clone());
    let root = state.project_root.clone();
    state.project_root.push("other");
    assert!(!editable(&state));
    state.project_root = root;
    fs::write(&path, "external change").unwrap();
    action(&mut state, "GraphClose");
    action(&mut state, "GraphSaveChanges");
    assert!(doc(&mut state).error.is_some());
    action(&mut state, "GraphReload");
    action(&mut state, "GraphDiscard");
    assert!(doc(&mut state).dirty());
    assert_eq!(doc(&mut state).value(0), Some(0.7));
    assert_eq!(fs::read_to_string(&path).unwrap(), "external change");
}

#[test]
fn draft_history_is_bounded_and_canceled_scrubs_restore_the_previous_value() {
    let (_stage, mut state, path) = fixture();
    let original = fs::read(&path).unwrap();
    let doc = doc(&mut state);
    doc.drag = Some(Drag::Value { axis: 1, initial: 0.55, start: 10.0 });
    doc.set_value(1, 0.8);
    doc.cancel();
    assert!(!doc.dirty());
    assert!(doc.undo.is_empty());
    for index in 0..HISTORY + 3 {
        let before = doc.graph.clone();
        doc.graph.nodes[1].at[0] += 1.0;
        doc.changed(before);
        assert_eq!(doc.undo.len(), (index + 1).min(HISTORY));
    }
    doc.undo();
    assert_eq!(doc.redo.len(), 1);
    let before = doc.graph.clone();
    doc.graph.links.clear();
    doc.changed(before);
    assert!(doc.redo.is_empty());
    action(&mut state, "GraphSave");
    assert!(state.surface_preview.graph.as_ref().unwrap().error.as_deref().unwrap().contains("Tint"));
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn preview_mode_buttons_keep_the_disconnected_draft_and_inspector_intact() {
    use crate::{controls_ctx::hover_name, theme_ext::pk, workspace::find_rect};
    use winit::event::{ElementState, MouseButton};

    let (_stage, mut state, path) = fixture();
    let original = fs::read(&path).unwrap();
    let draft = doc(&mut state);
    draft.refresh(false, |_, _| Ok(()));
    let before = draft.graph.clone();
    draft.graph.links.clear();
    draft.changed(before);
    let before = draft.graph.clone();
    draft.set_value(0, 0.25);
    draft.changed(before);
    let before = draft.graph.clone();
    draft.set_value(0, 0.4);
    draft.changed(before);
    draft.undo();
    draft.refresh(false, |_, _| Ok(()));
    assert!(draft.error.as_deref().unwrap().contains("Tint"));
    let graph = draft.graph.clone();
    let selection = draft.selection;
    let undo = draft.undo.clone();
    let redo = draft.redo.clone();
    number(&mut state, "0.5");

    let width = 820.0;
    let height = 520.0;
    let tree = workspace(&state, width, height).unwrap();
    let preview = find_rect(&tree, "GraphPreview").unwrap();
    let side = find_rect(&tree, "GraphSidebar").unwrap();
    let title = find_rect(&tree, "GraphPreviewLabel").unwrap();
    let uv = find_rect(&tree, "GraphPreviewUv").unwrap();
    let lit = find_rect(&tree, "GraphPreviewLit").unwrap();
    assert!(title.x + title.width <= uv.x && uv.x + uv.width < lit.x);
    assert!(lit.x + lit.width <= side.x + side.width);
    assert!(uv.y + uv.height <= preview.y && lit.y + lit.height <= preview.y);
    let fill = |tree: &UiTree, name: &str| tree.iter().find(|(_, node)| node.name == name).unwrap().1.style.fill_color;
    assert_eq!(fill(&tree, "GraphPreviewUv"), pk::SEL);

    for (id, target, other) in [("GraphPreviewLit", lit, "GraphPreviewUv"), ("GraphPreviewUv", uv, "GraphPreviewLit")] {
        let tree = workspace(&state, width, height).unwrap();
        let point = [target.x + target.width * 0.5, target.y + target.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), id);
        let mode = doc(&mut state).mode;
        for button in [MouseButton::Right, MouseButton::Middle] {
            input::pointer(&tree, point, button, ElementState::Pressed, &mut state);
            input::pointer(&tree, point, button, ElementState::Released, &mut state);
            let draft = doc(&mut state);
            assert_eq!(draft.mode, mode);
            assert_eq!(draft.number.as_ref().unwrap().text, "0.5");
            assert_eq!(draft.undo, undo);
        }
        input::pointer(&tree, point, MouseButton::Left, ElementState::Pressed, &mut state);
        let tree = workspace(&state, width, height).unwrap();
        assert_eq!(fill(&tree, id), pk::SEL);
        assert_ne!(fill(&tree, other), pk::SEL);
        for name in ["GraphPreview", "GraphPreviewState", "GraphStatus", "GraphValue_0", "GraphValue_1", "GraphValue_2", "GraphValueHelp"] {
            let rect = find_rect(&tree, name).unwrap();
            assert!(rect.height > 0.0 && rect.y + rect.height <= side.y + side.height, "{name}");
        }
    }

    let draft = doc(&mut state);
    assert!(matches!(draft.mode, PreviewMode::Uv));
    assert_eq!(draft.graph, graph);
    assert_eq!(draft.selection, selection);
    assert_eq!(draft.undo, undo);
    assert_eq!(draft.redo, redo);
    assert_eq!(draft.number.as_ref().unwrap().text, "0.5");
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn render_state_controls_cycle_undo_save_reload_and_recompile_preview() {
    use me_asset::surface_shader::{BlendMode, CullMode, RenderState};

    let (_stage, mut state, path) = fixture();
    assert_eq!(doc(&mut state).graph.render_state, RenderState::default());
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let default_key = preview_state(&state).unwrap().1;

    // Smart depth-write toggle when cycling Blend without manual override.
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::AlphaBlend);
    assert!(!doc(&mut state).graph.render_state.depth_write);
    assert!(doc(&mut state).dirty() && doc(&mut state).pending);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let alpha_key = preview_state(&state).unwrap().1;
    assert_ne!(alpha_key, default_key);

    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::Additive);
    assert!(!doc(&mut state).graph.render_state.depth_write);
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::Multiply);
    assert!(!doc(&mut state).graph.render_state.depth_write);
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::Premultiplied);
    assert!(!doc(&mut state).graph.render_state.depth_write);
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::Opaque);
    assert!(doc(&mut state).graph.render_state.depth_write);

    // Manual DepthWrite override persists across Blend cycling.
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::AlphaBlend);
    assert!(!doc(&mut state).graph.render_state.depth_write);
    click(&mut state, "GraphDepthWrite");
    assert!(doc(&mut state).graph.render_state.depth_write);
    click(&mut state, "GraphBlend");
    assert_eq!(doc(&mut state).graph.render_state.blend, BlendMode::Additive);
    assert!(doc(&mut state).graph.render_state.depth_write);

    // Cull cycles Back -> Front -> None -> Back.
    click(&mut state, "GraphCull");
    assert_eq!(doc(&mut state).graph.render_state.cull, CullMode::Front);
    click(&mut state, "GraphCull");
    assert_eq!(doc(&mut state).graph.render_state.cull, CullMode::None);

    // Alpha cutoff steps by 0.05 and clamps to 0.0 without creating no-op undo entries.
    let undo_before = doc(&mut state).undo.len();
    click(&mut state, "GraphAlphaDec");
    assert_eq!(doc(&mut state).graph.render_state.alpha_cutoff, 0.0);
    assert_eq!(doc(&mut state).undo.len(), undo_before);
    click(&mut state, "GraphAlphaInc");
    assert!((doc(&mut state).graph.render_state.alpha_cutoff - 0.05).abs() < 1e-6);
    click(&mut state, "GraphAlphaInc");
    assert!((doc(&mut state).graph.render_state.alpha_cutoff - 0.10).abs() < 1e-6);

    // Undo / Redo restore render_state and trigger preview recompilation.
    let expected = doc(&mut state).graph.render_state.clone();
    click(&mut state, "GraphUndo");
    assert!((doc(&mut state).graph.render_state.alpha_cutoff - 0.05).abs() < 1e-6);
    assert!(doc(&mut state).pending);
    click(&mut state, "GraphRedo");
    assert_eq!(doc(&mut state).graph.render_state, expected);

    // Save & reload preserve non-default render_state and recompiled preview key.
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let expected_key = preview_state(&state).unwrap().1;
    assert_ne!(expected_key, default_key);
    click(&mut state, "GraphSave");
    assert!(!doc(&mut state).dirty());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("\"render_state\""));
    action(&mut state, "GraphReload");
    assert_eq!(doc(&mut state).graph.render_state, expected);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(preview_state(&state).unwrap().1, expected_key);
}

#[test]
fn render_state_controls_stay_clickable_in_narrow_workspace() {
    let (_stage, mut state, _) = fixture();
    let size = [420.0, 520.0];
    for name in ["GraphBlend", "GraphCull", "GraphDepthWrite", "GraphAlphaInc", "GraphAlphaDec"] {
        click_at(&mut state, name, size, MouseButton::Left);
    }
    assert_eq!(doc(&mut state).graph.render_state.alpha_cutoff, 0.0);
}
