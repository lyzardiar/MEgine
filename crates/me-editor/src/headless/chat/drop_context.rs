use super::{Capture, DETACH, Editor, PROMPT, Result, SCENE, SCRIPT, empty_chat, find_named_rect, fs, require, type_text};
use crate::{controls::ActiveDrag, controls_ctx::{hover_name, region_at}};
use me_ecs::Entity;
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const DRAFT: &str = "Keep this draft while attaching context.";
const OBJECT_DETACH: &str = "AgentObjectDetach_0";

pub(super) fn replay(editor: &mut Editor, capture: &mut Capture<'_>, entity: Entity, script: &Path) -> Result {
    require(empty_chat(editor) && editor.state.agent.ui.code.objects.is_empty() && !editor.state.code.has_document(),
        "Chat drop replay needs an empty local chat with Code closed")?;
    let dock = editor.state.dock.clone();
    editor.state.open_dock_panel("project", "Project", &["scene_view", "code_editor"]);
    let folder = script.parent().ok_or("Fixture script has no Project folder")?;
    editor.state.open_folder(folder.to_owned());
    let index = editor.state.project_items().iter().position(|entry| !entry.is_dir && entry.path == script)
        .ok_or("Project did not list the fixture script")?;
    let item = format!("ProjItem_{index}");
    let row = format!("EntityRow_{}", entity.to_bits());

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

    drag(editor, &row, |drag| matches!(drag, ActiveDrag::HierReparent { entity: source, active: true, .. } if *source == entity))?;
    let code = &editor.state.agent.ui.code;
    require(code.objects.len() == 1 && code.objects[0].entity == entity && code.context.is_empty(),
        format!("Hierarchy drop did not attach only the fixture object: {}", editor.state.agent.ui.status))?;
    require(editor.state.agent.draft == DRAFT && !editor.state.code.has_document(), "Hierarchy drop changed the draft or opened Code")?;
    capture.frame(editor, "20a-hierarchy-drop", &[&row, PROMPT, OBJECT_DETACH])?;

    drag(editor, &item, |drag| matches!(drag, ActiveDrag::SpriteAsset { path, source: Some(_), folder: false, moved: true, .. } if path == script))?;
    let code = &editor.state.agent.ui.code;
    require(code.objects.len() == 1 && code.objects[0].entity == entity && code.context.len() == 1 && code.context[0].relative == SCRIPT,
        format!("Project drop did not add the fixture script alongside the object: {}", editor.state.agent.ui.status))?;
    require(editor.state.agent.draft == DRAFT && !editor.state.code.has_document(), "Project drop changed the draft or opened Code")?;
    capture.frame(editor, "20b-project-drop", &[&item, PROMPT, OBJECT_DETACH, DETACH])?;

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
    let tree = editor.tree();
    let rect = find_named_rect(&tree, source).ok_or_else(|| format!("Drag source {source} is missing or clipped"))?;
    let [x, y] = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    require(rect.width > 0.0 && rect.height > 0.0 && hover_name(&tree, x, y) == source, format!("Drag source {source} is not hittable"))?;
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    button(editor, ElementState::Pressed);

    let tree = editor.tree();
    let prompt = find_named_rect(&tree, PROMPT).ok_or("Chat prompt is missing during drag")?;
    let [x, y] = [prompt.x + prompt.width / 2.0, prompt.y + prompt.height / 2.0];
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    require(editor.controls.active_drag.as_ref().is_some_and(started), format!("{source} did not start the expected native drag"))?;
    require(region_at(&editor.tree(), x, y, &[PROMPT]).is_some(), format!("{source} drag did not hit the Chat prompt"))?;
    button(editor, ElementState::Released);
    editor.app.tick_edit_only();
    require(editor.controls.active_drag.is_none(), format!("{source} drag stayed active after release"))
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
