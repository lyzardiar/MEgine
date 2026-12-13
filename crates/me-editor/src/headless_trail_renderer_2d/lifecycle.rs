//! TR-08 observations across the Editor's real Play, Pause, Step and Stop operations.

use super::{Host, Result, Session, display};
use crate::inspector_panel::trail::{self, Field};
use me_app::Time;
use me_ecs::{Entity, LocalTransform, SceneRecordId};
use me_render::{TrailRenderer2D, TrailRuntime2D, trail_2d::TrailStep};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog, trail_evidence::{self, EvidenceCase, EvidenceFrame, SIZE, STEP_SECONDS, TrailEvidenceHost}};
use serde_json::json;
use std::{collections::HashMap, path::Path};
use winit::keyboard::KeyCode;

pub(super) fn run(host: &mut Host, out: &Path, line: &EvidenceCase, evidence: &mut EvidenceCase) -> Result {
    let (scene, stable_id) = trail_evidence::line_fixture()?;
    let ids = host.load_edit(&scene)?;
    let trail = ids[&stable_id];
    let authored = config(host, trail).clone();
    let original_name = host.app().world.get::<SceneName>(trail).ok_or("TR-08: missing authored name")?.0.clone();
    rename(host, trail, "Before Play", "Author rename")?;
    // Model a saved Edit state with an undo entry still available.
    host.session().state.scene_dirty = false;
    let history = history_snapshot(host);
    require(history.0.len() == 1, "pre-Play history missing")?;
    let edit = host.capture()?;
    let edit_frame = write_frame(host, out, "edit_before", &edit, &ids)?;
    require(!host.app().world.contains_resource::<TrailRuntime2D>() && edit_frame.draws.is_empty(), "Edit generated a trail")?;
    evidence.frames.insert("edit_before".into(), edit_frame);

    host.play()?;
    host.app().world.resource_mut::<Time>().fixed_dt = STEP_SECONDS;
    require(last_step(host, trail).is_none() && host.capture()? == edit, "Play started with trail history")?;
    for x in [0.0, 1.0, 4.0] {
        move_to(host, trail, x)?;
        host.advance(1)?;
        evidence.steps.push(observe(host, trail)?);
    }
    let paused = host.capture()?;
    let expected = write_frame(host, out, "paused_s2", &paused, &ids)?;
    require(expected.sha256 == line.frames["s2"].sha256, "pre-Pause pixels diverged from TR-01 s2")?;
    evidence.frames.insert("paused_s2".into(), expected);
    {
        let Session { state, app, .. } = host.session();
        state.toggle_audio_pause(app);
    }
    require(host.session().state.is_paused, "Pause did not pause Game")?;
    let time = *host.app().world.resource::<Time>();
    let sample_time = host.app().world.resource::<TrailRuntime2D>().next_sample_time_seconds();
    let sample = serde_json::to_value(observe(host, trail)?).map_err(display)?;
    for present in 1..=3 {
        host.refresh()?;
        let pixels = host.capture()?;
        let current = host.app().world.resource::<Time>();
        require(current.elapsed_seconds == time.elapsed_seconds && current.frame_count == time.frame_count
            && current.fixed_accumulator == time.fixed_accumulator && pixels == paused, "a paused presentation advanced time or changed Game pixels")?;
        require(host.app().world.resource::<TrailRuntime2D>().next_sample_time_seconds() == sample_time, "a paused presentation advanced the trail clock")?;
        require(serde_json::to_value(observe(host, trail)?).map_err(display)? == sample, "a paused presentation changed samples")?;
        let name = format!("pause_{present}");
        evidence.frames.insert(name.clone(), write_frame(host, out, &name, &pixels, &ids)?);
    }
    passed(evidence, "pause_sample_time", json!({
        "elapsed_seconds": time.elapsed_seconds, "frame_count": time.frame_count, "next_sample_time_seconds": sample_time, "sample": sample,
        "frames": ["pause_1", "pause_2", "pause_3"],
    }));

    move_to(host, trail, 8.0)?;
    step(host);
    let s3 = observe(host, trail)?;
    let stepped = host.capture()?;
    let frame = write_frame(host, out, "step_s3", &stepped, &ids)?;
    let current = host.app().world.resource::<Time>();
    let stepped_once = current.elapsed_seconds == time.elapsed_seconds + f64::from(STEP_SECONDS) && current.frame_count == time.frame_count + 1
        && current.fixed_steps_this_frame == 1;
    require(host.app().world.resource::<TrailRuntime2D>().next_sample_time_seconds() == sample_time + f64::from(STEP_SECONDS), "Step did not advance the trail clock once")?;
    let state = &host.session().state;
    require(stepped_once && state.play_step_count == 1 && state.is_paused,
        "Step did not advance exactly one fixed update and remain paused")?;
    require(frame.sha256 == line.frames["s3"].sha256 && serde_json::to_value(&s3).map_err(display)? == serde_json::to_value(&line.steps[3]).map_err(display)?,
        "Step diverged from TR-01 s3 samples or pixels")?;
    passed(evidence, "single_step", json!({ "step": s3.step, "frame": "step_s3", "sha256": frame.sha256 }));
    evidence.steps.push(s3);
    evidence.frames.insert("step_s3".into(), frame);

    runtime_edits(host, out, trail, &ids, &stepped, evidence)?;
    {
        let Session { state, app, .. } = host.session();
        require(trail::command(trail::MENU, state, app) && trail::key(KeyCode::Enter, false, false, false, state, app),
            "Play component menu did not execute Reset")?;
    }
    require(config(host, trail) == &TrailRenderer2D::default(), "Play Reset did not restore defaults")?;
    passed(evidence, "play_reset", json!({"defaults": config(host, trail)}));
    require(!host.session().state.scene_dirty && history_snapshot(host) == (vec![], vec![]),
        "Play Inspector edits changed the dirty flag or transaction history")?;
    rename(host, trail, "During Play", "Play rename")?;
    require(host.session().state.scene_dirty && host.app().world.resource::<TransactionLog>().undo_len() == 1, "Play did not create isolated dirty state and history")?;
    {
        let Session { state, app, .. } = host.session();
        state.exit_play_mode(app);
    }
    let restored_ids = host.app().world.query::<(Entity, &SceneRecordId)>().iter(&host.app().world).map(|(entity, id)| (id.0, entity)).collect::<HashMap<_, _>>();
    let restored = *restored_ids.get(&stable_id).ok_or("TR-08: Stop lost the trail's stable ID")?;
    require(!host.session().state.is_playing && !host.session().state.is_paused && !host.session().state.scene_dirty
        && config(host, restored) == &authored && !host.app().world.contains_resource::<TrailRuntime2D>()
        && host.app().world.get::<SceneName>(restored).is_some_and(|name| name.0 == "Before Play"),
        "Stop did not restore the authored fields, name, runtime state and dirty flag")?;
    // Capture immediately after Stop. No host refresh or simulation is needed before presenting.
    let stopped = host.capture()?;
    require(stopped == edit, "Stop did not restore Edit pixels in the same presentation")?;
    let frame = write_frame(host, out, "stopped", &stopped, &restored_ids)?;
    let restored_history = history_snapshot(host);
    require(restored_history == history, "Stop did not restore the pre-Play undo and redo stacks")?;
    {
        let Session { state, app, .. } = host.session();
        require(state.undo(app).as_deref() == Some("Author rename")
            && app.world.get::<SceneName>(restored).is_some_and(|name| name.0 == original_name), "pre-Play undo could not restore the authored entity")?;
    }
    passed(evidence, "stop_restore", json!({
        "frame": "stopped", "sha256": frame.sha256, "dirty": false, "history": restored_history, "undo": "Author rename",
    }));
    evidence.frames.insert("stopped".into(), frame);

    host.play()?;
    let restart = host.capture()?;
    require(last_step(host, restored).is_none() && restart == edit, "second Play did not start from empty history and Edit pixels")?;
    evidence.frames.insert("restart".into(), write_frame(host, out, "restart", &restart, &restored_ids)?);
    host.advance(1)?;
    let seed = observe(host, restored)?;
    require(seed.step == 0 && seed.decision == "seed" && births(&seed) == [0], "second Play did not seed a new history on its first fixed step")?;
    passed(evidence, "replay_empty_history", json!({ "empty_frame": "restart", "first_step": seed }));
    Ok(())
}

