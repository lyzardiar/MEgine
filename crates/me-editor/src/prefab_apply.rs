//! Shared Inspector confirmation and recovery for Prefab source writeback.

use super::{fields::{component_fold, field_controls}, focus, linked, prefab_ops};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::{PrefabInstanceNode, PrefabSourceRef, prefab_diff::PrefabFieldId};
use me_scene::transaction::{PrefabApplyError, PrefabApplyPreview, PrefabApplyScope, commit_prefab_apply_with_refresh, preview_prefab_apply, preview_prefab_variant_revert, recover_prefab_source_edit};
use me_ui::UiTree;
use std::{cell::{Cell, RefCell}, collections::HashMap, path::PathBuf};
use winit::keyboard::KeyCode;

pub(super) const CONFIRM: &str = "PrefabApplyConfirmBtn";
pub(super) const CANCEL: &str = "PrefabApplyCancelBtn";
pub(super) const FEEDBACK: &str = "PrefabApplyFeedback";
pub(super) const REVIEW: &str = "PrefabApplyReviewBtn";
pub(super) const RETRY: &str = "PrefabApplyRetryBtn";
pub(super) const RESCAN: &str = "PrefabRescanSourceBtn";
pub(super) const ALL: &str = "PrefabPopupApplyAllBtn";
pub(super) const COMPONENT: &str = "CompCtx_ApplyPrefab";
pub(crate) const VARIANT_ASSET: &str = "InspPrefabVariantAsset";
pub(super) const GHOST_MENU: &str = "PrefabRemovedCompMenu_";

pub(super) fn ghost_menu(key: &str) -> String {
    component_fold(key).and_then(|fold| {
        let suffix = fold.strip_prefix("Fold_")?;
        (!suffix.starts_with("Script_")).then(|| format!("CompMenu_{suffix}"))
    }).unwrap_or_else(|| format!("{GHOST_MENU}{key}"))
}

#[derive(Default)]
pub(crate) struct ApplyUi {
    pub(super) session: Option<Session>,
    pending: HashMap<AssetGuid, PendingRefresh>,
    pub(super) success: Option<(AssetGuid, String)>,
    pub(super) scroll: Cell<usize>,
    pub(super) scroll_max: Cell<usize>,
    pub(super) actions: RefCell<Vec<&'static str>>,
    // One shot, consumed only after a successful source replacement.
    fail_next_refresh: Option<String>,
}

impl ApplyUi {
    pub(crate) fn close(&mut self) { self.session = None; self.actions.borrow_mut().clear(); }
}

pub(crate) fn reset_scene(state: &mut EditorState) {
    state.prefab_ui.apply = ApplyUi::default();
}

pub(crate) fn history_published(state: &mut EditorState, label: &str) {
    if matches!(label, "Apply Prefab Variant Overrides" | "Revert Prefab Variant Overrides" | "Apply Prefab Mesh Section" | "Apply Nested Prefab Field" | "Apply Prefab Overrides") {
        state.prefab_ui.apply.success = None;
        state.refresh_assets();
    }
}

enum Target {
    Instance { owner: Entity, root: Entity },
    Variant { asset: PathBuf, member: Option<u64>, return_focus: String },
}

pub(super) struct Session {
    target: Target,
    scope: PrefabApplyScope,
    pub source: PrefabSourceRef,
    pub base: Option<PrefabSourceRef>,
    pub nested: Option<(u64, String, PrefabSourceRef)>,
    pub preview: Option<PrefabApplyPreview>,
    pub phase: Phase,
    blurred: bool,
}

pub(super) enum Phase { Ready, Writing, WriteFailed(String), Review(String), RefreshFailed(String) }

struct PendingRefresh { confirmed: PrefabApplyPreview, count: usize, reason: String }

impl Session {
    pub(super) fn is_variant_revert(&self) -> bool { matches!(self.target, Target::Variant { .. }) }

