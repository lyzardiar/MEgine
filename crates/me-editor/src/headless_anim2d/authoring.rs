//! Focused acceptance of authoring transactions that go beyond the fixed-frame cases.
use super::*;
use me_anim::anim2d::{TrackProperty2D, TrackValue2D};
use winit::event::ElementState;

pub(super) fn verify(editor: &mut Verification, project: &Path, ui: &Path) -> VerifyResult {
    let owner = editor.entity("Animation");
    let sprite = editor.entity("Sprite");
    let panel = editor.entity("Panel Renamed");
    editor.state.select_entity(Some(owner), &editor.app);
    editor.state.reparent_entity(sprite, Some(owner), &mut editor.app);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    press(editor, KeyCode::KeyD, ModifiersState::CONTROL);
    let copy = editor.state.selected.unwrap();
    let cloned = tl::slot_target(&editor.app.world, copy, 1).unwrap();
    assert_ne!(cloned, sprite);
    assert_eq!(editor.app.world.get::<me_ecs::ParentEntity>(cloned).unwrap().0, copy);
    assert_binding(editor, copy, 2, panel);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get_entity(copy).is_err());
    select(editor, "Animation");

    let author_undo = editor.app.world.resource::<TransactionLog>().undo_len();
    let original = tl::clip(&editor.state).unwrap().clone();
    let tree = editor.tree();
    let from = find_named_rect(&tree, "Tl2dStepKey_0_14").unwrap();
    let ruler = find_named_rect(&tree, "Timeline2dRuler").unwrap();
    let point = [from.x + 2.0, from.y + from.height * 0.5];
    editor.pointer(point, ElementState::Pressed);
    let moved = [point[0] + ruler.width / original.duration_ticks as f32, point[1]];
    editor.move_cursor(moved);
    assert_eq!(editor.state.anim2d.dragged_tick, Some(15));
    editor.pointer(moved, ElementState::Released);
    assert_eq!(tl::clip(&editor.state).unwrap().tracks[0].kind.key_ticks(), [0, 15, 30, 45, 60]);
    assert_eq!(slice(editor, 0, 15), 3);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state), Some(&original));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), author_undo);

    seek(editor, 15);
    click(editor, "Btn_Tl2dAutoKey");
    select(editor, "Panel Renamed");
    let before = *editor.app.world.get::<RectTransform>(panel).unwrap();
    click(editor, "CanvasEdit_RectPosX");
    editor.controls.handle_ime_commit("48", &mut editor.state);
    press(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.app.world.get::<RectTransform>(panel), Some(&before));
    let clip = tl::clip(&editor.state).unwrap();
    assert!(matches!(clip.tracks.iter().find(|t| t.kind.property() == TrackProperty2D::AnchoredPosition).unwrap().kind.sample_at_tick(15.0),
        Some(TrackValue2D::AnchoredPosition([48.0, 0.0]))));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), author_undo);
    click(editor, "Btn_Tl2dAutoKey");
    click(editor, "CanvasEdit_RectPosX");
    editor.controls.handle_ime_commit("6", &mut editor.state);
    press(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.app.world.get::<RectTransform>(panel).unwrap().anchored_position[0], 6.0);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), author_undo + 1);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    select(editor, "Animation");
    editor.state.focus_panel = FocusPanel::Timeline;
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state), Some(&original));

    let first = project.join(PACK).join("Animations/NewAnimation2D.anim2d.ron");
    editor.state.selected_asset = Some(first.clone());
    editor.state.focus_panel = FocusPanel::Project;
    press(editor, KeyCode::F2, ModifiersState::empty());
    editor.state.asset_rename_draft = "EditorAuthoring".into();
    press(editor, KeyCode::Enter, ModifiersState::empty());
    let path = first.with_file_name("EditorAuthoring.anim2d.ron");
    assert!(path.is_file());
    editor.state.open_asset(&path, &mut editor.app, None);
    click(editor, "Btn_Tl2dSlotTrack_1");
    click(editor, "Anim2dAddTrack_1_0");
    let menu = editor.tree();
    assert_eq!(tl::clip(&editor.state).unwrap().tracks.len(), 1);
    assert!(find_named_rect(&menu, "Tl2dTrack_0").is_some());
    click(editor, "Btn_Tl2dAddKey");
    let thumbnail = find_named_rect(&editor.tree(), "Tl2dPickSlice_7::thumbnail").unwrap();
    let picker = editor.capture(&ui.join("slice-picker-1600x900.png"))?;
    pixel(&picker, [(thumbnail.x + thumbnail.width * 0.5) as u32, (thumbnail.y + thumbnail.height * 0.5) as u32], [0,255,0]);
    click(editor, "Tl2dPickSlice_0");
    assert_eq!(slice(editor, 0, 0), 0);
    seek(editor, 15);
    click(editor, "Btn_Tl2dAddKey");
    click(editor, "Btn_Tl2dBatchAppendSlices");
    let clip = tl::clip(&editor.state).unwrap();
    assert_eq!(clip.duration_ticks, 75);
    assert_eq!(clip.tracks[0].kind.key_ticks(), [0, 15, 30, 45, 60, 75]);
    for (tick, id) in [(15,3), (30,7), (45,11), (60,19), (75,23)] { assert_eq!(slice(editor, 0, tick), id); }
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state).unwrap().tracks[0].kind.key_ticks(), [0]);

    for kind in 0..tl::PROPERTIES.len() { cmd(editor, &format!("Anim2dAddTrack_1_{kind}")); }
    let clip = tl::clip(&editor.state).unwrap();
    assert_eq!(clip.tracks.iter().map(|track| track.kind.property()).collect::<Vec<_>>(), tl::PROPERTIES);
    open(editor, &project.join(LOOP))?;
    println!("AN-03/04/05/06/10: Ctrl+D remap, built-in properties and duplicate guard, drag replace Undo, real picker thumbnail, #0/batch, Auto-Key separation");
    Ok(())
}

fn slice(editor: &Verification, track: usize, tick: u32) -> u32 {
    let value = tl::clip(&editor.state).unwrap().tracks[track].kind.sample_at_tick(f64::from(tick));
    let Some(TrackValue2D::SpriteFrame(frame)) = value else { panic!("no Sprite key at {tick}") };
    frame.sprite_slice_id
}


pub(super) fn verify_controller_asset(editor: &mut Verification, project: &Path) -> VerifyResult {
    let path = project.join(PACK).join("Animations/Animation.controller.ron");
    let meta = std::fs::read(AssetMeta::sidecar_path(&path))?;
    let original: AnimatorController = ron::from_str(&std::fs::read_to_string(&path)?)?;
    click(editor, "Slot_AnimStateMotion2D");
    click(editor, "Anim2dMotion_Slot_AnimStateMotion2D_none");
    let selected = crate::inspector_anim2d::controller(&editor.state, &editor.app).unwrap();
    assert!(selected.states[0].motion_2d.is_none());
    assert_eq!(selected.states[0].motion, original.states[0].motion);
    press(editor, KeyCode::KeyS, ModifiersState::CONTROL);
    let saved: AnimatorController = ron::from_str(&std::fs::read_to_string(&path)?)?;
    assert!(saved.states[0].motion_2d.is_none());
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    press(editor, KeyCode::KeyS, ModifiersState::CONTROL);
    let restored: AnimatorController = ron::from_str(&std::fs::read_to_string(&path)?)?;
    assert_eq!(restored.states[0].motion_2d, original.states[0].motion_2d);
    assert_eq!(std::fs::read(AssetMeta::sidecar_path(&path))?, meta);
    Ok(())
}
