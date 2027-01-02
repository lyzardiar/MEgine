//! Inspector UI and TransactionLog actions for multi-track `TimelineDirector` (`.mtimeline.ron`).

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, slider_row_editable as slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_anim::{TimelineAsset, TimelineWrapMode};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::Entity;
use me_scene::{
    SceneName, SceneOp, SerializedTimelineDirector, TimelineDirector, TransactionBatch,
    evaluate_timeline_director_at, scene_record_id,
};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::path::Path;
use std::sync::Arc;

pub(crate) const FOLD_ID: &str = "Fold_TimelineDirector";
pub(crate) const ADD_COMP_BTN: &str = "AddComp_TimelineDirector";
pub(crate) const PLAY_ON_AWAKE_TOGGLE: &str = "Toggle_TimelinePlayOnAwake";
pub(crate) const SPEED_SLIDER: &str = "Slider_TimelineSpeed";
pub(crate) const WRAP_MODE_BTN: &str = "Btn_TimelineWrapMode";
pub(crate) const LOAD_ASSET_BTN: &str = "Btn_TimelineLoadAsset";
pub(crate) const SAVE_ASSET_BTN: &str = "Btn_TimelineSaveAsset";
pub(crate) const SCRUB_SLIDER: &str = "Slider_TimelineScrub";
pub(crate) const MAX_SPEED: f32 = 4.0;

pub(crate) fn serialize_director(app: &App, entity: Entity) -> Option<SerializedTimelineDirector> {
    let director = app.world.get::<TimelineDirector>(entity)?;
    Some(director.serialize_with(|target| scene_record_id(&app.world, target)))
}

pub(crate) fn set_timeline_director(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    director: Option<SerializedTimelineDirector>,
    label: &str,
) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return false;
    }
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: label.into(),
                ops: vec![SceneOp::SetTimelineDirector {
                    entity_bits: entity.to_bits(),
                    director: director.map(Box::new),
                }],
            },
        )
        .is_some()
}

pub(crate) fn cycle_wrap_mode(current: Option<TimelineWrapMode>) -> Option<TimelineWrapMode> {
    match current {
        None => Some(TimelineWrapMode::Once),
        Some(TimelineWrapMode::Once) => Some(TimelineWrapMode::Loop),
        Some(TimelineWrapMode::Loop) => Some(TimelineWrapMode::Hold),
        Some(TimelineWrapMode::Hold) => None,
    }
}

fn wrap_mode_label(mode: Option<TimelineWrapMode>) -> &'static str {
    match mode {
        None => "Asset",
        Some(TimelineWrapMode::Once) => "Once",
        Some(TimelineWrapMode::Loop) => "Loop",
        Some(TimelineWrapMode::Hold) => "Hold",
    }
}