    pub(super) fn title(&self) -> &'static str {
        match (self.is_variant_revert(), &self.scope) {
            (false, PrefabApplyScope::Field(_)) => "Apply Field",
            (false, PrefabApplyScope::Component(_) | PrefabApplyScope::MeshSection(_)) => "Apply Component",
            (false, PrefabApplyScope::Instance) => "Apply All",
            (true, PrefabApplyScope::Field(_)) => "Revert Variant Field",
            (true, PrefabApplyScope::Component(_) | PrefabApplyScope::MeshSection(_)) => "Revert Variant Component",
            (true, PrefabApplyScope::Instance) => "Revert Variant Overrides",
        }
    }

    pub(super) fn target_name(&self, app: &App) -> String {
        if let Some(preview) = &self.preview { return preview.instance_name().into(); }
        match &self.target {
            Target::Instance { owner, .. } => super::hierarchy_label(app, *owner),
            Target::Variant { .. } => self.source.path.rsplit('/').next().unwrap_or(&self.source.path).into(),
        }
    }

    pub(super) fn visible(&self, state: &EditorState, app: &App) -> bool {
        match &self.target {
            Target::Instance { owner, root } => state.inspected_entities() == [*owner]
                && linked(app, *owner).is_some_and(|node| node.instance_root == *root),
            Target::Variant { asset, .. } => !state.inspector_locked && state.selected_asset.as_ref() == Some(asset)
                && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::Inspector),
        }
    }
}

fn guid(node: &PrefabInstanceNode) -> Option<AssetGuid> {
    node.source_state.resolved_source().and_then(|source| source.guid).or(node.source.guid)
}

fn pending_key(state: &EditorState, guid: AssetGuid) -> Option<AssetGuid> {
    if state.prefab_ui.apply.pending.contains_key(&guid) { return Some(guid); }
    state.prefab_ui.apply.pending.iter().filter_map(|(&key, pending)| {
        pending.confirmed.guarded_sources().any(|source| source.guid == Some(guid)).then_some(key)
    }).min()
}

pub(crate) fn source_pending_reason<'a>(state: &'a EditorState, source: &PrefabSourceRef) -> Option<&'a str> {
    pending_key(state, source.guid?).and_then(|key| state.prefab_ui.apply.pending.get(&key)).map(|pending| pending.reason.as_str())
}

pub(super) fn pending_reason<'a>(state: &'a EditorState, node: &PrefabInstanceNode) -> Option<&'a str> {
    pending_key(state, guid(node)?).and_then(|key| state.prefab_ui.apply.pending.get(&key)).map(|pending| pending.reason.as_str())
}

pub(crate) fn source_success<'a>(state: &'a EditorState, source: &PrefabSourceRef) -> Option<&'a str> {
    state.prefab_ui.apply.success.as_ref().filter(|(guid, _)| Some(*guid) == source.guid).map(|(_, message)| message.as_str())
}

pub(super) fn success<'a>(state: &'a EditorState, node: &PrefabInstanceNode) -> Option<&'a str> {
    source_success(state, &node.source_state.resolved_source().unwrap_or_else(|| node.source.clone()))
}

pub(crate) fn preserve_source(state: &EditorState, source: &PrefabSourceRef, resolved: &me_scene::PrefabSourceState, expected: Option<&PrefabSourceRef>) -> bool {
    let guid = resolved.resolved_source().and_then(|source| source.guid).or(source.guid);
    guid.and_then(|guid| pending_key(state, guid)).is_some_and(|key| expected.and_then(|source| source.guid) != Some(key))
}

#[cfg(test)]
pub(crate) fn pending_refresh(state: &EditorState) -> bool { !state.prefab_ui.apply.pending.is_empty() }

pub(crate) fn writing(state: &EditorState) -> bool {
    state.prefab_ui.apply.session.as_ref().is_some_and(|session| matches!(session.phase, Phase::Writing))
}

/// Headless verification can fail the refresh after the confirmed write has reached disk.
#[allow(dead_code)]
pub(crate) fn fail_next_refresh_after_write(state: &mut EditorState, reason: impl Into<String>) {
    state.prefab_ui.apply.fail_next_refresh = Some(reason.into());
}

