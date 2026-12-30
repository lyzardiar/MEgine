//! Only explicit choices enter a model request. Local scene references stay local.
use super::{CONTEXT_LIMIT, Document, EditorState, FocusedInput, ObjectSnapshot, Snapshot, objects};
use me_app::App;
use me_ecs::{Entity, bevy_ecs::world::WorldId};
use std::path::{Path, PathBuf};

const MAX_OBJECTS: usize = 8;
const TOO_LARGE: &str = "Attach up to 64 KiB of code and objects in total.";

enum Choice { Object(Entity), Script(PathBuf) }

pub(super) struct Choices {
    project: PathBuf,
    scene: Option<PathBuf>,
    world: WorldId,
    entries: Vec<Choice>,
}

fn focus(state: &mut EditorState) {
    state.open_dock_panel("copilot", "AI Chat", &["inspector", "lighting"]);
    state.agent.show_sessions_drawer = false;
    state.focused_input = FocusedInput::AgentPrompt;
    state.code.items.clear();
}

fn add_file(state: &mut EditorState, target: Snapshot) -> Result<(), String> {
    let code = &mut state.agent.ui.code;
    let index = code.context.iter().position(|s| s.path == target.path);
    if index.is_none() && code.context.len() >= 4 { return Err("Remove a file before adding another (4 max).".into()); }
    let other = code.context.iter().filter(|s| s.path != target.path).map(|s| s.source.len()).sum::<usize>();
    if other + target.source.len() + code.objects.iter().map(|o| o.source.len()).sum::<usize>() > CONTEXT_LIMIT { return Err(TOO_LARGE.into()); }
    if let Some(i) = index { code.context[i] = target; } else { code.context.push(target); }
    Ok(())
}

pub(crate) fn attach(state: &mut EditorState) {
    if state.agent_busy() { return; }
    focus(state);
    let target = state.code.docs.get(state.code.active).ok_or_else(|| "Open a script in Code first.".to_owned()).and_then(Snapshot::capture);
    state.agent.ui.status = target.and_then(|target| add_file(state, target)).err().unwrap_or_default();
}

fn whole_file(state: &mut EditorState, path: &Path) -> Result<(), String> {
    // Choosing a project file always means its whole current buffer, even when Code has a selection.
    if let Some(doc) = state.code.docs.iter().find(|doc| doc.path == path) {
        return add_file(state, Snapshot::capture_scope(doc, true)?);
    }
    let doc = Document::load(state, path)?;
    add_file(state, Snapshot::capture_scope(&doc, true)?)?;
    state.code.docs.push(doc);
    Ok(())
}

pub(crate) fn attach_file(state: &mut EditorState, path: &Path) {
    if state.agent_busy() { return; }
    focus(state);
    state.agent.ui.status = whole_file(state, path).err().unwrap_or_default();
}

fn add_objects(state: &mut EditorState, app: &App, entities: &[Entity], expected: Option<&str>) -> Result<(), String> {
    if entities.is_empty() { return Err("Select a GameObject in Hierarchy or choose one from the list.".into()); }
    if entities.len() > MAX_OBJECTS { return Err("Select up to 8 GameObjects.".into()); }
    let code = &state.agent.ui.code;
    let mut next = code.objects.clone();
    for &entity in entities {
        let snapshot = ObjectSnapshot::capture(state, app, entity)?;
        if expected.is_some_and(|label| label != snapshot.label) { return Err("The list changed. Open Add context again.".into()); }
        if let Some(current) = next.iter_mut().find(|s| s.entity == entity) { *current = snapshot; }
        else if next.len() < MAX_OBJECTS { next.push(snapshot); }
        else { return Err("Remove an object before adding another (8 max).".into()); }
    }
    if code.context.iter().map(|s| s.source.len()).sum::<usize>() + next.iter().map(|o| o.source.len()).sum::<usize>() > CONTEXT_LIMIT {
        return Err(TOO_LARGE.into());
    }
    state.agent.ui.code.objects = next;
    Ok(())
}

fn show_picker(state: &mut EditorState, app: &App, scripts: bool) -> Result<(), String> {
    let items: Vec<_> = if scripts {
        let mut paths: Vec<_> = state.asset_index.iter()
            .filter(|entry| !entry.is_dir && entry.path.starts_with(&state.assets_root) && me_asset::is_script_asset(&entry.path))
            .map(|entry| (state.rel_path(&entry.path), Choice::Script(entry.path.clone()))).collect();
        paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        paths
    } else {
        objects::choices(app).into_iter().map(|(entity, label)| (label, Choice::Object(entity))).collect()
    };
    if items.is_empty() {
        return Err(if scripts { "No scripts in this project's assets." } else { "No GameObjects in this scene." }.into());
    }
    let (labels, entries) = items.into_iter().unzip();
    state.agent.ui.code.picker = labels;
    state.agent.ui.code.choices = Some(Choices {
        project: state.project_root.clone(), scene: state.active_scene_path.clone(), world: app.world.id(), entries,
    });
    crate::agent_panel::show_context_picker(state);
    Ok(())
}

fn choose(state: &mut EditorState, app: &App, index: &str) -> Result<(), String> {
    let stale = "The list changed. Open Add context again.";
    let choices = state.agent.ui.code.choices.take().ok_or(stale)?;
    let labels = std::mem::take(&mut state.agent.ui.code.picker);
    if choices.project != state.project_root || choices.world != app.world.id() || choices.scene != state.active_scene_path { return Err(stale.into()); }
    let i = index.parse::<usize>().map_err(|_| stale)?;
    match choices.entries.get(i).ok_or(stale)? {
        Choice::Script(path) => whole_file(state, path),
        Choice::Object(entity) => add_objects(state, app, &[*entity], Some(labels.get(i).ok_or(stale)?)),
    }
}

pub(crate) fn context_action(state: &mut EditorState, app: &App, name: &str) -> bool {
    let index = name.strip_prefix("AgentPickEntry_");
    if index.is_none() && !matches!(name, "AgentAttachSelection" | "AgentAttachAsset" | "AgentPickObjects" | "AgentPickScripts") { return false; }
    if state.agent_busy() || state.agent.show_sessions_drawer { return true; }
    if state.is_playing { state.agent.ui.status = "Stop Play before attaching context.".into(); return true; }
    focus(state);
    let result = match name {
        "AgentPickObjects" | "AgentPickScripts" => show_picker(state, app, name == "AgentPickScripts"),
        "AgentAttachSelection" => {
            let objects = state.selected_entities().to_vec();
            add_objects(state, app, &objects, None)
        }
        "AgentAttachAsset" => match state.selected_asset.clone() {
            Some(path) => whole_file(state, &path),
            None => Err("Select a text file in Project or choose a script from the list.".into()),
        },
        _ => choose(state, app, index.unwrap()),
    };
    state.agent.ui.status = result.err().unwrap_or_default();
    true
}

pub(crate) fn validate_context(state: &EditorState, app: &App) -> Result<(), String> {
    let code = &state.agent.ui.code;
    for object in &code.objects { object.validate(state, app)?; }
    for snapshot in &code.context {
        let doc = &state.code.docs[snapshot.index(state)?];
        doc.verify_attachment(&state.project_root, &state.assets_root, snapshot.saved_stamp)?;
    }
    Ok(())
}
