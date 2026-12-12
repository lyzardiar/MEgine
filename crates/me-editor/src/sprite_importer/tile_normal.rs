//! Static TileAsset normal-strength draft and asset-only history.

use crate::{inspector_lighting_2d::{fixed_input_named, note, property, slider}, sprite_authoring_ui as layout, state::{EditorState, FocusPanel, FocusedInput}, theme_ext::pk};
use crate::sprite_draft_feedback::{check_bytes, publish_draft, read_optional};
use me_asset::{AssetMeta, TileAsset};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

const FIELD: &str = "TileNormalScale";
const INPUT: &str = "TileNormalScaleInput";
const SLIDER: &str = "Slider_TileNormalScale";

pub(crate) struct Draft {
    path: PathBuf,
    source: Vec<u8>,
    sidecar: Option<Vec<u8>>,
    tile: TileAsset,
    applied: f32,
    undo: Vec<f32>,
    redo: Vec<f32>,
    drag: Option<f32>,
    error: Option<String>,
}

impl Draft {
    fn display(path: &Path) -> Option<Self> {
        let source = std::fs::read(path).ok()?;
        let tile = ron::from_str::<TileAsset>(std::str::from_utf8(&source).ok()?.trim_start_matches('\u{feff}')).ok()?;
        if tile.validate().is_err() { return None; }
        Some(Self { path: path.to_owned(), source, sidecar: None, applied: tile.normal_scale, tile, undo: Vec::new(), redo: Vec::new(), drag: None, error: None })
    }

    fn load(path: &Path) -> Option<Self> {
        let mut draft = Self::display(path)?;
        draft.sidecar = read_optional(&AssetMeta::sidecar_path(path)).ok()?;
        Some(draft)
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    pub(crate) fn error(&self) -> Option<String> { self.error.clone() }

    fn publish(&self) -> Result<(), String> {
        publish_draft(&self.path, &self.tile, true, || {
            if std::fs::read(&self.path).ok().as_deref() != Some(self.source.as_slice()) {
                return Err("Tile changed on disk. Revert to reload before applying.".into());
            }
            check_bytes(&AssetMeta::sidecar_path(&self.path), "Tile sidecar", &self.sidecar)
        })
    }

    fn checkpoint(&mut self, before: f32) {
        if self.tile.normal_scale.to_bits() != before.to_bits() {
            self.undo.push(before);
            self.redo.clear();
            self.error = None;
        }
    }

    pub(crate) fn dirty(&self) -> bool { self.tile.normal_scale.to_bits() != self.applied.to_bits() }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let fallback;
    let draft = if let Some(draft) = state.tile_normal_draft.as_ref().filter(|draft| draft.path == path) { Some(draft) }
        else { fallback = Draft::display(path); fallback.as_ref() };
    let root = tree.spawn("TileAssetInspector", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), fill_color: pk::SIDE, clip_children: true, ..Default::default()
    });
    let body = layout::content(tree, state, root, "TileAssetInspectorBody", w, state.insp_scroll, 8.0);
    let Some(draft) = draft else {
        note(tree, body, "TileNormalError", "Tile asset could not be read.", pk::ERR);
        return root;
    };
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    note(tree, body, "TileAssetTitle", &format!("{file}{}", if draft.dirty() { " *" } else { "" }), pk::HI);
    note(tree, body, "TileAssetSprite", &format!("Sprite · {} #{}", draft.tile.sprite_path, draft.tile.sprite_slice_id), pk::MUTED);
    let (scale, issue) = draft.tile.effective_normal_scale();
    let row = property(tree, body, "TileNormalScaleRow", "Normal Scale");
    slider(tree, row, SLIDER, scale / 2.0, pk::IC_CANVAS, !state.is_playing);
    fixed_input_named(tree, state, row, FIELD, INPUT, draft.tile.normal_scale);
    if let Some(issue) = issue { note(tree, body, "TileNormalScaleHint", &format!("{issue}. Effective scale: {scale:.2}. Enter 0.00 to 2.00 to repair."), pk::WARN); }
    let width = layout::inner_width(tree, body);
    layout::buttons_enabled(tree, state, body, "TileNormalActions", width, [
        ("TileNormalUndo", "Undo", !state.is_playing && !draft.undo.is_empty()),
        ("TileNormalRedo", "Redo", !state.is_playing && !draft.redo.is_empty()),
        ("TileNormalRevert", "Revert", !state.is_playing),
        ("TileNormalApply", "Apply", !state.is_playing && draft.dirty()),
    ]);
    if let Some(error) = &draft.error { note(tree, body, "TileNormalError", error, pk::ERR); }
    root
}

