//! Tile Inspector text, scrub, reorder, and Project Sprite drop handling.

use super::{PLAY_NOTICE, creation, draft, draft_mut, indexed, modify, picker, preview};
use crate::state::{ColorTarget, EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_asset::{SpriteKey, TileAnimation, TileAnimationFrame, TileAsset, TilePhaseMode};
use me_ui::{UiRect, UiTree};
use std::path::Path;
use winit::keyboard::KeyCode;

pub(crate) enum Drag {
    Scrub { field: String, start: f32, value: f64, slider: Option<(UiRect, f32)>, before: TileAsset },
    Reorder { from: usize, slot: Option<usize> },
}

pub(crate) fn value(state: &EditorState, id: &str) -> Option<f64> {
    let d = draft(state)?;
    if id == "TileNormalScaleInput" { return Some(d.asset.normal_scale.into()); }
    let a = d.asset.animation.as_ref()?;
    let phase = a.phase_mode;
    match id {
        "TileAnimTpsInput" => Some(a.ticks_per_second.into()),
        "TileAnimSpeedInput" => Some(a.speed.into()),
        "TileAnimStepXInput" if let TilePhaseMode::SpatialLinear { step_ticks_x, .. } = phase => Some(step_ticks_x.into()),
        "TileAnimStepYInput" if let TilePhaseMode::SpatialLinear { step_ticks_y, .. } = phase => Some(step_ticks_y.into()),
        "TileAnimSeedInput" if let TilePhaseMode::CellHash { seed } = phase => Some(seed.into()),
        "TileFrameBatchDurationInput" => Some(state.tile_asset_draft.batch.unwrap_or(15).into()),
        "TilePreviewProbeX" => Some(d.preview.probe[0].into()),
        "TilePreviewProbeY" => Some(d.preview.probe[1].into()),
        _ => {
            let (kind, i) = indexed(id)?;
            if kind != "TileFrameTicks" { return None; }
            Some(a.frames.get(i)?.duration_ticks.into())
        }
    }
}

pub(crate) fn display(state: &EditorState, id: &str) -> String {
    if state.focused_input == FocusedInput::InspectorCanvas && state.tile_asset_draft.input.as_deref() == Some(id) {
        return state.numeric_draft.clone();
    }
    let n = value(state, id).unwrap_or_default();
    if matches!(id, "TileAnimSpeedInput" | "TileNormalScaleInput") { format!("{n:.2}") } else { format!("{n:.0}") }
}

pub(super) fn field_command(name: &str, state: &mut EditorState) -> bool {
    if name == "TileAnimReseedBtn" {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u32;
        modify(state, |asset| {
            if let Some(a) = &mut asset.animation && let TilePhaseMode::CellHash { seed: current } = &mut a.phase_mode {
                *current = if *current == seed { seed.wrapping_add(1) } else { seed };
            }
        });
        return true;
    }
    if value(state, name).is_none() { return false; }
    state.numeric_draft = display(state, name);
    state.canvas_replace_draft = true;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.tile_asset_draft.input = Some(name.into());
    true
}

fn clamp(state: &EditorState, id: &str, raw: f64) -> f64 {
    match id {
        "TileNormalScaleInput" => raw.clamp(0.0, 2.0),
        "TileAnimTpsInput" => raw.clamp(1.0, f64::from(TileAnimation::MAX_TICKS_PER_SECOND)),
        "TileAnimSpeedInput" => raw.clamp(0.0, f64::from(TileAnimation::MAX_SPEED)),
        "TileAnimStepXInput" | "TileAnimStepYInput" => raw.clamp(-f64::from(TileAnimation::MAX_PHASE_STEP), f64::from(TileAnimation::MAX_PHASE_STEP)),
        "TileAnimSeedInput" => raw.clamp(0.0, f64::from(u32::MAX)),
        "TilePreviewProbeX" | "TilePreviewProbeY" => raw.clamp(-1048576.0, 1048575.0),
        _ => raw.clamp(1.0, draft(state).and_then(|d| d.asset.animation.as_ref()).map_or(1.0, |a| f64::from(a.ticks_per_second * 3600))),
    }
}

fn write(asset: &mut TileAsset, id: &str, n: f64) {
    if id == "TileNormalScaleInput" { asset.normal_scale = n as f32; return; }
    let Some(a) = &mut asset.animation else { return };
    match id {
        "TileAnimTpsInput" => {
            a.ticks_per_second = n as u32;
            for frame in &mut a.frames { frame.duration_ticks = frame.duration_ticks.min(a.ticks_per_second * 3600); }
        }
        "TileAnimSpeedInput" => a.speed = n as f32,
        "TileAnimStepXInput" if let TilePhaseMode::SpatialLinear { step_ticks_x, .. } = &mut a.phase_mode => *step_ticks_x = n as i32,
        "TileAnimStepYInput" if let TilePhaseMode::SpatialLinear { step_ticks_y, .. } = &mut a.phase_mode => *step_ticks_y = n as i32,
        "TileAnimSeedInput" if let TilePhaseMode::CellHash { seed } = &mut a.phase_mode => *seed = n as u32,
        _ => if let Some(("TileFrameTicks", i)) = indexed(id) && let Some(frame) = a.frames.get_mut(i) { frame.duration_ticks = n as u32; },
    }
}

pub(crate) fn commit_text(state: &mut EditorState) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas { return false; }
    let Some(id) = state.tile_asset_draft.input.take() else { return false };
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    state.canvas_replace_draft = false;
    if state.is_playing || value(state, &id).is_none() { return true; }
    let raw = state.numeric_draft.trim();
    let parsed = match id.as_str() {
        "TileAnimSeedInput" => raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))
            .map_or_else(|| raw.parse::<u32>(), |s| u32::from_str_radix(s, 16)).ok().map(f64::from),
        "TileAnimSpeedInput" | "TileNormalScaleInput" => raw.parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => raw.parse::<i64>().ok().map(|n| n as f64),
    };
    let Some(raw) = parsed else { state.status_message = "Enter a valid value".into(); return true };
    if raw < 1.0 && (id == "TileFrameBatchDurationInput" || id.starts_with("TileFrameTicks_")) {
        state.status_message = "Frame duration must be at least 1 tick".into();
        return true;
    }
    let n = clamp(state, &id, raw);
    if n != raw { state.status_message = format!("Value clamped to {n}"); }
    match id.as_str() {
        "TileFrameBatchDurationInput" => state.tile_asset_draft.batch = Some(n as u32),
        "TilePreviewProbeX" | "TilePreviewProbeY" => if let Some(d) = draft_mut(state) {
            d.preview.probe[usize::from(id.ends_with('Y'))] = n as i32;
            d.preview.focused = true;
        },
        _ => modify(state, |asset| write(asset, &id, n)),
    }
    true
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if code == KeyCode::Escape && creation::active(state) && !state.ime_preedit.is_empty() {
        state.ime_preedit.clear();
        return true;
    }
    if code == KeyCode::Escape && creation::escape(state) { return true; }
    if code == KeyCode::Escape && cancel(state) { return true; }
    if !super::is_selected(state) || state.focus_panel != FocusPanel::Inspector || state.tile_brush.captured() { return false; }
    if ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
        if !state.is_playing && !cancel(state) {
            commit_text(state);
            super::history(state, app, code == KeyCode::KeyY || shift);
        }
        return true;
    }
    if state.tile_asset_draft.input.is_some() && state.focused_input == FocusedInput::InspectorCanvas {
        if code == KeyCode::Enter { return commit_text(state); }
        if code == KeyCode::Escape {
            state.tile_asset_draft.input = None;
            state.focused_input = FocusedInput::None;
            state.ime_preedit.clear();
            return true;
        }
    }
    code == KeyCode::Space && !ctrl && !shift && state.focused_input == FocusedInput::None && state.open_menu == OpenMenu::None && preview::space(state)
}

