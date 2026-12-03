//! SE-06 evidence using the authored Lethal fixture and real Editor controls.

use super::{Editor, Options, Result, evidence, replay, require};
use crate::particle_preview::{self, Playback};
use me_ecs::{Entity, SceneRecordId};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_ui::{DockNode, DockTab};
use me_vfx::{ParticleRuntime2D, ParticleSimulation2D};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::{Duration, Instant}};
use winit::keyboard::KeyCode;

const PARENT: u64 = 10;
const CHILD: u64 = 42;
const EDIT: &str = "SE-06 authored target";
const REDO: &str = "SE-06 redo target";
const PLAY: &str = "SE-06 runtime target";

#[derive(PartialEq, Serialize)]
struct History {
    undo: Vec<(u64, String)>,
    redo: Vec<(u64, String)>,
    scene_dirty: bool,
}

impl History {
    fn read(editor: &Editor) -> Self {
        let log = editor.app.world.resource::<TransactionLog>();
        Self { undo: log.undo_labels(), redo: log.redo_labels(), scene_dirty: editor.state.scene_dirty }
    }
}

#[derive(PartialEq, Serialize)]
struct Pool {
    record_id: u64,
    actual_seed: Option<u32>,
    next_ordinal: u64,
    alive_ordinals: Option<[u64; 2]>,
    spawned: u64,
    expired: u64,
    dropped_capacity: u64,
    alive: usize,
    particles: Vec<Value>,
    quads: Vec<Value>,
}

impl Pool {
    fn read(sim: &ParticleSimulation2D, key: u64, record_id: u64) -> Result<Self> {
        let stats = sim.stats(key).ok_or_else(|| format!("missing emitter record {record_id} at F{}", sim.sub_emitter_step().step))?;
        let particles = sim.motion_samples(key).into_iter().map(|p| json!({
            "ordinal": p.ordinal, "age_ticks": p.age_ticks, "life_ticks": p.life_ticks, "center": p.center.to_array(),
            "velocity": p.velocity.to_array(), "radius": p.radius,
        })).collect();
        let quads = sim.quads(key).into_iter().map(|q| json!({
            "ordinal": q.ordinal, "center": q.center.to_array(), "edge_x": q.edge_x.to_array(), "edge_y": q.edge_y.to_array(),
            "color": q.color, "frame_index": q.frame_index,
        })).collect();
        // The simulation uses the cumulative request count as the next spawn ordinal.
        Ok(Self { record_id, actual_seed: sim.actual_seed(key), next_ordinal: stats.requested, alive_ordinals: sim.alive_ordinals(key),
            spawned: stats.spawned, expired: stats.expired, dropped_capacity: stats.dropped_capacity, alive: stats.alive, particles, quads })
    }
}

#[derive(PartialEq, Serialize)]
struct Checkpoint {
    frame: u64,
    simulation_step: u64,
    preview_playback: String,
    is_playing: bool,
    is_paused: bool,
    transaction: History,
    subemitters: Value,
    parent: Pool,
    child: Pool,
    viewport: &'static str,
    image_blake3: String,
}

impl Checkpoint {
    fn capture(editor: &mut Editor) -> Result<Self> {
        let parent = entity(editor, PARENT)?;
        let child = entity(editor, CHILD)?;
        let preview = &editor.state.particle_preview;
        let is_playing = editor.state.is_playing;
        let is_paused = editor.state.is_paused;
        let preview_playback = format!("{:?}", preview.playback());
        let transaction = History::read(editor);
        let (frame, simulation, parent_key, child_key) = if is_playing {
            let runtime = editor.app.world.resource::<ParticleRuntime2D>();
            (editor.state.play_step_count, runtime.simulation(), parent.to_bits(), child.to_bits())
        } else {
            let (sim, parent_key) = preview.sampled_emitter(parent).ok_or("missing parent in completed preview")?;
            let (_, child_key) = preview.sampled_emitter(child).ok_or("missing child in completed preview")?;
            (preview.frame(), sim, parent_key, child_key)
        };
        let step = simulation.sub_emitter_step();
        let parent = Pool::read(simulation, parent_key, PARENT)?;
        let child = Pool::read(simulation, child_key, CHILD)?;
        let (viewport, image) = if is_playing { ("Game", editor.game()?.0) } else { ("Scene", editor.scene_preview()?) };
        Ok(Self { frame, simulation_step: step.step, preview_playback, is_playing, is_paused, transaction, parent, child, viewport,
            subemitters: json!({ "requested": step.requested, "born": step.born, "alive": step.alive }),
            image_blake3: blake3::hash(image.as_raw()).to_hex().to_string() })
    }