fn runtime_edits(host: &mut Host, out: &Path, trail: Entity, ids: &HashMap<u64, Entity>, stepped: &[u8], evidence: &mut EvidenceCase) -> Result {
    let Session { state, app, .. } = host.session();
    state.select_entity(Some(trail), app);
    edit_number(host, Field::HeadWidth, "10")?;
    host.refresh()?;
    let wider = host.capture()?;
    require(pixel(stepped, 22, 44) == [0, 0, 0, 255] && pixel(&wider, 22, 44) == pixel(stepped, 22, 47),
        "runtime width did not take effect in the next Game extraction")?;
    require(observe(host, trail)?.strips.last().and_then(|strip| strip.samples.last()).is_some_and(|sample| sample.width == 10.0),
        "runtime width did not reach the trail tip")?;
    evidence.frames.insert("width".into(), write_frame(host, out, "width", &wider, ids)?);
    passed(evidence, "play_width_edit", json!({ "head_width": 10.0, "frame": "width", "probe": pixel(&wider, 22, 44) }));

    edit_number(host, Field::Lifetime, "0.375")?;
    edit_number(host, Field::Samples, "2")?;
    host.refresh()?;
    require(births(&observe(host, trail)?) == [0, 2, 3], "lifetime or budget changed history before the fixed step")?;
    move_to(host, trail, 12.0)?;
    step(host);
    let trimmed = observe(host, trail)?;
    require(trimmed.step == 4 && trimmed.expired_steps == [0] && trimmed.evicted_steps == [2] && births(&trimmed) == [3, 4],
        "next fixed step did not expire or evict the expected samples")?;
    passed(evidence, "next_step_lifetime_budget", json!({ "step": trimmed }));

    let edit_hash = evidence.frames["edit_before"].sha256.clone();
    for (enabled, name) in [(false, "disabled"), (true, "reenabled")] {
        toggle_enabled(host)?;
        require(config(host, trail).enabled == enabled, "Play Inspector did not toggle the component")?;
        host.refresh()?;
        let rgba = host.capture()?;
        let frame = write_frame(host, out, name, &rgba, ids)?;
        require(last_step(host, trail).is_none() && frame.draws.is_empty() && frame.sha256 == edit_hash,
            "disable/enable retained Play samples or draws before reseeding")?;
        evidence.frames.insert(name.into(), frame);
    }
    step(host);
    let seed = observe(host, trail)?;
    require(seed.step == 5 && seed.decision == "seed" && births(&seed) == [5], "re-enabled trail did not reseed on the next fixed step")?;
    passed(evidence, "play_disable_enable", json!({ "frames": ["disabled", "reenabled"], "seed": seed }));

    // A script can remove and reattach between fixed steps. Presentation must
    // clear the old history even while paused, then preserve the next seed.
    move_to(host, trail, 16.0)?;
    step(host);
    require(births(&observe(host, trail)?) == [5, 6], "reattach setup has no segment")?;
    let before = config(host, trail).clone();
    host.app().world.entity_mut(trail).remove::<TrailRenderer2D>();
    host.app().world.entity_mut(trail).insert(before);
    host.refresh()?;
    let empty = host.capture()?;
    let empty_frame = write_frame(host, out, "reattach_empty", &empty, ids)?;
    require(last_step(host, trail).is_none() && empty_frame.sha256 == edit_hash,
        "remove/reattach retained old history during paused presentation")?;
    evidence.frames.insert("reattach_empty".into(), empty_frame);
    step(host);
    let seed = observe(host, trail)?;
    require(seed.step == 7 && seed.decision == "seed" && births(&seed) == [7],
        "remove/reattach did not preserve its new seed after presentation")?;
    // Also let FixedUpdate encounter the removal first; PostUpdate's reader
    // must not subsequently erase the seed it just created.
    let value = config(host, trail).clone();
    host.app().world.entity_mut(trail).remove::<TrailRenderer2D>();
    host.app().world.entity_mut(trail).insert(value);
    step(host);
    let fixed_first = observe(host, trail)?;
    require(fixed_first.step == 8 && fixed_first.decision == "seed" && births(&fixed_first) == [8],
        "presentation erased the new seed after FixedUpdate processed removal")?;
    passed(evidence, "paused_remove_reattach", json!({ "seed": seed, "fixed_first": fixed_first }));
    // Leave enabled changed so Stop exercises restoration of the component toggle as well.
    toggle_enabled(host)
}

