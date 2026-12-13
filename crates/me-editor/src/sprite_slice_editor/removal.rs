//! A destructive Apply starts a fresh disk check. Only the original action can
//! consume its result, and only while that draft and project are still current.
use crate::{
    asset_db::{project_refs::slices::{SavedUse, Scan, matches_sheet}, scene_refs},
    sprite_authoring_ui::leave::{self, Leave},
    sprite_importer::SpriteImportDraft,
    state::{ActiveModal, EditorState},
};
use me_app::App;
use me_base::AssetGuid;
use me_scene::SceneName;
use std::{collections::HashSet, path::{Path, PathBuf}, sync::Arc};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct LiveUse {
    owner: u64,
    slot: String,
    slice: u32,
    label: String,
}

#[derive(PartialEq)]
struct Warning {
    live: Vec<LiveUse>,
    saved: Vec<SavedUse>,
    revision: u64,
    removed: HashSet<u32>,
    message: String,
}

struct Pending {
    scan: Scan,
    project: PathBuf,
    mount: PathBuf,
    selection: Option<PathBuf>,
    scene: Option<PathBuf>,
    revision: u64,
    draft: Arc<()>,
    modal: ActiveModal,
    leave: Option<Leave>,
    resuming: bool,
}

#[derive(Default)]
pub(crate) struct Guard {
    pending: Option<Pending>,
    warning: Option<Warning>,
}

impl Guard {
    pub(crate) fn clear(&mut self) { *self = Self::default(); }

    pub(crate) fn busy(&self) -> bool {
        self.pending.as_ref().is_some_and(|job| !job.resuming)
    }
}

fn removed_ids(draft: &SpriteImportDraft) -> HashSet<u32> {
    let Some(meta) = draft.original_meta() else { return HashSet::new() };
    if meta.sprite.slices.is_empty() { return HashSet::new(); }
    let keep: HashSet<_> = draft.settings.slices.iter().map(|s| s.id).collect();
    let disabled = draft.disables_slices();
    meta.sprite.slices.iter().map(|s| s.id).filter(|id| *id != 0 && (disabled || !keep.contains(id))).collect()
}

pub(super) fn confirmed(state: &mut EditorState, app: &App, path: &Path) -> bool {
    let Some(draft) = state.sprite_import.as_ref().filter(|d| d.path() == path && d.can_apply()) else { return false; };
    let removed = removed_ids(draft);
    if removed.is_empty() { return true; }
    let guid = draft.original_meta().unwrap().guid;
    if draft.confirm_removed.pending.is_none() {
        let pending = Pending {
            scan: Scan::start(state, path, guid, removed),
            project: state.project_root.clone(), mount: state.assets_root.clone(),
            selection: state.selected_asset.clone(), scene: state.active_scene_path.clone(),
            revision: state.asset_index_revision, draft: Arc::clone(&draft.slice_revision),
            modal: state.active_modal, leave: state.sprite_ui.leave.clone(), resuming: false,
        };
        let draft = state.sprite_import.as_mut().unwrap();
        // Other validation or grid actions may replace the visible warning
        // without committing a change to the sheet. Never accept it unseen.
        if draft.confirm_removed.warning.as_ref().is_some_and(|warning|
            draft.diagnostics().next().as_ref() != Some(&warning.message))
        {
            draft.confirm_removed.warning = None;
        }
        draft.start_reference_check();
        draft.confirm_removed.pending = Some(pending);
        return false;
    }

    let relative = state.rel_path(path);
    let draft = state.sprite_import.as_mut().unwrap();
    let pending = draft.confirm_removed.pending.take().unwrap();
    let previous = draft.confirm_removed.warning.take();
    let saved = match pending.scan.result() {
        Ok(saved) => saved,
        Err(reason) => {
            draft.error = Some(format!("Cannot verify saved slice references · {reason}. Draft kept. Retry Apply."));
            return false;
        }
    };
    let live = references(app, &relative, guid, &removed);
    if saved.is_empty() && live.is_empty() { return true; }
    let count = saved.len() + live.len();
    let mut labels = saved.iter().map(|r| format!("{} (#{})", r.path, r.slice))
        .chain(live.iter().map(|r| r.label.clone())).take(8).collect::<Vec<_>>().join(", ");
    if count > 8 { labels.push_str(&format!(" (+{} more)", count - 8)); }
    let message = format!("Apply again to break {count} slice reference(s) · {labels}");
    let warning = Warning { live, saved: saved.to_vec(), revision: pending.revision, removed, message };
    if previous.as_ref() == Some(&warning) { return true; }
    draft.error = Some(warning.message.clone());
    draft.confirm_removed.warning = Some(warning);
    false
}

pub(crate) fn poll(state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
    let Some(draft) = &mut state.sprite_import else { return; };
    let Some(pending) = &mut draft.confirm_removed.pending else { return; };
    if pending.project != state.project_root || pending.mount != state.assets_root
        || pending.selection != state.selected_asset || pending.scene != state.active_scene_path
        || pending.revision != state.asset_index_revision || !Arc::ptr_eq(&pending.draft, &draft.slice_revision)
        || pending.modal != state.active_modal || pending.leave != state.sprite_ui.leave
    {
        draft.confirm_removed.clear();
        draft.error = Some("Project or edit changed. Draft kept. Retry Apply.".into());
        return;
    }
    if !pending.scan.ready() { return; }
    // Re-enter the original command so its target checks and deferred navigation
    // are preserved. Duplicate clicks cannot consume an in-flight check.
    pending.resuming = true;
    if pending.modal == ActiveModal::SpriteDraftLeave {
        crate::sprite_draft_leave::command("SpriteDraftApply", state, app, renderer);
    } else if pending.leave.is_some() {
        leave::command("SpriteLeaveApply", state, app);
    } else {
        super::apply(state, app);
    }
    if let Some(draft) = &mut state.sprite_import
        && draft.confirm_removed.pending.as_ref().is_some_and(|job| job.resuming)
    {
        draft.confirm_removed.clear();
    }
}

fn references(app: &App, relative: &str, sheet: AssetGuid, removed: &HashSet<u32>) -> Vec<LiveUse> {
    let mut result = Vec::new();
    for entity in app.world.archetypes().iter().flat_map(|arch| arch.entities()).map(|row| row.id()) {
        scene_refs::visit_sprites(app, entity, |slot, guid, path, slice| {
            if !removed.contains(&slice) || !matches_sheet(sheet, relative, guid, path) { return; }
            let fallback = match slot { "Image" => "UI Image", "Sprite" => "SpriteRenderer", _ => slot };
            let title = app.world.get::<SceneName>(entity).map(|n| n.0.as_str()).filter(|n| !n.is_empty()).unwrap_or(fallback);
            result.push(LiveUse { owner: entity.to_bits(), slot: slot.into(), slice, label: format!("{title} (#{slice})") });
        });
    }
    result.sort_unstable();
    result
}

#[cfg(test)]
pub(crate) fn wait(state: &mut EditorState, app: &mut App) {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    while state.sprite_import.as_ref().is_some_and(|draft| draft.confirm_removed.busy()) {
        assert!(start.elapsed() < Duration::from_secs(15), "slice reference worker timed out");
        poll(state, app, None);
        std::thread::yield_now();
    }
}