    fn matches_lethal(&self, frame: u64) -> bool {
        let (born, alive, requested, expired) = match frame { 0 | 1 => (0, 0, 0, 0), 2 => (2, 2, 2, 0), _ => (0, 0, 2, 2) };
        self.frame == frame && self.simulation_step == frame && self.parent.actual_seed == Some(11) && self.child.actual_seed == Some(37)
            && self.parent.next_ordinal == u64::from(frame > 0) && self.parent.alive == usize::from(frame == 1)
            && self.child.next_ordinal == requested && self.child.alive == alive && self.child.expired == expired
            && self.child.spawned == requested && self.child.alive_ordinals == (frame == 2).then_some([0, 1])
            && self.subemitters == json!({ "requested": born, "born": born, "alive": alive })
            && self.child.particles.len() == alive && self.child.quads.len() == alive
            && self.child.particles.iter().enumerate().all(|(index, p)| {
                p["ordinal"] == index && p["age_ticks"] == 0 && p["life_ticks"] == 1
                    && p["center"].as_array().is_some_and(|center| center.iter().zip([0.5, 0.0, 0.0])
                        .all(|(actual, expected)| actual.as_f64().is_some_and(|value| (value - expected).abs() <= 1e-4)))
            })
    }
}

fn entity(editor: &Editor, record: u64) -> Result<Entity> {
    let mut query = editor.app.world.try_query::<(Entity, &SceneRecordId)>().ok_or("missing SceneRecordId query")?;
    query.iter(&editor.app.world).find_map(|(entity, id)| (id.0 == record).then_some(entity)).ok_or_else(|| format!("missing Lethal record {record}").into())
}

fn rename(editor: &mut Editor, name: &str) -> Result {
    let child = entity(editor, CHILD)?;
    require(editor.state.commit_tx(&mut editor.app, TransactionBatch {
        label: name.into(), ops: vec![SceneOp::SetName { entity_bits: child.to_bits(), name: name.into() }],
    }).is_some(), format!("SE-06 transaction failed: {name}"))
}