fn edit_number(host: &mut Host, field: Field, value: &str) -> Result {
    let Session { state, app, .. } = host.session();
    require(trail::command(field.id(), state, app) && trail::key(KeyCode::KeyA, true, false, false, state, app)
        && trail::insert_keyboard_text(state, app, value) && trail::key(KeyCode::Enter, false, false, false, state, app),
        "Play Inspector numeric edit was not handled")
}

fn toggle_enabled(host: &mut Host) -> Result {
    let Session { state, app, .. } = host.session();
    require(trail::command("Trail2DEnabled", state, app), "Play Inspector toggle was not handled")
}

fn require(ok: bool, message: &str) -> Result {
    if ok { Ok(()) } else { Err(format!("TR-08: {message}")) }
}

fn passed(case: &mut EvidenceCase, name: &str, evidence: serde_json::Value) {
    case.checks.insert(name.into(), json!({ "passed": true, "evidence": evidence }));
}

fn config(host: &mut Host, trail: Entity) -> &TrailRenderer2D {
    host.app().world.get::<TrailRenderer2D>(trail).expect("TR-08 fixture trail")
}

fn last_step(host: &mut Host, trail: Entity) -> Option<TrailStep> {
    let world = &host.app().world;
    world.get_resource::<TrailRuntime2D>()?.last_step(trail, world.get::<TrailRenderer2D>(trail)?)
}

