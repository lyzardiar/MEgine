use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_platform::MouseButton as GameMouseButton;
use me_scene::{SceneActive, SceneAsset, capture_scene_snapshot, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin};
use me_script::{ScriptComponents, ScriptEntityRef, ScriptFaultKind, ScriptFieldEntry, ScriptFieldValue, ScriptHost, ScriptSlot};
use me_ui::pointer::PointerAction;
use std::collections::BTreeMap;
use std::time::Instant;

const STEP: &str = "ScriptField_2_stepPerFrame";
const TIMEOUT: &str = "assets/script-lifecycle-mvp/Scripts/AcceptanceTimeout.js";

pub(super) fn verify(output: &Path) -> VerifyResult {
    let project = prepare_project(output)?;
    let mut editor = Replay::open(&project)?;
    let timeout_source = project.join(TIMEOUT);
    fs::write(&timeout_source, "export default { onUpdate() { while (true) {} } };\n")?;
    let timeout_meta = AssetMeta::for_path(TIMEOUT, ImporterKind::Script);
    timeout_meta.write(&timeout_source)?;

    authoring(&mut editor, &project, output)?;
    report("authoring", "field 0.10→0.20→0.10→0.20→0.10; orphan I32(42); RON and binary bindings; sidecar bytes");
    let edit = snapshot(&mut editor);
    editor.command("PlayButton");
    assert!(editor.state.is_playing);
    first_two_frames(&mut editor);
    assert_eq!(errors(&editor).len(), 1, "first Play must record a single fault");
    report("frames", "F1=AES; F2=BoomFrame2 once; dirty write rolled back; healthy slot advanced");

    let mover = editor.entity(MOVER);
    editor.app.world.entity_mut(mover).insert(SceneActive(false));
    editor.command("StepButton");
    editor.mover_position(-2.8);
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AES:F2:C0");
    editor.app.world.entity_mut(mover).insert(SceneActive(true));
    editor.command("StepButton");
    editor.mover_position(-2.7);
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AESDE:F3:C0");
    assert_eq!(errors(&editor).len(), 1, "a faulted slot must stay faulted after reactivation");

    editor.command("PauseButton");
    game_click(&mut editor, [440.0, 650.0], "Comp_ClickBtn");
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AESDE:F3:C1");
    game_click(&mut editor, [840.0, 650.0], "Legacy_ClickBtn");
    assert_eq!(editor.text(LEGACY_TEXT), "Legacy:1");
    assert_eq!(errors(&editor).len(), 1, "Canvas dispatch or optional legacy hook emitted a new error");
    report("activation-and-clicks", "AESDE; component C1; Legacy:1");

    let timeout_entity = editor.app.world.spawn((LocalTransform::default(), SceneName("AcceptanceTimeout".into()), ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, script_guid: Some(timeout_meta.guid), script_path: TIMEOUT.into(), ..ScriptSlot::default() },
    ], 2))).id();
    let start = Instant::now();
    editor.command("StepButton");
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    assert!(ms < 150.0, "watchdog step took {ms:.1} ms");
    let errs = errors(&editor);
    assert_eq!(errs.len(), 2, "watchdog must add exactly one slot fault: {errs:?}");
    assert!(errs.iter().any(|line| line.contains("AcceptanceTimeout.js")), "timeout slot diagnostic missing");
    let host = editor.app.world.get_non_send::<ScriptHost>().expect("Play script host");
    let fault = host.slot_status(timeout_entity, 1).and_then(|status| status.fault.as_ref()).expect("watchdog slot was not faulted");
    assert_eq!(fault.kind, ScriptFaultKind::ExecutionTimeout);
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AESDE:F4:C1");
    editor.command("StepButton");
    assert_eq!(errors(&editor).len(), 2, "timed-out slot ran again");
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AESDE:F5:C1");
    report("timeout", &format!("ExecutionTimeout once in {ms:.1} ms; healthy slot reached F5"));

    editor.command("PlayButton");
    stopped(&mut editor, &edit);
    assert!(!editor.app.world.query::<&SceneName>().iter(&editor.app.world).any(|n| n.0 == "AcceptanceTimeout"));
    editor.command("PlayButton");
    editor.command("StepButton");
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AES:F1:C0");
    assert_eq!(editor.text(FAULT_TEXT), "Fault:F1_OK");
    assert_eq!(editor.text(LEGACY_TEXT), "Legacy:0");
    assert!(errors(&editor).is_empty(), "second Play kept a stale error");
    for _ in 1..30 { editor.command("StepButton"); }
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AES:F30:C0");
    assert_eq!(editor.text(FAULT_TEXT), "Fault:F1_OK");
    assert_eq!(errors(&editor).len(), 1);
    editor.mover_position(0.0);
    editor.command("PlayButton");
    stopped(&mut editor, &edit);
    fs::remove_file(AssetMeta::sidecar_path(&timeout_source))?;
    fs::remove_file(timeout_source)?;
    report("repeated-play", "fresh lifecycle reached F30 at x=0; both Stop snapshots and selection restored");

    legacy(&mut editor, &project)?;
    report("legacy", "MSCENE08 and RON match; old Canvas click advanced counter/order 1→10; Stop restored");
    println!("Script lifecycle Editor PASS project={}", project.display());
    Ok(())
}