fn selected(state: &EditorState) -> Option<PathBuf> {
    if state.is_playing || state.inspector_locked || !matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::SpriteAssetInspector) { return None; }
    state.selected_asset.as_ref().filter(|path| TileAsset::is_asset_path(path)).cloned()
}

fn draft(state: &mut EditorState) -> Option<&mut Draft> {
    let path = selected(state)?;
    // Other entry points must not implicitly replace a pending edit.
    if state.tile_normal_draft.as_ref().is_some_and(|draft| draft.path != path && draft.dirty()) {
        state.log("WARN", "Apply or revert the previous Tile edit first.");
        return None;
    }
    if state.tile_normal_draft.as_ref().is_none_or(|draft| draft.path != path) { state.tile_normal_draft = Draft::load(&path); }
    state.tile_normal_draft.as_mut()
}

pub(crate) fn apply(state: &mut EditorState) -> bool {
    if state.is_playing || state.inspector_locked { return false; }
    let Some(draft) = state.tile_normal_draft.as_mut() else { return false };
    if !draft.dirty() { return true; }
    if let Err(reason) = draft.publish() {
        draft.error = Some(reason);
        return false;
    }
    state.tile_normal_draft = Draft::load(&draft.path);
    state.refresh_assets();
    true
}

pub(crate) fn command(state: &mut EditorState, id: &str) -> bool {
    if !matches!(id, INPUT | "TileNormalUndo" | "TileNormalRedo" | "TileNormalRevert" | "TileNormalApply") { return false; }
    let Some(draft) = draft(state) else { return true };
    match id {
        INPUT => {
            let value = draft.tile.normal_scale.to_string();
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(FIELD.into());
            state.numeric_draft = value;
            state.canvas_replace_draft = true;
        }
        "TileNormalUndo" | "TileNormalRedo" => { history(state, id.ends_with("Redo")); }
        "TileNormalRevert" => state.tile_normal_draft = Draft::load(&draft.path),
        "TileNormalApply" => { apply(state); }
        _ => {}
    }
    true
}

pub(crate) fn commit(state: &mut EditorState, field: &str) -> bool {
    if field != FIELD { return false; }
    if let Some(value) = state.numeric_draft.trim().parse::<f32>().ok().filter(|n| n.is_finite())
        && let Some(draft) = draft(state)
    {
        let before = std::mem::replace(&mut draft.tile.normal_scale, value.clamp(0.0, 2.0));
        draft.checkpoint(before);
    }
    true
}

pub(crate) fn history(state: &mut EditorState, redo: bool) -> bool {
    if selected(state).is_none() { return false; }
    if let Some(draft) = draft(state) {
        let (source, target) = if redo { (&mut draft.redo, &mut draft.undo) } else { (&mut draft.undo, &mut draft.redo) };
        if let Some(value) = source.pop() { target.push(std::mem::replace(&mut draft.tile.normal_scale, value)); draft.error = None; }
    }
    true
}

pub(crate) fn drag(state: &mut EditorState, id: &str, t: f32) -> bool {
    if id != SLIDER { return false; }
    if let Some(draft) = draft(state) {
        draft.drag.get_or_insert(draft.tile.normal_scale);
        draft.tile.normal_scale = 2.0 * t.clamp(0.0, 1.0);
    }
    true
}

pub(crate) fn finish(state: &mut EditorState, commit: bool) -> bool {
    let Some(draft) = state.tile_normal_draft.as_mut() else { return false };
    let Some(before) = draft.drag.take() else { return false };
    if commit { draft.checkpoint(before); } else { draft.tile.normal_scale = before; }
    true
}
