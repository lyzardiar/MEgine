//! No-window capture of production Player audio as interleaved IEEE Float32 WAV.

use crate::{audio_session::{engine, engine_mut}, begin_player_session, create_output_parent};
use me_app::{App, Plugin, Stage, Time};
use me_audio::{AudioDeviceStatus, MOCK_SAMPLE_RATE};
use me_ecs::{Resource, World, bevy_ecs};
use bevy_ecs::{change_detection::DetectChangesMut, schedule::{IntoScheduleConfigs, common_conditions::{not, resource_exists}}};
use me_project::{Project, Role, SceneLocation, StagingDir};
use std::{fs, io::{BufWriter, Write}, path::Path};

mod trace;
mod sample;

const STEP_FRAMES: usize = (MOCK_SAMPLE_RATE / 60) as usize;
const CHANNELS: usize = 2;
const FRAME_BYTES: usize = CHANNELS * size_of::<f32>();

#[derive(Resource, Default)]
struct ExternalAudioClock(Option<Result<(), String>>);

pub(super) struct CaptureAudioPlugin;

impl Plugin for CaptureAudioPlugin {
    fn name(&self) -> &'static str { "me.audio" }

    fn build(&self, app: &mut App) {
        use me_audio::sync_audio_sources_system as sync;
        app.world.insert_non_send(me_audio::AudioEngine::new_headless());
        app.add_systems(Stage::PostUpdate, sync.after(me_ecs::propagate_transforms_system).run_if(not(resource_exists::<ExternalAudioClock>)));
        app.add_systems(Stage::PostUpdate, sync_without_render.after(sync).run_if(resource_exists::<ExternalAudioClock>));
    }
}

fn sync_without_render(world: &mut World) {
    // Only the shared audio sync sees a zero delta. The normal fixed step and listener ordering still run.
    let delta = std::mem::replace(&mut world.resource_mut::<Time>().bypass_change_detection().delta_seconds, 0.0);
    let result = world.run_system_cached(me_audio::sync_audio_sources_system).map_err(|error| error.to_string());
    world.resource_mut::<Time>().bypass_change_detection().delta_seconds = delta;
    world.resource_mut::<ExternalAudioClock>().0 = Some(result);
}

/// Map the packaged startup's source spelling to the compiled scene.
pub(crate) fn resolve_scene(project: &Project, requested: Option<&Path>) -> me_project::Result<SceneLocation> {
    #[derive(serde::Deserialize)]
    struct CookedStartup { project_name: String, startup_scene: String }

    if let Some(requested) = requested {
        let relative = me_project::relative_path(requested)?;
        let startup = Path::new(&project.manifest.startup_scene);
        if relative != startup && startup.to_string_lossy().ends_with(".mscene.bin") {
            let source = startup.with_extension("ron");
            if let Ok(manifest) = me_project::contained_file(&project.root, Path::new("build-manifest.ron"), "BuildManifestMissing")
                && let Ok(text) = fs::read_to_string(manifest)
                && let Ok(cooked) = ron::from_str::<CookedStartup>(&text)
                && me_project::relative_path(Path::new(&cooked.startup_scene)).is_ok_and(|path| path == startup)
                && (relative == source || relative == Path::new("assets").join(cooked.project_name).join(&source)) {
                return project.scene(None, Role::Player, true);
            }
        }
    }
    project.scene(requested, Role::Player, true)
}