fn authoring(editor: &mut Replay, project: &Path, output: &Path) -> VerifyResult {
    let scene_path = project.join(MAIN);
    let original = load_scene_ron(&scene_path)?;
    let meta = AssetMeta::sidecar_path(&scene_path);
    let meta_before = fs::read(&meta)?;
    assert_eq!(original.entities.iter().map(|record| record.stable_id).collect::<Vec<_>>(), [1, 2, 3, 10, 11, 12, 13, 14, 15]);
    let expected_slots: &[(&str, &[(u32, &str)])] = &[
        (MOVER, &[(1, "FaultyThrower.js"), (2, "CounterMover.js")]),
        ("Legacy_Host", &[(1, "LegacyGlobal.js")]),
        ("Comp_ClickBtn", &[(1, "ClickRelay.js")]),
    ];
    for &(name, slots) in expected_slots {
        let record = original.entities.iter().find(|record| record.name == name).unwrap();
        assert_eq!(record.scripts.len(), slots.len());
        for (slot, &(id, file)) in record.scripts.iter().zip(slots) {
            let path = format!("{PACK}/Scripts/{file}");
            assert_eq!((slot.slot_id, slot.enabled, slot.script_path.as_str()), (id, true, path.as_str()));
            assert_eq!(slot.script_guid, Some(AssetMeta::read(&project.join(&path), &path, ImporterKind::Script)?.guid));
        }
    }
    assert!(!editor.state.scene_dirty, "selecting a script entity in Edit dirtied the scene");
    assert_values(editor, 0.10, false);
    editor.enter(STEP, "0.20");
    assert_values(editor, 0.20, false);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_values(editor, 0.10, false);
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_values(editor, 0.20, false);
    editor.enter(STEP, "0.10");
    assert_values(editor, 0.10, false);

    let mover = editor.entity(MOVER);
    let mut scripts = editor.app.world.get_mut::<ScriptComponents>(mover).unwrap();
    scripts.slots[1].fields.push(ScriptFieldEntry { name: "legacyKeep".into(), value: ScriptFieldValue::I32(42) });
    editor.command("SaveSceneBtn");
    assert!(!editor.state.scene_dirty);
    assert_eq!(fs::read(&meta)?, meta_before, "Save Scene changed the existing .meta");
    let saved = load_scene_ron(&scene_path)?;
    let mover = saved.entities.iter().find(|record| record.name == MOVER).unwrap();
    let label = saved.entities.iter().find(|record| record.name == SCRIPT_TEXT).unwrap();
    assert_eq!(field(&mover.scripts[1], "statusLabel"), Some(&ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(label.stable_id))));
    editor.state.open_scene_document(Path::new(MAIN), &mut editor.app)?;
    assert_values(editor, 0.10, true);
    let bin_path = output.join("roundtrip.mscene.bin");
    save_scene_bin(&bin_path, &saved)?;
    let binary = load_scene_bin(&bin_path)?;
    assert_eq!(binary, saved, "RON and binary scene records differ");
    restore_scene_snapshot(&mut editor.app.world, &binary);
    assert_values(editor, 0.10, true);
    editor.state.open_scene_document(Path::new(MAIN), &mut editor.app)?;
    editor.state.select_by_name(&mut editor.app, MOVER);
    Ok(())
}

