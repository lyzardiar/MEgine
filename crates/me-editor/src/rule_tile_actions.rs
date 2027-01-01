//! RuleTile authoring, creation, and asset-local history.

#[path = "rule_tile_picker.rs"]
mod picker;
#[path = "rule_tile_create.rs"]
mod creation;
pub(crate) use creation::{cancel, press};
use creation::{CreateDialog, begin, create};
pub(crate) use picker::{cell, commit_text, output, picker_entries, right_click, symmetry_index, SYMMETRY_NAMES};
use crate::{control_actions::inspect_asset, state::{ColorTarget, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteKey, TileCollision};
use me_asset::{NeighborCondition as Cond, RuleTileAsset, TilingRule};
use me_base::AssetGuid;
use std::{collections::{HashMap, VecDeque}, path::{Path, PathBuf}};
use winit::keyboard::KeyCode;

pub(crate) const MAX_RULES: usize = RuleTileAsset::MAX_RULES;
const HISTORY_LIMIT: usize = 64;
pub(crate) const NAME: &str = "RuleTileCreateName";
pub(crate) const GROUP: &str = "CanvasEdit_RuleTileMatchGroup";
pub(crate) const COND_GROUP: &str = "RuleTileConditionGroup";

pub(crate) struct RuleTileDraft {
    pub author: RuleTileAsset,
    pub applied: RuleTileAsset,
    // Never reuse an ID within this editing session, including after undo and Revert.
    next_id: u32,
    undo: VecDeque<History<RuleTileAsset>>,
    redo: VecDeque<History<RuleTileAsset>>,
    pub shadows: Vec<me_asset::RuleTileShadow>,
    pub error: Option<String>,
    pub selected_cell: Option<(u32, usize)>,
}

#[derive(Default)]
pub(crate) struct RuleTileState {
    pub variant: crate::rule_tile_variant::State,
    drafts: HashMap<AssetGuid, RuleTileDraft>,
    selected: Option<(PathBuf, AssetGuid)>,
    pub load_error: Option<String>,
    pub create: Option<CreateDialog>,
    pub input: String,
    pub replace: bool,
    pub tint_start: Option<RuleTileAsset>,
    pub condition_target: Option<(u32, usize, String)>,
    pub picker_anchor: Option<String>,
    pub show_inspector: bool,
    pub(crate) play_brush: Option<(me_ecs::Entity, me_ecs::tilemap::TileRef, crate::tile_palette::TileTool)>,
    pub(crate) play_inspector: bool,
}

impl RuleTileState {
    pub(crate) fn author_dirty(&self) -> bool {
        self.drafts.values().any(RuleTileDraft::dirty)
    }
}

impl RuleTileDraft {
    pub(crate) fn dirty(&self) -> bool { self.author != self.applied }
}

pub(crate) struct History<T> { pub asset: T, pub persisted: bool }

pub(crate) fn push<T>(history: &mut VecDeque<History<T>>, asset: T, persisted: bool) {
    if history.len() == HISTORY_LIMIT { history.pop_front(); }
    history.push_back(History { asset, persisted });
}

pub(crate) fn is_asset(path: &Path) -> bool { RuleTileAsset::is_asset_path(path) }

pub(crate) fn is_selected(state: &EditorState) -> bool {
    !state.inspector_locked && (state.rule_tile.show_inspector || matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets))
        && state.selected_asset.as_deref().is_some_and(is_asset)
}

pub(crate) fn pointer_focus(state: &EditorState, tree: &me_ui::UiTree, [x, y]: [f32; 2]) -> bool {
    (is_selected(state) || crate::rule_tile_variant::is_selected(state))
        && crate::controls_ctx::region_at(tree, x, y, &["RuleTileInspector", crate::rule_tile_variant::ROOT]).is_some()
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    if !is_asset(path) { return; }
    let result: Result<_, String> = (|| {
        let meta = AssetMeta::read(path, "", ImporterKind::RuleTile).map_err(|e| e.to_string())?;
        if meta.importer != ImporterKind::RuleTile || meta.guid.is_zero() { return Err("Invalid RuleTile sidecar".into()); }
        let id = meta.guid;
        let applied = crate::tile_palette::resolve_rule(state, id, &state.rel_path(path))?;
        Ok((id, applied))
    })();
    let ui = &mut state.rule_tile;
    ui.selected = None;
    ui.load_error = None;
    match result {
        Ok((id, applied)) => {
            let initial = || RuleTileDraft { author: applied.clone(), applied: applied.clone(), next_id: applied.next_rule_id,
                undo: VecDeque::new(), redo: VecDeque::new(), shadows: applied.shadowed_rules(id), error: None, selected_cell: None };
            let draft = ui.drafts.entry(id).or_insert_with(initial);
            if !draft.dirty() && draft.applied != applied { *draft = initial(); }
            ui.selected = Some((path.to_owned(), id));
        }
        Err(error) => ui.load_error = Some(error),
    }
}