fn disabled(state: &EditorState, node: &PrefabInstanceNode, has_changes: bool, check_source_file: bool) -> Option<&'static str> {
    if state.is_playing { return Some("Apply disabled in Play Mode"); }
    if pending_reason(state, node).is_some() { return Some("Prefab saved. Re-scan before applying."); }
    if writing(state) { return Some("Applying…"); }
    if !super::resolved(node) || guid(node).is_none() { return Some("Prefab source unresolved"); }
    if !has_changes { return Some("No writable overrides"); }
    if check_source_file && prefab_ops::source_path(state, node).and_then(|path| std::fs::metadata(path).ok()).is_some_and(|meta| meta.permissions().readonly()) {
        return Some("Prefab source is read-only");
    }
    None
}

fn has_changes(app: &App, entity: Entity, node: &PrefabInstanceNode, scope: &PrefabApplyScope) -> bool {
    match scope {
        PrefabApplyScope::Field(field) => node.overridden_fields.contains(field.as_str()) && (entity != node.instance_root || field.as_str() != "name") && !field.is_root_placement(entity == node.instance_root),
        PrefabApplyScope::Component(key) => super::fields::marked_component(app, node, key.as_str()).is_some(),
        PrefabApplyScope::MeshSection(section) => !node.overridden_fields.contains("mesh")
            && section.fields().iter().any(|&key| node.overridden_fields.contains(key)),
        PrefabApplyScope::Instance => super::members(app, node.instance_root).into_iter().any(|member| {
            super::overrides(app, member).into_iter().any(|key| key != "name" || member != node.instance_root)
        }),
    }
}

fn target_locked(app: &App, state: &EditorState, entity: Entity, root: Entity, scope: &PrefabApplyScope) -> bool {
    state.locked_entities.contains(&entity.to_bits()) || state.locked_entities.contains(&root.to_bits())
        || matches!(scope, PrefabApplyScope::Instance) && !prefab_ops::instance_editable(state, app, root)
}

pub(crate) fn scope_reason(app: &App, state: &EditorState, entity: Entity, scope: &PrefabApplyScope) -> Option<&'static str> {
    scope_reason_inner(app, state, entity, scope, true)
}

pub(super) fn popup_field_can_apply(app: &App, state: &EditorState, entity: Entity, field: PrefabFieldId) -> bool {
    scope_reason_inner(app, state, entity, &PrefabApplyScope::Field(field), false).is_none()
}

fn scope_reason_inner(app: &App, state: &EditorState, entity: Entity, scope: &PrefabApplyScope, check_source_file: bool) -> Option<&'static str> {
    let Some(node) = linked(app, entity) else { return Some("Prefab source unresolved") };
    if state.is_paused { return Some("Apply disabled while paused"); }
    if !state.is_playing && target_locked(app, state, entity, node.instance_root, scope) { return Some("Prefab target is locked"); }
    let reason = disabled(state, node, has_changes(app, entity, node, scope), check_source_file);
    if !super::resolved(node) || state.is_playing || pending_reason(state, node).is_some() || writing(state) { return reason; }
    let nested_member = |entity| linked(app, entity).is_some_and(|member| {
        super::registered_source(app, member).and_then(|source| source.nested.as_ref())
            .is_some_and(|nested| nested.position_of(member.source_entity_id).is_some())
    });
    match scope {
        PrefabApplyScope::Instance if super::members(app, node.instance_root).into_iter().any(|member| {
            linked(app, member).is_some_and(|node| node.overridden_fields.iter().any(|key| !me_scene::prefab_diff::is_override_metadata(key))) && nested_member(member)
        }) => Some("Apply a field or component on the nested member"),
        PrefabApplyScope::Field(field) if prefab_ops::nested_placement_locked(app, entity, field.as_str()) => Some("Nested placement is locked in the scene"),
        _ => reason,
    }
}

