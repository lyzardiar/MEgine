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

pub(super) fn hierarchy_badges(editor: &mut Verification, entity: me_ecs::Entity, stage: &str, expected: &[&str]) -> Result<Value, Box<dyn std::error::Error>> {
    let tree = editor.tree();
    let row_id = format!("EntityRow_{}", entity.to_bits());
    let row = author_node(&tree, &row_id).computed_rect;
    let body = author_node(&tree, "HierarchyBody").computed_rect;
    let name = author_node(&tree, &format!("{row_id}::lbl")).computed_rect;
    let paint = me_ui::UiPainter::collect_with_text(&tree, &editor.gpu, &mut editor.compositor.glyph_atlas, &mut editor.compositor.text_engine);
    let mut boxes = Vec::new();
    let mut left = name.x + name.width;
    for label in ["DRAG", "DROP"] {
        let id = format!("{row_id}::Badge::{label}");
        let present = super::find_named_rect(&tree, &id).is_some();
        ensure(present == expected.contains(&label), format!("CDDU-02 {stage}: unexpected {label} presence ({present})"))?;
        if !present { continue; }
        let node = author_node(&tree, &id);
        let rect = node.computed_rect;
        let me_ui::WidgetKind::Label { text, font_size } = &node.kind else { return Err(format!("CDDU-02 {stage}: {label} is not a label").into()); };
        let [pl, _, pr, _] = node.style.padding_sides();
        let text_box = UiRect { x: rect.x + pl, width: rect.width - pl - pr, ..rect };
        let measured = editor.compositor.text_engine.measure_with(text, *font_size, node.style.font, 4096.0);
        ensure(text == label && rect.x >= left && contains(row, rect) && contains(body, rect) && measured.width <= text_box.width,
            format!("CDDU-02 {stage}: {label} clips or overlaps, row {row:?}, badge {rect:?}, text {text_box:?}, required width {}", measured.width))?;
        let mut glyphs = Vec::new();
        for quad in paint.text_quads.iter().filter(|quad| quad.color == node.style.text_color && row.contains(quad.bounds[0], quad.bounds[1])) {
            let [x, y, width, height] = quad.bounds;
            let glyph = UiRect { x, y, width, height };
            let [x, y, width, height] = quad.clip_rect;
            let clip = UiRect { x, y, width, height };
            ensure(contains(text_box, glyph) && contains(clip, glyph), format!("CDDU-02 {stage}: {label} glyph {glyph:?} clipped by {clip:?} or outside {text_box:?}"))?;
            glyphs.push(bounds(glyph));
        }
        ensure(glyphs.len() == label.len(), format!("CDDU-02 {stage}: {label} emitted {} of {} glyphs", glyphs.len(), label.len()))?;
        boxes.push(json!({"label": label, "badge": bounds(rect), "text_box": bounds(text_box), "glyphs": glyphs}));
        left = rect.x + rect.width;
    }
    Ok(json!({"stage": stage, "row": bounds(row), "name": bounds(name), "badges": boxes}))
}

fn click_gutter(editor: &mut Verification, id: &str) -> VerifyResult {
    let tree = editor.tree();
    let rect = super::find_named_rect(&tree, id).ok_or_else(|| format!("CDDU-02 missing gutter {id}"))?;
    let body = author_node(&tree, "HierarchyBody").computed_rect;
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    ensure(contains(body, rect), format!("CDDU-02 {id} outside Hierarchy {body:?}"))?;
    editor.move_cursor(point);
    let tree = editor.tree();
    ensure(super::find_named_rect(&tree, &format!("{id}::ic")).is_some()
        && crate::controls_ctx::hover_name(&tree, point[0], point[1]) == id,
        format!("CDDU-02 {id} has no visible, hittable icon after hover"))?;
    editor.click_position(point);
    Ok(())
}

pub(super) fn hierarchy_hits(editor: &mut Verification, entity: me_ecs::Entity) -> VerifyResult {
    let bits = entity.to_bits();
    let row = format!("EntityRow_{bits}");
    for label in ["DRAG", "DROP"] {
        editor.state.select_entity(None, &mut editor.app);
        editor.click(&format!("{row}::Badge::{label}"));
        ensure(editor.state.selected == Some(entity) && editor.state.focus_panel == crate::state::FocusPanel::Hierarchy,
            format!("CDDU-02 {label} click did not select its Hierarchy row"))?;
    }
    editor.state.select_entity(None, &mut editor.app);
    let eye = format!("HierVis_{bits}");
    click_gutter(editor, &eye)?;
    ensure(editor.state.hidden_entities.contains(&bits) && editor.state.selected.is_none(), "CDDU-02 eye click did not toggle visibility independently")?;
    click_gutter(editor, &eye)?;
    ensure(!editor.state.hidden_entities.contains(&bits), "CDDU-02 eye click did not restore visibility")?;
    let lock = format!("HierLock_{bits}");
    // Compact rows reserve one gutter for the eye until the entity is locked.
    let tree = editor.tree();
    let compact = super::find_named_rect(&tree, &lock).is_none();
    if compact {
        let body = author_node(&tree, "HierarchyBody").computed_rect;
        ensure(body.width < 200.0, "CDDU-02 missing picking lock in full-width Hierarchy")?;
        author_key(editor, KeyCode::Space, ModifiersState::SHIFT);
        ensure(editor.state.dock.maximized.as_ref().is_some_and(|tab| tab.id == "hierarchy"),
            "CDDU-02 Shift+Space did not maximize the Hierarchy")?;
    }
    click_gutter(editor, &lock)?;
    ensure(editor.state.locked_entities.contains(&bits) && editor.state.selected.is_none(), "CDDU-02 lock click did not toggle picking independently")?;
    if compact {
        author_key(editor, KeyCode::Space, ModifiersState::SHIFT);
        ensure(editor.state.dock.maximized.is_none(), "CDDU-02 Shift+Space did not restore the compact Hierarchy")?;
    }
    click_gutter(editor, &lock)?;
    ensure(!editor.state.locked_entities.contains(&bits), "CDDU-02 lock click did not restore picking")?;
    select(editor, entity);
    Ok(())
}

pub(super) fn hierarchy_frame(editor: &mut Verification, out: &Path, stages: Vec<Value>) -> VerifyResult {
    const FILE: &str = "cddu-02-hierarchy-880x640.png";
    let size = editor.dimensions;
    ensure(size == [880, 640], "CDDU-02 frame must be 880x640")?;
    let tree = editor.tree();
    let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let frame = editor.capture_tree(&tree, Some((&target, size)), &out.join(FILE))?;
    ensure([frame.width(), frame.height()] == size, "CDDU-02 PNG dimensions differ from layout")?;
    fs::write(out.join("cddu-02-hierarchy.json"), serde_json::to_vec_pretty(&json!({
        "frame": FILE, "size": size, "stages": stages, "clicks": ["DRAG selects row", "DROP selects row", "visibility toggles twice", "picking lock toggles twice"]
    }))?)?;
    Ok(())
}
