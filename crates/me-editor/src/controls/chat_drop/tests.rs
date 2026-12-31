use super::*;
use crate::{asset_db::relocation::MoveSource, controls_ctx::find_named_rect, selection::Selection};
use me_agent::{AgentRunState, TurnRole};
use me_ecs::{Entity, LocalTransform};
use me_ui::{UiStyle, WidgetKind};
use std::{path::Path, sync::Arc};
use winit::event::{ElementState, MouseButton};

fn panel(state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::agent_panel::build_docked_chat_panel(&mut tree, state, 420.0, 360.0);
    tree.set_root(root);
    tree.compute_layout(420.0, 360.0);
    tree
}

fn point(tree: &UiTree, name: &str) -> [f32; 2] {
    let rect = find_named_rect(tree, name).unwrap_or_else(|| panic!("Missing {name}"));
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn release(drag: ActiveDrag, hit: &str, state: &mut EditorState, app: &mut App) {
    let tree = panel(state);
    let mut input = EditorInputController::default();
    input.active_drag = Some(drag);
    input.cursor_px = point(&tree, hit);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, state, app, None);
    assert!(input.active_drag.is_none());
}

fn hierarchy(entity: Entity) -> ActiveDrag {
    ActiveDrag::HierReparent { entity, stable_id: entity.to_bits(), start: [0.0, 0.0], active: true, camera_canvas: None,
        preserve_inspector: true, script_drop_owner: None, deferred_script_click: None }
}

fn object(app: &mut App, name: &str) -> Entity {
    app.world.spawn((me_scene::SceneName(name.into()), LocalTransform::IDENTITY)).id()
}

#[test]
fn chat_drop_keeps_the_selection_and_ignores_bubbles_and_send() {
    let mut state = EditorState::default();
    let mut app = App::new();
    let a = object(&mut app, "First");
    let b = object(&mut app, "Second");
    let private = object(&mut app, "Other");
    state.selections.current = Selection::group(vec![a, b]);
    state.selected = Some(b);
    state.agent.draft = "Keep my unsent draft".into();
    state.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::User, "Existing conversation", vec![], None);

    release(hierarchy(a), "AgentHistoryLine_1", &mut state, &mut app);
    release(hierarchy(a), "AgentSendBtn", &mut state, &mut app);
    assert!(state.agent.ui.code.objects.is_empty());
    release(hierarchy(a), PROMPT, &mut state, &mut app);
    assert_eq!(state.agent.ui.code.objects.iter().map(|object| object.entity).collect::<Vec<_>>(), vec![a, b]);

    release(hierarchy(private), PROMPT, &mut state, &mut app);
    assert_eq!(state.agent.ui.code.objects.iter().map(|object| object.entity).collect::<Vec<_>>(), vec![a, b, private]);
    assert_eq!(state.selected_entities(), &[a, b]);
    assert_eq!(state.agent.draft, "Keep my unsent draft");
    assert_eq!(state.agent.orchestrator.sessions.active().turns.len(), 1);
}

#[test]
fn chat_drop_requires_an_unobscured_prompt_and_rejects_play_or_busy() {
    let mut state = EditorState::default();
    let mut app = App::new();
    let entity = object(&mut app, "Pawn");
    let mut tree = panel(&state);
    let rect = find_named_rect(&tree, PROMPT).unwrap();
    let cover = tree.spawn("DropCover", WidgetKind::Panel, UiStyle { absolute_pos: Some([rect.x, rect.y]),
        width: Some(rect.width), height: Some(rect.height), popup: true, ..Default::default() });
    tree.add_child(tree.root().unwrap(), cover);
    tree.compute_layout(420.0, 360.0);
    let mut input = EditorInputController::default();
    input.active_drag = Some(hierarchy(entity));
    input.cursor_px = point(&tree, PROMPT);
    assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "DropCover");
    assert!(input.release_chat_context(&tree, &mut state, &mut app));
    assert!(state.agent.ui.code.objects.is_empty());

    state.is_playing = true;
    release(hierarchy(entity), PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.contains("Play mode"));
    state.is_playing = false;
    state.agent.orchestrator.run_state = AgentRunState::Running;
    release(hierarchy(entity), PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.contains("current Chat request"));
    assert!(state.agent.ui.code.objects.is_empty());
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
}

fn project_drag(state: &EditorState, path: &Path) -> ActiveDrag {
    let source = MoveSource::capture(state, path).ok().map(Arc::new);
    ActiveDrag::SpriteAsset { source, path: path.into(), key: None, folder: false, deferred_click: None, inspector: None,
        start: [0.0, 0.0], moved: true }
}