fn preview(state: &EditorState, app: &mut App, session: &mut Session) -> Result<(), PrefabApplyError> {
    session.preview = None;
    let next = match &session.target {
        Target::Instance { owner, .. } => preview_prefab_apply(&mut app.world, &state.project_root, *owner, session.scope.clone()),
        Target::Variant { member, .. } => preview_prefab_variant_revert(&mut app.world, &state.project_root, &session.source, *member, session.scope.clone()),
    }?;
    let track_scene = next.is_variant() || next.involves_nested_sources() || matches!(next.scope(), PrefabApplyScope::MeshSection(_));
    let next = if track_scene && let Some(path) = &state.active_scene_path { next.with_scene_file(path)? } else { next };
    session.source = next.source().clone();
    session.base = next.is_variant().then(|| next.base_source().clone());
    if let (Some(id), Target::Instance { owner, .. }) = (next.nested_position(), &session.target) {
        let name = super::scene_position(&app.world, *owner).map_or_else(|| format!("#{id}"), |position| position.name);
        session.nested = Some((id, name, next.base_source().clone()));
    }
    session.preview = Some(next);
    Ok(())
}

pub(super) fn open(state: &mut EditorState, app: &mut App, owner: Entity, scope: PrefabApplyScope) {
    let Some(node) = linked(app, owner) else { return };
    if let Some(reason) = scope_reason(app, state, owner, &scope) { state.status_message = reason.into(); return; }
    let source = node.source_state.resolved_source().unwrap_or_else(|| node.source.clone());
    let base = prefab_ops::variant_base(app, node);
    let session = Session { target: Target::Instance { owner, root: node.instance_root }, scope, source, base, nested: None, preview: None, phase: Phase::Ready, blurred: false };
    open_session(state, app, session);
}

/// Open the same confirmation card from the variant asset Inspector.
pub(crate) fn open_variant_revert(state: &mut EditorState, app: &mut App, source: PrefabSourceRef, member: Option<u64>, scope: PrefabApplyScope) {
    if state.is_playing || state.is_paused || state.inspector_locked || writing(state) { return; }
    let Some(asset) = state.selected_asset.clone() else { return; };
    if state.rel_path(&asset) != source.path { return; }
    if let Some(reason) = source_pending_reason(state, &source) {
        state.status_message = format!("Prefab saved. Re-scan before reverting. {reason}");
        return;
    }
    let base = prefab_ops::variant_base_ref(app, &source);
    let return_focus = state.prefab_ui.keyboard.clone().filter(|id| id.starts_with("PrefabVariantAsset")).unwrap_or_else(|| state.hovered.clone());
    let session = Session { target: Target::Variant { asset, member, return_focus }, scope, source, base, nested: None, preview: None, phase: Phase::Ready, blurred: false };
    open_session(state, app, session);
}

fn open_session(state: &mut EditorState, app: &mut App, mut session: Session) {
    if let Err(error) = preview(state, app, &mut session) { session.phase = Phase::Review(error.to_string()); }
    state.close_menus();
    state.prefab_ui.owner = match &session.target { Target::Instance { owner, .. } => Some(*owner), Target::Variant { .. } => None };
    state.prefab_ui.target = None;
    if !session.is_variant_revert() { state.focus_panel = FocusPanel::Inspector; }
    state.prefab_ui.apply.session = Some(session);
    state.prefab_ui.apply.success = None;
    state.prefab_ui.apply.scroll.set(0);
    state.open_menu = OpenMenu::PrefabOverrides;
    focus(state, CANCEL.into());
}

