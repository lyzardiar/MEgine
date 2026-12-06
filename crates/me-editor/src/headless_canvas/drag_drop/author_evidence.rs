//! Authoring evidence from the Editor input router and offscreen compositor.

use super::{POTION, Verification, VerifyResult, WIDE, author_click, author_node, ensure, history, select, undo};
use crate::headless_canvas::{author_key, author_label, author_reveal};
use crate::inspector_drag_drop_actions::{FIX, Slot};
use me_scene::{CanvasEntityBinding, UiImage, scene_record_id};
use me_ui::UiRect;
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn repair(editor: &mut Verification, out: &Path) -> VerifyResult {
    let owner = editor.entity("DropZone_Bag");
    let target = editor.entity("DropZone_Equip");
    let stable = scene_record_id(&editor.app.world, target).ok_or("CDDU-03 target has no stable ID")?;
    let slot = Slot::Graphic;
    let label = format!("{}::lbl", slot.id());
    let binding = |editor: &Verification| slot.binding(&editor.app.world, owner).unwrap();
    select(editor, owner);
    author_click(editor, slot.id());
    let option = format!("DragDropPick_{}_{}", slot.id(), target.to_bits());
    let tree = editor.tree();
    let row = tree.iter().find(|(_, node)| node.name.ends_with(&option)).ok_or("CDDU-03 target missing from graphic picker")?.1.name.clone();
    author_click(editor, &row);
    let assigned_label = author_label(&editor.tree(), &label);
    ensure(binding(editor).resolve(&editor.app.world) == Some(target), "CDDU-03 graphic picker did not bind the target")?;

    select(editor, target);
    editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
    let before_delete = history(editor).undo_len();
    author_key(editor, KeyCode::Delete, ModifiersState::empty());
    ensure(editor.app.world.get_entity(target).is_err() && history(editor).undo_len() == before_delete + 1, "CDDU-03 Delete did not remove the selected graphic in one transaction")?;
    select(editor, owner);
    let missing = binding(editor).status(&editor.app.world);
    let missing_label = author_label(&author_reveal(editor, slot.id()), &label);
    ensure(missing == CanvasEntityBinding::Missing(stable) && missing_label == format!("Missing(#{stable})"), "CDDU-03 missing slot did not retain and display the stable ID")?;

    undo(editor);
    select(editor, owner);
    let recovered = binding(editor).resolve(&editor.app.world).ok_or("CDDU-03 Undo did not reconnect the slot")?;
    let restored_label = author_label(&editor.tree(), &label);
    ensure(recovered != target && scene_record_id(&editor.app.world, recovered) == Some(stable)
        && restored_label == assigned_label && history(editor).undo_len() == before_delete, "CDDU-03 Undo did not restore the same stable target and slot label")?;

    let source = editor.entity(POTION);
    let original = editor.app.world.get::<UiImage>(source).ok_or("CDDU-03 source image missing")?.clone();
    select(editor, source);
    let mut fixes = Vec::new();
    for setup in ["disabled-image", "absent-image"] {
        if setup == "disabled-image" {
            editor.app.world.get_mut::<UiImage>(source).unwrap().raycast_target = false;
        } else {
            editor.app.world.entity_mut(source).remove::<UiImage>();
        }
        let hit_before = raycast(editor);
        ensure(hit_before != Some(source), format!("CDDU-03 {setup} source was already hittable"))?;
        let tree = author_reveal(editor, FIX);
        let click_rect = author_node(&tree, FIX).computed_rect;
        let before_fix = history(editor).undo_len();
        author_click(editor, FIX);
        let hit_after = raycast(editor);
        let image = editor.app.world.get::<UiImage>(source).ok_or("CDDU-03 fix did not provide an image")?;
        ensure(image.raycast_target && (setup != "disabled-image" || image.color == original.color) && hit_after == Some(source)
            && history(editor).undo_len() == before_fix + 1 && !super::has(editor, FIX), format!("CDDU-03 {setup} click did not repair the raycast in one transaction"))?;
        fixes.push(json!({"setup": setup, "button": FIX, "button_rect": bounds(click_rect), "canvas_sample": [200, 240],
            "before_hits_source": hit_before == Some(source), "after_hits_source": hit_after == Some(source), "source_id": scene_record_id(&editor.app.world, source),
            "undo_depth_before": before_fix, "undo_depth_after": history(editor).undo_len()}));
    }
    fs::write(out.join("cddu-03-authoring.json"), serde_json::to_vec_pretty(&json!({
        "slot": slot.id(), "target_id": stable, "before_label": assigned_label, "missing_label": missing_label, "undo_label": restored_label,
        "original_entity_bits": target.to_bits(), "undo_entity_bits": recovered.to_bits(), "raycast_repairs": fixes
    }))?)?;
    println!("CDDU-03 PASS: Missing(#{stable}), one Ctrl+Z reconnect, enable and add raycast graphic");
    Ok(())
}

fn raycast(editor: &mut Verification) -> Option<me_ecs::Entity> {
    let slot = UiRect { x: 0.0, y: 0.0, width: WIDE[0] as f32, height: WIDE[1] as f32 };
    let view = crate::game_input::sync_game_view(&mut editor.app, &editor.state, slot).1;
    me_ui_bridge::layout_frame(&mut editor.app.world, view).hit_test([200.0, 240.0]).map(|hit| hit.entity)
}

pub(super) fn workspace(editor: &mut Verification, out: &Path, geometry: Vec<Value>, keys: Vec<String>, offset_x: UiRect, offset_y: UiRect) -> VerifyResult {
    const FILE: &str = "cddu-12-author-workspace.png";
    const FIELD: &str = "CanvasEdit_DragChannel";
    let size = editor.dimensions;
    let tree = editor.tree();
    let body = author_node(&tree, "InspectorBody").computed_rect;
    let field = author_node(&tree, FIELD).computed_rect;
    ensure(size == [880, 640] && (body.width - 200.0).abs() <= 0.5 && editor.state.numeric_field.as_deref() == Some(FIELD)
        && contains(body, field), "CDDU-12 focused workspace does not match 880x640 / 200 px Inspector")?;
    let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let frame = editor.capture_tree(&tree, Some((&target, size)), &out.join(FILE))?;
    ensure([frame.width(), frame.height()] == size, "CDDU-12 PNG dimensions differ from authoring layout")?;
    fs::write(out.join("cddu-12-workspace.json"), serde_json::to_vec_pretty(&json!({
        "frame": FILE, "size": size, "frame_inspector_body": bounds(body), "frame_focused_field": FIELD, "frame_focused_rect": bounds(field),
        "focus": format!("{:?}", editor.state.focused_input), "gizmo": format!("{:?}", editor.state.gizmo_mode), "blocked_shortcuts": keys,
        "controls_measured_after_reveal": geometry, "preview_offset_rows": [bounds(offset_x), bounds(offset_y)]
    }))?)?;
    println!("CDDU-12 PASS: 880x640 author workspace, {:.1} px Inspector, 25 control rects and 8 focused shortcut checks", body.width);
    Ok(())
}

pub(super) fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn contains(outer: UiRect, inner: UiRect) -> bool {
    outer.contains(inner.x, inner.y) && outer.contains(inner.x + inner.width, inner.y + inner.height)
}
