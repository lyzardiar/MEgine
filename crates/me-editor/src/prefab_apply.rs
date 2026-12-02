//! Shared Inspector confirmation and recovery for Prefab source writeback.

use super::{fields::{component_fold, field_controls}, focus, linked, prefab_ops};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::{PrefabInstanceNode, PrefabSourceRef};
use me_scene::transaction::{PrefabApplyError, PrefabApplyPreview, PrefabApplyScope, commit_prefab_apply, commit_prefab_apply_with_refresh, preview_prefab_apply};
use me_ui::UiTree;
use std::{cell::{Cell, RefCell}, collections::HashMap};
use winit::keyboard::KeyCode;

pub(super) const CONFIRM: &str = "PrefabApplyConfirmBtn";
pub(super) const CANCEL: &str = "PrefabApplyCancelBtn";
pub(super) const FEEDBACK: &str = "PrefabApplyFeedback";
pub(super) const REVIEW: &str = "PrefabApplyReviewBtn";
pub(super) const RETRY: &str = "PrefabApplyRetryBtn";
pub(super) const RESCAN: &str = "PrefabRescanSourceBtn";
pub(super) const ALL: &str = "PrefabPopupApplyAllBtn";
pub(super) const COMPONENT: &str = "CompCtx_ApplyPrefab";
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

pub(super) struct Session {
    pub owner: Entity,
    root: Entity,
    scope: PrefabApplyScope,
    pub source: PrefabSourceRef,
    pub preview: Option<PrefabApplyPreview>,
    pub phase: Phase,
    blurred: bool,
}

pub(super) enum Phase { Ready, Writing, WriteFailed(String), Review(String), RefreshFailed(String) }

struct PendingRefresh { confirmed: PrefabApplyPreview, count: usize, reason: String }

impl Session {
    pub(super) fn title(&self) -> &'static str {
        match self.scope {
            PrefabApplyScope::Field(_) => "Apply Field",
            PrefabApplyScope::Component(_) => "Apply Component",
            PrefabApplyScope::Instance => "Apply All",
        }
    }
}

fn guid(node: &PrefabInstanceNode) -> Option<AssetGuid> {
    node.source_state.resolved_source().and_then(|source| source.guid).or(node.source.guid)
}

pub(super) fn pending_reason<'a>(state: &'a EditorState, node: &PrefabInstanceNode) -> Option<&'a str> {
    state.prefab_ui.apply.pending.get(&guid(node)?).map(|pending| pending.reason.as_str())
}

pub(super) fn success<'a>(state: &'a EditorState, node: &PrefabInstanceNode) -> Option<&'a str> {
    state.prefab_ui.apply.success.as_ref().filter(|(source, _)| Some(*source) == guid(node)).map(|(_, message)| message.as_str())
}

pub(crate) fn preserve_source(state: &EditorState, source: &PrefabSourceRef, resolved: &me_scene::PrefabSourceState, expected: Option<&PrefabSourceRef>) -> bool {
    let guid = resolved.resolved_source().and_then(|source| source.guid).or(source.guid);
    guid.is_some_and(|guid| state.prefab_ui.apply.pending.contains_key(&guid) && expected.and_then(|source| source.guid) != Some(guid))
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

pub(super) fn disabled(state: &EditorState, node: &PrefabInstanceNode, has_changes: bool) -> Option<&'static str> {
    if state.is_playing { return Some("Apply disabled in Play Mode"); }
    if pending_reason(state, node).is_some() { return Some("Prefab saved. Re-scan before applying."); }
    if writing(state) { return Some("Applying…"); }
    if !super::resolved(node) || guid(node).is_none() { return Some("Prefab source unresolved"); }
    if !has_changes { return Some("No writable overrides"); }
    if prefab_ops::source_path(state, node).and_then(|path| std::fs::metadata(path).ok()).is_some_and(|meta| meta.permissions().readonly()) {
        return Some("Prefab source is read-only");
    }
    None
}

fn has_changes(app: &App, entity: Entity, node: &PrefabInstanceNode, scope: &PrefabApplyScope) -> bool {
    match scope {
        PrefabApplyScope::Field(field) => node.overridden_fields.contains(field.as_str()) && (entity != node.instance_root || field.as_str() != "name") && !field.is_root_placement(entity == node.instance_root),
        PrefabApplyScope::Component(key) => super::fields::marked_component(app, node, key.as_str()).is_some(),
        PrefabApplyScope::Instance => super::members(app, node.instance_root).into_iter().any(|member| {
            super::overrides(app, member).into_iter().any(|key| key != "name" || member != node.instance_root)
        }),
    }
}

pub(super) fn scope_reason(app: &App, state: &EditorState, entity: Entity, scope: &PrefabApplyScope) -> Option<&'static str> {
    let Some(node) = linked(app, entity) else { return Some("Prefab source unresolved") };
    disabled(state, node, has_changes(app, entity, node, scope))
}

fn preview(state: &EditorState, app: &mut App, session: &mut Session) -> Result<(), PrefabApplyError> {
    session.preview = None;
    let next = preview_prefab_apply(&mut app.world, &state.project_root, session.owner, session.scope.clone())?;
    session.source = next.source().clone();
    session.preview = Some(next);
    Ok(())
}

