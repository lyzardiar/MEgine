//! Script creation and safe Project asset routing.

use super::script_actions::{add_slot, open_picker, set_field, swap_script};
use super::script_ui::{FieldTarget, Picker};
use crate::{controls_ctx::{hover_name, region_at}, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::Entity;
use me_script::{ScriptComponents, ScriptEntityRef, ScriptFieldValue, ScriptSlot};
use me_ui::UiTree;
use std::{io::Write, path::{Path, PathBuf}};

pub(crate) fn is_script(path: &Path) -> bool { matches!(extension(path).as_str(), "js" | "mjs" | "ts") && !path.to_string_lossy().to_ascii_lowercase().ends_with(".d.ts") }
pub(crate) fn attachable(path: &Path) -> bool { is_script(path) }
fn extension(path: &Path) -> String { path.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase() }

pub(crate) fn safe_asset(state: &EditorState, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    if relative.contains(['\\', ':']) || !path.components().all(|component| matches!(component, std::path::Component::Normal(_))) { return None; }
    let root = state.project_root.canonicalize().ok()?;
    me_project::contained_file(&root, path, "AssetMissing").ok().map(|_| state.project_root.join(path))
}

pub(crate) fn safe_meta(state: &EditorState, path: &Path) -> Option<AssetMeta> {
    let relative = state.rel_path(path);
    let source = safe_asset(state, &relative)?;
    let sidecar = safe_asset(state, &format!("{relative}.meta"))?.canonicalize().ok()?;
    if sidecar != AssetMeta::sidecar_path(&source.canonicalize().ok()?) { return None; }
    crate::canvas_preview::asset_meta(&source)
}

pub(crate) fn resolve_asset(state: &EditorState, guid: Option<AssetGuid>, hint: &str) -> Option<PathBuf> {
    let hint_path = safe_asset(state, hint);
    let Some(guid) = guid else { return hint_path };
    if hint_path.as_ref().is_some_and(|path| safe_meta(state, path).is_some_and(|meta| meta.guid == guid)) { return hint_path; }
    let mut matches = state.asset_index.iter().filter(|entry| !entry.is_dir && entry.path != state.project_root.join(hint))
        .filter(|entry| safe_meta(state, &entry.path).is_some_and(|meta| meta.guid == guid));
    let entry = matches.next()?;
    if matches.next().is_some() { return None; }
    safe_asset(state, &state.rel_path(&entry.path))
}

pub(crate) fn create(state: &mut EditorState, attach: bool) -> Option<PathBuf> {
    create_with_extension(state, attach, "js")
}

pub(crate) fn create_ts(state: &mut EditorState) -> Option<PathBuf> {
    if state.is_playing { return None; }
    create_with_extension(state, false, "ts")
}

fn create_with_extension(state: &mut EditorState, attach: bool, ext: &str) -> Option<PathBuf> {
    match create_file(state, attach, ext) {
        Ok(path) => {
            state.refresh_assets();
            locate(state, &state.rel_path(&path));
            state.begin_rename_selected_asset();
            Some(path)
        }
        Err(error) => { state.log("ERR", format!("Create script failed: {error}")); None }
    }
}

fn create_file(state: &EditorState, attach: bool, ext: &str) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    let assets = state.assets_root.canonicalize()?;
    let root = state.project_root.canonicalize()?;
    if !assets.starts_with(&root) { return Err(Error::new(ErrorKind::InvalidInput, "Assets directory is outside the project")); }
    let base = if attach { state.assets_root.join("scripts") } else { state.current_dir.clone() };
    if attach { std::fs::create_dir_all(&base)?; }
    let base = if base.is_dir() { base } else { state.assets_root.clone() };
    let canonical = base.canonicalize()?;
    if !canonical.starts_with(&assets) { return Err(Error::new(ErrorKind::InvalidInput, "Script directory is outside assets")); }
    let depth = base.strip_prefix(&state.project_root).map_or(1, |relative| relative.components().count());
    let sdk = format!("/// <reference path=\"{}scripts/sdk/mengine.d.ts\" />\n", "../".repeat(depth));
    let template = concat!("export default {\n", "  fields: { speed: { type: \"f32\", default: 1.0 } },\n", "  onAwake(ctx) {},\n", "  onStart(ctx) {},\n", "  onUpdate(ctx, dt) {},\n", "};\n");
    for counter in 1..=u32::MAX {
        let name = if counter == 1 { format!("NewBehaviour.{ext}") } else { format!("NewBehaviour_{counter}.{ext}") };
        let path = base.join(name);
        if AssetMeta::sidecar_path(&path).try_exists()? { continue; }
        let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let result = file.write_all(sdk.as_bytes()).and_then(|()| file.write_all(template.as_bytes()));
        drop(file);
        let meta = AssetMeta::for_path(&state.rel_path(&path), ImporterKind::Script);
        if let Err(error) = result.and_then(|()| meta.write(&path).map_err(Error::other)) {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    Err(Error::new(ErrorKind::AlreadyExists, "No available script file name"))
}

pub(crate) fn locate(state: &mut EditorState, relative: &str) {
    let Some(path) = safe_asset(state, relative) else { return };
    let Some(parent) = path.parent() else { return };
    state.open_dock_panel("project", "Project", &["console", "profiler"]);
    state.project_search.clear();
    state.project_type_filter = crate::state::AssetTypeFilter::All;
    state.open_folder(parent.to_owned());
    crate::control_actions::inspect_asset(state, path);
    state.script_ui.project_reveal.set(true);
    state.focus_panel = FocusPanel::Project;
}

pub(crate) fn open_external(state: &mut EditorState, relative: &str) {
    let Some(path) = safe_asset(state, relative) else { return };
    #[cfg(windows)]
    if open_windows_editor(&path) { return; }
    #[cfg(windows)]
    let opener = "notepad.exe";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = "xdg-open";
    if let Err(error) = std::process::Command::new(opener).arg(path).spawn() { state.log("WARN", format!("Open script failed: {error}")); }
}

#[cfg(windows)]
pub(crate) fn open_windows_editor(path: &Path) -> bool {
    use std::{os::windows::ffi::OsStrExt, ptr::{null, null_mut}};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let verb: Vec<_> = "edit".encode_utf16().chain([0]).collect();
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // The Edit association opens source text. The Open association can execute .js through WSH.
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), path.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32 }
}

