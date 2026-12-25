use super::*;
use crate::state::FocusPanel;
use me_render::sprite_ik::{IkFault2D, RuntimeIkTargetBinding, SpriteIkReadout2D};
use me_scene::{animation_2d::AnimationRuntime2D, scene_record_id};

pub(super) fn delete(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K5_TargetLifecycle")?;
    preview(ed, 15)?;
    angles(ed, host, &[90.0, 0.0])?;
    pixels(ed, &[([156, 76], [255, 0, 0]), ([160, 58], [0, 255, 255]), ([168, 94], [0, 0, 0]), ([180, 76], [0, 0, 0])])?;
    let mut removed = target(ed, host);
    let id = scene_record_id(&ed.app.world, removed).ok_or("target has no stable ID")?;
    expand_ik(ed)?;
    ensure(label_under(&ed.tree(), SLOT, &format!("IkTarget (#{id})")), "initial target slot label missing")?;
    seek(ed, 30)?;
    select(ed, removed)?;
    let undo = history(ed).0;
    let log_start = ed.state.console_logs.len();
    evidence.state(ed, host, "before_delete")?;
    evidence.write("key", serde_json::json!("Delete"))?;
    key(ed, KeyCode::Delete, PLAIN);
    for attempt in 0..3 {
        ensure(ed.app.world.get_entity(removed).is_err() && history(ed).0 == undo + 1, "Hierarchy Delete/Redo did not remove target in one transaction")?;
        ensure(missing_count(ed, host) == 1, "edit readout did not report one TargetMissing on the event frame")?;
        angles(ed, host, &[0.0, 90.0])?;
        pixels(ed, &[([168, 94], [255, 0, 0]), ([180, 76], [0, 255, 255]), ([185, 76], [0, 255, 255]), ([156, 76], [0, 0, 0]), ([160, 58], [0, 0, 0])])?;
        let fallback = geometry(ed, host)?.joints;
        ensure(fallback[0].rotation_deg.to_bits() == 0.0_f32.to_bits() && fallback[1].rotation_deg.to_bits() == 90.0_f32.to_bits(), "missing target fallback differs from AnimatedPose2D at the bit level")?;
        select(ed, host)?;
        expand_ik(ed)?;
        let tree = ed.tree();
        ensure(label_under(&tree, SLOT, &format!("Missing (#{id})")) && find_named_rect(&tree, "Banner_IkTargetMissing_1").is_some()
            && find_named_rect(&tree, TARGET).is_none() && tree.iter().any(|(_, n)| n.name == "scene_view::ik2d_badge::text"
                && n.style.text_color == crate::theme_ext::hex(0xF04D58)
                && matches!(&n.kind, WidgetKind::Label { text, .. } if text == &format!("⊗ Target #{id} Missing"))),
            "missing target UI did not refresh in edit mode")?;
        for _ in 0..3 { ed.app.tick_edit_only(); ed.tree(); }
        let warnings = ed.state.console_logs.iter().skip(log_start).filter(|log| log.level == "WARN" && log.message.contains("TargetMissing")).count();
        ensure(warnings == 1, format!("expected one deduplicated TargetMissing console warning, got {warnings}"))?;
        evidence.state(ed, host, &format!("missing-{attempt}"))?;
        if attempt == 0 {
            evidence.frame(ed, "missing-scene", "scene_view")?;
            reveal(ed, "Banner_IkTargetMissing_1")?;
            evidence.frame(ed, "missing-inspector", "InspectorBody")?;
        }

        evidence.undo(ed)?;
        let restored = target(ed, host);
        ensure(restored != removed && scene_record_id(&ed.app.world, restored) == Some(id) && history(ed).0 == undo
            && ik(ed, host).solvers[0].target == RuntimeIkTargetBinding::Entity { entity: restored, stable_id: id }, "Undo did not restore a fresh generation and stable binding")?;
        ensure(missing_count(ed, host) == 0, "Undo left a TargetMissing readout on the event frame")?;
        angles(ed, host, &[90.0, 0.0])?;
        pixels(ed, &[([156, 76], [255, 0, 0]), ([160, 58], [0, 255, 255])])?;
        evidence.state(ed, host, &format!("undo-selection-{attempt}"))?;
        ensure(ed.state.selected == Some(restored), "Undo did not restore selection to the recreated target")?;
        let tree = ed.tree();
        ensure(!label_under(&tree, "scene_view", &format!("Target #{id} Missing")) && find_named_rect(&tree, TARGET).is_some(), "Undo did not restore the target gizmo")?;
        select(ed, host)?;
        expand_ik(ed)?;
        let tree = ed.tree();
        ensure(find_named_rect(&tree, "Banner_IkTargetMissing_1").is_none() && label_under(&tree, SLOT, &format!("IkTarget (#{id})")), "Undo did not reconnect the host Inspector")?;
        removed = restored;
        evidence.state(ed, host, &format!("restored-{attempt}"))?;
        if attempt == 0 { evidence.frame(ed, "restored-scene", "scene_view")?; }
        if attempt < 2 {
            evidence.write("key", serde_json::json!("Ctrl+Y"))?;
            key(ed, KeyCode::KeyY, CTRL);
        }
    }

    select(ed, removed)?;
    click(ed, "InspActiveToggle")?;
    angles(ed, host, &[0.0, 90.0])?;
    select(ed, host)?;
    expand_ik(ed)?;
    ensure(label_under(&ed.tree(), &format!("{SLOT}::inactive"), "(Inactive · Skipped)") && missing_count(ed, host) == 0
        && !ed.state.console_logs.iter().any(|log| log.level == "WARN" && log.message.contains("TargetInactive")), "inactive target reported a fault or lost inactive slot feedback")?;
    select(ed, removed)?;
    click(ed, "InspActiveToggle")?;
    angles(ed, host, &[90.0, 0.0])
}

