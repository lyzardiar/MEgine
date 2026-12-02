//! SM-07 witnesses from the same Editor Game session as the Mixed click replay.

use super::{Editor, Result, replay_inputs, require, write_ron};
use crate::headless_frame_debugger::pixel_delta;
use image::RgbaImage;
use me_ecs::{Entity, ParentEntity, SiblingIndex, World};
use me_platform::MouseButton::Left;
use me_render::frame_debugger::{CANVAS_STENCIL_PALETTE, FrameCaptureReport, FrozenFrameSession, InspectAttachmentKind, PreviewOptions};
use me_scene::{DropdownOption, RectMask2D, RectTransform, SceneName, UiButton, UiDropdown, UiImage, UiOutline, UiShadow};
use me_ui::{UiRect, UiTree, pointer::PointerAction};
use me_ui_bridge::{CanvasRuntime, canvas_replay::CanvasEvent};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn verify(editor: &mut Editor, mut slot: UiRect, tree: &mut UiTree, capture: &mut FrozenFrameSession, game: &RgbaImage, output: &Path) -> Result {
    let (outer, inner, child) = {
        let world = &mut editor.app.world;
        (named(world, "CanvasMaskOuter")?, named(world, "CanvasMaskInner")?, named(world, "CanvasMaskEffects")?)
    };
    let stencil = verify_stencil(editor, capture, game, [outer, inner, child])?;
    editor.app.world.get_mut::<UiShadow>(child).ok_or("Mixed shadow missing")?.enabled = false;
    editor.app.world.get_mut::<UiOutline>(child).ok_or("Mixed outline missing")?.enabled = false;
    let off = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
    let controls = canvas_steps(off.report());
    require(controls.len() == 5 && (controls[0].1, controls[1].1, controls[2].1, controls[3].1, controls[4].1)
        == ("canvas_mask_push", "canvas_mask_push", "canvas_masked_draw", "canvas_mask_pop", "canvas_mask_pop")
        && controls[2].2 == 2 && controls[2].3 == 0 && source_is(off.report(), controls[2].0, child),
        format!("effects-off removed more than the effects batch: {controls:?}"))?;
    require_world_mask(off.report())?;
    write_ron(&output.join("effects-off.ron"), off.report())?;
    let invalidation = verify_invalidation(editor, &mut slot, tree, [outer, inner, child], output)?;
    let receipt = json!({"size": [game.width(), game.height()], "im12": stencil, "effects_off_rows": controls, "im06": invalidation});
    fs::write(output.join("mixed-mask.json"), serde_json::to_string_pretty(&receipt)?)?;
    Ok(())
}

fn verify_stencil(editor: &mut Editor, capture: &mut FrozenFrameSession, game: &RgbaImage, [outer, inner, child]: [Entity; 3]) -> Result<Value> {
    let rows = canvas_steps(capture.report());
    let shape: Vec<_> = rows.iter().map(|&(_, stage, reference, write)| (stage, reference, write)).collect();
    require(shape == [("canvas_mask_push", 0, 255), ("canvas_mask_push", 1, 255), ("canvas_masked_draw", 2, 0),
        ("canvas_masked_draw", 2, 0), ("canvas_mask_pop", 2, 255), ("canvas_mask_pop", 1, 255)], format!("unexpected Mixed stencil rows: {rows:?}"))?;
    let [push1, push2, effect, draw, pop2, pop1] = std::array::from_fn(|i| rows[i].0);
    let rows = json!(rows);
    require(push1 > 0 && [(push1, outer), (push2, inner), (draw, child), (pop2, inner), (pop1, outer)].into_iter()
        .all(|(step, owner)| source_is(capture.report(), step, owner)), "unexpected Mixed stencil source entities")?;
    let attachment = capture.report().canvas_mask_stencil().ok_or("Mixed Canvas stencil attachment missing")?;
    require(attachment.format == "Stencil8" && attachment.clear == Some(0) && attachment.stored, "unexpected Mixed Canvas stencil attachment")?;
    require_world_mask(capture.report())?;

    let [x, y] = point(game.width(), [236, 40]);
    let [hx, hy] = point(game.width(), [244, 50]);
    let mut depths = Vec::new();
    let mut color_changes = Vec::new();
    let mut previous_color = read(editor, capture, push1 - 1, InspectAttachmentKind::Color0)?;
    let mut pushed = None;
    for (step, depth) in [(push1, 1), (push2, 2), (effect, 2), (draw, 2), (pop2, 1), (pop1, 0)] {
        let stencil = read(editor, capture, step, InspectAttachmentKind::Stencil)?;
        require(stencil.get_pixel(x, y).0 == stencil_color(depth) && stencil.get_pixel(hx, hy).0 == stencil_color(0),
            format!("step {step}: unexpected intersection or hole stencil depth, expected {depth}/0"))?;
        if step == push2 { pushed = Some(stencil); }
        else if step == effect || step == draw { require(stencil == *pushed.as_ref().ok_or("inner stencil witness missing")?, format!("draw {step} changed stencil pixels"))?; }
        depths.push(depth);
        let color = read(editor, capture, step, InspectAttachmentKind::Color0)?;
        color_changes.push(pixel_delta(&previous_color, &color)?.0);
        previous_color = color;
    }
    let [push1_color, push2_color, effect_color, draw_color, pop2_color, pop1_color] = <[usize; 6]>::try_from(color_changes.as_slice())?;
    require(push1_color == 0 && push2_color == 0 && effect_color > 0 && draw_color > 0 && pop2_color == 0 && pop1_color == 0,
        format!("unexpected Mixed Color0 deltas: {color_changes:?}"))?;
    let last = capture.last_step();
    let final_stencil = read(editor, capture, last, InspectAttachmentKind::Stencil)?;
    let final_nonzero = final_stencil.pixels().filter(|pixel| pixel.0 != stencil_color(0)).count();
    let final_color = read(editor, capture, last, InspectAttachmentKind::Color0)?;
    let replay_delta = pixel_delta(game, &final_color)?;
    require(final_nonzero == 0 && replay_delta.0 == 0, format!("Mixed final stencil nonzero={final_nonzero}, replay delta={replay_delta:?}"))?;
    Ok(json!({"rows": rows, "intersection": [x, y], "hole": [hx, hy], "depths": depths, "hole_depth": 0,
        "color_changed_pixels": color_changes, "draw_stencil_changed_pixels": [0, 0], "final_nonzero": final_nonzero, "game_replay_diff_pixels": replay_delta.0}))
}