pub(crate) fn pointer_focus(state: &mut EditorState, tree: &UiTree, cursor: [f32; 2]) -> bool {
    if !super::is_selected(state) || crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["TileAssetInspector"]).is_none() { return false; }
    state.focus_panel = FocusPanel::Inspector;
    let in_preview = crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["TileAnimPreviewBox"]).is_some();
    if let Some(d) = draft_mut(state) { d.preview.focused = in_preview; }
    true
}

fn slider_field(name: &str) -> Option<(&'static str, f32)> {
    match name {
        "Slider_TileAnimSpeed" => Some(("TileAnimSpeedInput", TileAnimation::MAX_SPEED)),
        "Slider_TileNormalScale" => Some(("TileNormalScaleInput", 2.0)),
        _ => None,
    }
}

pub(crate) fn press(state: &mut EditorState, name: &str, rect: UiRect, x: f32) -> bool {
    if !super::is_selected(state) { return false; }
    let field = name.strip_prefix("TileScrub_").or_else(|| slider_field(name).map(|(field, _)| field));
    if let Some(field) = field {
        if state.is_playing { return true; }
        if let Some(value) = value(state, field) && let Some(d) = draft(state) {
            let slider = slider_field(name).map(|(_, max)| (rect, max));
            let value = if field == "TileNormalScaleInput" { f64::from(d.asset.effective_normal_scale().0) } else { value };
            state.tile_asset_draft.drag = Some(Drag::Scrub { field: field.into(), start: x, value, slider, before: d.asset.clone() });
            if slider.is_some() { motion(state, None, [x, 0.0]); }
        }
        return true;
    }
    if let Some(("TileFrameGrip", from)) = indexed(name) {
        if !state.is_playing { state.tile_asset_draft.drag = Some(Drag::Reorder { from, slot: None }); }
        return true;
    }
    false
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, cursor: [f32; 2]) -> bool {
    match state.tile_asset_draft.drag.as_ref() {
        Some(Drag::Scrub { field, start, value, slider, .. }) => {
            let id = field.clone();
            let dx = cursor[0] - start;
            let n = if let Some((rect, max)) = slider { f64::from((cursor[0] - rect.x) / rect.width.max(1.0) * max) }
                else { value + if dx.abs() < 2.0 { 0.0 } else if id == "TileAnimSpeedInput" { f64::from(dx) * 0.05 }
                    else if id == "TileNormalScaleInput" { f64::from(dx) * 0.01 } else { f64::from(dx.round()) } };
            let n = clamp(state, &id, n);
            if let Some(d) = draft_mut(state) { write(&mut d.asset, &id, n); }
            true
        }
        Some(Drag::Reorder { .. }) => {
            let len = draft(state).and_then(|d| d.asset.animation.as_ref()).map_or(0, |a| a.frames.len());
            let slot = tree.and_then(|tree| insertion(state, tree, cursor, len));
            if let Some(Drag::Reorder { slot: current, .. }) = &mut state.tile_asset_draft.drag { *current = slot; }
            true
        }
        None => false,
    }
}