fn restore_focus(state: &mut EditorState, app: &App, session: &Session, keep_rows: bool) {
    if session.blurred || !session.visible(state, app) { return; }
    let (owner, root) = match &session.target {
        Target::Instance { owner, root } => (*owner, *root),
        Target::Variant { return_focus, .. } => {
            focus(state, "PrefabVariantAssetLocateBase".into());
            state.prefab_ui.focus_fallbacks = [return_focus.clone(), "PrefabVariantAssetRevertAll".into(), "PrefabVariantAssetLocateBase".into()].into();
            return;
        }
    };
    if keep_rows && matches!(session.scope, PrefabApplyScope::Instance)
        && let Some((entity, key)) = super::members(app, root).into_iter().find_map(|entity| super::overrides(app, entity).into_iter().next().map(|key| (entity, key))) {
        state.open_menu = OpenMenu::PrefabOverrides;
        focus(state, super::inspector_prefab_popup::item_id(app, entity, key));
        return;
    }
    let mut targets = match &session.scope {
        PrefabApplyScope::Field(field) => field_controls(field.as_str(), owner),
        PrefabApplyScope::MeshSection(section) => vec![super::mesh_menu(*section).into()],
        PrefabApplyScope::Component(key) => component_fold(key.as_str()).map(|id| {
            super::fields::component_menu_id(key.as_str(), id.trim_start_matches("Fold_"))
        }).into_iter().collect(),
        PrefabApplyScope::Instance => Vec::new(),
    };
    let component = match &session.scope {
        PrefabApplyScope::Field(field) => field.inspector_component(),
        PrefabApplyScope::Component(key) => Some(key.as_str()),
        PrefabApplyScope::Instance | PrefabApplyScope::MeshSection(_) => None,
    };
    if let Some(component) = component {
        if let Some(fold) = component_fold(component) {
            if let Some(suffix) = fold.strip_prefix("Fold_") { targets.push(format!("Menu_{suffix}")); }
            targets.push(fold);
        }
        targets.push(ghost_menu(component));
    }
    targets.push("PrefabOverridesBtn".into());
    focus(state, "PrefabOverridesBtn".into());
    state.prefab_ui.focus_fallbacks = targets;
}

pub(super) fn dismiss(state: &mut EditorState, app: &App) -> bool {
    if writing(state) { return true; }
    let Some(session) = state.prefab_ui.apply.session.take() else { return false };
    state.close_menus();
    restore_focus(state, app, &session, true);
    true
}

pub(crate) fn blur(state: &mut EditorState) {
    if let Some(session) = state.prefab_ui.apply.session.as_mut() {
        if matches!(session.phase, Phase::Writing) { session.blurred = true; }
        else { state.close_menus(); }
        state.prefab_ui.keyboard = None;
        state.prefab_ui.focus_fallbacks.clear();
    }
}

fn review(state: &EditorState, app: &mut App, session: &mut Session) {
    session.phase = Phase::Review(preview(state, app, session).err().map_or_else(String::new, |err| err.to_string()));
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::PrefabOverrides || state.prefab_ui.apply.session.is_none() { return false; }
    if writing(state) { return true; }
    if !matches!(name, CANCEL | CONFIRM | RETRY | REVIEW | RESCAN | "PrefabPopupCloseBtn" | "PrefabOverridesBtn") { return false; }
    if matches!(name, CANCEL | "PrefabPopupCloseBtn" | "PrefabOverridesBtn") { return dismiss(state, app); }
    let mut session = state.prefab_ui.apply.session.take().unwrap();
    match name {
        CONFIRM if matches!(session.phase, Phase::Ready) && !state.is_playing => session.phase = Phase::Writing,
        RETRY if matches!(session.phase, Phase::WriteFailed(_)) && !state.is_playing => session.phase = Phase::Writing,
        REVIEW if matches!(session.phase, Phase::Review(_)) && !state.is_playing => {
            session.phase = match preview(state, app, &mut session) {
                Ok(()) => Phase::Ready,
                Err(error) => Phase::Review(error.to_string()),
            };
            state.prefab_ui.apply.scroll.set(0);
            focus(state, CANCEL.into());
        }
        RESCAN if !state.is_playing && matches!(session.phase, Phase::Review(_) | Phase::RefreshFailed(_)) => {
            state.prefab_ui.apply.session = Some(session);
            rescan(state, app);
            return true;
        }
        _ => {}
    }
    state.prefab_ui.apply.session = Some(session);
    true
}