fn field<'a>(slot: &'a ScriptSlot, name: &str) -> Option<&'a ScriptFieldValue> {
    slot.fields.iter().find(|field| field.name == name).map(|field| &field.value)
}

fn assert_values(editor: &mut Replay, step: f32, orphan: bool) {
    let entity = editor.entity(MOVER);
    let label = editor.entity(SCRIPT_TEXT);
    let scripts = editor.app.world.get::<ScriptComponents>(entity).expect("Mover scripts");
    let slot = &scripts.slots[1];
    assert_eq!(slot.slot_id, 2);
    assert_eq!(field(slot, "stepPerFrame"), Some(&ScriptFieldValue::F32(step)));
    assert_eq!(field(slot, "tagPrefix"), Some(&ScriptFieldValue::Str("Live".into())));
    assert_eq!(field(slot, "legacyKeep"), orphan.then_some(&ScriptFieldValue::I32(42)));
    let Some(ScriptFieldValue::EntityRef(reference)) = field(slot, "statusLabel") else { panic!("statusLabel was discarded") };
    assert_eq!(reference.target(&editor.app.world), Some(label), "Entity field failed to resolve to the current ECS entity");
}

fn first_two_frames(editor: &mut Replay) {
    editor.command("StepButton");
    first_frame(editor);
    editor.command("StepButton");
    fault_frame(editor);
}

pub(super) fn first_frame(editor: &mut Replay) {
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AES:F1:C0");
    assert_eq!(editor.text(FAULT_TEXT), "Fault:F1_OK");
    assert!(errors(editor).is_empty(), "first update emitted an error: {:?}", errors(editor));
    editor.mover_position(-2.9);
}

pub(super) fn fault_frame(editor: &mut Replay) {
    let errs = errors(editor);
    assert_eq!(errs.len(), 1, "faulting update must add exactly one ERR: {errs:?}");
    assert!(errs[0].contains("BoomFrame2") && errs[0].contains("FaultyThrower.js"), "unexpected fault: {}", errs[0]);
    assert_eq!(editor.text(FAULT_TEXT), "Fault:F1_OK", "faulting update leaked its staged write");
    assert_eq!(editor.text(SCRIPT_TEXT), "Live:AES:F2:C0");
    editor.mover_position(-2.8);
    let mover = editor.entity(MOVER);
    let host = editor.app.world.get_non_send::<ScriptHost>().expect("Play script host");
    assert!(host.slot_status(mover, 1).is_some_and(|slot| slot.fault.is_some()), "slot #1 must be faulted");
    assert!(host.slot_status(mover, 2).is_some_and(|slot| slot.currently_enabled && slot.fault.is_none()), "slot #2 must stay active");
}

fn errors(editor: &Replay) -> Vec<&str> {
    editor.state.console_logs.iter().filter(|log| log.level == "ERR").map(|log| log.message.as_str()).collect()
}