fn insertion(state: &mut EditorState, tree: &UiTree, cursor: [f32; 2], len: usize) -> Option<usize> {
    let body = crate::controls_ctx::find_named_rect(tree, "InspectorBody")?;
    let [x, y] = cursor;
    if x < body.x || x > body.x + body.width || y < body.y || y > body.y + body.height { return None; }
    let content = crate::controls_ctx::find_named_rect(tree, "InspectorContent")?;
    let max = (content.height - body.height + 12.0).max(0.0);
    if y > body.y + body.height - 18.0 { state.insp_scroll = (state.insp_scroll + 8.0).min(max); }
    if y < body.y + 18.0 { state.insp_scroll = (state.insp_scroll - 8.0).max(0.0); }
    tree.iter().filter_map(|(_, n)| {
        let (kind, i) = indexed(&n.name)?;
        let r = n.computed_rect;
        (kind == "TileFrameRow" && y <= r.y + r.height * 0.5).then_some(i)
    }).min().or(Some(len))
}

pub(crate) fn release(state: &mut EditorState) -> bool {
    match state.tile_asset_draft.drag.take() {
        Some(Drag::Scrub { before, .. }) => if let Some(d) = draft_mut(state) { d.record(before); },
        Some(Drag::Reorder { from, slot: Some(slot) }) => modify(state, |asset| {
            if let Some(a) = &mut asset.animation && from < a.frames.len() {
                let to = slot.saturating_sub(usize::from(slot > from)).min(a.frames.len() - 1);
                if from != to { let frame = a.frames.remove(from); a.frames.insert(to, frame); }
            }
        }),
        Some(_) => {}
        None => return false,
    }
    true
}

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    state.tile_asset_draft.drop_hot = false;
    let Some(drag) = state.tile_asset_draft.drag.take() else { return false };
    if let Drag::Scrub { before, .. } = drag && let Some(d) = draft_mut(state) { d.asset = before; }
    true
}