fn missing_count(ed: &Verification, host: Entity) -> usize {
    ed.app.world.get::<SpriteIkReadout2D>(host).map_or(0, |readout| readout.diagnostics.iter().filter(|d| d.fault == IkFault2D::TargetMissing).count())
}

pub(super) fn clone_target(ed: &mut Verification) -> VerifyResult {
    let host = open(ed, "K5_TargetLifecycle")?;
    let external = target(ed, host);
    let parent = ed.app.world.get::<me_ecs::ParentEntity>(host).ok_or("K5 host has no fixture parent")?.0;
    key(ed, KeyCode::KeyD, CTRL);
    let lone = ed.state.selected.ok_or("clone did not select copied host")?;
    ensure(lone != host && target(ed, lone) == external, "single host clone did not share its external target")?;
    key(ed, KeyCode::KeyZ, CTRL);
    select(ed, parent)?;
    key(ed, KeyCode::KeyD, CTRL);
    let copy = ed.state.selected.ok_or("clone did not select copied tree")?;
    let copied_host = ed.app.world.query::<(Entity, &SpriteIk2D, &me_ecs::ParentEntity)>()
        .iter(&ed.app.world).find_map(|(entity, _, p)| (p.0 == copy).then_some(entity)).ok_or("clone has no copied IK host")?;
    let copied_target = target(ed, copied_host);
    ensure(copy != parent && copied_target != external && target(ed, host) == external
        && ed.app.world.get::<me_ecs::ParentEntity>(copied_target).is_some_and(|p| p.0 == copy), "duplicated subtree did not remap to its own target")
}

fn field(ed: &mut Verification, id: &str, value: &str) -> VerifyResult {
    inspect(ed, id)?;
    key(ed, KeyCode::KeyA, CTRL);
    ed.controls.handle_ime_commit(value, &mut ed.state);
    key(ed, KeyCode::Enter, PLAIN);
    Ok(())
}

fn rig_context(ed: &mut Verification, path: &Path) {
    crate::control_actions::inspect_asset(&mut ed.state, path.to_owned());
    ed.state.focus_panel = FocusPanel::Project;
    ed.state.insp_scroll = 0.0;
}

fn field_shows(ed: &mut Verification, id: &str, value: &str) -> bool {
    let tree = ed.tree();
    label_under(&tree, id, value) || tree.iter().any(|(_, n)| n.name == id && matches!(&n.kind, WidgetKind::TextInput { value: v, .. } if v == value))
}