pub(super) fn run(editor: &mut Editor, options: &Options, capture: Option<&Path>) -> Result<(Value, bool)> {
    editor.state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false)], active: 0 };
    editor.state.dock.maximized = None;
    editor.state.scene_is_2d = true;
    editor.state.cam_target = me_base::Vec3::ZERO;
    editor.state.cam_distance = editor.contract.camera.orthographic_half_height / 0.45;
    rename(editor, EDIT)?;
    rename(editor, REDO)?;
    let setup_undo = editor.state.undo(&mut editor.app);
    let parent = entity(editor, PARENT)?;
    editor.state.select_entity(Some(parent), &editor.app);
    let authored = editor.snapshot();
    let now = Instant::now();
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    editor.preview_control("ParticlePreviewPlay")?;
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    let at_f2 = now + Duration::from_millis(34);
    particle_preview::sync(&mut editor.state, &mut editor.app, at_f2);
    editor.preview_control("ParticlePreviewPlay")?;
    particle_preview::sync(&mut editor.state, &mut editor.app, at_f2 + Duration::from_secs(1));
    let paused = Checkpoint::capture(editor)?;
    let child = entity(editor, CHILD)?;
    editor.state.hidden_entities.insert(child.to_bits());
    let without_child = editor.scene_preview();
    editor.state.hidden_entities.remove(&child.to_bits());
    let hidden_child_hash = blake3::hash(without_child?.as_raw()).to_hex().to_string();
    let (edit_game, edit_game_emitters) = editor.game()?;
    let edit_game_hash = blake3::hash(edit_game.as_raw()).to_hex().to_string();

    let mut play_frames = Vec::new();
    let mut runtime_history = None;
    let play = replay(editor, options, None, capture, |editor, frame| {
        play_frames.push(Checkpoint::capture(editor)?);
        if frame == 4 {
            rename(editor, PLAY)?;
            editor.state.scene_dirty = false;
            runtime_history = Some(History::read(editor));
        }
        Ok(())
    })?;

    let stopped = Checkpoint::capture(editor)?;
    editor.preview_control("ParticlePreviewStep")?;
    let stepped = Checkpoint::capture(editor)?;
    let restored_document = editor.snapshot() == authored;

    editor.state.particle_preview.reset();
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    editor.preview_control("ParticlePreviewPlay")?;
    editor.preview_control("ParticlePreviewPlay")?;
    let mut independent = vec![Checkpoint::capture(editor)?];
    for _ in 1..=3 {
        editor.preview_control("ParticlePreviewStep")?;
        independent.push(Checkpoint::capture(editor)?);
    }

    let mut scrub = Vec::new();
    for (frame, key) in [(0, KeyCode::Digit0), (3, KeyCode::Digit3), (2, KeyCode::Digit2), (1, KeyCode::Digit1), (2, KeyCode::Digit2)] {
        editor.scrub(frame, key, now)?;
        scrub.push(Checkpoint::capture(editor)?);
    }
    let redo = editor.state.redo(&mut editor.app);
    let child = entity(editor, CHILD)?;
    let redo_name = editor.app.world.get::<SceneName>(child).map(|name| name.0.clone());
    let after_redo = History::read(editor);
    let undo = editor.state.undo(&mut editor.app);
    let after_undo = History::read(editor);

    let checks = BTreeMap::from([
        ("edit_paused_f2", paused.matches_lethal(2) && paused.preview_playback == format!("{:?}", Playback::Paused) && !paused.is_playing),
        ("play_matches_lethal_f0_f4", play_frames.iter().enumerate().all(|(i, row)| row.matches_lethal(i as u64) && row.is_playing
            && row.is_paused == (i != 0) && row.preview_playback == format!("{:?}", Playback::Suspended)
            && row.transaction.undo.is_empty() && row.transaction.redo.is_empty())),
        ("play_game_draws_child", play_frames[2].image_blake3 != play_frames[0].image_blake3 && play_frames[3].image_blake3 == play_frames[4].image_blake3),
        ("edit_scene_draws_child", paused.image_blake3 != hidden_child_hash),
        ("edit_game_has_no_preview", edit_game_emitters.is_empty() && edit_game_hash == play_frames[0].image_blake3),
        ("stop_restores_paused_f2", stopped == paused && restored_document),
        ("step_matches_independent_f3", stepped == independent[3] && stepped.matches_lethal(3)),
        ("scrub_matches_independent", scrub.iter().zip([0, 3, 2, 1, 2]).all(|(row, frame)| *row == independent[frame] && row.matches_lethal(frame as u64))),
        ("undo_redo_survive_play", setup_undo.as_deref() == Some(REDO) && paused.transaction.scene_dirty
            && paused.transaction.undo.len() == 1 && paused.transaction.redo.len() == 1
            && runtime_history.as_ref().is_some_and(|history| !history.scene_dirty && history.undo.len() == 1 && history.undo[0].1 == PLAY)
            && redo.as_deref() == Some(REDO) && redo_name.as_deref() == Some(REDO) && undo.as_deref() == Some(REDO)
            && after_undo == paused.transaction && editor.snapshot() == authored),
    ]);
    let passed = checks.values().all(|passed| *passed);
    let report = SessionReport { play, preview_session: json!({
        "id": "SE-06-session", "passed": passed, "checks": checks,
        "edit_paused_f2": paused, "play_f0_f4": play_frames, "stop_restored_f2": stopped, "step_f3": stepped,
        "independent_edit_f0_f3": independent, "scrub": scrub,
        "scene_f2_hidden_child_blake3": hidden_child_hash,
        "edit_game_f2_blake3": edit_game_hash,
        "history_exercise": { "setup_undo": setup_undo, "play_mutated": runtime_history,
            "redo": redo, "redo_target_name": redo_name, "after_redo": after_redo, "undo": undo, "after_undo": after_undo },
    }) };
    Ok((serde_json::to_value(report)?, passed))
}

#[derive(Serialize)]
struct SessionReport {
    #[serde(flatten)]
    play: evidence::Report,
    preview_session: Value,
}