fn verify_invalidation(editor: &mut Editor, slot: &mut UiRect, tree: &mut UiTree, [outer, inner, child]: [Entity; 3], output: &Path) -> Result<Value> {
    let world = &mut editor.app.world;
    let canvas = world.get::<ParentEntity>(outer).ok_or("Mixed Canvas missing")?.0;
    let outer_rect = *world.get::<RectTransform>(outer).ok_or("Mixed outer rect missing")?;
    let outer_clip = world.spawn((outer_rect, ParentEntity(canvas), SiblingIndex(1), RectMask2D { padding: [0.0, 0.0, 0.0, 2.0], ..Default::default() })).id();
    let local_rect = RectTransform { anchored_position: [0.0; 2], ..outer_rect };
    let inner_clip = world.spawn((local_rect, ParentEntity(outer), RectMask2D { padding: [0.0, 6.0, 0.0, 0.0], ..Default::default() })).id();
    let under = world.spawn((outer_rect, ParentEntity(canvas), SiblingIndex(0), SceneName("MixedUnderlay".into()), UiImage::default(), UiButton::default())).id();
    world.entity_mut(outer).insert((ParentEntity(outer_clip), local_rect));
    world.entity_mut(inner).insert(ParentEntity(inner_clip));
    world.get_mut::<RectTransform>(inner).unwrap().anchored_position[0] = 16.0;
    // Invisible mask graphics must let the underlay receive points rejected by a deeper layer.
    for mask in [outer, inner] { world.get_mut::<UiImage>(mask).unwrap().raycast_target = false; }
    world.entity_mut(child).insert(UiDropdown { options: (0..7).map(|i| DropdownOption { text: format!("Option {i}"), ..Default::default() }).collect(), ..Default::default() });
    editor.app.tick_edit_only();
    editor.state.sync_game_slot(&mut editor.app, *slot);

    let physical = |sample| point(slot.width as u32, sample).map(|axis| axis as f32);
    let pass = physical([246, 40]);
    let cuts = [[246, 33], [246, 50], [246, 69], [253, 50]].map(physical);
    for (index, sample) in cuts.into_iter().enumerate() {
        click(editor, slot, tree, sample)?;
        let rt = editor.app.world.resource::<CanvasRuntime>();
        require(rt.click_count(under) == index as u32 + 1 && rt.open_dropdown().is_none(), format!("Mixed clip {} did not pass through at {sample:?}: hit {:?}, underlay clicks {}", index + 1, editor.state.game_input.last_hit, rt.click_count(under)))?;
    }
    click(editor, slot, tree, pass)?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(runtime.frame().node(child).is_some_and(|node| node.stencil_depth() == 2), "Mixed Dropdown is outside the two image-mask layers")?;
    let popup = runtime.open_dropdown().filter(|popup| popup.host.entity == child).ok_or("Mixed Dropdown did not open in the intersection")?;
    let (index, outside) = popup.layout.visible_items(popup.scroll_offset).filter(|&index| index != 0).find_map(|index| {
        let row = popup.layout.row(index, popup.scroll_offset);
        let sample = runtime.frame().project_plane(popup.host.canvas, std::array::from_fn(|axis| (row.min[axis] + row.max[axis]) * 0.5))?;
        runtime.frame().window_to_local(child, sample).is_some_and(|point| !point.in_clip).then_some((index, sample))
    }).ok_or("Mixed Dropdown has no option outside ancestor clip")?;
    let width = slot.width as u32;
    let mut popup_capture = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, *slot)?;
    require_world_mask(popup_capture.report())?;
    let popup_last = popup_capture.last_step();
    let popup_color = read(editor, &mut popup_capture, popup_last, InspectAttachmentKind::Color0)?;
    let popup_stencil = read(editor, &mut popup_capture, popup_last, InspectAttachmentKind::Stencil)?;
    let [px, py] = outside.map(|axis| axis as u32);
    require(popup_stencil.get_pixel(px, py).0 == stencil_color(0), "Mixed outside popup option was drawn at nonzero stencil depth")?;
    click(editor, slot, tree, outside)?;
    require(editor.app.world.get::<UiDropdown>(child).is_some_and(|control| control.value == index as i32), "Mixed outside option did not receive the click")?;
    let closed_color = editor.compositor.capture_game(&mut editor.app, &mut editor.state, *slot)?;
    require(closed_color.get_pixel(px, py) != popup_color.get_pixel(px, py), "Mixed outside option had no Color0 contribution")?;
    click(editor, slot, tree, pass)?;
    require(editor.app.world.resource::<CanvasRuntime>().open_dropdown().is_some(), "Mixed Dropdown could not reopen")?;

    let value_events = |editor: &Editor| editor.state.console_logs.iter().filter(|row| row.message.starts_with("Canvas dropdown: entity=\"CanvasMaskEffects\"")).count();
    let before = value_events(editor);
    require(before == 1, "Mixed outside option did not dispatch exactly one value event")?;
    editor.app.world.get_mut::<RectMask2D>(outer_clip).unwrap().padding[0] = 40.0;
    editor.state.sync_game_slot(&mut editor.app, *slot);
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(runtime.open_dropdown().is_none() && runtime.frame().clipped_screen_rect(child).is_none(), "cropping Mixed to empty retained the host or popup")?;
    click(editor, slot, tree, outside)?;
    require(value_events(editor) == before && editor.app.world.get::<UiDropdown>(child).is_some_and(|control| control.value == index as i32),
        "Mixed cropped popup dispatched a value event")?;
    let clipped = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, *slot)?;
    require_world_mask(clipped.report())?;
    require(clipped.report().canvas_mask_stencil().is_none() && canvas_steps(clipped.report()).is_empty(), "cropped Mixed subtree left Canvas stencil draws")?;
    write_ron(&output.join("cropped.ron"), clipped.report())?;
    Ok(json!({"target_width": width, "cut_samples": cuts, "underlay_clicks": 4, "intersection": pass, "outside_popup_sample": outside,
        "outside_popup_depth": 0, "selected_index": index, "crop_closed_same_layout": true, "crop_value_events": value_events(editor) - before}))
}

