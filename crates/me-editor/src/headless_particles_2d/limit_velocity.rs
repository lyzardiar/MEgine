//! Editor Play and Scene preview replay for fixed-step Limit Velocity.

use super::{Result, evidence_dir, noise::{control, scrub}};
use crate::{particle_preview::{self, Playback}, state::{EditorLayout, EditorState}};
use me_app::{App, Time};
use me_scene::particle_limit_velocity_evidence::{self as evidence, CASES, DT, SOURCE, entity, require, sample};
use serde_json::{Value, json};
use std::{path::Path, time::Instant};

pub(super) fn run(output: &Path) -> Result {
    let output = evidence_dir(output)?;
    let project = output.join("project");
    evidence::prepare(&project)?;
    let mut report = evidence::replay(|| {
        let (mut state, mut app) = open(&project)?;
        state.enter_play_mode(&mut app);
        require(state.is_playing, "PLV Editor failed to enter Play")?;
        Ok(app)
    })?;
    report["scene_preview"] = preview(&project)?;
    evidence::write_report(&output.join("editor-limit-velocity.json"), "Editor", report)
}

fn open(project: &Path) -> Result<(EditorState, App)> {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
    state.apply_layout(EditorLayout::Default);
    state.game_maximize_on_play = false;
    state.open_scene_document(&project.join(SOURCE), &mut app)?;
    app.world.resource_mut::<Time>().fixed_dt = DT;
    Ok((state, app))
}

fn preview(project: &Path) -> Result<Value> {
    let (mut state, mut app) = open(project)?;
    let now = Instant::now();
    let mut cases = Vec::new();
    for &name in CASES {
        let emitter = entity(&mut app.world, name)?;
        state.select_entity(Some(emitter), &app);
        particle_preview::sync(&mut state, &mut app, now);
        control(&mut state, &mut app, "ParticlePreviewPlay")?;
        control(&mut state, &mut app, "ParticlePreviewPlay")?;
        let read = |state: &EditorState, frame| -> Result<Value> {
            let (sim, key) = state.particle_preview.sampled_emitter(emitter).ok_or("missing PLV preview snapshot")?;
            sample(sim, key, name, frame)
        };
        let mut frames = vec![read(&state, 0)?];
        for frame in 1..=4 {
            control(&mut state, &mut app, "ParticlePreviewStep")?;
            frames.push(read(&state, frame)?);
        }
        let replay_transport = matches!(name, "PLV-03" | "PLV-06");
        if replay_transport {
            control(&mut state, &mut app, "ParticlePreviewRestart")?;
            require(read(&state, 0)? == frames[0], format!("{name}: Restart changed F0"))?;
            scrub(&mut state, &mut app, now, 4)?;
            require(read(&state, 4)? == frames[4], format!("{name}: Scrub changed F4"))?;
            particle_preview::sync(&mut state, &mut app, now);
            require(read(&state, 4)? == frames[4] && state.particle_preview.playback() == Playback::Paused,
                format!("{name}: zero-step refresh changed the paused snapshot"))?;
        }
        if name == "PLV-06" {
            let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
            let dirty = state.scene_dirty;
            state.enter_play_mode(&mut app);
            require(state.is_playing && state.particle_preview.playback() == Playback::Suspended, "PLV-06 global Play did not suspend preview")?;
            state.toggle_pause();
            require(state.is_paused && state.particle_preview.playback() == Playback::Suspended, "PLV-06 global Pause did not keep preview suspended")?;
            state.exit_play_mode(&mut app);
            let emitter = entity(&mut app.world, name)?;
            let (sim, key) = state.particle_preview.sampled_emitter(emitter).ok_or("PLV-06 Stop lost the preview snapshot")?;
            require(sample(sim, key, name, 4)? == frames[4] && state.particle_preview.playback() == Playback::Paused
                && app.world.resource::<me_scene::TransactionLog>().undo_len() == history && state.scene_dirty == dirty,
                "PLV-06 global Stop changed the preview, history or scene dirty flag")?;
        }
        cases.push(json!({"case":name,"frames":frames,"restart_scrub_checked":replay_transport}));
    }
    Ok(json!(cases))
}