pub(crate) fn refresh(state: &mut EditorState) {
    if let Some(path) = state.selected_asset.clone().filter(|path| is_asset(path)) { inspect(state, &path); }
    crate::rule_tile_variant::refresh(state);
}

pub(crate) fn selected_id(state: &EditorState) -> Option<AssetGuid> {
    let (path, id) = state.rule_tile.selected.as_ref()?;
    (state.selected_asset.as_ref() == Some(path)).then_some(*id)
}

pub(crate) fn draft(state: &EditorState) -> Option<&RuleTileDraft> { state.rule_tile.drafts.get(&selected_id(state)?) }

fn draft_mut(state: &mut EditorState) -> Option<&mut RuleTileDraft> {
    let id = selected_id(state)?;
    state.rule_tile.drafts.get_mut(&id)
}

pub(crate) fn modify(state: &mut EditorState, edit: impl FnOnce(&mut RuleTileDraft)) {
    if state.is_playing { return; }
    let Some(id) = selected_id(state) else { return };
    let draft = state.rule_tile.drafts.get_mut(&id).unwrap();
    let before = draft.author.clone();
    edit(draft);
    if before != draft.author {
        push(&mut draft.undo, before, false);
        draft.shadows = draft.author.shadowed_rules(id);
        draft.redo.clear();
        draft.error = None;
    }
}

fn save(state: &mut EditorState, app: &mut App, asset: &RuleTileAsset) -> Result<RuleTileAsset, String> {
    let Some((path, guid)) = state.rule_tile.selected.as_ref() else { return Err("Select a RuleTile asset".into()) };
    let meta = AssetMeta::read(path, "", ImporterKind::RuleTile).map_err(|error| error.to_string())?;
    if meta.guid != *guid || meta.importer != ImporterKind::RuleTile { return Err("RuleTile identity changed. Refresh the asset database.".into()); }
    let previous = draft(state).ok_or("Select a RuleTile asset")?.applied.clone();
    if RuleTileAsset::load(path).map_err(|e| e.to_string())? != previous { return Err("RuleTile changed on disk. Refresh and Revert to reload it.".into()); }
    let saved = asset.update(&state.project_root, &state.rel_path(path), *guid).map_err(|error| error.to_string())?;
    crate::tile_brush_rule_preview::invalidate(state, &mut app.world, *guid, previous.match_group(), saved.asset.match_group());
    app.tick_edit_only();
    Ok(saved.asset)
}

fn apply(state: &mut EditorState, app: &mut App) {
    let Some(asset) = draft(state).filter(|d| d.dirty()).map(|d| d.author.clone()) else { return };
    match save(state, app, &asset) {
        Ok(asset) => {
            let draft = draft_mut(state).unwrap();
            draft.author = asset.clone();
            draft.applied = asset;
            for entry in &mut draft.undo { entry.persisted = true; }
            draft.error = None;
            state.refresh_assets();
        }
        Err(error) => draft_mut(state).unwrap().error = Some(error),
    }
}

fn history(state: &mut EditorState, app: &mut App, redo: bool) {
    let Some(id) = selected_id(state) else { return };
    let draft = &state.rule_tile.drafts[&id];
    let Some(entry) = (if redo { &draft.redo } else { &draft.undo }).back() else { return };
    let (mut next, persisted) = (entry.asset.clone(), entry.persisted);
    if persisted {
        next.next_rule_id = next.next_rule_id.max(draft.next_id);
        match save(state, app, &next) {
            Ok(saved) => next = saved,
            Err(error) => { draft_mut(state).unwrap().error = Some(error); return; }
        }
    }
    let draft = draft_mut(state).unwrap();
    let before = std::mem::replace(&mut draft.author, next.clone());
    if redo { draft.redo.pop_back(); push(&mut draft.undo, before, persisted); }
    else { draft.undo.pop_back(); push(&mut draft.redo, before, persisted); }
    draft.error = None;
    draft.shadows = draft.author.shadowed_rules(id);
    if persisted { draft.applied = next; state.refresh_assets(); }
}

