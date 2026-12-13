//! Shared material authoring. A gesture owns the exact revision it began on.
//! Publication and undo are asset-only, never scene transactions.
mod input;
mod view;
#[cfg(test)]
mod tests;

pub(crate) use input::{cancel, command, key, motion, pointer, text};
pub(crate) use view::build;

use crate::state::EditorState;
use me_app::App;
use me_asset::{AssetMeta, physics_material_2d::{self as pm, MaterialIndex, PhysicsMaterial2DAsset as Asset}};
use me_base::{AssetGuid, PhysicsMaterialCombine2D as Rule};
use me_physics::{Collider2D, PhysicsMaterial2DRegistry, TilemapCollider2D};
use std::{cell::RefCell, collections::BTreeMap, io::Read, path::{Path, PathBuf}, rc::Rc};

const FIELDS: [&str; 5] = [
    "PMat2DNameInput", "CanvasEdit_PMat2D_Friction", "CanvasEdit_PMat2D_Restitution",
    "PMat2DFrictionCombinePick", "PMat2DRestitutionCombinePick",
];
const RULES: [Rule; 4] = [Rule::Average, Rule::Minimum, Rule::Multiply, Rule::Maximum];
const SLIDERS: [&str; 2] = ["PMat2DFrictionSlider", "PMat2DBouncinessSlider"];

#[derive(Default)]
pub(crate) struct Drafts {
    cache: RefCell<Option<(PathBuf, u64, Result<Revision, String>)>>,
    history: BTreeMap<AssetGuid, History>,
    edit: Option<Edit>,
    drag: Option<Drag>,
    menu: Option<(Revision, usize)>,
    counterparty: usize,
    collapsed: bool,
}

#[derive(Clone, PartialEq)]
struct Revision {
    path: PathBuf,
    guid: AssetGuid,
    source: Rc<[u8]>,
    meta: Rc<[u8]>,
    value: Result<Asset, String>,
}

#[derive(Default)]
struct History {
    head: Option<Revision>,
    undo: Vec<Asset>,
    redo: Vec<Asset>,
}

struct Edit {
    base: Revision,
    field: usize,
    buffer: String,
    replace: bool,
}

struct Drag {
    base: Revision,
    value: Asset,
    field: usize,
    left: f32,
    width: f32,
    prior: Option<me_base::PhysicsMaterial2DData>,
}

impl Drafts {
    pub(crate) fn invalidate(&self) {
        self.cache.replace(None);
    }

    fn history(&self, rev: &Revision) -> Option<&History> {
        self.history.get(&rev.guid).filter(|h| h.head.as_ref() == Some(rev))
    }
}

fn selected(state: &EditorState) -> Option<&Path> {
    crate::inspector_panel::asset_lock::selected_preview(state).filter(|path| {
        pm::is_material_path(path) && path.starts_with(&state.assets_root)
            && !state.multi_selected() && !crate::project_panel::selection::has_foreign_target(state)
            && state.audio.deferred.is_none()
    })
}