fn script_reference(state: &EditorState, path: &Path) -> Option<(Option<AssetGuid>, String)> {
    let relative = state.rel_path(path);
    let source = safe_asset(state, &relative)?;
    let root = state.assets_root.canonicalize().ok()?;
    if !attachable(&source) || !source.canonicalize().ok()?.starts_with(root) { return None; }
    let sidecar = AssetMeta::sidecar_path(&source);
    let meta = if sidecar.exists() {
        safe_meta(state, path)?
    } else {
        AssetMeta::load_or_create(&source, &relative, ImporterKind::Script).ok()?
    };
    let index = me_asset::ScriptAssetIndex::scan(&state.project_root).ok()?;
    (meta.importer == ImporterKind::Script && index.path_of(meta.guid) == Some(relative.as_str())).then_some((Some(meta.guid), relative))
}

pub(crate) fn attach(state: &mut EditorState, app: &mut App, entity: Entity, slot: Option<u32>, path: &Path) {
    if state.is_playing || app.world.get_entity(entity).is_err() { return; }
    let Some((guid, relative)) = script_reference(state, path) else {
        state.log("WARN", format!("InvalidScriptPath · {}", state.rel_path(path)));
        return;
    };
    state.script_ui.invalidate_assets();
    if let Some(slot) = slot { swap_script(state, app, entity, slot, guid, relative); }
    else { add_slot(state, app, entity, ScriptSlot { script_guid: guid, script_path: relative, ..Default::default() }); }
}

pub(crate) fn assign_asset(state: &mut EditorState, app: &mut App, target: &FieldTarget, path: Option<&Path>) {
    let (guid, path) = if let Some(path) = path {
        let relative = state.rel_path(path);
        if safe_asset(state, &relative).is_none() {
            state.log("WARN", format!("InvalidScriptPath · {relative}"));
            return;
        }
        (safe_meta(state, path).map(|meta| meta.guid), relative)
    } else { (None, String::new()) };
    set_field(state, app, target, Some(ScriptFieldValue::AssetRef { guid, path }), "set_script_field");
}

pub(crate) fn assign_entity(state: &mut EditorState, app: &mut App, target: &FieldTarget, entity: Option<Entity>) {
    use me_scene::SceneName;
    let reference = match entity {
        Some(entity) if app.world.get::<SceneName>(entity).is_some() => ScriptEntityRef::bind_stable(entity, me_scene::scene_record_id(&app.world, entity).unwrap_or(entity.to_bits())),
        Some(_) => return,
        None => ScriptEntityRef::Unassigned,
    };
    set_field(state, app, target, Some(ScriptFieldValue::EntityRef(reference)), "set_script_field");
}