/// Drain the confirmed write after the Editor has presented the Applying state.
pub(crate) fn finish_write(state: &mut EditorState, app: &mut App) {
    if !writing(state) { return; }
    let mut session = state.prefab_ui.apply.session.take().unwrap();
    let locked = matches!(session.target, Target::Instance { owner, root } if target_locked(app, state, owner, root, &session.scope));
    if locked || state.is_playing || state.is_paused || !session.visible(state, app) || state.open_menu != OpenMenu::PrefabOverrides {
        state.close_menus();
        if locked || state.is_paused { state.status_message = "Apply cancelled. Prefab target is locked or paused.".into(); }
        return;
    }
    let Some(confirmed) = session.preview.as_ref() else { return };
    let injected = &mut state.prefab_ui.apply.fail_next_refresh;
    let result = commit_prefab_apply_with_refresh(&mut app.world, &state.project_root, confirmed, || match injected.take() {
        Some(reason) => Err(reason),
        None => Ok(()),
    });
    let focus_id = match result {
        Ok(result) if result.refresh_error.is_none() => {
            publish(state, app, confirmed, result.applied_overrides);
            state.close_menus();
            restore_focus(state, app, &session, true);
            return;
        }
        Ok(result) => {
            let reason = result.refresh_error.expect("failed refresh");
            state.prefab_ui.apply.pending.insert(session.source.guid.expect("confirmed source has a GUID"),
                PendingRefresh { confirmed: confirmed.clone(), count: result.applied_overrides, reason: reason.clone() });
            session.phase = Phase::RefreshFailed(reason);
            FEEDBACK
        }
        Err(PrefabApplyError::PendingRefresh) => {
            let reason = source_pending_reason(state, &session.source).unwrap_or("Re-scan the saved Prefab source").to_owned();
            session.phase = Phase::RefreshFailed(reason);
            FEEDBACK
        }
        Err(PrefabApplyError::File { path, source }) if !matches!(source.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData) => {
            session.phase = Phase::WriteFailed(format!("{path}: {source}"));
            FEEDBACK
        }
        Err(_) => { review(state, app, &mut session); CANCEL }
    };
    if session.blurred { state.close_menus(); return; }
    state.prefab_ui.apply.session = Some(session);
    state.prefab_ui.apply.scroll.set(0);
    focus(state, focus_id.into());
}

fn publish(state: &mut EditorState, app: &mut App, confirmed: &PrefabApplyPreview, count: usize) {
    let source = confirmed.source();
    let file = source.path.rsplit('/').next().unwrap_or(&source.path);
    let message = if confirmed.is_variant_revert() { format!("Reverted {count} overrides in {file} to Base") }
        else { format!("Applied {count} overrides to {file}") };
    if let Some(guid) = source.guid { state.prefab_ui.apply.success = Some((guid, message.clone())); }
    state.scene_dirty |= !confirmed.is_variant_revert() || confirmed.impact().updated_siblings != 0;
    state.sync_after_scene_edit(app);
    state.refresh_assets();
    state.log("INFO", message);
}

pub(crate) fn rescan_variant_source(state: &mut EditorState, app: &mut App, source: &PrefabSourceRef) {
    if state.is_playing || writing(state) { return; }
    rescan_for(state, app, source.guid);
}

pub(super) fn rescan(state: &mut EditorState, app: &mut App) {
    let key = state.prefab_ui.apply.session.as_ref().and_then(|session| session.source.guid)
        .or_else(|| state.inspected_entity().and_then(|entity| linked(app, entity)).and_then(guid));
    rescan_for(state, app, key);
}