fn revert(state: &mut EditorState) {
    let Some(path) = state.selected_asset.as_deref() else { return };
    let asset = RuleTileAsset::load(path);
    let Some(id) = selected_id(state) else { return };
    let Some(draft) = draft_mut(state) else { return };
    match asset {
        Ok(asset) => {
            draft.next_id = draft.next_id.max(asset.next_rule_id);
            draft.shadows = asset.shadowed_rules(id);
            if asset != draft.applied { draft.undo.clear(); draft.redo.clear(); }
            else { draft.undo.retain(|entry| entry.persisted); draft.redo.retain(|entry| entry.persisted); }
            draft.author = asset.clone();
            draft.applied = asset;
            draft.error = None;
        }
        Err(error) => draft.error = Some(error.to_string()),
    }
}

pub(crate) fn sprite(state: &EditorState, path: &Path, slice_id: u32) -> Option<(SpriteKey, String, String)> {
    if !path.starts_with(&state.assets_root) || !path.is_file() || !crate::canvas_ops::image_asset(path) { return None; }
    let meta = crate::canvas_preview::asset_meta(path)?;
    if meta.importer != ImporterKind::Sprite || meta.guid.is_zero() { return None; }
    let name = if slice_id == 0 { path.file_stem()?.to_string_lossy().into_owned() }
        else { meta.sprite.slices.iter().find(|slice| slice.id == slice_id)?.name.clone() };
    Some((SpriteKey { guid: meta.guid, slice_id }, state.rel_path(path), name))
}

pub(crate) fn edit_rules(state: &mut EditorState, path: PathBuf) {
    state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
    inspect_asset(state, path);
    state.inspector_locked = false;
    state.focus_panel = FocusPanel::Inspector;
    state.insp_scroll = 0.0;
}

fn add(draft: &mut RuleTileDraft, after: Option<usize>) {
    let asset = &mut draft.author;
    if asset.rules.len() == MAX_RULES || draft.next_id == u32::MAX { return; }
    asset.next_rule_id = asset.next_rule_id.max(draft.next_id);
    let Ok(id) = asset.allocate_rule_id() else { return };
    let rule = after.and_then(|i| asset.rules.get(i)).cloned()
        .unwrap_or_else(|| TilingRule { sprite_slice_id: asset.default_sprite_slice_id, ..TilingRule::new(id) });
    asset.rules.insert(after.map_or(asset.rules.len(), |i| i + 1), TilingRule { id, ..rule });
    draft.next_id = asset.next_rule_id;
}

pub(crate) fn collision(collision: TileCollision) -> &'static str { match collision { TileCollision::None => "None", TileCollision::SolidCell => "Solid Cell" } }

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(name, "AssetCreate_RuleTile" | "AssetCreateRuleTileBtn" | "SpriteSliceCreateRuleTileBtn" | "AssetCreate_RuleTileVariant") {
        if !crate::rule_tile_variant::read_only(state) { begin(state, name); }
        return true;
    }
    if state.rule_tile.create.is_some() && matches!(name, NAME | "RuleTileCreateConfirm" | "RuleTileCreateCancel") {
        if name == "RuleTileCreateCancel" || crate::rule_tile_variant::read_only(state) { cancel(state); }
        else if name == NAME { state.focused_input = FocusedInput::RuleTileCreateName; state.rule_tile.replace = false; }
        else { create(state); }
        return true;
    }
    if crate::rule_tile_variant::command(name, state, app) || picker::command(name, state) { return true; }
    if !is_selected(state) || !matches!(state.focus_panel, FocusPanel::Inspector | FocusPanel::Project | FocusPanel::Assets) { return false; }
    if name == "Fold_RuleTileDefaults" {
        if !state.canvas_fields_folded.remove("Fold_RuleTileDefaults") { state.canvas_fields_folded.insert("Fold_RuleTileDefaults"); }
        return true;
    }
    let indexed = name.rsplit_once('_').and_then(|(kind, i)| Some((kind, i.parse::<usize>().ok()?)));
    let edit = matches!(name, "RuleTileApplyBtn" | "RuleTileRevertBtn" | "RuleTileAddRuleBtn" | "OpenColor_RuleTileTint" | GROUP)
        || indexed.is_some_and(|(kind, _)| matches!(kind, "RuleEnable" | "RuleUp" | "RuleDown" | "RuleDup" | "RuleDel" | "RuleCenter" | "RuleApplySymmetryToggle" | "RulePromoteAbove"))
        || picker::cell(name).is_some();
    if !edit { return false; }
    state.focus_panel = FocusPanel::Inspector;
    if state.is_playing { return true; }
    match name {
        "RuleTileApplyBtn" => apply(state, app),
        "RuleTileRevertBtn" => revert(state),
        "RuleTileAddRuleBtn" => modify(state, |draft| add(draft, None)),
        "OpenColor_RuleTileTint" => {
            state.color_target = Some(ColorTarget::RuleTileTint);
            state.open_menu = OpenMenu::ColorPicker;
        }
        GROUP if state.focused_input != FocusedInput::RuleTileMatchGroup => focus_text(state, draft(state).map_or(String::new(), |d| d.author.match_group.clone()), FocusedInput::RuleTileMatchGroup),
        _ if let Some((i, slot)) = picker::cell(name) => modify(state, |draft| {
            if let Some(rule) = draft.author.rules.get_mut(i) {
                draft.selected_cell = Some((rule.id, slot));
                rule.neighbors[slot] = match rule.neighbors[slot] { Cond::DontCare => Cond::This, Cond::This => Cond::NotThis, Cond::NotThis => Cond::Empty, _ => Cond::DontCare };
            }
        }),
        _ if let Some((kind, i)) = indexed => modify(state, |draft| {
            let rules = &mut draft.author.rules;
            if i >= rules.len() { return; }
            match kind {
                "RuleEnable" => rules[i].enabled = !rules[i].enabled,
                "RuleUp" if i > 0 => rules.swap(i, i - 1),
                "RuleDown" if i + 1 < rules.len() => rules.swap(i, i + 1),
                "RuleDup" => add(draft, Some(i)),
                "RuleDel" => { rules.remove(i); }
                "RuleCenter" => rules[i].symmetry = picker::SYMMETRIES[(picker::symmetry_index(rules[i].symmetry) + 1) % 5],
                "RuleApplySymmetryToggle" if rules[i].symmetry != picker::SYMMETRIES[0] => rules[i].apply_symmetry_to_output ^= true,
                "RulePromoteAbove" if let Some(above) = draft.shadows.iter().find(|shadow| shadow.rule_index == i).map(|shadow| shadow.shadowing_rule_index) => {
                    let rule = draft.author.rules.remove(i);
                    draft.author.rules.insert(above, rule);
                }
                _ => {}
            }
        }),
        _ => {}
    }
    true
}

