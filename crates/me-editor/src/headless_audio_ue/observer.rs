use super::{AudioUeCounters, AudioUeDeviceFallback, AudioUeFault, AudioUeStream, AudioUeTap, AudioUeWav, Result, WAV_POINTS};
use me_app::App;
use me_audio::{AudioDeviceStatus, AudioEngine, AudioError, MOCK_SAMPLE_RATE};

const CAPTURE_FRAMES: usize = 800;

pub(super) fn install(app: &mut App) {
    let mut audio = app.world.non_send_mut::<AudioEngine>();
    audio.enable_stream_read_trace();
    audio.set_mock_capture_capacity(CAPTURE_FRAMES);
    app.world.insert_non_send(AudioUeTap {
        counters, stream_reads: |app| engine(app).stream_read_ranges(), drain_pcm,
        wav_pcm, stream_file, stream_fault, no_output_device, lose_output_device,
    });
}

fn engine(app: &App) -> &AudioEngine { app.world.non_send::<AudioEngine>() }

fn counters(app: &App) -> AudioUeCounters {
    let stats = engine(app).stats();
    AudioUeCounters {
        cached_bytes: stats.cached_bytes, active_static_pcm_bytes: stats.active_static_pcm_bytes,
        active_voices: stats.active_voices, active_streams: stats.active_streams,
        reserved_bytes: stats.stream_pool_reserved_bytes, peak_reserved_bytes: stats.stream_pool_reserved_bytes,
        open_stream_files: stats.open_stream_files, read_bytes: stats.file_bytes_read,
    }
}

fn drain_pcm(app: &mut App) -> Vec<[f32; 2]> {
    let mut pcm = [0.0; CAPTURE_FRAMES * 2];
    let frames = app.world.non_send_mut::<AudioEngine>().drain_mock_capture(&mut pcm);
    pcm[..frames * 2].chunks_exact(2).map(|pair| [pair[0], pair[1]]).collect()
}

fn wav_pcm(app: &App) -> Result<AudioUeWav> {
    let entity = app.world.iter_entities().find(|e| e.get::<me_scene::SceneName>().is_some_and(|name| name.0 == "Pulse"))
        .ok_or("missing Pulse source")?.id();
    let clip = engine(app).entity_static_sound(entity).ok_or("Pulse voice is not Kira static PCM")?;
    if clip.frames.len() <= WAV_POINTS[WAV_POINTS.len() - 1] as usize { return Err("Pulse PCM is shorter than the fixture".into()); }
    let samples = WAV_POINTS.map(|point| { let frame = clip.frames[point as usize]; [frame.left, frame.right] });
    let peak = clip.frames.iter().map(|frame| frame.left.abs().max(frame.right.abs())).fold(0.0f32, f32::max);
    Ok(AudioUeWav { frames: clip.frames.len(), sample_rate: clip.sample_rate, peak, samples })
}

fn stream_file(app: &App) -> Result<AudioUeStream> {
    let stream = engine(app).active_stream().ok_or("no active streaming voice")?;
    let path = stream.backing_file.ok_or("voice does not use a backing file")?;
    Ok(AudioUeStream { path, offset: stream.payload_offset, bytes: stream.payload_bytes })
}

fn stream_fault(app: &App) -> Option<AudioUeFault> {
    let record = engine(app).last_stream_failure()?;
    let AudioError::StreamDecodeFailed { frame_offset, .. } = record.error.as_ref()? else { return None; };
    Some(AudioUeFault { error: "StreamDecodeFailed".into(), frame_offset: *frame_offset, fade_frames: record.fault_fade_frames })
}

fn no_output_device(app: &mut App) -> Result<AudioUeDeviceFallback> {
    let mut audio = AudioEngine::new_device_fallback("injected no-device startup");
    if audio.device_status() != AudioDeviceStatus::NoDevice { return Err("auto backend did not fall back".into()); }
    audio.advance_mock(1.0);
    let stats = audio.stats();
    let result = AudioUeDeviceFallback { mock_sample_rate: stats.mock_frames.try_into()?, warnings: stats.device_fallback_count.try_into()? };
    app.world.insert_non_send(audio);
    Ok(result)
}

fn lose_output_device(app: &mut App) -> Result {
    let mut audio = app.world.non_send_mut::<AudioEngine>();
    audio.simulate_device_loss();
    if !audio.poll_audio_device() || audio.device_status() != AudioDeviceStatus::DeviceLost { return Err("device loss did not switch the mixer".into()); }
    Ok(())
}

const _: () = assert!(CAPTURE_FRAMES == MOCK_SAMPLE_RATE as usize / 60);
