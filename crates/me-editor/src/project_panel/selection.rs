//! Stable multi-selection for the Project grid/list. Selection is independent of
//! the single asset being inspected; commands must opt into a safe batch action.

use super::rows::Cursor;
use crate::state::{EditorState, FocusPanel};
use std::{cell::RefCell, collections::HashSet, path::PathBuf};
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(crate) struct Selection {
    committed: RefCell<SelectionState>,
    pub(super) marquee: RefCell<Option<super::marquee::Marquee>>,
    pub(crate) batch: super::batch::State,
}

#[derive(Default)]
struct SelectionState {
    items: HashSet<Cursor>,
    repeating: Option<KeyCode>,
    anchor: Option<Cursor>,
    focus: Option<Cursor>,
    generation: Option<u64>,
    explicit: bool,
}
fn sync(state: &EditorState) -> std::cell::RefMut<'_, SelectionState> {
    let generation = state.project_display_revision.generation(state);
    let mut selected = state.project_selection.committed.borrow_mut();
    if selected.generation != Some(generation) {
        state.project_selection.batch.cancel();
        *selected = SelectionState { generation: Some(generation), ..Default::default() };
    }
    selected
}

fn edit(state: &EditorState) -> std::cell::RefMut<'_, SelectionState> {
    state.project_selection.batch.cancel();
    sync(state)
}

pub(crate) fn count(state: &EditorState) -> usize {
    sync(state).items.len()
}

pub(crate) fn is_multi(state: &EditorState) -> bool {
    count(state) > 1
}

pub(crate) fn has_foreign_target(state: &EditorState) -> bool {
    let selected = sync(state);
    if selected.items.len() > 1 || (selected.focus.is_some() || selected.explicit) && selected.items.is_empty() {
        return true;
    }
    selected.items.iter().any(|cursor| !inspected(state, cursor))
}

fn inspected(state: &EditorState, cursor: &Cursor) -> bool {
    match cursor {
        Cursor::Asset(path) => state.selected_asset.as_ref() == Some(path) && state.project_sprite_slice == 0,
        Cursor::Slice { path, key } => state.selected_asset.as_ref() == Some(path)
            && state.project_sprite_slice == key.slice_id
            && state.project_sprite_sources.get(path).is_some_and(|source| source.guid == key.guid),
    }
}

pub(crate) fn highlighted(state: &EditorState, cursor: &Cursor) -> bool {
    let selected = sync(state);
    let committed = if selected.focus.is_some() || selected.explicit {
        selected.items.contains(cursor)
    } else {
        inspected(state, cursor)
    };
    super::marquee::highlighted(state, cursor, selected.generation, committed)
}

pub(crate) fn clear(state: &EditorState) {
    super::marquee::cancel(state);
    let mut selected = edit(state);
    selected.items.clear();
    selected.repeating = None;
    selected.anchor = None;
    selected.focus = None;
    selected.explicit = false;
}

pub(crate) fn single(state: &EditorState, cursor: Cursor) {
    let mut selected = edit(state);
    selected.repeating = None;
    selected.items.clear();
    selected.items.insert(cursor.clone());
    selected.anchor = Some(cursor.clone());
    selected.focus = Some(cursor);
}

// Only a committed singleton can replace the Inspector. In particular, the
// last Ctrl-click or marquee hit may have just removed the focused item.
pub(crate) fn preview_single(state: &mut EditorState, app: &mut me_app::App) {
    let mut selected = sync(state);
    selected.repeating = None;
    if selected.items.len() != 1 { return; }
    let Some(cursor) = selected.items.iter().next().cloned() else { return };
    drop(selected);
    single(state, cursor.clone());
    state.project_keyboard_cursor = Some(cursor.clone());
    if !inspected(state, &cursor) {
        super::hit::Context::select_cursor(state, app, cursor, false);
    }
}

// Key repeat moves the highlight and scroll only. Avoid loading every asset
// crossed in a long traversal. Foreign-target checks stay active until key-up.
pub(super) fn after_key(state: &mut EditorState, app: &mut me_app::App, key: KeyCode, repeat: bool) {
    if repeat {
        sync(state).repeating = Some(key);
    } else {
        preview_single(state, app);
    }
}