#[test]
fn chat_drop_attaches_only_current_project_scripts() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-chat/drop-context-tests");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_replay(project.path());
    let mut app = App::new();
    let good = assets.join("motor.ts");
    let changed = assets.join("changed.js");
    let declaration = assets.join("types.d.ts");
    let outside = project.path().join("outside.ts");
    for file in [&good, &changed, &declaration, &outside] {
        std::fs::write(file, "export const speed = 3;").unwrap();
    }
    let stale = project_drag(&state, &changed);
    std::fs::write(&changed, "export const replacement = 4096;").unwrap();

    release(project_drag(&state, &good), PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.is_empty(), "{}", state.agent.ui.status);
    assert_eq!(state.agent.ui.code.context.len(), 1);
    assert!(state.agent.ui.code.context[0].relative.ends_with("motor.ts"));

    release(stale, PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.contains("changed or is unavailable"));
    for file in [&declaration, &outside] {
        release(project_drag(&state, file), PROMPT, &mut state, &mut app);
        assert!(state.agent.ui.status.contains("Drag a script from this Project"));
    }
    assert_eq!(state.agent.ui.code.context.len(), 1);
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
}

#[test]
fn chat_drop_rejects_script_on_wrong_targets_play_busy_and_removes_chips() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-chat/drop-context-tests");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_replay(project.path());
    let mut app = App::new();
    let script = assets.join("actor.ts");
    let before = "export const hp = 10;";
    std::fs::write(&script, before).unwrap();
    let actor = object(&mut app, "Actor");
    state.agent.draft = "Keep my script draft".into();
    state.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::User, "Existing bubble", vec![], None);

    // Wrong targets: chat bubble and send button.
    release(project_drag(&state, &script), "AgentHistoryLine_1", &mut state, &mut app);
    release(project_drag(&state, &script), "AgentSendBtn", &mut state, &mut app);
    assert!(state.agent.ui.code.context.is_empty());

    // Obscured prompt (popup cover) rejects script drop.
    let mut tree = panel(&state);
    let rect = find_named_rect(&tree, PROMPT).unwrap();
    let cover = tree.spawn("DropCover", WidgetKind::Panel, UiStyle { absolute_pos: Some([rect.x, rect.y]),
        width: Some(rect.width), height: Some(rect.height), popup: true, ..Default::default() });
    tree.add_child(tree.root().unwrap(), cover);
    tree.compute_layout(420.0, 360.0);
    let mut input = EditorInputController::default();
    input.active_drag = Some(project_drag(&state, &script));
    input.cursor_px = point(&tree, PROMPT);
    assert!(input.release_chat_context(&tree, &mut state, &mut app));
    assert!(state.agent.ui.code.context.is_empty());

    // Sessions drawer open rejects both script and object drops.
    state.agent.show_sessions_drawer = true;
    input.active_drag = Some(project_drag(&state, &script));
    let mut drawer_tree = panel(&state);
    let drawer_cover = drawer_tree.spawn("AgentPromptInput", WidgetKind::Panel, UiStyle {
        width: Some(200.0), height: Some(40.0), ..Default::default()
    });
    drawer_tree.add_child(drawer_tree.root().unwrap(), drawer_cover);
    drawer_tree.compute_layout(420.0, 360.0);
    input.cursor_px = point(&drawer_tree, PROMPT);
    input.release_chat_context(&drawer_tree, &mut state, &mut app);
    assert!(state.agent.ui.code.context.is_empty());
    state.agent.show_sessions_drawer = false;

    // Play mode and busy request reject script drop.
    state.is_playing = true;
    release(project_drag(&state, &script), PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.contains("Play mode"));
    state.is_playing = false;
    state.agent.orchestrator.run_state = AgentRunState::Running;
    release(project_drag(&state, &script), PROMPT, &mut state, &mut app);
    assert!(state.agent.ui.status.contains("current Chat request"));
    state.agent.orchestrator.run_state = AgentRunState::Idle;
    assert!(state.agent.ui.code.context.is_empty());

    // Valid drops attach both chips, preserve draft and disk, and chips can be removed.
    release(project_drag(&state, &script), PROMPT, &mut state, &mut app);
    release(hierarchy(actor), PROMPT, &mut state, &mut app);
    assert_eq!(state.agent.ui.code.context.len(), 1);
    assert_eq!(state.agent.ui.code.objects.len(), 1);
    assert_eq!(state.agent.draft, "Keep my script draft");
    assert_eq!(std::fs::read_to_string(&script).unwrap(), before);
    assert!(crate::agent_panel::action(&mut state, "AgentObjectDetach_0"));
    assert!(crate::code_editor::assistant::action(&mut state, "AgentCodeDetach_0"));
    assert!(state.agent.ui.code.objects.is_empty());
    assert!(state.agent.ui.code.context.is_empty());
    assert_eq!(state.agent.draft, "Keep my script draft");
}