fn focus_text(state: &mut EditorState, value: String, focus: FocusedInput) {
    state.focused_input = focus;
    state.rule_tile.input = value;
    state.rule_tile.replace = false;
}

pub(crate) fn key(code: KeyCode, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.rule_tile.create.is_some() {
        if crate::rule_tile_variant::read_only(state) { cancel(state); return true; }
        if state.open_menu != OpenMenu::None {
            if code == KeyCode::Escape {
                if crate::rule_tile_variant::picker_open(state) {
                    state.close_menus();
                    state.focused_input = FocusedInput::RuleTileCreateName;
                } else { cancel(state); }
            }
            return true;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter => create(state),
            KeyCode::Escape => cancel(state),
            KeyCode::KeyA if ctrl => state.rule_tile.replace = true,
            KeyCode::Backspace if state.focused_input == FocusedInput::RuleTileCreateName => {
                let name = &mut state.rule_tile.create.as_mut().unwrap().name;
                if std::mem::take(&mut state.rule_tile.replace) { name.clear(); } else { name.pop(); }
            }
            _ => return state.focused_input != FocusedInput::RuleTileCreateName,
        }
        return true;
    }
    if state.focus_panel == FocusPanel::Inspector && is_selected(state) && ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
        if !state.is_playing && !state.tile_brush.captured() {
            finish_tint(state);
            commit_text(state);
            history(state, app, code == KeyCode::KeyY);
        }
        return true;
    }
    picker::text_key(code, ctrl, state)
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    let target = match state.focused_input {
        FocusedInput::RuleTileCreateName => state.rule_tile.create.as_mut().map(|dialog| &mut dialog.name),
        FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup => Some(&mut state.rule_tile.input),
        _ => return false,
    };
    if let Some(target) = target {
        if std::mem::take(&mut state.rule_tile.replace) { target.clear(); }
        target.extend(text.chars().filter(|ch| !ch.is_control()));
    }
    true
}

pub(crate) fn begin_tint(state: &mut EditorState) {
    if state.color_target == Some(ColorTarget::RuleTileTint) && !state.is_playing { state.rule_tile.tint_start = draft(state).map(|draft| draft.author.clone()); }
}

pub(crate) fn stage_tint(state: &mut EditorState, color: [f32; 4]) {
    if state.is_playing || !color.iter().all(|value| (0.0..=1.0).contains(value)) { return; }
    if state.rule_tile.tint_start.is_some() {
        if let Some(draft) = draft_mut(state) { draft.author.tint = color; }
    } else { modify(state, |draft| draft.author.tint = color); }
}

pub(crate) fn finish_tint(state: &mut EditorState) {
    if let Some(before) = state.rule_tile.tint_start.take() && let Some(draft) = draft_mut(state) && draft.author != before {
        push(&mut draft.undo, before, false);
        draft.redo.clear();
    }
}