pub(super) fn transport(ed: &mut Verification) -> VerifyResult {
    let host = open(ed, "K5_TargetLifecycle")?;
    let rig = ed.state.project_root.join(inspector::RIG);
    let rig_file = fs::read(&rig)?;
    let clip_file = ed.state.project_root.join(PACK).join("Animations/ArmBend.anim2d.ron");
    let clip_on_disk = fs::read(&clip_file)?;
    let field_id = "Input_RigJointName_2";
    rig_context(ed, &rig);
    field(ed, field_id, "Forearm Draft")?;
    field(ed, field_id, "Forearm Redo")?;
    key(ed, KeyCode::KeyZ, CTRL);
    ensure(field_shows(ed, field_id, "Forearm Draft"), "failed to seed Rig undo and redo")?;

    select(ed, host)?;
    field(ed, "InspEntityName", "IK Author Arm")?;
    field(ed, "InspEntityName", "IK Author Arm Redo")?;
    key(ed, KeyCode::KeyZ, CTRL);
    let entity = target(ed, host);
    preview(ed, 15)?;
    select(ed, entity)?;
    let before_delete = history(ed);
    for tick in [30, 0] {
        click(ed, &format!("Tl2dBoneKey_1_2_{tick}"))?;
        ensure(ed.state.focus_panel == FocusPanel::Timeline, "bone key did not focus Timeline")?;
        key(ed, KeyCode::Delete, PLAIN);
        ensure(ed.app.world.get_entity(entity).is_ok() && ed.app.world.get_entity(host).is_ok() && history(ed) == before_delete,
            "Timeline Delete leaked into the scene transaction log or deleted an entity")?;
        ensure(!timeline::clip(&ed.state).ok_or("clip lost after key deletion")?.tracks[1].kind.key_ticks().contains(&tick), "Timeline Delete kept the selected bone key")?;
    }
    key(ed, KeyCode::KeyZ, CTRL);
    select(ed, host)?;
    preview(ed, 15)?;
    // Keep the preview at the authored tick with a dirty clip and populated undo / redo.
    let drafts = super::super::clip_state(ed);
    let captured = super::super::capture_binding(ed, host).ok_or("missing IK settings")?;
    let bind_pose = bind_pose(ed, host)?;
    let host_before = transform(ed, host);
    let target_before = transform(ed, entity);
    let target_id = scene_record_id(&ed.app.world, entity);
    let scene_undo = history(ed);
    let preview = ed.state.anim2d.preview.ok_or("missing author preview")?;
    let clip_dirty = ed.state.anim2d.dirty();
    let scene_dirty = ed.state.scene_dirty;
    let focus = ed.state.focus_panel;
    let selected_asset = ed.state.selected_asset.clone();
    ensure(clip_dirty && scene_dirty && scene_undo.0 > 0 && scene_undo.1 > 0, "Stop test requires dirty author domains and nonempty scene undo/redo")?;
    let pre_play = geometry(ed, host)?;

    click(ed, "PlayButton")?;
    ensure(ed.state.is_playing && ed.state.play_step_count == 0 && playback_tick(ed) == Some(0.0), "Play did not start from F0")?;
    click(ed, "PauseButton")?;
    for _ in 0..3 { ed.app.tick_edit_only(); }
    ensure(ed.state.is_paused && ed.state.play_step_count == 0 && playback_tick(ed) == Some(0.0), "Pause drifted from F0")?;
    click(ed, "StepButton")?;
    ensure(ed.state.is_paused && ed.state.play_step_count == 1 && playback_tick(ed) == Some(1.0)
        && (ed.app.world.resource::<me_app::Time>().elapsed_seconds - 1.0 / 60.0).abs() < 1e-8,
        "Step did not advance exactly 1/60 second")?;
    click(ed, "PlayButton")?;
    let host = find_host(ed).ok_or("Stop lost authored host")?;
    let entity = target(ed, host);
    ensure(!ed.state.is_playing && super::super::capture_binding(ed, host).as_ref() == Some(&captured) && self::bind_pose(ed, host)? == bind_pose,
        "Stop did not restore authored Sprite IK and bind pose")?;
    ensure(scene_record_id(&ed.app.world, entity) == target_id && same_transform(transform(ed, host), host_before) && same_transform(transform(ed, entity), target_before),
        "Stop did not restore host / target transform and live reference")?;
    ensure(ed.state.selected == Some(host) && ed.state.inspected_entity() == Some(host) && ed.state.selected_asset == selected_asset && ed.state.focus_panel == focus,
        "Stop changed selected entity or inspection context")?;
    ensure(history(ed) == scene_undo && super::super::clip_state(ed) == drafts && ed.state.scene_dirty == scene_dirty && ed.state.anim2d.dirty() == clip_dirty,
        "Stop changed scene / clip history, draft or dirty state")?;
    let resumed = ed.state.anim2d.preview.ok_or("Stop lost suspended Timeline preview")?;
    ensure((resumed.guid, resumed.tick, resumed.playing) == (preview.guid, 15, preview.playing)
        && ed.state.anim2d.cursor == 15 && geometry(ed, host)?.vertices == pre_play.vertices, "Stop did not restore the Tick 15 preview pose")?;

    rig_context(ed, &rig);
    ensure(field_shows(ed, field_id, "Forearm Draft") && ed.tree().iter().any(|(_, n)| {
        n.name == "AssetInsp_SpriteRig2D::title" && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("Rig *"))
    }), "Stop lost the unsaved Rig draft or its dirty flag")?;
    inspect(ed, field_id)?;
    key(ed, KeyCode::Escape, PLAIN);
    key(ed, KeyCode::KeyY, CTRL);
    ensure(field_shows(ed, field_id, "Forearm Redo"), "Stop lost Rig redo")?;
    key(ed, KeyCode::KeyZ, CTRL);
    ensure(field_shows(ed, field_id, "Forearm Draft"), "Stop lost Rig undo")?;
    ensure(history(ed) == scene_undo && super::super::clip_state(ed) == drafts && fs::read(&rig)? == rig_file && fs::read(&clip_file)? == clip_on_disk,
        "Rig shortcuts modified scene / clip domains or wrote source files")
}