pub(crate) fn drop_asset(tree: &UiTree, state: &mut EditorState, app: &mut App, cursor: [f32; 2], path: &Path) -> bool {
    let [x, y] = cursor;
    let hit = hover_name(tree, x, y);
    if let Some(entity) = state.inspected_entity() {
        if let Some(target) = FieldTarget::parse(entity, &hit, "ScriptField_Asset_") {
            assign_asset(state, app, &target, Some(path));
            return true;
        }
        if attachable(path) && let Some(slot) = hit.strip_prefix("ScriptAssetPick_").and_then(|id| id.parse().ok()) {
            attach(state, app, entity, Some(slot), path);
            return true;
        }
        if attachable(path) && (matches!(hit.as_str(), "InspectorBody" | "InspectorContent" | "OpenAddCompBtn" | "InspAddWrap")
            || hit.is_empty() && region_at(tree, x, y, &["InspectorBody"]).is_some())
        {
            attach(state, app, entity, None, path);
            return true;
        }
    }
    if attachable(path) && let Some(entity) = hit.strip_prefix("EntityRow_").or_else(|| hit.strip_prefix("HierRow_")).and_then(|bits| bits.parse().ok()).and_then(Entity::try_from_bits) {
        attach(state, app, entity, None, path);
        return true;
    }
    if attachable(path) && region_at(tree, x, y, &["ProjectBody", "AssetsSection"]).is_none() {
        state.log("WARN", "InvalidScriptPath · Drop on a GameObject, script slot, or Asset field");
        return true;
    }
    false
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, hit: &str, entity: Entity) -> bool {
    let Some(owner) = state.inspected_entity() else { return false };
    let Some(target) = FieldTarget::parse(owner, hit, "ScriptField_Entity_") else { return false };
    if state.inspector_locked { assign_entity(state, app, &target, Some(entity)); }
    true
}

pub(crate) fn slot_path(state: &EditorState, slot: &ScriptSlot) -> Option<String> {
    if slot.script_guid.is_none() && slot.script_path.is_empty() { return None; }
    let schema = state.script_ui.schema(&state.project_root, slot.script_guid, &slot.script_path, None);
    match schema.result {
        Ok(schema) => Some(schema.module_specifier),
        Err(me_script::ScriptError::Fault(error)) if !matches!(error.kind, me_script::ScriptFaultKind::ScriptAssetMissing | me_script::ScriptFaultKind::InvalidScriptPath)
            && safe_asset(state, &error.script_path).is_some() => Some(error.script_path),
        _ => None,
    }
}

pub(crate) fn asset_command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    match id {
        "AssetOpenScriptExternalBtn" | "AssetReloadSchemaBtn" => {
            let Some(path) = state.selected_asset.as_ref().filter(|p| is_script(p)).map(|p| state.rel_path(p)) else { return true };
            if id == "AssetOpenScriptExternalBtn" {
                let fault = state.script_ui.schema(&state.project_root, None, &path, None).result.err();
                let location = match fault { Some(me_script::ScriptError::Fault(fault)) => fault.location, _ => None }
                    .unwrap_or(me_script::SourceLocation { script_path: path, line: 1, col: 1 });
                crate::script_debug_ui::open_source(state, &location);
            }
            else { state.script_ui.invalidate_assets(); let _ = state.script_ui.schema(&state.project_root, None, &path, None); }
        }
        "ScriptAddMenu" => {
            if let Some(entity) = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok()) {
                if !state.is_playing { open_picker(state, Picker::Add, "ScriptAddMenu", entity, 0, None); }
            }
        }
        "ScriptCtx_Locate" | "ScriptCtx_OpenExt" => {
            if let Some((entity, id_slot)) = state.script_ui.context
                && let Some(slot) = app.world.get::<ScriptComponents>(entity).and_then(|scripts| scripts.slots.iter().find(|slot| slot.slot_id == id_slot))
                && let Some(path) = slot_path(state, slot)
            {
                if id == "ScriptCtx_Locate" { locate(state, &path); } else { open_external(state, &path); }
            }
        }
        _ => return false,
    }
    true
}