pub(super) fn keyboard_active(state: &EditorState) -> bool {
    state.focus_panel == FocusPanel::Project && state.focused_input == crate::state::FocusedInput::None
        && state.open_menu == crate::state::OpenMenu::None && state.submenu_id.is_none()
        && state.active_modal == crate::state::ActiveModal::None && !state.is_playing
        && state.code.debugger.paused.is_none() && !super::marquee::active(state)
}

pub(crate) fn release(state: &mut EditorState, app: &mut me_app::App, key: KeyCode) {
    if state.project_selection.committed.borrow().repeating != Some(key) { return; }
    if sync(state).repeating.take().is_some() && keyboard_active(state) { preview_single(state, app); }
}

fn set_range(items: &mut SelectionState, order: &[Cursor], target: &Cursor, union: bool) {
    let anchor = items
        .anchor
        .clone()
        .unwrap_or_else(|| items.focus.clone().unwrap_or_else(|| target.clone()));
    let Some(a) = order.iter().position(|item| item == &anchor) else {
        items.anchor = Some(target.clone());
        items.items.clear();
        items.items.insert(target.clone());
        items.focus = Some(target.clone());
        return;
    };
    let Some(b) = order.iter().position(|item| item == target) else {
        return;
    };
    if !union {
        items.items.clear();
    }
    let (start, end) = if a <= b { (a, b) } else { (b, a) };
    for item in &order[start..=end] {
        items.items.insert(item.clone());
    }
    items.anchor = Some(anchor);
    items.focus = Some(target.clone());
}

fn seed(state: &EditorState) {
    let selected = sync(state);
    if selected.focus.is_some() || selected.explicit { return; }
    drop(selected);
    if let Some(cursor) = super::rows::visible_inspection(state) {
        single(state, cursor);
    }
}

pub(super) fn commit_marquee(
    state: &mut EditorState,
    items: HashSet<Cursor>,
    last: Option<Cursor>,
    mode: super::marquee::Mode,
) {
    use super::marquee::Mode;
    if mode != Mode::Replace { seed(state); }
    let mut selected = edit(state);
    match mode {
        Mode::Replace => selected.items = items,
        Mode::Add => selected.items.extend(items),
        Mode::Toggle => {
            for item in items {
                if !selected.items.remove(&item) { selected.items.insert(item); }
            }
        }
    }
    let focus = last.filter(|cursor| selected.items.contains(cursor))
        .or_else(|| state.project_keyboard_cursor.clone().filter(|cursor| selected.items.contains(cursor)));
    selected.anchor = focus.clone();
    selected.focus = focus.clone();
    selected.explicit = true;
    drop(selected);
    state.project_keyboard_cursor = focus;
    state.texture_inspector.invalidate_changed_target(state);
}

pub(crate) fn modified_click(state: &mut EditorState, target: Cursor, ctrl: bool, shift: bool) {
    seed(state);
    if shift {
        let order = super::rows::displayed(state);
        let mut selected = edit(state);
        set_range(&mut selected, &order, &target, ctrl);
        drop(selected);
    } else if ctrl {
        let mut selected = edit(state);
        if !selected.items.remove(&target) {
            if selected.anchor.is_none() {
                selected.anchor = Some(target.clone());
            }
            selected.items.insert(target.clone());
        }
        selected.focus = Some(target.clone());
        drop(selected);
    }
    state.project_keyboard_cursor = Some(target);
    state.focus_panel = FocusPanel::Project;
    state.texture_inspector.invalidate_changed_target(state);
}

pub(crate) fn keyboard_extend(state: &mut EditorState, target: Cursor, extend: bool) {
    if extend {
        seed(state);
        let order = super::rows::displayed(state);
        let mut selected = edit(state);
        set_range(&mut selected, &order, &target, false);
        selected.focus = Some(target.clone());
        drop(selected);
    } else {
        single(state, target.clone());
    }
    state.project_keyboard_cursor = Some(target);
    state.focus_panel = FocusPanel::Project;
    state.texture_inspector.invalidate_changed_target(state);
}