pub(super) fn open(state: &mut EditorState, app: &mut App, owner: Entity, scope: PrefabApplyScope) {
    let Some(node) = linked(app, owner) else { return };
    if let Some(reason) = scope_reason(app, state, owner, &scope) { state.status_message = reason.into(); return; }
    let source = node.source_state.resolved_source().unwrap_or_else(|| node.source.clone());
    let mut session = Session { owner, root: node.instance_root, scope, source, preview: None, phase: Phase::Ready, blurred: false };
    if let Err(error) = preview(state, app, &mut session) { session.phase = Phase::Review(error.to_string()); }
    state.close_menus();
    state.prefab_ui.owner = Some(owner);
    state.prefab_ui.target = None;
    state.prefab_ui.apply.session = Some(session);
    state.prefab_ui.apply.success = None;
    state.prefab_ui.apply.scroll.set(0);
    state.open_menu = OpenMenu::PrefabOverrides;
    state.focus_panel = FocusPanel::Inspector;
    focus(state, CANCEL.into());
}

fn restore_focus(state: &mut EditorState, app: &App, session: &Session, keep_rows: bool) {
    if session.blurred || state.inspected_entity() != Some(session.owner)
        || !linked(app, session.owner).is_some_and(|node| node.instance_root == session.root) { return; }
    if keep_rows && matches!(session.scope, PrefabApplyScope::Instance)
        && let Some((entity, key)) = super::members(app, session.root).into_iter().find_map(|entity| super::overrides(app, entity).into_iter().next().map(|key| (entity, key))) {
        state.open_menu = OpenMenu::PrefabOverrides;
        focus(state, super::inspector_prefab_popup::item_id(app, entity, key));
        return;
    }
    let mut targets = match &session.scope {
        PrefabApplyScope::Field(field) => field_controls(field.as_str()),
        PrefabApplyScope::Component(key) => component_fold(key.as_str()).map(|id| {
            if let Some(slot) = id.strip_prefix("Fold_Script_") { format!("ScriptMenu_{slot}") }
            else { format!("CompMenu_{}", id.trim_start_matches("Fold_")) }
        }).into_iter().collect(),
        PrefabApplyScope::Instance => Vec::new(),
    };
    let component = match &session.scope {
        PrefabApplyScope::Field(field) => field.component_key(),
        PrefabApplyScope::Component(key) => Some(key.as_str()),
        PrefabApplyScope::Instance => None,
    };
    if let Some(component) = component {
        targets.extend(component_fold(component));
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
    if state.is_playing || state.inspected_entity() != Some(session.owner) || state.open_menu != OpenMenu::PrefabOverrides {
        state.close_menus();
        return;
    }
    let Some(confirmed) = session.preview.as_ref() else { return };
    let injected = &mut state.prefab_ui.apply.fail_next_refresh;
    let result = if injected.is_some() {
        commit_prefab_apply_with_refresh(&mut app.world, &state.project_root, confirmed, || Err(injected.take().unwrap()))
            .map(|result| (result.applied_overrides, result.refresh_error))
    } else {
        commit_prefab_apply(&mut app.world, &state.project_root, confirmed).map(|count| (count, None))
    };
    let focus_id = match result {
        Ok((count, None)) => { publish(state, app, &session.source, count); state.close_menus(); restore_focus(state, app, &session, true); return; }
        Ok((count, Some(reason))) => {
            state.prefab_ui.apply.pending.insert(session.source.guid.expect("confirmed source has a GUID"),
                PendingRefresh { confirmed: confirmed.clone(), count, reason: reason.clone() });
            session.phase = Phase::RefreshFailed(reason);
            FEEDBACK
        }
        Err(PrefabApplyError::File { source, .. }) if !matches!(source.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData) => {
            session.phase = Phase::WriteFailed(source.to_string());
            FEEDBACK
        }
        Err(_) => { review(state, app, &mut session); CANCEL }
    };
    if session.blurred { state.close_menus(); return; }
    state.prefab_ui.apply.session = Some(session);
    state.prefab_ui.apply.scroll.set(0);
    focus(state, focus_id.into());
}

fn publish(state: &mut EditorState, app: &mut App, source: &PrefabSourceRef, count: usize) {
    let file = source.path.rsplit('/').next().unwrap_or(&source.path);
    let message = format!("Applied {count} overrides to {file}");
    if let Some(guid) = source.guid { state.prefab_ui.apply.success = Some((guid, message.clone())); }
    state.scene_dirty = true;
    state.sync_after_scene_edit(app);
    state.refresh_assets();
    state.log("INFO", message);
}

pub(super) fn rescan(state: &mut EditorState, app: &mut App) {
    let key = state.inspected_entity().and_then(|entity| linked(app, entity)).and_then(guid);
    let pending = key.and_then(|key| state.prefab_ui.apply.pending.get(&key).map(|pending| (key, pending.confirmed.clone(), pending.count)));
    if let Some((key, confirmed, count)) = pending {
        match state.try_reload_prefab_sources(app, Some(&confirmed)) {
            Ok(()) => {
                state.prefab_ui.apply.pending.remove(&key);
                let session = state.prefab_ui.apply.session.take();
                publish(state, app, confirmed.source(), count);
                if let Some(session) = session {
                    state.close_menus();
                    restore_focus(state, app, &session, true);
                } else { focus(state, "PrefabOverridesBtn".into()); }
            }
            Err(reason) => {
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
    dismiss(state, app);
    if state.open_menu == OpenMenu::PrefabOverrides {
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