fn game_click(editor: &mut Replay, point: [f32; 2], name: &str) {
    assert!(editor.state.is_playing && !editor.state.is_paused);
    // Native pointer flushing synchronizes Canvas input after resuming from Step.
    editor.state.sync_game_lifecycle(&mut editor.app);
    let expected = editor.entity(name);
    let slot = UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 };
    let down = editor.state.route_game_pointer(&mut editor.app, slot, Some(point), PointerAction::Press(GameMouseButton::Left));
    let up = editor.state.route_game_pointer(&mut editor.app, slot, Some(point), PointerAction::Release(GameMouseButton::Left));
    assert!(down.click.is_none(), "{name} clicked on press");
    assert_eq!(down.hit.map(|hit| hit.entity), Some(expected), "Game press at {point:?}");
    assert_eq!(up.click.map(|click| (click.button, click.count)), Some((expected, 1)), "Game release at {point:?}");
}

fn snapshot(editor: &mut Replay) -> SceneAsset {
    let mut scene = capture_scene_snapshot(&mut editor.app.world, "Script lifecycle acceptance");
    // A restored World can reuse an ECS index with a new generation. Compare scene-local identities by fixture name.
    scene.entities.sort_by(|a, b| a.name.cmp(&b.name));
    let ids: BTreeMap<_, _> = scene.entities.iter().enumerate().map(|(i, record)| (record.stable_id, i as u64 + 1)).collect();
    for record in &mut scene.entities {
        record.stable_id = ids[&record.stable_id];
        record.parent_id = record.parent_id.map(|id| ids[&id]);
        for field in record.scripts.iter_mut().flat_map(|slot| &mut slot.fields) {
            if let ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(id)) = &mut field.value { *id = ids[id]; }
        }
    }
    scene
}

fn stopped(editor: &mut Replay, edit: &SceneAsset) {
    assert!(!editor.state.is_playing && !editor.state.scene_dirty);
    let mover = editor.entity(MOVER);
    assert_eq!(editor.state.selected, Some(mover));
    editor.mover_position(-3.0);
    assert_eq!(editor.text(SCRIPT_TEXT), "Edit:Idle");
    assert_eq!(editor.text(FAULT_TEXT), "Fault:Init");
    assert_eq!(editor.text(LEGACY_TEXT), "Legacy:0");
    assert_values(editor, 0.10, true);
    assert_eq!(&snapshot(editor), edit, "Stop altered the authored snapshot");
}

fn legacy(editor: &mut Replay, project: &Path) -> VerifyResult {
    let bin_path = project.join(LEGACY_BIN);
    assert!(fs::read(&bin_path)?.starts_with(b"MSCENE08"));
    let old_binary = load_scene_bin(&bin_path)?;
    let old_ron = load_scene_ron(&project.join(CANVAS_SAMPLE))?;
    assert!(old_binary.entities.iter().chain(&old_ron.entities).all(|record| record.scripts.is_empty()));
    assert_eq!(old_binary, old_ron, "legacy v8 binary differs from the old Canvas RON");
    editor.state.open_scene_document(Path::new(CANVAS_SAMPLE), &mut editor.app)?;
    let order = |editor: &mut Replay| {
        let entity = editor.entity("Sprite_Crate");
        editor.app.world.get::<me_render::SpriteRenderer>(entity).expect("legacy SpriteRenderer").order_in_layer
    };
    assert_eq!(order(editor), 1);
    editor.command("PlayButton");
    game_click(editor, [640.0, 666.0], "BottomCenter_SwapBtn");
    assert_eq!(editor.text("Status_CounterText"), "Clicks: 1 | Crate Order: 10 (Front)");
    assert_eq!(order(editor), 10);
    assert!(errors(editor).is_empty());
    editor.command("PlayButton");
    assert_eq!(order(editor), 1);
    assert_eq!(editor.text("Status_CounterText"), "Clicks: 0 | Crate Order: 1 (Behind)");
    Ok(())
}

fn report(stage: &str, observations: &str) { println!("Script lifecycle Editor {stage} PASS {observations}"); }
