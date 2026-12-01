//! Synthetic production slider, scene save and play-session checks.

use super::{Editor, Result, center, mouse, move_pointer, node_rect, reveal};
use crate::controls_ctx::hover_name;
use me_ecs::{Entity, LocalTransform};
use me_render::{Light2D, SpriteRenderer};
use me_scene::{SceneAsset, SceneName, TransactionLog, load_scene_bin, save_scene_bin};
use me_ui::{UiStyle, UiTree, WidgetKind};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

use super::super::{SIZE, capture, open, require, scene_path};

const CTRL: ModifiersState = ModifiersState::CONTROL;

fn scalar(text: &str, key: &str) -> Option<f32> {
    text.split_once(&format!("{key}:")).and_then(|(_, tail)| tail.split([',', ')']).next()).and_then(|number| number.trim().parse().ok())
}

fn field(document: &SceneAsset, entity: &str, key: &str) -> Result<f32> {
    let record = document.entities.iter().find(|record| record.name == entity).ok_or_else(|| format!("missing {entity}"))?;
    Ok(scalar(&ron::to_string(record)?, key).unwrap_or(1.0))
}

fn slider(editor: &mut Editor, id: &str, end: f32, cancel: bool) -> Result {
    let tree = reveal(editor, "InspectorBody", id)?;
    let rect = node_rect(&tree, id)?;
    let point = |ratio| [rect.x + ratio * rect.width, center(rect)[1]];
    let [x, y] = point(0.22);
    require(hover_name(&tree, x, y) == id, format!("{id}: start of slider cannot receive input"))?;
    move_pointer(editor, [x, y]);
    mouse(editor, ElementState::Pressed);
    for pos in [0.37, 0.62, end] { move_pointer(editor, point(pos)); }
    if cancel { editor.key(KeyCode::Escape, ModifiersState::empty()); }
    mouse(editor, ElementState::Released);
    Ok(())
}

fn slider_undo(editor: &mut Editor, name: &str, key: &str, id: &str) -> Result {
    editor.select(name)?;
    let before = editor.snapshot();
    let value = field(&before, name, key)?;
    let history = editor.history();
    let dirty = editor.state.scene_dirty;
    slider(editor, id, 0.78, true)?;
    require(editor.snapshot() == before && editor.history() == history && editor.state.scene_dirty == dirty,
        format!("{id}: Escape changed snapshot, history or dirty flag"))?;
    slider(editor, id, 0.78, false)?;
    let edited = editor.snapshot();
    let new_value = field(&edited, name, key)?;
    let log = editor.app.world.resource::<TransactionLog>();
    require(new_value != value && editor.state.scene_dirty && (log.undo_len(), log.redo_len()) == (history.0 + 1, 0),
        format!("{id}: expected one committed batch and a changed value, got {value} -> {new_value}"))?;
    editor.key(KeyCode::KeyZ, CTRL);
    require(editor.snapshot() == before && editor.history() == (history.0, 1), format!("{id}: a single Undo did not restore the complete pre-drag record"))?;
    editor.key(KeyCode::KeyY, CTRL);
    require(editor.snapshot() == edited && editor.history() == (history.0 + 1, 0), format!("{id}: Redo did not recover the edit"))?;
    Ok(())
}

pub(super) fn undo(editor: &mut Editor, output: &Path) -> Result<Value> {
    editor.layout([1600, 900], 360.0);
    open(editor, "FlipRotation")?;
    slider_undo(editor, "GemWest_FlipX", "normal_scale", "Slider_SpriteNormalScale")?;
    slider_undo(editor, "PointLight", "height", "Slider_Light2dHeight")?;
    let before = editor.snapshot();
    let path = scene_path(editor, "FlipRotation");
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let guid = fs::read(&sidecar)?;
    editor.key(KeyCode::KeyS, CTRL);
    require(!editor.state.scene_dirty && fs::read(&sidecar)? == guid, "saving normal/height changed scene GUID or failed to clear dirty flag")?;
    open(editor, "FlipRotation")?;
    require(editor.snapshot() == before, "saved RON lost the edited normal_scale or height")?;
    let binary = output.join("roundtrip.mscene.bin");
    save_scene_bin(&binary, &before)?;
    require(load_scene_bin(&binary)? == before, "binary round-trip lost normal-lighting scene fields")?;
    Ok(json!({"scene_batches": 2, "cancelled_batch_delta": 0, "ron_and_binary_roundtrip": true}))
}

fn replace<T: Serialize + DeserializeOwned>(value: &T, key: &str, next: f32) -> Result<T> {
    // The same probe also compiles on the pre-feature base. Require the typed
    // component to keep the field on deserialization instead of tolerating it.
    let text = ron::to_string(value)?;
    let prefix = format!("{key}:");
    let updated = if let Some((start, tail)) = text.split_once(&prefix) {
        let end = tail.find([',', ')']).ok_or("malformed serialized component")?;
        format!("{start}{prefix}{next:?}{}", &tail[end..])
    } else {
        format!("({prefix}{next:?},{}", text.strip_prefix('(').ok_or("expected a RON component record")?)
    };
    let updated: T = ron::from_str(&updated)?;
    require(scalar(&ron::to_string(&updated)?, key) == Some(next), format!("runtime component lost {key}"))?;
    Ok(updated)
}