fn rescan_for(state: &mut EditorState, app: &mut App, key: Option<AssetGuid>) {
    let pending = key.and_then(|key| pending_key(state, key)).and_then(|key| {
        state.prefab_ui.apply.pending.get(&key).map(|pending| (key, pending.confirmed.clone(), pending.count))
    });
    if let Some((key, confirmed, count)) = pending {
        match recover_prefab_source_edit(&mut app.world, &confirmed) {
            Ok(Some(_)) => {
                state.prefab_ui.apply.pending.remove(&key);
                let session = state.prefab_ui.apply.session.take();
                publish(state, app, &confirmed, count);
                if let Some(session) = session {
                    state.close_menus();
                    restore_focus(state, app, &session, true);
                } else if state.inspected_entity().and_then(|entity| linked(app, entity)).is_some() {
                    focus(state, "PrefabOverridesBtn".into());
                }
            }
            result => {
                let reason = match result {
                    Err(error) => error.to_string(),
                    Ok(None) => "The saved Prefab has no pending edit in this scene session".into(),
                    Ok(Some(_)) => unreachable!(),
                };
                if let Some(pending) = state.prefab_ui.apply.pending.get_mut(&key) { pending.reason.clone_from(&reason); }
                if let Some(session) = state.prefab_ui.apply.session.as_mut() { session.phase = Phase::RefreshFailed(reason.clone()); }
                state.log("WARN", format!("Prefab saved. Scene refresh failed. {reason}"));
            }
        }
        return;
    }
    prefab_ops::rescan_sources(state, app);
    if let Some(mut session) = state.prefab_ui.apply.session.take() {
        review(state, app, &mut session);
        state.prefab_ui.apply.session = Some(session);
        focus(state, CANCEL.into());
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], left: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.prefab_ui.apply.session.is_none() { return false; }
    if writing(state) { return true; }
    if crate::workspace::find_rect(tree, "PrefabOverridesPopup").is_some_and(|rect| rect.contains(point[0], point[1])) {
        if left { command(&crate::controls_ctx::hover_name(tree, point[0], point[1]), state, app); }
        return true;
    }
    let asset = state.prefab_ui.apply.session.as_ref().is_some_and(Session::is_variant_revert);
    dismiss(state, app);
    if !asset && state.open_menu == OpenMenu::PrefabOverrides {
        state.close_menus();
        focus(state, "PrefabOverridesBtn".into());
    }
    false
}

pub(crate) fn key(code: Option<KeyCode>, pressed: bool, repeat: bool, modifiers: [bool; 3], state: &mut EditorState, app: &mut App) -> bool {
    if state.prefab_ui.apply.session.is_none() { return false; }
    if !pressed || writing(state) { return true; }
    let [ctrl, shift, alt] = modifiers;
    match code {
        Some(KeyCode::Escape) if !repeat => { dismiss(state, app); }
        Some(KeyCode::KeyC) if ctrl && !alt && !repeat => {
            let session = state.prefab_ui.apply.session.as_ref().unwrap();
            state.clipboard_text = session.source.path.clone();
            crate::inspector_panel::script_console::copy_clipboard(&state.clipboard_text);
        }
        Some(KeyCode::Tab) if !ctrl && !alt => {
            let order = state.prefab_ui.apply.actions.borrow();
            let current = state.prefab_ui.keyboard.as_deref().and_then(|id| order.iter().position(|entry| *entry == id));
            let index = current.map_or_else(|| if shift { order.len().saturating_sub(1) } else { 0 },
                |index| if shift { index.checked_sub(1).unwrap_or(order.len() - 1) } else { (index + 1) % order.len() });
            let next = order.get(index).copied();
            drop(order);
            if let Some(next) = next { focus(state, next.into()); }
        }
        Some(KeyCode::Enter | KeyCode::Space) if !ctrl && !shift && !alt && !repeat => {
            if let Some(id) = state.prefab_ui.keyboard.clone().filter(|id| state.prefab_ui.apply.actions.borrow().contains(&id.as_str())) {
                command(&id, state, app);
            }
        }
        Some(KeyCode::PageUp | KeyCode::ArrowUp) if !ctrl && !alt => scroll(state, -1),
        Some(KeyCode::PageDown | KeyCode::ArrowDown) if !ctrl && !alt => scroll(state, 1),
        _ => {}
    }
    true
}

pub(super) fn scroll(state: &EditorState, direction: isize) {
    let apply = &state.prefab_ui.apply;
    apply.scroll.set(apply.scroll.get().saturating_add_signed(direction).min(apply.scroll_max.get()));
}