fn bind_pose(ed: &Verification, host: Entity) -> Result<Vec<[u32; 5]>, Box<dyn std::error::Error>> {
    let rig = me_render::sprite_skin::resolved_sprite_rig_2d(&ed.app.world, host).ok_or("no resolved bind pose")?;
    Ok(rig.asset().skeleton.joints.iter().map(|joint| {
        let pose = joint.bind_pose;
        [pose.translation[0], pose.translation[1], pose.rotation_deg, pose.scale[0], pose.scale[1]].map(f32::to_bits)
    }).collect())
}

fn playback_tick(ed: &mut Verification) -> Option<f64> {
    let owner = ed.entity("Animation");
    ed.app.world.resource::<AnimationRuntime2D>().frame(owner)?.tick
}

pub(super) fn game_isolation(ed: &mut Verification) -> VerifyResult {
    let host = open(ed, "K1_ReachCcw")?;
    ed.state.apply_layout(crate::state::EditorLayout::TwoByThree);
    select(ed, host)?;
    let tree = ed.tree();
    for (name, expected) in [("scene_view", 0), ("game_view", 2)] {
        ensure(tree.iter().any(|(_, n)| n.name == name && matches!(n.kind, WidgetKind::ViewportSlot { view_id, .. } if view_id == expected)),
            format!("missing viewport {name} ({expected})"))?;
    }
    rect(&tree, TARGET)?;
    let off = skinning_2d::game(ed, SIZE)?;
    click(ed, "GameGizmosBtn")?;
    ensure(ed.state.game_show_gizmos, "Game Gizmos toggle did not turn on")?;
    let tree = ed.tree();
    for (_, node) in tree.iter().filter(|(_, n)| n.name.contains("::ik_")) {
        let mut ancestor = node.parent;
        let mut scene = false;
        while let Some(id) = ancestor {
            let parent = tree.get(id).ok_or("overlay node has invalid ancestry")?;
            ensure(parent.name != "game_view", format!("Game contained IK overlay {}", node.name))?;
            scene |= parent.name == "scene_view";
            ancestor = parent.parent;
        }
        ensure(scene, format!("IK overlay {} was outside the Scene slot", node.name))?;
    }
    let on = skinning_2d::game(ed, SIZE)?;
    ensure(off == on, "Game pixels changed when enabling Gizmos")
}