fn read(root: &Path, path: &Path) -> Result<Rc<[u8]>, String> {
    let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let actual = me_project::contained_file(&root, relative, "MaterialMissing").map_err(|e| e.to_string())?;
    if actual != root.join(relative) { return Err("Linked material or sidecar".into()); }
    let mut bytes = Vec::new();
    me_project::open_plain_file(&actual, false, false).map_err(|e| e.to_string())?
        .take(pm::MAX_PHYSICS_MATERIAL_2D_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > pm::MAX_PHYSICS_MATERIAL_2D_BYTES { return Err("Material or sidecar exceeds 64 KiB".into()); }
    Ok(bytes.into())
}

fn snapshot(root: &Path, path: &Path, index: &MaterialIndex) -> Result<Revision, String> {
    let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
    let hint = relative.to_str().ok_or("Invalid material path")?.replace('\\', "/");
    let guid = index.identity_for_path(&hint)?;
    let meta = read(root, &AssetMeta::sidecar_path(path))?;
    let header: AssetMeta = ron::de::from_bytes(meta.strip_prefix(&[239, 187, 191]).unwrap_or(&meta)).map_err(|e| e.to_string())?;
    if header.guid != guid || guid.is_zero() || header.importer != me_asset::ImporterKind::PhysicsMaterial2D {
        return Err("Material GUID or importer changed. Refresh Project.".into());
    }
    let source = read(root, path)?;
    let value = pm::from_bytes(&source);
    Ok(Revision { path: path.into(), guid, source, meta, value })
}

fn current(state: &EditorState) -> Result<Revision, String> {
    let path = selected(state).ok_or("Select one unlocked Physics Material 2D")?;
    if let Some((owner, revision, value)) = &*state.pmat_drafts.cache.borrow()
        && owner == path && *revision == state.asset_index_revision { return value.clone(); }
    let result = super::index(state).as_ref().map_err(Clone::clone)
        .and_then(|index| snapshot(&state.project_root, path, index));
    state.pmat_drafts.cache.replace(Some((path.into(), state.asset_index_revision, result.clone())));
    result
}

#[derive(serde::Deserialize)]
struct Version { schema_version: u32 }

fn repair(rev: &Revision) -> Option<Asset> {
    let bytes = rev.source.strip_prefix(&[239, 187, 191]).unwrap_or(&rev.source);
    if rev.value.is_ok() || ron::de::from_bytes::<Version>(bytes).ok()?.schema_version != 1 {
        return None;
    }
    let mut value = ron::de::from_bytes::<Asset>(bytes).unwrap_or_default();
    let defaults = Asset::default();
    value.name.retain(|c| !c.is_control());
    for (v, fallback, max) in [(&mut value.friction, defaults.friction, 100.0), (&mut value.restitution, defaults.restitution, 1.0)] {
        *v = if v.is_finite() { v.clamp(0.0, max) + 0.0 } else { fallback };
    }
    Some(value)
}

#[derive(Clone, Copy)]
enum Action { Apply, Undo, Redo, Repair }

fn publish(state: &EditorState, rev: &Revision, next: &Asset) -> Result<Revision, String> {
    if state.is_playing || selected(state) != Some(rev.path.as_path()) || current(state)? != *rev {
        return Err("Material selection or revision changed. Revert and review.".into());
    }
    let parent = rev.path.parent().ok_or("Invalid asset directory")?;
    let _pin = me_project::pin_plain_directory(parent).map_err(|e| e.to_string())?;
    let bytes = pm::encode(next)?;
    me_project::atomic_bytes_checked(&rev.path, parent, &bytes, true, || {
        let fresh = MaterialIndex::scan(&state.project_root)
            .and_then(|index| snapshot(&state.project_root, &rev.path, &index));
        if fresh.as_ref().ok() != Some(rev) {
            return Err(me_project::ProjectError::at("RevisionConflict", &rev.path,
                fresh.err().unwrap_or_else(|| "Material or metadata changed externally".into())));
        }
        Ok(())
    }).map_err(|e| e.to_string())?;
    Ok(Revision { source: bytes.into(), value: Ok(next.clone()), ..rev.clone() })
}

fn refresh(state: &mut EditorState, app: &mut App) {
    state.pmat_drafts.invalidate();
    super::invalidate_index(state);
    if !state.is_playing {
        super::refresh(state, app);
    }
}

fn commit(state: &mut EditorState, app: &mut App, rev: &Revision, next: Asset, action: Action) -> bool {
    if rev.value.as_ref().ok() == Some(&next) { return true; }
    let result = publish(state, rev, &next);
    refresh(state, app);
    let updated = match result {
        Ok(value) => value,
        Err(error) => {
            state.log("ERROR", format!("Physics Material 2D not saved: {error}"));
            return false;
        }
    };
    let history = state.pmat_drafts.history.entry(rev.guid).or_default();
    if history.head.as_ref() != Some(rev) { *history = History::default(); }
    if let Ok(previous) = &rev.value {
        match action {
            Action::Undo => { history.undo.pop(); history.redo.push(previous.clone()); }
            Action::Apply | Action::Redo => {
                if matches!(action, Action::Redo) { history.redo.pop(); } else { history.redo.clear(); }
                if history.undo.len() >= 64 { history.undo.remove(0); }
                history.undo.push(previous.clone());
            }
            Action::Repair => unreachable!(),
        }
    }
    history.head = Some(updated);
    state.status_message = "Physics Material 2D saved".into();
    true
}

fn usage(app: &App, guid: AssetGuid) -> Vec<(me_ecs::Entity, String, bool, bool)> {
    #[allow(deprecated)]
    let mut refs = app.world.iter_entities().filter_map(|entity| {
        let collider = entity.get::<Collider2D>().is_some_and(|c| c.material == Some(guid));
        let tilemap = entity.get::<TilemapCollider2D>().is_some_and(|c| c.material == Some(guid));
        (collider || tilemap).then(|| (entity.id(), entity.get::<me_scene::SceneName>()
            .map_or_else(|| "Unnamed".to_string(), |n| n.0.clone()), collider, tilemap))
    }).collect::<Vec<_>>();
    refs.sort_by_key(|(id, ..)| id.to_bits());
    refs
}