fn click(editor: &mut Editor, slot: &mut UiRect, tree: &mut UiTree, point: [f32; 2]) -> Result {
    replay_inputs(editor, slot, tree, vec![CanvasEvent::Pointer(PointerAction::Press(Left), Some(point)), CanvasEvent::Pointer(PointerAction::Release(Left), Some(point))])?;
    Ok(())
}

fn read(editor: &mut Editor, capture: &mut FrozenFrameSession, step: u32, attachment: InspectAttachmentKind) -> Result<RgbaImage> {
    capture.replay(&editor.gpu, &mut editor.compositor.scene_renderer, None, step as usize, PreviewOptions { attachment, ..Default::default() })?;
    require(capture.preview().attachment() == Some(attachment), format!("step {step} did not replay {attachment:?}"))?;
    let [width, height] = capture.report().target_size;
    RgbaImage::from_raw(width, height, capture.preview().read_rgba8(&editor.gpu)?).ok_or_else(|| "invalid Mixed replay readback size".into())
}

fn canvas_steps(report: &FrameCaptureReport) -> Vec<(u32, &str, u8, u8)> {
    report.events.iter().filter(|event| event.stage_tag.starts_with("canvas_mask")).map(|event| {
        (event.event_id, event.stage_tag.as_str(), event.state.stencil_reference.unwrap_or(u8::MAX), event.state.stencil_write_mask.unwrap_or(1))
    }).collect()
}

fn source_is(report: &FrameCaptureReport, step: u32, owner: Entity) -> bool {
    report.events[step as usize].quad_sources.iter().any(|span| span.entity_bits == owner.to_bits())
}

fn require_world_mask(report: &FrameCaptureReport) -> Result {
    require(report.events.iter().any(|event| event.stage_tag == "world_sprite_mask_establish"), "same-frame World Sprite Mask pass missing")
}

fn named(world: &mut World, label: &str) -> Result<Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, name)| (name.0 == label).then_some(entity)).ok_or_else(|| format!("Mixed entity {label} missing").into())
}

fn point(width: u32, sample: [u32; 2]) -> [u32; 2] { sample.map(|axis| if width == 640 { 2 * axis + 1 } else { axis }) }

fn stencil_color(depth: usize) -> [u8; 4] {
    let [_, r, g, b] = CANVAS_STENCIL_PALETTE[depth].to_be_bytes();
    [r, g, b, 255]
}
