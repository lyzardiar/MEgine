use super::*;
use me_vfx::{FlipbookStartPhase2D as Phase, FlipbookWrap2D as Wrap, ParticleFlipbookFrame2D as Frame, ParticleFlipbookMode2D as Mode};

fn press(editor: &mut Editor, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None), "{id}");
}

fn choose(editor: &mut Editor, field: &str, value: &str) {
    press(editor, field);
    press(editor, &format!("CanvasPick_{field}_{value}"));
}

#[test]
fn flipbook_options_and_empty_slot_dispatch_are_undoable_and_owner_bound() {
    let (mut ed, _, _project) = flipbook_sprite();
    let mut value = ParticleSystem2D::default();
    value.flipbook.enabled = true;
    value.flipbook.frames = vec![Frame::default()];
    let owner = ed.attach_fixture(value.clone());
    choose(&mut ed, "Particle2DFlipbookMode", "1");
    assert_eq!(ed.settings().flipbook.mode, Mode::FixedFps { fps: 30.0 });
    choose(&mut ed, "Particle2DFlipbookWrap", "1");
    assert_eq!(ed.settings().flipbook.wrap, Wrap::Clamp);
    choose(&mut ed, "Particle2DFlipbookStartPhase", "1");
    assert_eq!(ed.settings().flipbook.start_phase, Phase::RandomFrame);
    choose(&mut ed, "Particle2DFlipbookStartPhase", "0");
    assert_eq!(ed.settings().flipbook.start_phase, Phase::FixedFrame(0));
    let before = ed.history().0;
    choose(&mut ed, flipbook_actions::ADD, "none");
    assert_eq!(ed.settings().flipbook.frames, [Frame::default(), Frame::default()]);
    assert_eq!(ed.history().0, before + 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.settings().flipbook.frames, [Frame::default()]);
    ed.state.redo(&mut ed.app).unwrap();
    let other = ed.app.world.spawn((me_ecs::LocalTransform::IDENTITY, value)).id();
    press(&mut ed, flipbook_actions::ADD);
    ed.state.select_entity(Some(other), &ed.app);
    press(&mut ed, "CanvasPick_Particle2DFlipbookAddFrame_none");
    assert_eq!(ed.app.world.get::<ParticleSystem2D>(other).unwrap().flipbook.frames.len(), 1);
    assert_eq!(ed.app.world.get::<ParticleSystem2D>(owner).unwrap().flipbook.frames.len(), 2);
    assert_eq!(ed.history().0, before + 1);
}

#[test]
fn flipbook_sprite_pages_exclude_offscreen_choices_and_rebind_requires_a_sprite() {
    let (mut ed, source, _project) = flipbook_sprite();
    let mut meta = crate::canvas_preview::asset_meta(&source).unwrap();
    let slice = meta.sprite.slices[0].clone();
    meta.sprite.slices = (1..=18).map(|id| me_asset::SpriteSlice { id, name: format!("Frame {id}"), ..slice.clone() }).collect();
    meta.sprite.next_slice_id = 19;
    meta.write(&source).unwrap();
    ed.state.refresh_assets();
    ed.attach_fixture(ParticleSystem2D::default());
    let field = flipbook_actions::ADD;
    let asset = ed.state.asset_index.iter().position(|row| row.path == source).unwrap();
    let choice = format!("CanvasPick_{field}_{asset}-18");
    let visible = |ed: &Editor, id: &str| picker_entries(&ed.state, &ed.app, field).unwrap().iter()
        .any(|row| matches!(row, MenuEntry::Item { id: key, enabled: true, .. } if key == id));
    press(&mut ed, field);
    let count = ed.history().0;
    assert!(visible(&ed, "CanvasPickerNext") && !visible(&ed, &choice));
    press(&mut ed, &choice);
    assert_eq!(ed.history().0, count);
    press(&mut ed, "CanvasPickerNext");
    assert!(visible(&ed, "CanvasPickerPrevious") && visible(&ed, &choice));
    press(&mut ed, "CanvasPickerPrevious");
    assert_eq!(ed.state.canvas_picker_page, 0);
    press(&mut ed, "CanvasPickerNext");
    press(&mut ed, &choice);
    let bound = ed.settings().flipbook.frames[0].clone();
    assert_eq!((bound.sprite_guid, bound.sprite_slice_id), (Some(meta.guid), 18));
    assert_eq!(ed.history().0, count + 1);
    std::fs::remove_file(&source).unwrap();
    ed.state.refresh_assets();
    let rebind = "Particle2DFlipbookRebind_0";
    press(&mut ed, rebind);
    let rows = picker_entries(&ed.state, &ed.app, rebind).unwrap();
    assert!(matches!(rows.as_slice(), [MenuEntry::Item { id, enabled: false, .. }] if id == "Particle2DFlipbookNoSprites"));
    press(&mut ed, "Particle2DFlipbookNoSprites");
    press(&mut ed, "CanvasPick_Particle2DFlipbookRebind_0_none");
    assert_eq!(ed.settings().flipbook.frames, [bound]);
    assert_eq!(ed.history().0, count + 1);
}
