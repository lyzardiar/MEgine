//! Native control replay for the Rig, Timeline and Scene authoring domains.

use super::*;
use crate::control_actions::inspect_asset;
use me_anim::{AnimationClip2D, TrackProperty2D, TrackValue2D};
use me_asset::{AssetMeta, SpriteRig2DAsset};
use me_render::SpriteSkin2D;
use me_scene::animation_2d::{AnimationPlayer2D, RuntimeAnimationTarget2D};
use winit::event::MouseScrollDelta;

fn edit_weight(editor: &mut Verification, value: &str) {
    reveal(editor, "Input_VtxWeight_4_0");
    field(editor, "Input_VtxWeight_4_0", value);
    editor.state.insp_scroll = 0.0;
}

pub(super) fn rig(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let path = project.join(PACK).join(RIG);
    let meta_path = AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(&meta_path)?;
    let original = fs::read(&path)?;
    inspect_asset(&mut editor.state, path.clone());
    editor.state.focus_panel = FocusPanel::Project;
    editor.state.insp_scroll = 0.0;
    let undo = undo_len(editor);

    reveal(editor, "Pick_RigJointParent_2");
    click(editor, "Pick_RigJointParent_2");
    let parents = editor.tree();
    assert!(parents.iter().any(|(_, node)| node.name == "RigParentPick_2_1"));
    assert!(!parents.iter().any(|(_, node)| node.name == "RigParentPick_2_2"));
    key(editor, KeyCode::Escape, ModifiersState::empty());
    for (id, value) in [("Input_RigBindScaleX_2", "0"), ("Pick_VtxJoint_4_1", "RigWeightPick_4_1_1")] {
        reveal(editor, id);
        if id.starts_with("Pick_") {
            click(editor, id);
            click(editor, value);
        } else { field(editor, id, value); }
        editor.state.insp_scroll = 0.0;
        click(editor, "Btn_RigSave");
        assert_eq!(fs::read(&path)?, original, "Rig save must reject {id}");
        editor.state.focus_panel = FocusPanel::Inspector;
        key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    }

    let evidence = output.join("ui-01-rig-inspector-and-block-save-1600x900.png");
    for weight in ["-0.1", "1.1"] {
        edit_weight(editor, weight);
        click(editor, "Btn_RigSave");
        assert_eq!(fs::read(&path)?, original, "Rig save must reject weight {weight}");
        editor.state.insp_scroll = 0.0;
        assert!(editor.tree().iter().any(|(_, node)| node.name.starts_with("RigAssetToolbar::diagnostic")));
    }
    let blocked = editor.capture(&evidence)?;
    click(editor, "Btn_RigNormalizeWeights");
    click(editor, "Btn_RigValidate");
    let normalized = editor.capture(&evidence)?;
    // Show the two actual Inspector renders in the same evidence image.
    let inspector = rect(&editor.tree(), "InspectorBody");
    let (x, y, w, h) = (inspector.x as u32, inspector.y as u32, inspector.width as u32, inspector.height as u32);
    let mut docked = normalized;
    image::imageops::replace(&mut docked, &image::imageops::crop_imm(&blocked, x, y, w, h).to_image(), i64::from(x - w - 12), i64::from(y));
    docked.save(&evidence)?;

    editor.state.focus_panel = FocusPanel::Inspector;
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    click(editor, "Btn_RigSave");
    assert_eq!(fs::read(&path)?, original, "Rig Undo restores the invalid draft");
    editor.state.insp_scroll = 0.0;
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    click(editor, "Btn_RigSave");
    let saved = SpriteRig2DAsset::load(&path)?;
    let influences = saved.mesh.vertices[4].influences;
    assert!((influences.iter().map(|weight| weight.weight).sum::<f32>() - 1.0).abs() < 1e-6);
    assert_ne!(fs::read(&path)?, original);
    assert_eq!(fs::read(&meta_path)?, original_meta);
    assert_eq!(undo_len(editor), undo);

    assert!(crate::control_actions::handle_unity_command("ProjCreate_SpriteRig2D", &mut editor.state, &mut editor.app, None));
    let created = editor.state.selected_asset.clone().unwrap();
    assert!(AssetMeta::sidecar_path(&created).is_file());
    assert_eq!(SpriteRig2DAsset::load(&created)?.skeleton.next_joint_id, 3);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    for id in ["Btn_RigAddJoint", "Btn_RigDelJoint_3", "Btn_RigAddJoint", "Btn_RigSave"] {
        reveal(editor, id);
        click(editor, id);
    }
    let skeleton = SpriteRig2DAsset::load(&created)?.skeleton;
    assert_eq!(skeleton.joints.iter().map(|joint| joint.id).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(skeleton.next_joint_id, 5);
    pass("SK-01", "paired creation, stable joint IDs, parent guard, save gates and normalization");
    pass("RIG-UNDO", "Rig Undo/Redo affected the draft and kept the scene transaction stack and sidecar intact");
    Ok(())
}

fn select_rig(editor: &mut Verification, id: &str) {
    reveal(editor, "Slot_Skin2dRig");
    click(editor, "Slot_Skin2dRig");
    click(editor, &format!("SkinRigPick_{id}"));
}

pub(super) fn persistence(editor: &mut Verification, project: &Path) -> VerifyResult {
    let rig_path = project.join(PACK).join(RIG);
    let clip_path = project.join(PACK).join(CLIP);
    let scene_path = project.join(PACK).join("scenes/Bend.mscene.ron");
    let sidecars: Vec<_> = [&rig_path, &clip_path, &scene_path].into_iter().map(|path| AssetMeta::sidecar_path(path)).collect();
    let identities = sidecars.iter().map(fs::read).collect::<Result<Vec<_>, _>>()?;
    let rig_guid = AssetMeta::read(&rig_path, &format!("{PACK}/{RIG}"), me_asset::ImporterKind::SpriteRig2D)?.guid;
    let arm = editor.entity(ARM);
    let owner = editor.entity(OWNER);
    let undo = undo_len(editor);
    select(editor, OWNER);
    reveal(editor, "OpenAddCompBtn");
    click(editor, "OpenAddCompBtn");
    click(editor, "MenuSub_comp-render-2d");
    click(editor, "AddComp_SpriteSkin2D");
    assert!(editor.app.world.get::<SpriteSkin2D>(owner).is_some());
    reveal(editor, "Btn_Skin2dAddSpriteRenderer");
    click(editor, "Btn_Skin2dAddSpriteRenderer");
    assert!(editor.app.world.get::<me_render::SpriteRenderer>(owner).is_some());
    editor.state.focus_panel = FocusPanel::Hierarchy;
    for _ in 0..2 { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
    assert!(editor.app.world.get::<SpriteSkin2D>(owner).is_none() && editor.app.world.get::<me_render::SpriteRenderer>(owner).is_none());
    assert_eq!(undo_len(editor), undo);
    select(editor, ARM);
    select_rig(editor, "None");
    assert!(editor.app.world.get::<SpriteSkin2D>(arm).unwrap().rig_guid.is_none());
    assert_eq!(undo_len(editor), undo + 1);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<SpriteSkin2D>(arm).unwrap().rig_guid, Some(rig_guid));
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<SpriteSkin2D>(arm).unwrap().rig_guid.is_none());
    layout(editor, 340.0, true, "project");
    editor.state.open_folder(rig_path.parent().unwrap().to_owned());
    let index = editor.state.project_items().iter().position(|entry| entry.path == rig_path).unwrap();
    let tree = editor.tree();
    let item = rect(&tree, &format!("ProjItem_{index}"));
    let target = rect(&tree, &format!("EntityRow_{}", arm.to_bits()));
    let center = |r: UiRect| [r.x + r.width * 0.5, r.y + r.height * 0.5];
    editor.pointer(center(item), winit::event::ElementState::Pressed);
    editor.move_cursor(center(target));
    editor.pointer(center(target), winit::event::ElementState::Released);
    assert_eq!(editor.app.world.get::<SpriteSkin2D>(arm).unwrap().rig_guid, Some(rig_guid));
    layout(editor, 340.0, true, "timeline");
    select(editor, ARM);
    reveal(editor, "SpriteDrawModePickBtn");
    click(editor, "SpriteDrawModePickBtn");
    click(editor, "CanvasPick_SpriteDrawModePickBtn_1");
    reveal(editor, "Btn_Skin2dSetSimpleMode");
    click(editor, "Btn_Skin2dSetSimpleMode");
    assert_eq!(editor.app.world.get::<me_render::SpriteRenderer>(arm).unwrap().draw_mode, me_base::SpriteDrawMode::Simple);
    pass("SK-02", "menu attach, SpriteRenderer repair, drag binding and Sliced conflict fix");

    select(editor, OWNER);
    let original = tl::clip(&editor.state).unwrap().clone();
    let scene_undo = undo_len(editor);
    click(editor, "Tl2dBoneKey_1_2_30");
    field(editor, "Input_Tl2dBone_2", "91");
    assert_ne!(tl::clip(&editor.state), Some(&original));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state), Some(&original));
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_ne!(tl::clip(&editor.state), Some(&original));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state), Some(&original));
    click(editor, "Tl2dBoneKey_1_2_30");
    key(editor, KeyCode::Delete, ModifiersState::empty());
    assert!(editor.app.world.get_entity(arm).is_ok());
    assert_ne!(tl::clip(&editor.state), Some(&original));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(tl::clip(&editor.state), Some(&original));
    assert_eq!(undo_len(editor), scene_undo);

    click(editor, "Tl2dTrack_Bone_1_2");
    for tick in [14, 15] {
        seek(editor, tick);
        key(editor, KeyCode::KeyK, ModifiersState::empty());
    }
    assert_eq!(forearm(editor).key_ticks(), [0, 14, 15, 30, 60]);
    click(editor, "Btn_Tl2dBoneResetBind");
    assert_eq!(forearm_angle(editor, 15), 0.0);
    for _ in 0..3 { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
    assert_eq!(tl::clip(&editor.state), Some(&original));

    for (tick, angle) in [(0, "179"), (30, "-179")] {
        click(editor, &format!("Tl2dBoneKey_1_2_{tick}"));
        field(editor, "Input_Tl2dBone_2", angle);
    }
    assert!((forearm_angle(editor, 15).abs() - 180.0).abs() < 1e-3);
    for _ in 0..2 { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
    assert_eq!(tl::clip(&editor.state), Some(&original));
    pass("SK-04", "distinct 14/15 integer keys, Reset to Bind, field edit, Undo and shortest-arc interpolation");

    click(editor, "Tl2dBoneKey_1_2_60");
    field(editor, "Input_Tl2dBone_2", "2");
    let authored = tl::clip(&editor.state).unwrap().clone();
    assert_ne!(authored, original);
    click(editor, "Btn_Tl2dSave");

    select(editor, ARM);
    key(editor, KeyCode::Delete, ModifiersState::empty());
    let owner = editor.entity(OWNER);
    assert!(matches!(editor.app.world.get::<AnimationPlayer2D>(owner).unwrap().bindings().get(&1), Some(RuntimeAnimationTarget2D::Missing(_))));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    let arm = editor.entity(ARM);
    let owner = editor.entity(OWNER);
    assert_eq!(tl::slot_target(&editor.app.world, owner, 1), Some(arm));
    assert_eq!(editor.app.world.get::<SpriteSkin2D>(arm).unwrap().rig_guid, Some(rig_guid));
    select(editor, OWNER);
    seek(editor, 30);
    assert_eq!(vertices(editor)?.as_array().map(Vec::len), Some(6));
    pass("SK-06", "Scene/Clip undo domains were independent and one Undo reconnected the revived entity and binding");

    key(editor, KeyCode::Digit4, ModifiersState::CONTROL);
    assert_eq!(editor.state.focus_panel, FocusPanel::Hierarchy);
    assert!(editor.state.scene_dirty);
    key(editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    open(editor, project, "Bend")?;
    let arm = editor.entity(ARM);
    let owner = editor.entity(OWNER);
    let restored = editor.app.world.get::<SpriteSkin2D>(arm).unwrap();
    assert_eq!((restored.rig_guid, restored.rig_path.as_str(), restored.enabled), (Some(rig_guid), format!("{PACK}/{RIG}").as_str(), true));
    assert_eq!(tl::slot_target(&editor.app.world, owner, 1), Some(arm));
    assert_eq!(tl::clip(&editor.state), Some(&authored));
    let (disk_clip, diagnostics) = AnimationClip2D::from_ron(&fs::read_to_string(&clip_path)?)?;
    assert!(diagnostics.is_empty());
    assert_eq!(disk_clip, authored);
    assert_eq!(sidecars.iter().map(fs::read).collect::<Result<Vec<_>, _>>()?, identities);
    // Restore the endpoint for the playback phases using the same Timeline controls.
    click(editor, "Tl2dBoneKey_1_2_60");
    field(editor, "Input_Tl2dBone_2", "0");
    assert_eq!(tl::clip(&editor.state), Some(&original));
    click(editor, "Btn_Tl2dSave");
    pass("SK-07", "Scene and changed Clip save/reopen preserved binding, bone keys and three sidecars byte-for-byte");
    Ok(())
}

fn forearm(editor: &Verification) -> &me_anim::TrackKind2D {
    &tl::clip(&editor.state).unwrap().tracks.iter().find(|track| track.slot == 1 && track.kind.property() == TrackProperty2D::BonePose2D(2)).unwrap().kind
}

fn forearm_angle(editor: &Verification, tick: u32) -> f32 {
    let Some(TrackValue2D::BonePose2D(pose)) = forearm(editor).sample_at_tick(f64::from(tick)) else { panic!("missing forearm pose at {tick}") };
    pose.rotation_deg
}

fn steps(editor: &Verification) -> u64 { editor.app.world.resource::<AnimationRuntime2D>().steps() }

fn assert_tick(editor: &mut Verification, tick: u32) {
    let owner = editor.entity(OWNER);
    assert_eq!(steps(editor), u64::from(tick));
    assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().tick, Some(f64::from(tick)));
}

pub(super) fn stop(editor: &mut Verification, project: &Path, output: &Path, samples: &mut serde_json::Map<String, Value>) -> VerifyResult {
    open(editor, project, "Bend")?;
    select(editor, ARM);
    reveal(editor, "Chk_Skin2dEnabled");
    click(editor, "Chk_Skin2dEnabled");
    click(editor, "Chk_Skin2dEnabled");
    select(editor, OWNER);
    click(editor, "Tl2dBoneKey_1_2_60");
    field(editor, "Input_Tl2dBone_2", "1");
    seek(editor, 15);
    let before = game(editor, SIZE)?;
    let pose = vertices(editor)?;
    let draft = tl::clip(&editor.state).unwrap().clone();
    let key_selection = editor.state.anim2d.selection;
    let restore = editor.state.anim2d.preview.unwrap();
    let undo = undo_len(editor);
    let redo = editor.app.world.resource::<TransactionLog>().redo_len();
    assert!(editor.state.scene_dirty && editor.state.anim2d.dirty() && !restore.playing);

    click(editor, "PlayButton");
    click(editor, "PauseButton");
    for tick in [0, 15, 30] {
        while steps(editor) < u64::from(tick) { click(editor, "StepButton"); }
        assert_tick(editor, tick);
        samples.insert(format!("play-f{tick}"), vertices(editor)?);
        let image = game(editor, SIZE)?;
        image.save(output.join(format!("Bend-f{tick}.png")))?;
        for _ in 0..3 { editor.app.tick_edit_only(); }
        assert_tick(editor, tick);
        assert_eq!(image, game(editor, SIZE)?);
    }

    click(editor, "PlayButton");
    assert!(!editor.state.is_playing);
    let arm = editor.entity(ARM);
    let owner = editor.entity(OWNER);
    assert!(editor.app.world.get::<SpriteSkinPose2D>(arm).is_none());
    assert_eq!(editor.state.selected, Some(owner));
    assert_eq!(editor.state.anim2d.selection, key_selection);
    assert_eq!(undo_len(editor), undo);
    assert_eq!(editor.app.world.resource::<TransactionLog>().redo_len(), redo);
    assert!(editor.state.scene_dirty && editor.state.anim2d.dirty());
    assert_eq!(tl::clip(&editor.state), Some(&draft));
    let preview = editor.state.anim2d.preview.unwrap();
    assert_eq!((preview.tick, preview.playing, preview.guid), (15, false, restore.guid));
    assert_eq!(vertices(editor)?, pose);
    assert_eq!(game(editor, SIZE)?, before);
    editor.capture(&output.join("ui-04-after-stop-restored-1024x720.png"))?;

    click(editor, "PlayButton");
    assert_tick(editor, 0);
    click(editor, "PlayButton");
    pass("SK-08", "Play F0, paused steps F15/F30, freeze, six Stop restores and repeat Play F0");
    Ok(())
}

fn no_overlap(a: UiRect, b: UiRect) -> bool {
    a.x + a.width <= b.x + 0.01 || b.x + b.width <= a.x + 0.01 || a.y + a.height <= b.y + 0.01 || b.y + b.height <= a.y + 0.01
}

pub(super) fn narrow(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    layout(editor, 200.0, false, "timeline");
    open(editor, project, "Bend")?;
    assert!(tl::clip(&editor.state).unwrap().tracks.iter().any(|track| track.kind.property() == TrackProperty2D::BonePose2D(2)));
    let timeline = editor.tree();
    let transport = rect(&timeline, "Tl2dTransport");
    let metadata = rect(&timeline, "Tl2dMetadata");
    assert!(metadata.y >= transport.y + transport.height);
    assert_eq!(rect(&timeline, "Tl2dRulerHeader").width, 144.0);
    if find_named_rect(&timeline, "Tl2dBoneKey_1_2_30").is_none() {
        let tracks = rect(&timeline, "Tl2dTracks");
        editor.move_cursor([tracks.x + tracks.width * 0.5, tracks.y + tracks.height * 0.5]);
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&timeline), &mut editor.state, &mut editor.app);
    }
    click(editor, "Tl2dBoneKey_1_2_30");
    let timeline = editor.tree();
    assert!(no_overlap(rect(&timeline, "Input_Tl2dBoneTick"), rect(&timeline, "Input_Tl2dBone_0")));

    select(editor, ARM);
    reveal(editor, "Slot_Skin2dRig");
    let tree = editor.tree();
    let bounds = rect(&tree, "InspectorBody");
    assert!((bounds.width - 200.0).abs() < 1.1, "Inspector width {}", bounds.width);
    let label = rect(&tree, "Skin2d::rigLabel");
    let slot = rect(&tree, "Slot_Skin2dRig");
    assert!(label.y + label.height <= slot.y && (slot.x - label.x).abs() < 1.0);
    let buttons = ["Slot_Skin2dRig", "Btn_Skin2dInspectRig", "Btn_Skin2dLocateRig"];
    for (i, id) in buttons.iter().enumerate() {
        let r = rect(&tree, id);
        assert!(r.x >= bounds.x && r.x + r.width <= bounds.x + bounds.width + 0.5);
        assert_eq!(hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), *id);
        for previous in &buttons[..i] { assert!(no_overlap(r, rect(&tree, previous))); }
    }
    editor.capture(&output.join("ui-05-narrow-880x640-200px-inspector.png"))?;
    pass("SK-12", "200 px Inspector, 144 px Timeline header, stacked fields and live pointer hit targets");
    Ok(())
}