fn edit_runtime(editor: &mut Editor) -> Result {
    let gem = editor.entity("GemWest_FlipX")?;
    let light = editor.entity("PointLight")?;
    let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(gem).ok_or("runtime gem is missing SpriteRenderer")?;
    *sprite = replace(&*sprite, "normal_scale", 0.2)?;
    sprite.flip_x = false;
    let mut point = editor.app.world.get_mut::<Light2D>(light).ok_or("runtime point is missing Light2D")?;
    *point = replace(&*point, "height", 0.5)?;
    point.enabled = false;
    Ok(())
}

fn selection(editor: &Editor) -> Option<String> {
    editor.state.selected.and_then(|entity: Entity| editor.app.world.get::<SceneName>(entity)).map(|name| name.0.clone())
}

pub(super) fn play_stop(editor: &mut Editor) -> Result<Value> {
    editor.layout([1600, 900], 360.0);
    for dirty in [false, true] {
        open(editor, "FlipRotation")?;
        editor.select("GemWest_FlipX")?;
        require(editor.history() == (0, 0), "Play setup did not start with an empty scene history")?;
        let redo_snapshot = if dirty {
            // The prior save/reopen probe may have already saved a slider endpoint in this scene.
            let start = editor.snapshot();
            let normal = field(&start, "GemWest_FlipX", "normal_scale")?;
            slider(editor, "Slider_SpriteNormalScale", if normal >= 1.0 { 0.25 } else { 0.75 }, false)?;
            let after_normal = editor.snapshot();
            require(field(&after_normal, "GemWest_FlipX", "normal_scale")? != normal && editor.history() == (1, 0), "Normal Scale did not create the first scene batch")?;
            editor.select("PointLight")?;
            let height = field(&after_normal, "PointLight", "height")?;
            slider(editor, "Slider_Light2dHeight", if height >= 5.0 { 0.25 } else { 0.75 }, false)?;
            let after_height = editor.snapshot();
            require(field(&after_height, "PointLight", "height")? != height && editor.history() == (2, 0), "Height did not create the second scene batch")?;
            editor.key(KeyCode::KeyZ, CTRL);
            require(editor.history() == (1, 1) && editor.snapshot() == after_normal, "dirty Play setup is missing Undo/Redo history")?;
            Some(after_height)
        } else { None };
        let before = editor.snapshot();
        let frame = capture::game(editor, SIZE)?;
        let history = editor.history();
        let selected = selection(editor);
        require(editor.state.scene_dirty == dirty, "incorrect Play setup dirty flag")?;
        editor.key(KeyCode::KeyP, CTRL);
        let runtime = (|| -> Result {
            require(editor.state.is_playing, "Play did not start")?;
            edit_runtime(editor)?;
            editor.key(KeyCode::KeyP, CTRL | ModifiersState::SHIFT);
            require(editor.state.is_paused && capture::game(editor, SIZE)? != frame, "Pause failed or runtime edits did not change Game")?;
            Ok(())
        })();
        if editor.state.is_playing { editor.key(KeyCode::KeyP, CTRL); }
        runtime?;
        require(!editor.state.is_playing && !editor.state.is_paused && editor.state.scene_dirty == dirty && editor.history() == history
            && selection(editor) == selected && editor.snapshot() == before && capture::game(editor, SIZE)? == frame,
            format!("Stop failed to restore pixels, snapshot, selection, dirty={dirty} or Undo/Redo"))?;
        if let Some(expected) = redo_snapshot {
            editor.key(KeyCode::KeyY, CTRL);
            require(editor.history() == (2, 0) && editor.snapshot() == expected, "Stop did not restore the pending Redo batch")?;
            editor.key(KeyCode::KeyZ, CTRL);
            require(editor.history() == (1, 1) && editor.snapshot() == before, "Stop did not restore the Undo batch")?;
        }
    }
    Ok(json!({"restored_sessions": 2, "runtime_fields": 4, "dirty_history": [1, 1], "redo_and_undo_replayed": true}))
}

pub(super) fn scene_toggle(editor: &mut Editor) -> Result<Value> {
    editor.layout([1600, 900], 360.0);
    open(editor, "FlipRotation")?;
    let gem = editor.entity("GemWest_FlipX")?;
    require(editor.app.world.get::<LocalTransform>(gem).is_some() && editor.state.scene_is_2d, "Scene preview did not enter the 2D fixture")?;
    let [w, h] = SIZE;
    let mut scene = UiTree::new();
    let root = scene.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: String::new() },
        UiStyle { width: Some(w as f32), height: Some(h as f32), ..Default::default() });
    scene.set_root(root);
    scene.compute_layout(w as f32, h as f32);
    let before = editor.snapshot();
    let history = editor.history();
    require(editor.state.scene_lighting_2d, "Scene starts with lighting preview disabled")?;
    let game = capture::game(editor, SIZE)?;
    let lit = editor.render(&scene, SIZE)?;
    editor.click("Btn_SceneToggle2dLighting")?;
    let off = (|| -> Result {
        require(!editor.state.scene_lighting_2d && editor.render(&scene, SIZE)? != lit, "Scene lighting toggle did not bypass lighting")?;
        require(capture::game(editor, SIZE)? == game, "Scene preview toggle changed Game pixels")
    })();
    editor.click("Btn_SceneToggle2dLighting")?;
    off?;
    require(editor.state.scene_lighting_2d && editor.snapshot() == before && editor.history() == history && !editor.state.scene_dirty
        && editor.render(&scene, SIZE)? == lit, "Scene lighting did not restore identically")?;
    Ok(json!({"game_delta_lsb": 0, "restored_scene_delta_lsb": 0}))
}
