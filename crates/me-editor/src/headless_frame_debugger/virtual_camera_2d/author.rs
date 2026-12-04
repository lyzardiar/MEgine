use super::{Editor, Result, replay, require};
use crate::{inspector_virtual_camera_2d::preview_view, keyboard::EditorKeyInput};
use me_ecs::{Entity, World};
use me_render::{CameraFollow2D, RuntimeEntityBinding, SceneEntityBinding, VirtualCamera2D, VirtualCameraRig2D};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, scene_record_id, format::{self, SceneAsset}};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect};
use serde_json::{Value, json};
use std::path::Path;
use winit::{dpi::PhysicalPosition, event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

#[derive(Default)]
pub(super) struct AuthorReplay {
    selection: Option<(u64, [u64; 2])>,
}

impl AuthorReplay {
    pub(super) fn apply(&mut self, editor: &mut Editor, output: &Path, operation: &str) -> Result<Value> {
        if operation == "select_base" {
            let world = &mut editor.app.world;
            let (base, rig) = world.query::<(Entity, &VirtualCameraRig2D)>().iter(world).next().ok_or("fixture needs a rig")?;
            let base = scene_record_id(world, base).ok_or("fixture rig has no record ID")?;
            let [Some(a), Some(b)] = rig.cameras.map(binding_id) else { return Err("fixture needs two camera references".into()); };
            self.selection = Some((base, [a, b]));
            let tabs = |id: &str, title: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
            editor.state.show_activity_bar = false;
            editor.state.game_maximize_on_play = false;
            editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.60,
                first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") };
            editor.state.dock.maximized = None;
        }
        let (base, ids) = self.selection.ok_or("select_base must run first")?;
        let saved = std::path::absolute(output.join("author-saved.mscene.ron"))?;
        let mut extra = json!({});
        let no_mods = ModifiersState::empty();
        match operation {
            "select_base" => select(editor, base)?,
            "preview_0" => click(editor, "Preview")?,
            "preview_2" => { click(editor, "Next")?; click(editor, "Next")?; }
            "preview_4" => { click(editor, "Tick")?; editor.key(KeyCode::End, no_mods); }
            "priority_commit" => {
                select(editor, ids[1])?;
                click(editor, "Priority")?;
                type_text(editor, "11");
                editor.key(KeyCode::Enter, no_mods);
                select(editor, base)?;
                click(editor, "Preview")?;
                click(editor, "Tick")?;
                editor.key(KeyCode::End, no_mods);
            }
            "duration_drag" => {
                let [x, y] = point(editor, "Duration")?;
                for (x, edge) in [(x, ElementState::Pressed), (x + 8.0, ElementState::Released)] {
                    let tree = editor.tree();
                    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
                    editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
                }
            }
            "undo" => editor.key(KeyCode::KeyZ, ModifiersState::CONTROL),
            "redo" => editor.key(KeyCode::KeyY, ModifiersState::CONTROL),
            "escape" => { click(editor, "Duration")?; type_text(editor, "100"); editor.key(KeyCode::Escape, no_mods); }
            "save_reopen" => {
                editor.state.active_scene_path = Some(saved.clone());
                editor.state.save_current_scene(&mut editor.app);
                require(saved.is_file(), "Editor did not save author scene")?;
                editor.load(saved.to_str().ok_or("scene path must be UTF-8")?)?;
                select(editor, base)?;
            }
            "play_stop" => {
                click(editor, "Preview")?;
                editor.state.enter_play_mode(&mut editor.app);
                require(editor.state.is_playing, "Editor could not enter Play")?;
                editor.app.tick_fixed_once();
                editor.state.exit_play_mode(&mut editor.app);
                select(editor, base)?;
            }
            "delete_reference" => {
                select(editor, ids[1])?;
                editor.state.delete_selected(&mut editor.app);
                select(editor, base)?;
            }
            "roundtrip" => {
                let scene = document(editor);
                let ron = output.join("author-roundtrip.mscene.ron");
                let binary = output.join("author-roundtrip.mscene.bin");
                format::save_scene_ron(&ron, &scene)?;
                format::save_scene_bin(&binary, &scene)?;
                let text = std::fs::read_to_string(&ron)?;
                extra = json!({"ron": authored(&format::load_scene_ron(&ron)?, base, ids)?, "binary": authored(&format::load_scene_bin(&binary)?, base, ids)?,
                    "session_fields_serialized": (["elapsed_ticks", "winner_id", "preview_step"].iter().any(|key| text.contains(key)))});
            }
            "legacy" => {
                let mut scene = format::load_scene_ron(&saved)?;
                // MSCENE52 predates virtual cameras and is still accepted by the RON loader.
                scene.schema_version = 52;
                for row in &mut scene.entities { row.virtual_camera_2d = None; row.virtual_camera_rig_2d = None; }
                let path = output.join("author-legacy.mscene.ron");
                std::fs::write(&path, ron::to_string(&scene)?)?;
                let mut world = World::new();
                let map = format::try_restore_scene_snapshot(&mut world, &format::load_scene_ron(&path)?)?;
                let base = *map.get(&base).ok_or("legacy scene has no Base")?;
                extra = json!({"legacy_source_version": scene.schema_version, "legacy_has_rig": world.get::<VirtualCameraRig2D>(base).is_some(),
                    "legacy_has_virtual_camera": world.query::<&VirtualCamera2D>().iter(&world).next().is_some(), "legacy_pose": me_scene::virtual_camera_2d::base_view(&world, base, false)});
            }
            "prefab_copy" => extra = remap(document(editor), base, ids)?,
            _ => return Err(format!("unknown Inspector operation {operation}").into()),
        }

        let doc = document(editor);
        let sha = me_scene::virtual_camera_2d::evidence_digest(ron::to_string(&doc)?.as_bytes());
        let world = &mut editor.app.world;
        let owner = replay::entity(world, base)?;
        let rig = *world.get::<VirtualCameraRig2D>(owner).ok_or("missing authored rig")?;
        let selected = editor.state.inspected_entity().and_then(|entity| scene_record_id(world, entity));
        let priorities = ids.map(|id| replay::entity(world, id).ok().and_then(|entity| world.get::<VirtualCamera2D>(entity).map(|camera| camera.priority)));
        let bindings = rig.cameras.map(|binding| {
            let id = binding_id(binding);
            let kind = if me_scene::virtual_camera_2d::bound_candidate(world, binding).is_some() { "entity" } else if id.is_some() { "missing" } else { "unassigned" };
            json!({"kind": kind, "id": id})
        });
        let history = world.resource::<TransactionLog>();
        let mut row = json!({"operation": operation, "selected_id": selected, "slots": rig.cameras.map(binding_id), "bindings": bindings, "priorities": priorities,
            "blend_ticks": rig.blend_ticks, "undo": history.undo_len(), "redo": history.redo_len(), "dirty": editor.state.scene_dirty, "playing": editor.state.is_playing,
            "preview_closed": editor.state.virtual_camera.preview.is_none(), "author_scene_sha256": sha,
            "preview_step": editor.state.virtual_camera.preview.map(|preview| preview.ticks.min(rig.blend_ticks)),
            "preview": preview_view(&editor.app, &editor.state).map(|(_, view)| view)});
        row.as_object_mut().unwrap().append(extra.as_object_mut().unwrap());
        if editor.state.virtual_camera.preview.is_some() {
            let name = format!("inspector-{operation}.png");
            editor.screenshot(&output.join(&name))?;
            row["inspector_capture"] = json!(name);
        }
        Ok(row)
    }
}

fn document(editor: &mut Editor) -> SceneAsset { format::capture_scene_document(&mut editor.app.world, "Virtual Camera Author") }

fn binding_id(binding: RuntimeEntityBinding) -> Option<u64> {
    match binding { RuntimeEntityBinding::Entity { stable_id, .. } | RuntimeEntityBinding::Missing(stable_id) => Some(stable_id), RuntimeEntityBinding::Unassigned => None }
}

fn select(editor: &mut Editor, id: u64) -> Result {
    let entity = replay::entity(&mut editor.app.world, id)?;
    editor.state.select_entity(Some(entity), &editor.app);
    Ok(())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn point(editor: &mut Editor, name: &str) -> Result<[f32; 2]> {
    let widget = format!("Virtual2D_{name}");
    for _ in 0..8 {
        let tree = editor.tree();
        let target = center(crate::workspace::find_rect(&tree, &widget).ok_or_else(|| format!("missing Inspector input {widget}"))?);
        if crate::controls::hover_name(&tree, target[0], target[1]) == widget { return Ok(target); }
        let pane = center(crate::workspace::find_rect(&tree, "InspectorBody").ok_or("missing Inspector body")?);
        editor.controls.handle_cursor_moved(pane[0], pane[1], Some(&tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, f64::from(pane[1] - target[1]) * 1.5)),
            Some(&tree), &mut editor.state, &mut editor.app);
    }
    Err(format!("Inspector input {widget} is not reachable").into())
}

fn click(editor: &mut Editor, name: &str) -> Result {
    let pos = point(editor, name)?;
    editor.click_at(pos);
    Ok(())
}

fn type_text(editor: &mut Editor, text: &str) {
    editor.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) },
        &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
}