pub(crate) fn run(app: &mut App, project: &Path, script_entry: Option<String>, output: &Path, steps: u32, trace: Option<(&Path, &Path)>) -> Result<(), String> {
    let header = wav_header(steps)?;
    let mut sample = None;
    let trace = if let Some((input, report)) = trace {
        #[derive(serde::Deserialize)]
        struct Version { version: u32 }
        let invalid = |error| format!("audio capture actions {}: {error}", input.display());
        let bytes = fs::read(input).map_err(|error| invalid(error.to_string()))?;
        match serde_json::from_slice::<Version>(&bytes).map_err(|error| invalid(error.to_string()))?.version {
            me_scene::spatial_audio_replay::VERSION => Some(trace::CaptureTrace::load(input, report, steps)?),
            sample::VERSION => {
                sample = Some(sample::SampleCapture::load(&bytes, report, steps).map_err(invalid)?);
                None
            }
            version => return Err(invalid(format!("unsupported version {version}"))),
        }
    } else { None };
    if engine(&app.world).device_status() != AudioDeviceStatus::Headless {
        return Err("audio capture requires the headless audio backend".into());
    }
    begin_player_session(app, project, script_entry)?;
    use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
    let assets = AnimationAssets2D::load(&mut app.world, project)?;
    AnimationRuntime2D::begin(&mut app.world, assets);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
    let mut trace = trace.map(|trace| trace.begin(&mut app.world)).transpose()?;
    let render_origin = sample.as_ref().map(|_| engine(&app.world).stats().mock_frames);

    create_output_parent(output)?;
    let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let wav = stage.path().join("capture.wav");
    let map_io = |error| format!("write {}: {error}", output.display());
    let mut writer = BufWriter::new(fs::File::create(&wav).map_err(map_io)?);
    writer.write_all(&header).map_err(map_io)?;
    engine_mut(&mut app.world).set_mock_capture_capacity(if sample.is_some() { 0 } else { STEP_FRAMES + 1 });
    let mut pcm = [0.0_f32; (STEP_FRAMES + 1) * CHANNELS];
    let mut bytes = [0_u8; STEP_FRAMES * FRAME_BYTES];
    for step in 1..=steps {
        if let Some(sample) = &mut sample {
            app.world.insert_resource(ExternalAudioClock::default());
            app.tick_fixed_once();
            app.world.remove_resource::<ExternalAudioClock>().and_then(|clock| clock.0).ok_or("sample capture audio sync did not run")??;
            sample.render_step(&mut app.world, &mut pcm[..STEP_FRAMES * CHANNELS])?;
        } else {
            if let Some(trace) = &trace { trace.apply(&mut app.world, step)?; }
            app.tick_fixed_once();
            let frames = engine_mut(&mut app.world).drain_mock_capture(&mut pcm);
            if frames != STEP_FRAMES {
                return Err(format!("audio capture step {step}: expected {STEP_FRAMES} frames, got {frames}"));
            }
            if let Some(trace) = &mut trace { trace.record(&app.world, step, &pcm)?; }
        }
        for (sample, target) in pcm.iter().zip(bytes.chunks_exact_mut(size_of::<f32>())) {
            target.copy_from_slice(&sample.to_le_bytes());
        }
        writer.write_all(&bytes).map_err(map_io)?;
    }
    if let Some(origin) = render_origin {
        let rendered = engine(&app.world).stats().mock_frames - origin;
        let expected = u64::from(steps) * STEP_FRAMES as u64;
        if rendered != expected { return Err(format!("production mixer rendered {rendered} frames, expected {expected}")); }
    }
    writer.flush().map_err(map_io)?;
    drop(writer);
    let report = if let Some(sample) = sample { Some(sample.finish()?) } else { trace.map(trace::TraceWriter::finish).transpose()? };
    fs::rename(&wav, output).map_err(map_io)?;
    if let Some(report) = report { report.publish()?; }
    Ok(())
}

fn wav_header(steps: u32) -> Result<[u8; 44], String> {
    let bytes = steps.checked_mul((STEP_FRAMES * FRAME_BYTES) as u32).filter(|bytes| *bytes <= u32::MAX - 36)
        .ok_or("--frames exceeds the RIFF WAV size limit")?;
    let mut header = [0; 44];
    header[..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + bytes).to_le_bytes());
    header[8..16].copy_from_slice(b"WAVEfmt ");
    header[16..20].copy_from_slice(&16_u32.to_le_bytes());
    header[20..22].copy_from_slice(&3_u16.to_le_bytes());
    header[22..24].copy_from_slice(&(CHANNELS as u16).to_le_bytes());
    header[24..28].copy_from_slice(&MOCK_SAMPLE_RATE.to_le_bytes());
    header[28..32].copy_from_slice(&(MOCK_SAMPLE_RATE * FRAME_BYTES as u32).to_le_bytes());
    header[32..34].copy_from_slice(&(FRAME_BYTES as u16).to_le_bytes());
    header[34..36].copy_from_slice(&((size_of::<f32>() * 8) as u16).to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&bytes.to_le_bytes());
    Ok(header)
}

#[cfg(test)]
mod tests;