pub(crate) fn select_all(state: &mut EditorState) -> bool {
    let order = super::rows::displayed(state);
    if order.is_empty() {
        return false;
    }
    let mut selected = edit(state);
    let anchor = order.first().cloned();
    let focus = order.last().cloned();
    selected.items = order.into_iter().collect();
    selected.anchor = anchor;
    selected.focus = focus.clone();
    drop(selected);
    if let Some(focus) = focus {
        state.project_keyboard_cursor = Some(focus);
    }
    state.focus_panel = FocusPanel::Project;
    state.texture_inspector.invalidate_changed_target(state);
    true
}

pub(crate) fn batch_paths(state: &EditorState) -> Result<Vec<PathBuf>, &'static str> {
    let selected = sync(state);
    if selected.items.len() < 2 || selected.items.iter().any(|item| matches!(item, Cursor::Slice { .. })) {
        return Err("Select two or more whole files without sprite slices");
    }
    let count = selected.items.len();
    drop(selected);
    let paths = ordered_paths(state);
    if paths.len() != count { return Err("Project selection changed. Select the files again."); }
    Ok(paths)
}

pub(crate) fn ordered_paths(state: &EditorState) -> Vec<PathBuf> {
    let order = super::rows::displayed(state);
    let selected = sync(state);
    let mut paths = Vec::new();
    let mut unique = HashSet::new();
    for cursor in order {
        if !selected.items.contains(&cursor) {
            continue;
        }
        let path = match cursor {
            Cursor::Asset(path) | Cursor::Slice { path, .. } => path,
        };
        if unique.insert(path.clone()) {
            paths.push(path);
        }
    }
    paths
}

pub(crate) fn copy_paths(state: &mut EditorState) -> bool {
    copy_paths_with(
        state,
        crate::inspector_panel::script_console::copy_clipboard,
    )
}

pub(crate) fn copy_paths_with(state: &mut EditorState, write: impl FnOnce(&str) -> bool) -> bool {
    let selected_count = count(state);
    let paths = ordered_paths(state);
    if selected_count == 0 || paths.is_empty() {
        state.status_message = "Select Project items to copy paths".into();
        return true;
    }
    let text = paths
        .iter()
        .map(|path| state.asset_rel(path))
        .collect::<Vec<_>>()
        .join("\n");
    if write(&text) {
        state.clipboard_text = text;
        state.status_message = format!(
            "Copied {} unique asset paths from {selected_count} selected items",
            paths.len()
        );
    } else {
        state.status_message = "System clipboard unavailable".into();
    }
    true
}

pub(crate) fn block_single_action(state: &mut EditorState, action: &str) -> bool {
    if !is_multi(state) && !has_foreign_target(state) {
        return false;
    }
    state.status_message =
        format!("{action} supports one Project item; choose a single item first");
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Cursor {
        Cursor::Asset(PathBuf::from(name))
    }

    #[test]
    fn range_membership_is_a_set_and_ctrl_shift_unions_without_duplicates() {
        let order = (0..8)
            .map(|i| asset(&format!("asset-{i}")))
            .collect::<Vec<_>>();
        let mut selection = SelectionState {
            items: HashSet::from([order[2].clone(), order[6].clone()]),
            anchor: Some(order[2].clone()),
            focus: Some(order[6].clone()),
            generation: Some(4),
            repeating: None,
            explicit: false,
        };

        set_range(&mut selection, &order, &order[5], true);
        assert_eq!(selection.items.len(), 5);
        for item in &order[2..=6] {
            assert!(selection.items.contains(item));
        }
        assert_eq!(selection.focus, Some(order[5].clone()));

        set_range(&mut selection, &order, &order[4], false);
        assert_eq!(selection.items.len(), 3);
        assert_eq!(
            selection.items,
            HashSet::from([order[2].clone(), order[3].clone(), order[4].clone()])
        );
    }

    #[test]
    fn missing_anchor_resets_to_the_visible_target_without_stale_members() {
        let mut selection = SelectionState {
            items: HashSet::from([asset("stale-a"), asset("stale-b")]),
            anchor: Some(asset("filtered-anchor")),
            focus: None,
            generation: Some(4),
            repeating: None,
            explicit: false,
        };
        let order = vec![asset("visible")];
        set_range(&mut selection, &order, &order[0], false);
        assert_eq!(selection.items, HashSet::from([asset("visible")]));
        assert_eq!(selection.anchor, Some(asset("visible")));
        assert_eq!(selection.focus, Some(asset("visible")));
    }
}