pub(crate) fn slider(id: &str, value: f32, state: &mut EditorState) -> bool {
    if preview::slider(id, value, state) { return true; }
    let Some((field, max)) = slider_field(id) else { return false };
    if !super::is_selected(state) || state.is_playing || !value.is_finite() { return true; }
    let value = f64::from(value.clamp(0.0, 1.0) * max);
    if matches!(&state.tile_asset_draft.drag, Some(Drag::Scrub { field: active, .. }) if active == field) {
        if let Some(d) = draft_mut(state) { write(&mut d.asset, field, value); }
    } else { modify(state, |asset| write(asset, field, value)); }
    true
}

pub(crate) fn suspend(state: &mut EditorState) {
    cancel(state);
    finish_tint(state);
    if let Some(d) = draft_mut(state) { d.preview.pause(); }
    if state.tile_asset_draft.input.take().is_some() && state.focused_input == FocusedInput::InspectorCanvas {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn leave_inspector(state: &mut EditorState) {
    suspend(state);
    state.tile_asset_draft.show = false;
}

pub(crate) fn preserve_inspector_for_drag(state: &EditorState, path: &Path) -> bool {
    !state.is_playing && super::is_selected(state) && crate::canvas_ops::image_asset(path)
        && draft(state).is_some_and(|d| d.asset.animation.is_some())
}

pub(crate) fn drag_hover(state: &mut EditorState, tree: Option<&UiTree>, cursor: [f32; 2], path: Option<&Path>) {
    state.tile_asset_draft.drop_hot = path.is_some_and(|path| crate::canvas_ops::image_asset(path)) && drop_zone(state, tree, cursor);
}

fn drop_zone(state: &EditorState, tree: Option<&UiTree>, [x, y]: [f32; 2]) -> bool {
    !state.is_playing && super::is_selected(state) && tree.is_some_and(|tree| crate::controls_ctx::region_at(tree, x, y, &["TileFrameDropZone"]).is_some())
}

pub(crate) fn drop_asset(state: &mut EditorState, tree: &UiTree, cursor: [f32; 2], path: &Path, key: Option<SpriteKey>) -> bool {
    state.tile_asset_draft.drop_hot = false;
    if !drop_zone(state, Some(tree), cursor) { return false; }
    let Some(d) = draft(state) else { return false };
    let base = d.asset.sprite_guid;
    let ids = if let Some(key) = key.filter(|key| key.slice_id != 0) { vec![key.slice_id] } else { creation::sprite_ids(path) };
    let frames: Vec<_> = ids.into_iter().filter_map(|slice| {
        let (key, relative, _) = crate::rule_tile_actions::sprite(state, path, slice)?;
        let mut frame = TileAnimationFrame::default();
        picker::bind(&mut frame, base, key, relative);
        Some(frame)
    }).collect();
    if frames.is_empty() { state.status_message = "Drop a valid Sprite or Sprite slice".into(); }
    else { super::append(state, frames); }
    true
}

pub(crate) fn open_tint(state: &mut EditorState) {
    if state.is_playing { state.status_message = PLAY_NOTICE.into(); return; }
    if draft(state).is_some() {
        state.color_target = Some(ColorTarget::TileTint);
        state.open_menu = OpenMenu::ColorPicker;
    }
}

pub(crate) fn tint(state: &mut EditorState, tint: [f32; 4]) {
    if state.is_playing || !tint.into_iter().all(|v| (0.0..=1.0).contains(&v)) { return; }
    if state.tile_asset_draft.tint.is_none() { state.tile_asset_draft.tint = draft(state).map(|d| d.asset.clone()); }
    if let Some(d) = draft_mut(state) { d.asset.tint = tint; }
}

pub(crate) fn finish_tint(state: &mut EditorState) {
    if let Some(before) = state.tile_asset_draft.tint.take() && let Some(d) = draft_mut(state) { d.record(before); }
}