fn observe(host: &mut Host, trail: Entity) -> Result<TrailStep> { last_step(host, trail).ok_or_else(|| "TR-08: missing fixed-step observation".into()) }

fn births(step: &TrailStep) -> Vec<u64> {
    step.strips.iter().flat_map(|strip| strip.samples.iter().map(|sample| sample.birth_step)).collect()
}

fn move_to(host: &mut Host, trail: Entity, x: f32) -> Result {
    host.app().world.get_mut::<LocalTransform>(trail).ok_or("TR-08: missing trail transform")?.translation[0] = x;
    Ok(())
}

fn step(host: &mut Host) {
    let Session { state, app, .. } = host.session();
    state.step_play_frame(app);
}

fn rename(host: &mut Host, trail: Entity, name: &str, label: &str) -> Result {
    let Session { state, app, .. } = host.session();
    require(state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetName { entity_bits: trail.to_bits(), name: name.into() }] }).is_some(),
        "rename transaction failed")
}

fn history_snapshot(host: &mut Host) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
    let log = host.app().world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    rgba[offset..offset + 4].try_into().unwrap()
}

fn write_frame(host: &mut Host, out: &Path, name: &str, rgba: &[u8], ids: &HashMap<u64, Entity>) -> Result<EvidenceFrame> {
    let frozen = host.freeze()?;
    trail_evidence::write_frame(out, &format!("TR-08-{name}"), rgba, frozen.report(), frozen.last_step(), ids)
}