fn asset_duration(director: &TimelineDirector) -> f32 {
    director.loaded_asset.as_ref().map_or(1.0, |a| a.effective_duration().max(0.5))
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let Some(director) = app.world.get::<TimelineDirector>(entity) else { return; };
    let open = !state.canvas_fields_folded.contains(FOLD_ID);
    component_header(tree, state, parent, FOLD_ID, Some((ic::HISTORY, pk::IC_ANIM)), "Timeline Director", open, Some(("CompMenu_TimelineDirector", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspTimelineDirectorBody");
    tree.add_child(parent, sec);

    let path_row = prop_row(tree, sec, "TimelineAssetRow", "Asset Path");
    let has_asset = !director.asset_path.trim().is_empty();
    let path_text = if has_asset { director.asset_path.as_str() } else { "None" };
    let path_lbl = kit::text_grow(tree, "TimelineAssetVal", path_text, 11.0, pk::HI, FontKind::Sans);
    tree.add_child(path_row, path_lbl);
    let ping = crate::insp_widgets::ping_icon_btn(tree, state, "Btn_TimelinePingAsset", has_asset,
        if has_asset { "Locate Timeline Asset in Project" } else { "No timeline asset assigned" });
    tree.add_child(path_row, ping);

    checkbox_row(tree, sec, PLAY_ON_AWAKE_TOGGLE, "Play On Awake", director.play_on_awake);
    slider_row(tree, state, sec, SPEED_SLIDER, "Speed", director.speed.clamp(0.0, MAX_SPEED), 0.0, MAX_SPEED);

    let wrap_row = prop_row(tree, sec, "TimelineWrapRow", "Wrap Mode");
    let wrap_btn = kit::text_btn(tree, state, WRAP_MODE_BTN, None, wrap_mode_label(director.wrap_mode_override), false, 22.0, true, false, pk::TEXT);
    tree.add_child(wrap_row, wrap_btn);

    let dur = asset_duration(director);
    slider_row(tree, state, sec, SCRUB_SLIDER, "Scrub Time", director.time.clamp(0.0, dur), 0.0, dur);

    let actions = kit::row(tree, "TimelineDirectorActions", 24.0, 6.0, [0.0; 2]);
    tree.add_child(sec, actions);
    let load_btn = kit::text_btn(tree, state, LOAD_ASSET_BTN, None, "Load Asset", false, 22.0, true, false, pk::TEXT);
    let save_btn = kit::text_btn(tree, state, SAVE_ASSET_BTN, None, "Save Asset", false, 22.0, true, false, pk::PINK);
    tree.add_child(actions, load_btn);
    tree.add_child(actions, save_btn);
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(id, SPEED_SLIDER | SCRUB_SLIDER) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    let clamped = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    if id == SPEED_SLIDER {
        let Some(mut serialized) = serialize_director(app, entity) else { return true; };
        let speed = clamped * MAX_SPEED;
        if (serialized.speed - speed).abs() <= f32::EPSILON { return true; }
        serialized.speed = speed;
        set_timeline_director(state, app, entity, Some(serialized), "Set Timeline Director Speed");
        return true;
    }
    let Some((dur, asset)) = app.world.get::<TimelineDirector>(entity).map(|d| (asset_duration(d), d.loaded_asset.clone())) else { return true; };
    let time = clamped * dur;
    if let Some(asset) = asset {
        evaluate_timeline_director_at(&mut app.world, entity, &asset, time);
    } else if let Some(mut director) = app.world.get_mut::<TimelineDirector>(entity) {
        director.time = time;
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD_ID {
        if !state.canvas_fields_folded.remove(FOLD_ID) {
            state.canvas_fields_folded.insert(FOLD_ID);
        }
        return true;
    }
    if name == ADD_COMP_BTN {
        if let Some(entity) = state.inspected_entity() && app.world.get::<TimelineDirector>(entity).is_none() {
            set_timeline_director(state, app, entity, Some(SerializedTimelineDirector::default()), "Add Timeline Director");
        }
        return true;
    }
    if !matches!(name, PLAY_ON_AWAKE_TOGGLE | WRAP_MODE_BTN | LOAD_ASSET_BTN | SAVE_ASSET_BTN) {
        return false;
    }
    let Some(entity) = state.inspected_entity() else { return true; };
    match name {
        PLAY_ON_AWAKE_TOGGLE => {
            if let Some(mut s) = serialize_director(app, entity) {
                s.play_on_awake = !s.play_on_awake;
                set_timeline_director(state, app, entity, Some(s), "Toggle Timeline Play On Awake");
            }
        }
        WRAP_MODE_BTN => {
            if let Some(mut s) = serialize_director(app, entity) {
                s.wrap_mode_override = cycle_wrap_mode(s.wrap_mode_override);
                set_timeline_director(state, app, entity, Some(s), "Set Timeline Wrap Mode");
            }
        }
        LOAD_ASSET_BTN => load_asset(state, app, entity),
        SAVE_ASSET_BTN => save_asset(state, app, entity),
        _ => {}
    }
    true
}

fn resolve_contained_timeline_path(
    project_root: &Path,
    raw: &str,
    must_exist: bool,
) -> Result<std::path::PathBuf, String> {
    let rel = me_project::relative_path(Path::new(raw))
        .map_err(|_| format!("Invalid timeline path '{raw}' (must be relative inside project)"))?;
    let joined = project_root.join(&rel);
    let canon_root = project_root
        .canonicalize()
        .map_err(|e| format!("Project root unreadable: {e}"))?;
    if must_exist || joined.exists() {
        let canon = joined
            .canonicalize()
            .map_err(|e| format!("Timeline path unreadable: {e}"))?;
        if !canon.starts_with(&canon_root) {
            return Err("Timeline path escapes project root".into());
        }
        return Ok(canon);
    }
    let parent = joined.parent().ok_or_else(|| "Invalid timeline parent path".to_owned())?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| format!("Timeline parent directory missing: {e}"))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err("Timeline path escapes project root".into());
    }
    Ok(canon_parent.join(joined.file_name().ok_or_else(|| "Invalid timeline file name".to_owned())?))
}

fn load_asset(state: &mut EditorState, app: &mut App, entity: Entity) {
    let raw_path = app.world.get::<TimelineDirector>(entity).map(|d| d.asset_path.trim().to_owned()).unwrap_or_default();
    let candidate = if !raw_path.is_empty() {
        match resolve_contained_timeline_path(&state.project_root, &raw_path, true) {
            Ok(p) => p,
            Err(err) => { state.status_message = err; return; }
        }
    } else if let Some(selected) = state.selected_asset.clone() {
        let rel_sel = state.rel_path(&selected);
        match resolve_contained_timeline_path(&state.project_root, &rel_sel, true) {
            Ok(p) => p,
            Err(err) => { state.status_message = err; return; }
        }
    } else {
        state.status_message = "Set an .mtimeline.ron path or select one in Project".into();
        return;
    };
    let bytes = match std::fs::read(&candidate) {
        Ok(b) => b,
        Err(err) => { state.status_message = format!("Failed to read timeline asset: {err}"); return; }
    };
    let asset = match TimelineAsset::from_bytes(&bytes) {
        Ok(a) => Arc::new(a),
        Err(err) => { state.status_message = format!("Failed to parse timeline asset: {err}"); return; }
    };
    let rel = state.rel_path(&candidate);
    let guid = AssetMeta::read(&candidate, &rel, ImporterKind::Timeline).ok().map(|m| m.guid);
    if let Some(mut s) = serialize_director(app, entity) {
        s.asset_path = rel.clone();
        s.asset_guid = guid;
        set_timeline_director(state, app, entity, Some(s), "Assign Timeline Asset");
    }
    if let Some(mut director) = app.world.get_mut::<TimelineDirector>(entity) {
        director.loaded_asset = Some(asset);
    }
    state.status_message = format!("Loaded timeline asset '{rel}'");
}

fn save_asset(state: &mut EditorState, app: &mut App, entity: Entity) {
    let Some((raw_path, asset)) = app.world.get::<TimelineDirector>(entity).map(|d| {
        (d.asset_path.trim().to_owned(), d.loaded_asset.as_deref().cloned().unwrap_or_default())
    }) else { return; };
    let ron = match asset.to_ron() {
        Ok(r) => r,
        Err(err) => { state.status_message = format!("Failed to serialize timeline: {err}"); return; }
    };
    let target = if !raw_path.is_empty() {
        match resolve_contained_timeline_path(&state.project_root, &raw_path, false) {
            Ok(p) => p,
            Err(err) => { state.status_message = err; return; }
        }
    } else {
        let stem = app.world.get::<SceneName>(entity).map_or("NewTimeline", |n| n.0.as_str());
        let folder = if state.current_dir.is_dir() { &state.current_dir } else { &state.assets_root };
        match crate::asset_db::creation::available(folder, stem, "mtimeline.ron") {
            Ok(p) => p,
            Err(err) => { state.status_message = format!("Failed to choose timeline path: {err}"); return; }
        }
    };
    let rel = state.rel_path(&target);
    let result = if target.exists() {
        std::fs::write(&target, ron.as_bytes()).map_err(|e| e.to_string())
    } else {
        AssetMeta::create_asset(&target, &rel, ImporterKind::Timeline, ron.as_bytes()).map(|_| ()).map_err(|e| e.to_string())
    };
    match result {
        Ok(()) => {
            let guid = AssetMeta::read(&target, &rel, ImporterKind::Timeline).ok().map(|m| m.guid);
            if let Some(mut s) = serialize_director(app, entity) {
                s.asset_path = rel.clone();
                s.asset_guid = guid;
                set_timeline_director(state, app, entity, Some(s), "Save Timeline Asset");
            }
            if let Some(mut director) = app.world.get_mut::<TimelineDirector>(entity) {
                director.loaded_asset = Some(Arc::new(asset));
            }
            state.refresh_assets();
            state.status_message = format!("Saved timeline asset '{rel}'");
        }
        Err(err) => state.status_message = format!("Failed to save timeline asset: {err}"),
    }
}