fn authored(scene: &SceneAsset, base: u64, ids: [u64; 2]) -> Result<Value> {
    let row = |id| scene.entities.iter().find(|row| row.stable_id == id).ok_or_else(|| format!("archive missing entity {id}"));
    let rig = row(base)?.virtual_camera_rig_2d.ok_or("archive missing rig")?;
    let priorities = [row(ids[0])?.virtual_camera_2d, row(ids[1])?.virtual_camera_2d].map(|camera| camera.map(|camera| camera.priority));
    let slots = rig.cameras.map(|binding| match binding { SceneEntityBinding::Entity(id) => Some(id), _ => None });
    Ok(json!({"slots": slots, "priorities": priorities, "blend_ticks": rig.blend_ticks}))
}

fn remap(mut scene: SceneAsset, base: u64, ids: [u64; 2]) -> Result<Value> {
    let targets = ids.map(|id| scene.entities.iter().find(|row| row.stable_id == id).and_then(|row| row.camera_follow_2d)
        .and_then(|follow| match follow.target { SceneEntityBinding::Entity(id) => Some(id), _ => None }));
    let [Some(ta), Some(tb)] = targets else { return Err("missing fixture follow targets".into()); };
    scene.entities.retain(|row| [base, ids[0], ids[1], ta, tb].contains(&row.stable_id));
    for row in &mut scene.entities { row.parent_id = (row.stable_id != base).then_some(base); }
    let mut world = World::new();
    let originals = format::try_restore_scene_snapshot(&mut world, &scene)?;
    let prefab = format::PrefabAsset { name: scene.name, schema_version: scene.schema_version, entities: scene.entities };
    let clones = format::instantiate_prefab_with_map(&mut world, &prefab, me_base::Vec3::ZERO, &[]);
    let prefab = remapped_row(&world, clones[&base], [clones[&ids[0]], clones[&ids[1]]], [clones[&ta], clones[&tb]])?;
    let copy = me_scene::capture_scene_subtree(&mut world, originals[&base]).ok_or("could not capture subtree")?;
    let (_, spawned) = TransactionLog::default().apply(&mut world, TransactionBatch { label: "Paste Virtual Cameras".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(copy), parent: None, root_offset: [0.0; 3] }] })?;
    let root = spawned.iter().copied().find(|&entity| world.get::<VirtualCameraRig2D>(entity).is_some()).ok_or("paste did not produce rig")?;
    let copied = |id| {
        let name = &world.get::<me_scene::SceneName>(originals[&id])?.0;
        spawned.iter().copied().find(|&entity| world.get::<me_scene::SceneName>(entity).is_some_and(|candidate| &candidate.0 == name))
    };
    let copied = [ids[0], ids[1], ta, tb].map(copied);
    let [Some(a), Some(b), Some(ta), Some(tb)] = copied else { return Err("paste did not recreate all fixture entities".into()); };
    Ok(json!({"prefab": prefab, "copy": remapped_row(&world, root, [a, b], [ta, tb])?}))
}

fn remapped_row(world: &World, base: Entity, candidates: [Entity; 2], targets: [Entity; 2]) -> Result<Value> {
    let rig = world.get::<VirtualCameraRig2D>(base).ok_or("remapped rig missing")?;
    let resolved = |binding| me_scene::virtual_camera_2d::bound_candidate(world, binding).map(|(_, id)| id);
    let virtual_ids = candidates.map(|entity| scene_record_id(world, entity));
    let target_ids = targets.map(|entity| scene_record_id(world, entity));
    let follow_targets = candidates.map(|entity| world.get::<CameraFollow2D>(entity).and_then(|follow| resolved(follow.target)));
    Ok(json!({"slots": rig.cameras.map(resolved), "virtual_ids": virtual_ids, "follow_targets": follow_targets, "target_ids": target_ids}))
}
