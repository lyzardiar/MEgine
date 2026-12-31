use super::{Capture, DETACH, Editor, PROMPT, Result, SCENE, SCRIPT, empty_chat, find_named_rect, fs, require, type_text};
use crate::{controls::ActiveDrag, controls_ctx::{hover_name, region_at}};
use me_ecs::Entity;
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const DRAFT: &str = "Keep this draft while attaching context.";
const OBJECT_DETACH: &str = "AgentObjectDetach_0";
const OBJECT_DETACH_SECOND: &str = "AgentObjectDetach_1";

pub(super) fn replay(editor: &mut Editor, capture: &mut Capture<'_>, entity: Entity, script: &Path) -> Result {
    require(empty_chat(editor) && editor.state.agent.ui.code.objects.is_empty() && !editor.state.code.has_document(),
        "Chat drop replay needs an empty local chat with Code closed")?;
    let name = editor.app.world.get::<me_scene::SceneName>(entity).ok_or("Fixture entity has no name")?.0.clone();
    let extra = editor.app.world.iter_entities()
        .find(|row| row.id() != entity && row.get::<me_scene::SceneName>().is_some_and(|n| n.0 == name))
        .map(|row| row.id())
        .ok_or("Missing second fixture entity for multi-object drop")?;
    let dock = editor.state.dock.clone();
    editor.state.open_dock_panel("project", "Project", &["scene_view", "code_editor"]);
    let folder = script.parent().ok_or("Fixture script has no Project folder")?;
    editor.state.open_folder(folder.to_owned());
    let index = editor.state.project_items().iter().position(|entry| !entry.is_dir && entry.path == script)
        .ok_or("Project did not list the fixture script")?;
    let item = format!("ProjItem_{index}");
    let row = format!("EntityRow_{}", entity.to_bits());
    let extra_row = format!("EntityRow_{}", extra.to_bits());

    let scene = editor.state.project_root.join(SCENE);
    let scene_file = fs::read(&scene)?;
    let script_file = fs::read(script)?;
    let script_sidecar = me_asset::AssetMeta::sidecar_path(script);
    let sidecar = read_optional(&script_sidecar)?;
    let authored = me_scene::capture_scene_snapshot(&mut editor.app.world, "Chat drop");
    let history = editor.history();
    let session = editor.state.agent.orchestrator.sessions.active_id.clone();
    editor.click(PROMPT)?;
    type_text(editor, DRAFT);
    require(editor.state.agent.draft == DRAFT, "Chat did not accept the drag fixture draft")?;

    // Select both Hierarchy entities so dragging one attaches both as chips.
    editor.click(&extra_row)?;
    editor.controls.modifiers = ModifiersState::CONTROL;
    editor.click(&row)?;
    editor.controls.modifiers = ModifiersState::empty();
    require(editor.state.selected_entities().contains(&extra) && editor.state.selected_entities().contains(&entity),
        "Hierarchy multi-select did not select both fixture entities")?;

    // Wrong targets (bubble, send button, obscured prompt) and Play/busy reject both drags.
    editor.state.agent.orchestrator.sessions.active_mut().push_turn(me_agent::TurnRole::User, "Bubble target", vec![], None);
    for target in ["AgentHistoryLine_1", "AgentSendBtn"] {
        drag_to(editor, &row, target, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
        drag_to(editor, &item, target, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
        require(editor.state.agent.ui.code.objects.is_empty() && editor.state.agent.ui.code.context.is_empty()
            && editor.state.agent.draft == DRAFT, format!("Drop on {target} must be rejected"))?;
    }
    drag_covered(editor, &row, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
    drag_covered(editor, &item, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
    require(editor.state.agent.ui.code.objects.is_empty() && editor.state.agent.ui.code.context.is_empty(),
        "Drop on obscured prompt must be rejected")?;
    editor.state.agent.orchestrator.sessions.active_mut().turns.pop();

    editor.state.is_playing = true;
    drag(editor, &row, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
    drag(editor, &item, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
    require(editor.state.agent.ui.code.objects.is_empty() && editor.state.agent.ui.code.context.is_empty()
        && editor.state.agent.ui.status.contains("Play mode"), "Play mode must reject chat drops")?;
    editor.state.is_playing = false;

    editor.state.agent.orchestrator.run_state = me_agent::AgentRunState::Running;
    drag(editor, &row, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
    drag(editor, &item, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
    require(editor.state.agent.ui.code.objects.is_empty() && editor.state.agent.ui.code.context.is_empty()
        && editor.state.agent.ui.status.contains("current Chat request"), "Busy chat must reject drops")?;
    editor.state.agent.orchestrator.run_state = me_agent::AgentRunState::Idle;
    editor.state.agent.ui.status.clear();

    drag(editor, &row, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
    let code = &editor.state.agent.ui.code;
    require(code.objects.len() == 2 && code.objects.iter().any(|o| o.entity == extra) && code.objects.iter().any(|o| o.entity == entity)
        && code.context.is_empty(),
        format!("Hierarchy multi-select drop did not attach both fixture objects: {}", editor.state.agent.ui.status))?;
    require(editor.state.agent.draft == DRAFT && !editor.state.code.has_document(), "Hierarchy drop changed the draft or opened Code")?;
    capture.frame(editor, "20a-hierarchy-drop", &[&row, PROMPT, OBJECT_DETACH, OBJECT_DETACH_SECOND])?;

    drag(editor, &item, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
    let code = &editor.state.agent.ui.code;
    require(code.objects.len() == 2 && code.context.len() == 1 && code.context[0].relative == SCRIPT,
        format!("Project drop did not add the fixture script alongside both objects: {}", editor.state.agent.ui.status))?;
    require(editor.state.agent.draft == DRAFT && !editor.state.code.has_document(), "Project drop changed the draft or opened Code")?;
    capture.frame(editor, "20b-project-drop", &[&item, PROMPT, OBJECT_DETACH, OBJECT_DETACH_SECOND, DETACH])?;

    editor.click(OBJECT_DETACH_SECOND)?;
    editor.click(OBJECT_DETACH)?;
    editor.click(DETACH)?;
    editor.click(PROMPT)?;
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    editor.state.dock = dock;
    require(empty_chat(editor) && editor.state.agent.ui.code.objects.is_empty() && !editor.state.code.has_document() &&
        editor.state.agent.orchestrator.sessions.active_id == session && !editor.state.agent_busy(),
        "Chat drops did not restore the same empty local session with Code closed")?;
    require(editor.history() == history && me_scene::capture_scene_snapshot(&mut editor.app.world, "Chat drop") == authored,
        "Chat drops changed the authored scene or its transaction history")?;
    require(fs::read(&scene)? == scene_file && fs::read(script)? == script_file && read_optional(&script_sidecar)? == sidecar,
        "Chat drops changed the fixture scene, script or script sidecar on disk")?;
    capture.frame(editor, "20c-drop-cleared", &[PROMPT])
}

fn drag(editor: &mut Editor, source: &str, started: impl FnOnce(&ActiveDrag) -> bool) -> Result {
    drag_to(editor, source, PROMPT, started)
}

fn drag_to(editor: &mut Editor, source: &str, target: &str, started: impl FnOnce(&ActiveDrag) -> bool) -> Result {
    let tree = editor.tree();
    let rect = find_named_rect(&tree, source).ok_or_else(|| format!("Drag source {source} is missing or clipped"))?;
    let [x, y] = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    require(rect.width > 0.0 && rect.height > 0.0 && hover_name(&tree, x, y) == source, format!("Drag source {source} is not hittable"))?;
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    button(editor, ElementState::Pressed);

    let tree = editor.tree();
    let dest = find_named_rect(&tree, target).ok_or_else(|| format!("Drop target {target} is missing during drag"))?;
    let [x, y] = [dest.x + dest.width / 2.0, dest.y + dest.height / 2.0];
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    require(editor.controls.active_drag.as_ref().is_some_and(started), format!("{source} did not start the expected native drag"))?;
    if target == PROMPT {
        require(region_at(&editor.tree(), x, y, &[PROMPT]).is_some(), format!("{source} drag did not hit the Chat prompt"))?;
    }
    button(editor, ElementState::Released);
    editor.app.tick_edit_only();
    require(editor.controls.active_drag.is_none(), format!("{source} drag stayed active after release"))
}

fn drag_covered(editor: &mut Editor, source: &str, started: impl FnOnce(&ActiveDrag) -> bool) -> Result {
    let tree = editor.tree();
    let rect = find_named_rect(&tree, source).ok_or_else(|| format!("Drag source {source} is missing or clipped"))?;
    let [x, y] = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    require(rect.width > 0.0 && rect.height > 0.0 && hover_name(&tree, x, y) == source, format!("Drag source {source} is not hittable"))?;
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    button(editor, ElementState::Pressed);

    let mut covered = editor.tree();
    let dest = find_named_rect(&covered, PROMPT).ok_or("Chat prompt is missing during covered drag")?;
    let cover = covered.spawn("DropCover", me_ui::WidgetKind::Panel, me_ui::UiStyle {
        absolute_pos: Some([dest.x, dest.y]), width: Some(dest.width), height: Some(dest.height), popup: true, ..Default::default()
    });
    covered.add_child(covered.root().unwrap(), cover);
    let [w, h] = [covered.get(covered.root().unwrap()).unwrap().computed_rect.width,
        covered.get(covered.root().unwrap()).unwrap().computed_rect.height];
    covered.compute_layout(w, h);
    let [px, py] = [dest.x + dest.width / 2.0, dest.y + dest.height / 2.0];
    editor.controls.handle_cursor_moved(px, py, Some(&covered), &mut editor.state, &mut editor.app);
    require(editor.controls.active_drag.as_ref().is_some_and(started), format!("{source} did not start the expected native drag"))?;
    require(hover_name(&covered, px, py) == "DropCover", "Cover did not obscure the Chat prompt")?;
    editor.controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &covered, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.state.flush_game_input(&mut editor.app);
    editor.app.tick_edit_only();
    require(editor.controls.active_drag.is_none(), format!("{source} covered drag stayed active after release"))
}

fn button(editor: &mut Editor, edge: ElementState) {
    let tree = editor.tree();
    editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.state.flush_game_input(&mut editor.app);
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}
