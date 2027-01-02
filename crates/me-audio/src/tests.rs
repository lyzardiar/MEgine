use {self::controlled_voice::voice, super::*};
mod controlled_voice;
#[path = "allocation_probe.rs"] pub(crate) mod allocation_probe;
#[path = "native_codec_tests.rs"] mod native_codecs;
#[path = "tests_doppler.rs"] mod doppler;
#[path = "tests_voice_occlusion.rs"] mod voice_occlusion;
use kira::sound::static_sound::StaticSoundData;
use me_app::App;
use me_asset::{AudioClipHeader, AudioPayloadCompression, AudioPayloadEncoding, AudioSeekPoint, AudioSourceFormat};
use me_ecs::{HierarchyOrder, SceneActive, WorldTransform};
use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};

struct FileFixture(PathBuf);

impl FileFixture {
    fn new(bytes: &[u8]) -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!("me-audio-{}-{}.mcook", std::process::id(), ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&path, bytes).unwrap();
        Self(path)
    }
}

impl Drop for FileFixture {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

fn header(load_type: AudioLoadType, encoding: AudioPayloadEncoding, count: u64, len: usize) -> AudioClipHeader {
    AudioClipHeader {
        header_version: 1, guid: me_base::AssetGuid::from_hash(format!("{load_type:?}-{encoding:?}-{count}").as_bytes()),
        source_format: if encoding == AudioPayloadEncoding::OggVorbis { AudioSourceFormat::OggVorbisI } else { AudioSourceFormat::WavPcmS16Le },
        load_type, encoding, payload_compression: AudioPayloadCompression::None, source_channels: 1, effective_channels: 1,
        force_to_mono: false, preload_audio_data: false, sample_rate_hz: MOCK_SAMPLE_RATE, total_frames: count,
        duration_sec: count as f64 / 48_000.0, linear_peak: 0.25, peak_dbfs: -12.0, payload_byte_len: len as u64,
        ogg_setup_byte_len: 0, seek_table: Vec::new(),
    }
}

fn ogg_header(bytes: &[u8]) -> AudioClipHeader {
    let mut h = header(AudioLoadType::Streaming, AudioPayloadEncoding::OggVorbis, 3_072_000, bytes.len());
    h.source_channels = 2;
    h.effective_channels = 2;
    let (mut offset, mut previous) = (0, 0);
    while offset < bytes.len() {
        let lacing = &bytes[offset + 27..offset + 27 + bytes[offset + 26] as usize];
        let len = 27 + lacing.len() + lacing.iter().map(|&lace| usize::from(lace)).sum::<usize>();
        let end = u64::from_le_bytes(bytes[offset + 6..offset + 14].try_into().unwrap());
        if end > previous {
            h.seek_table.push(AudioSeekPoint { sample_frame: previous, byte_offset: offset as u64, byte_len: len as u32, frame_count: (end - previous) as u32 });
            previous = end;
        } else if previous == 0 {
            h.ogg_setup_byte_len = (offset + len) as _;
        }
        offset += len;
    }
    h
}

fn add(engine: &mut AudioEngine, header: AudioClipHeader, file: &FileFixture, offset: u64) -> AudioClipRef {
    let guid = header.guid;
    engine.register_file_clip(AudioFileClip::new(header, &file.0, offset)).unwrap();
    AudioClipRef::Asset { guid, path: "informational/stale/path.wav".into() }
}

fn looping(bus: AudioBus) -> VoiceParams { VoiceParams { bus, looping: true, ..Default::default() } }

fn play(engine: &mut AudioEngine, bus: AudioBus, group: Option<MixerGroupId>, frames: Vec<Frame>) -> VoiceId {
    let mut world = me_ecs::World::new();
    play_on(engine, world.spawn_empty().id(), bus, group, frames)
}

fn play_on(engine: &mut AudioEngine, entity: me_ecs::Entity, bus: AudioBus, group: Option<MixerGroupId>, frames: Vec<Frame>) -> VoiceId {
    let clip_id = format!("fixture-{entity:?}");
    engine.register_clip(&clip_id, StaticSoundData { sample_rate: MOCK_SAMPLE_RATE, frames: frames.into(), settings: Default::default(), slice: None });
    let output_group = group.map(|id| MixerGroupRef { id, name_hint: "fixture".into() });
    engine.play_entity_voice(entity, &AudioSource { clip_id, bus, output_group, ..Default::default() }, 1.0, 0.0).unwrap()
}

fn render(engine: &mut AudioEngine, frames: usize) -> Vec<f32> {
    let mut output = vec![f32::NAN; frames * 2];
    assert_eq!(engine.render_mock_into(&mut output), frames);
    assert!(output.iter().all(|sample| sample.is_finite()));
    output
}

fn peak(output: &[f32]) -> f32 {
    output.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn one_shot_2d_respects_source_gain_bus_and_overlaps_without_looping() {
    let mut engine = AudioEngine::new_headless();
    let source = AudioSource { clip_id: "short".into(), volume: 0.5, bus: AudioBus::Ui,
        looping: true, loop_region: Some([0, 100]), spatial: false, ..Default::default() };
    engine.register_clip("short", StaticSoundData {
        sample_rate: MOCK_SAMPLE_RATE, frames: vec![Frame::from_mono(0.25); 2400].into(),
        settings: Default::default(), slice: None,
    });
    assert_eq!(engine.source_clip_duration(&source), Some(2400.0 / f64::from(MOCK_SAMPLE_RATE)));
    let first = engine.play_one_shot_2d(&source, 0.5).unwrap();
    let second = engine.play_one_shot_2d(&source, 1.0).unwrap();
    assert_ne!(first, second);
    assert_eq!(voice(&engine, first).bus, AudioBus::Ui);
    let both = peak(&render(&mut engine, 600));
    assert!((both - 0.1875).abs() < 0.001, "{both}");
    render(&mut engine, 3000);
    assert!(peak(&render(&mut engine, 600)) < 0.00001);
    engine.set_bus_state(AudioBus::Ui, BusState { volume: 1.0, muted: true });
    render(&mut engine, 1200);
    engine.play_one_shot_2d(&source, 1.0).unwrap();
    assert!(peak(&render(&mut engine, 600)) < 0.00001);
}

#[test]
fn controlled_2d_preserves_independent_slots_loop_gain_and_vm_lifetime() {
    let mut engine = AudioEngine::new_headless();
    let source = AudioSource {
        spatial: false, volume: 0.5, clip: AudioClipRef::BuiltIn("beep".into()), ..Default::default()
    };
    let vm = std::sync::Arc::new(());
    let a = std::sync::Arc::downgrade(&vm);
    let other = std::sync::Arc::new(());
    let b = std::sync::Arc::downgrade(&other);
    engine.play_controlled_2d(&a, 1, &source, 1.0, true).unwrap();
    let (id, state) = engine.controlled_voice(&a, 1).unwrap();
    assert_eq!(state, PlaybackState::Playing);
    assert!(engine.controlled_voice(&b, 1).is_none());
    assert!(engine.controlled_voice(&a, 2).is_none());
    engine.advance_mock(1.0);
    assert!(engine.voice_telemetry(id).unwrap().loop_count > 0);
    let base = peak(&render(&mut engine, 1200));
    assert!((base - 0.125).abs() < 0.001, "{base}");
    engine.update_controlled_2d(id, 0.25, true).unwrap();
    render(&mut engine, 1200);
    let lower = peak(&render(&mut engine, 1200));
    assert!((lower - base * 0.25).abs() < 0.001, "{lower}");
    engine.pause_voice(id);
    render(&mut engine, 1200);
    assert!(peak(&render(&mut engine, 1200)) < 0.00001);
    engine.resume_voice(id);
    assert!(peak(&render(&mut engine, 1200)) > 0.01);
    engine.update_controlled_2d(id, 1.0, false).unwrap();
    assert_eq!(engine.controlled_voice(&a, 1), Some((id, PlaybackState::Playing)));
    engine.advance_mock(1.0);
    assert!(engine.controlled_voice(&a, 1).is_none());
    for owner in [&a, &b, &b] {
        engine.play_controlled_2d(owner, 1, &source, 0.5, true).unwrap();
    }
    engine.play_controlled_2d(&a, 2, &source, 0.5, true).unwrap();
    assert_eq!(engine.active_voice_count(), 3);
    drop(vm);
    engine.reap_finished();
    assert_eq!(engine.active_voice_count(), 1);
    assert!(engine.controlled_voice(&b, 1).is_some());
    engine.stop_all_scene_voices();
    assert_eq!(engine.active_voice_count(), 0);
}

#[test]
fn four_buses_game_mute_and_preview_measure_renderer_samples() {
    let mut engine = AudioEngine::new_headless();
    let clip = AudioClipRef::BuiltIn("beep".into());
    engine.play_ref(&clip, looping(AudioBus::Music)).unwrap();
    engine.play_ref(&clip, VoiceParams { volume: 0.5, ..looping(AudioBus::Sfx) }).unwrap();
    engine.play_ref(&clip, VoiceParams { volume: 0.25, ..looping(AudioBus::Ui) }).unwrap();
    let base = peak(&render(&mut engine, 600));
    assert!((base - 0.4375).abs() < 0.001, "{base}");
    engine.set_bus_state(AudioBus::Music, BusState { volume: 0.5, muted: false });
    engine.set_bus_state(AudioBus::Ui, BusState { volume: 0.25, muted: true });
    engine.set_bus_state(AudioBus::Master, BusState { volume: 0.5, muted: false });
    let mixed = peak(&render(&mut engine, 800)[600..]);
    assert!((mixed - 0.125).abs() < 0.001, "{mixed}");
    engine.set_editor_mute(true);
    let muted = peak(&render(&mut engine, 800)[600..]);
    assert_eq!(muted, 0.0);
    let preview = engine.play_preview(&clip, VoiceParams::default()).unwrap();
    let audition = peak(&render(&mut engine, 480));
    assert!((audition - 0.125).abs() < 0.001);
    let replacement = engine.play_preview(&clip, VoiceParams::default()).unwrap();
    assert_ne!(preview, replacement);
    assert_eq!(engine.preview_slot(), Some(replacement));
    assert_eq!(voice(&engine, preview).state, PlaybackState::Stopped);
    engine.stop_preview();
    engine.set_editor_mute(false);
    let restored = peak(&render(&mut engine, 800)[600..]);
    assert!((restored - mixed).abs() < 0.001 && engine.bus_state(AudioBus::Ui).muted);
    assert_eq!(engine.bus_telemetry(AudioBus::Master).active_voices, 3);
    println!("mixed={mixed:.6} muted={muted:.6} preview={audition:.6} restored={restored:.6}");
}

#[test]
fn streamed_pcm_uses_bounded_file_region_and_loops_on_consumption() {
    let mut engine = AudioEngine::new_headless();
    let total = 150_000;
    let mut bytes = vec![0xff; 29];
    for frame in 0..total { bytes.extend_from_slice(&(if frame < 32_000 { 8192i16 } else { -8192i16 }).to_le_bytes()); }
    let h = header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, total, bytes.len() - 29);
    bytes.extend_from_slice(&[0xff; 100]);
    let file = FileFixture::new(&bytes);
    let clip = add(&mut engine, h, &file, 29);
    assert_eq!(engine.stats().file_bytes_read, 0);
    let params = VoiceParams { loop_region: Some([240, 600]), ..looping(AudioBus::Music) };
    let id = engine.play_ref(&clip, params).unwrap();
    let warm = voice(&engine, id);
    assert_eq!((warm.buffered_frames, warm.loop_count, warm.cursor), (4096, 0, 0));
    assert_eq!(warm.stream_reserved_bytes, 524_288);
    let backing = warm.stream.unwrap();
    assert_eq!((backing.backing_file.as_deref(), backing.payload_offset, backing.bytes_read), (Some(file.0.as_path()), 29, 65_536));
    assert_eq!(engine.stats().file_bytes_read, 65_536);
    let output = render(&mut engine, 600);
    assert_eq!(output[0], 0.25);
    assert_eq!(voice(&engine, id).loop_count, 1);
    assert_eq!(voice(&engine, id).cursor, 240);
    assert_eq!(voice(&engine, id).underrun_count, 0);
    engine.pause_voice(id);
    let read = engine.stats().file_bytes_read;
    render(&mut engine, 2_000);
    assert_eq!((engine.stats().file_bytes_read, voice(&engine, id).cursor), (read, 240));
    engine.seek_voice(id, 970).unwrap();
    assert_eq!(voice(&engine, id).cursor, 250);
    assert_eq!(voice(&engine, id).state, PlaybackState::Paused);
    engine.resume_voice(id);
    render(&mut engine, 100);
    assert_eq!(voice(&engine, id).cursor, 350);
    engine.stop_voice(id);
    let stopped = voice(&engine, id);
    assert_eq!((stopped.state, stopped.cursor, stopped.loop_count), (PlaybackState::Stopped, 0, 0));
    assert_eq!((engine.active_stream_count(), engine.stats().open_stream_files, engine.cached_bytes()), (0, 0, 0));
    let next = engine.play_ref(&clip, VoiceParams { loop_region: Some([100, 0]), ..params }).unwrap();
    assert_ne!(next, id);
    render(&mut engine, 50);
    assert_eq!(voice(&engine, next).cursor, 50);
    engine.stop_voice(next);
    fs::remove_file(&file.0).unwrap();
    println!("stream warm=4096 readahead={read} ring={} loops=1 underruns=0 stopped_files=0", engine.stats().stream_ring_allocated_bytes);
}

#[test]
fn corrupt_tail_stops_and_releases_file_with_short_decay() {
    let mut engine = AudioEngine::new_headless();
    let data = 8192i16.to_le_bytes().repeat(90_000);
    let file = FileFixture::new(&data);
    let clip = add(&mut engine, header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 90_000, data.len()), &file, 0);
    let id = engine.play_ref(&clip, VoiceParams::default()).unwrap();
    render(&mut engine, 4096);
    fs::OpenOptions::new().write(true).open(&file.0).unwrap().set_len(65_536).unwrap();
    let pcm = render(&mut engine, 33_000);
    let first_decay = pcm.chunks_exact(2).position(|s| s[0] < 0.25).unwrap();
    assert!(first_decay > 1000);
    assert!(peak(&pcm[(first_decay + 32) * 2..]) == 0.0);
    assert!(matches!(voice(&engine, id).error, Some(AudioError::StreamDecodeFailed { .. })));
    assert_eq!((engine.stats().open_stream_files, engine.stats().stream_failure_count), (0, 1));
    println!("corrupt fade_first_frame={first_decay} fade_limit=32 failures=1 files=0");
}

#[test]
fn residency_modes_and_lru_keep_active_voice_alive() {
    let mut engine = AudioEngine::new_headless();
    let pcm = 0.25f32.to_le_bytes().repeat(6_000);
    let zstd = zstd::bulk::compress(&pcm, 3).unwrap();
    let file = FileFixture::new(&zstd);
    let mut h = header(AudioLoadType::DecompressOnLoad, AudioPayloadEncoding::PcmF32Le, 6_000, zstd.len());
    h.payload_compression = AudioPayloadCompression::Zstd;
    h.preload_audio_data = true;
    let clip = add(&mut engine, h, &file, 0);
    assert_eq!(engine.cached_bytes(), 48_000);
    let static_voice = engine.play_ref(&clip, VoiceParams::default()).unwrap();
    engine.set_cache_limits(0, 0);
    assert_eq!((engine.cached_bytes(), engine.cached_clip_count()), (0, 0));
    assert_eq!(render(&mut engine, 1)[0], 0.25);
    engine.stop_voice(static_voice);
    render(&mut engine, 256);
    let raw = 8192i16.to_le_bytes().repeat(4096);
    let block = zstd::bulk::compress(&raw, 3).unwrap();
    let file = FileFixture::new(&block);
    let mut h = header(AudioLoadType::CompressedInMemory, AudioPayloadEncoding::ZstdChunkedPcmI16Le, 4096, block.len());
    h.seek_table.push(AudioSeekPoint { sample_frame: 0, byte_offset: 0, byte_len: block.len() as u32, frame_count: 4096 });
    let clip = add(&mut engine, h, &file, 0);
    assert_eq!(engine.compressed_cached_bytes(), 0);
    let compressed_voice = engine.play_ref(&clip, looping(AudioBus::Sfx)).unwrap();
    assert_eq!(engine.compressed_cached_bytes(), block.len());
    assert_eq!(voice(&engine, compressed_voice).stream_reserved_bytes, COMPRESSED_SLOT_BUDGET_BYTES);
    engine.set_compressed_cache_limits(0, 0);
    assert_eq!(engine.compressed_cached_bytes(), 0);
    fs::remove_file(&file.0).unwrap();
    assert_eq!(render(&mut engine, 4096)[0], 0.25);
    assert_eq!(voice(&engine, compressed_voice).loop_count, 1);
    println!("cache static=48000 compressed={} active_ref_survived_eviction", block.len());
}

#[test]
fn limits_clock_and_device_fallback_preserve_active_transport() {
    let mut engine = AudioEngine::new_device_fallback("test initialization failure");
    let pcm = 4096i16.to_le_bytes().repeat(70_000);
    let file = FileFixture::new(&pcm);
    let clip = add(&mut engine, header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 70_000, pcm.len()), &file, 0);
    let params = VoiceParams { loop_region: Some([0, 800]), ..looping(AudioBus::Music) };
    let ids: Vec<_> = (0..8).map(|_| engine.play_ref(&clip, params).unwrap()).collect();
    assert_eq!(engine.stats().open_stream_files, 8);
    assert_eq!(engine.stream_pool_reserved_bytes(), 4_194_304);
    assert!(matches!(engine.play_ref(&clip, params), Err(AudioError::VoiceLimitExceeded { pool: "streaming", .. })));
    let builtin = AudioClipRef::BuiltIn("chime".into());
    for _ in 8..32 { engine.play_ref(&builtin, params).unwrap(); }
    assert!(matches!(engine.play_ref(&builtin, params), Err(AudioError::VoiceLimitExceeded { pool: "global", .. })));
    engine.play_ref(&builtin, VoiceParams { priority: 0, ..params }).unwrap();
    assert_eq!(engine.stats().evicted_voice_count, 1);
    assert_eq!(engine.advance_mock(1.0 / 60.0), 800);
    let id = ids[1];
    let before = voice(&engine, id);
    engine.simulate_device_loss();
    assert!(engine.poll_audio_device());
    assert!(!engine.poll_audio_device());
    assert!(engine.simulate_device_retry_failure("still unavailable").is_err());
    assert_eq!(engine.stats().device_retry_count, 1);
    let after = voice(&engine, id);
    assert_eq!((after.cursor, after.loop_count), (before.cursor, before.loop_count));
    assert_eq!(engine.device_status(), AudioDeviceStatus::DeviceLost);
    assert_eq!(engine.stats().device_fallback_count, 2);
    engine.stop_all_voices();
    assert_eq!((engine.active_voice_count(), engine.active_stream_count(), engine.stats().open_stream_files), (0, 0, 0));
    assert_eq!((0..60).map(|_| engine.advance_mock(1.0 / 60.0)).sum::<u64>(), 48_000);
    assert_eq!((0..100).map(|_| engine.advance_mock(0.01)).sum::<u64>(), 48_000);
    println!("pool=4194304 stream_limit=8 voice_limit=32 rejected={} evicted=1 fallbacks=2 fixed=800", engine.stats().rejected_voice_count);
}

#[test]
fn scene_awake_legacy_listener_arbitration_and_session_step() {
    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    let a = app.world.spawn((AudioListener::default(), WorldTransform::IDENTITY, HierarchyOrder(7))).id();
    let b = app.world.spawn((AudioListener::default(), WorldTransform::IDENTITY, HierarchyOrder(7))).id();
    let legacy = app.world.spawn(AudioSource { clip_id: "beep".into(), play_requested: true, ..Default::default() }).id();
    let authored = app.world.spawn(AudioSource { clip: AudioClipRef::BuiltIn("chime".into()), play_on_awake: true, looping: true, ..Default::default() }).id();
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        audio.set_listener_record_id(a, 8);
        audio.set_listener_record_id(b, 3);
    }
    app.tick(1.0 / 60.0);
    {
        let audio = app.world.non_send::<AudioEngine>();
        assert_eq!((audio.listener_telemetry().active, audio.listener_telemetry().conflicts.as_slice()), (Some(b), &[a][..]));
        assert!(audio.entity_voice(legacy).is_some() && audio.entity_voice(authored).is_none());
    }
    begin_play_session(&mut app.world);
    app.world.non_send_mut::<AudioEngine>().set_mock_capture_capacity(800);
    app.tick(1.0 / 60.0);
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        let id = audio.entity_voice(authored).unwrap();
        let mut pcm = [0.0; 1600];
        assert_eq!(audio.drain_mock_capture(&mut pcm), 800);
        assert!(peak(&pcm) > 0.24);
        assert_eq!(voice(&audio, id).cursor, 800);
        audio.pause_session();
        assert_eq!(audio.step_session(1.0 / 60.0), 800);
        assert_eq!((voice(&audio, id).cursor, voice(&audio, id).state), (1600, PlaybackState::Paused));
        audio.resume_session();
        assert_eq!(voice(&audio, id).state, PlaybackState::Playing);
    }
    app.world.entity_mut(authored).insert(SceneActive(false));
    app.tick(1.0 / 60.0);
    assert!(app.world.non_send::<AudioEngine>().entity_voice(authored).is_none());
    assert!(app.world.get::<AudioSource>(authored).unwrap().play_on_awake);
    end_play_session(&mut app.world);
    let gain = compute_spatial_gain_pan(Vec3::ZERO, Vec3::X, Vec3::new(10.0, 0.0, 0.0), 1.0, 21.0);
    assert_eq!(gain, (0.55, 1.0));
}

#[test]
fn scene_voice_commands_follow_submission_order() {
    use AudioVoiceCommand::{Pause, Play, Resume, Seek, Stop};

    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    app.world.insert_resource(ExternalHeadlessAudioClock);
    let entity = app.world.spawn(AudioSource {
        clip: AudioClipRef::BuiltIn("chime".into()), looping: true, loop_region: Some([200, 1_000]), spatial: false, ..Default::default()
    }).id();
    begin_play_session(&mut app.world);
    let sync = |app: &mut App, commands: &[AudioVoiceCommand]| {
        for &command in commands { app.world.non_send_mut::<AudioEngine>().queue_entity_voice(entity, command); }
        app.tick(1.0 / 60.0);
        let audio = app.world.non_send::<AudioEngine>();
        audio.entity_voice(entity).map(|id| { let voice = voice(audio, id); (id, voice.state, voice.cursor) })
    };

    assert_eq!(sync(&mut app, &[Play, Stop]), None);
    let (id, state, cursor) = sync(&mut app, &[Stop, Play, Pause]).unwrap();
    assert_eq!((state, cursor), (PlaybackState::Paused, 0));
    assert_eq!(sync(&mut app, &[Resume, Pause]), Some((id, PlaybackState::Paused, 0)));
    assert_eq!(sync(&mut app, &[Seek(1_300), Resume]), Some((id, PlaybackState::Playing, 500)));
    let (restarted, state, cursor) = sync(&mut app, &[Seek(900), Play]).unwrap();
    assert_ne!(restarted, id);
    assert_eq!((state, cursor), (PlaybackState::Playing, 0));
    assert_eq!(sync(&mut app, &[Seek(700), Seek(800)]), Some((restarted, PlaybackState::Playing, 800)));
    assert_eq!(sync(&mut app, &[]), Some((restarted, PlaybackState::Playing, 800)));
}

#[test]
fn scene_voice_commands_respect_awake_and_inactive_sources() {
    use AudioVoiceCommand::{Pause, Play, Stop};

    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    let source = AudioSource { clip: AudioClipRef::BuiltIn("chime".into()), play_on_awake: true, spatial: false, ..Default::default() };
    let stopped = app.world.spawn(source.clone()).id();
    let playing = app.world.spawn(source.clone()).id();
    let paused = app.world.spawn(source.clone()).id();
    let inactive = app.world.spawn((SceneActive(false), AudioSource { play_on_awake: false, ..source.clone() })).id();
    let no_source = app.world.spawn_empty().id();
    begin_play_session(&mut app.world);
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        for (entity, command) in [(stopped, Stop), (playing, Play), (paused, Pause), (inactive, Play), (no_source, Play)] {
            audio.queue_entity_voice(entity, command);
        }
    }
    app.tick(1.0 / 60.0);
    app.world.entity_mut(inactive).insert(SceneActive(true));
    app.world.entity_mut(no_source).insert(AudioSource { play_on_awake: false, ..source });
    app.tick(1.0 / 60.0);
    let audio = app.world.non_send::<AudioEngine>();
    assert_eq!(audio.stats().played_count, 2);
    assert_eq!(voice(audio, audio.entity_voice(playing).unwrap()).state, PlaybackState::Playing);
    assert_eq!(voice(audio, audio.entity_voice(paused).unwrap()).state, PlaybackState::Paused);
    for entity in [stopped, inactive, no_source] { assert!(audio.entity_voice(entity).is_none()); }
}

#[test]
fn spatial_sync_keeps_voice_through_deadzone_ramp_silence_and_recovery() {
    use me_ecs::{Entity, LocalTransform};

    fn tick_pcm(app: &mut App, entity: Entity, expected: Option<VoiceId>, cursor: u64) -> (VoiceId, [f32; 1600]) {
        app.tick(1.0 / 60.0);
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        let id = audio.entity_voice(entity).unwrap();
        if let Some(expected) = expected { assert_eq!(id, expected); }
        assert_eq!((voice(&audio, id).state, voice(&audio, id).cursor, voice(&audio, id).bus), (PlaybackState::Playing, cursor, AudioBus::Music));
        let mut pcm = [0.0; 1600];
        assert_eq!(audio.drain_mock_capture(&mut pcm), 800);
        (id, pcm)
    }

    fn sample(pcm: &[f32], frame: usize, expected: [f32; 2]) {
        for (actual, expected) in pcm[frame * 2..frame * 2 + 2].iter().zip(expected) {
            assert!((actual - expected).abs() <= 2e-6, "frame {frame}: {actual} != {expected}");
        }
    }

    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    app.world.spawn((AudioListener::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    let entity = app.world.spawn((LocalTransform::from_translation(Vec3::X), WorldTransform::IDENTITY, AudioSource {
        clip_id: "spatial-sync".into(), play_on_awake: true, looping: true, bus: AudioBus::Music,
        min_distance: 2.0, max_distance: 10.0, volume: 0.5, ..Default::default()
    })).id();
    begin_play_session(&mut app.world);
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        audio.register_clip("spatial-sync", StaticSoundData {
            sample_rate: MOCK_SAMPLE_RATE, frames: vec![kira::Frame::from_mono(0.5); 8_000].into(), settings: Default::default(), slice: None,
        });
        audio.set_mock_capture_capacity(800);
        audio.set_bus_state(AudioBus::Music, BusState { volume: 0.5, muted: false });
    }
    let hard = 0.25 * std::f32::consts::SQRT_2;
    let (id, first) = tick_pcm(&mut app, entity, None, 800);
    sample(&first, 512, [0.0, 0.5 * hard]);

    app.world.get_mut::<AudioSource>(entity).unwrap().volume = 0.6;
    app.world.entity_mut(entity).insert(LocalTransform::from_translation(Vec3::new(1.0, 0.01, 0.0)));
    let (_, pan_deadzone) = tick_pcm(&mut app, entity, Some(id), 1600);
    sample(&pan_deadzone, 512, [0.0, 0.6 * hard]);

    app.world.get_mut::<AudioSource>(entity).unwrap().volume = 0.60005;
    app.world.entity_mut(entity).insert(LocalTransform::from_translation(-Vec3::X));
    let (_, gain_deadzone) = tick_pcm(&mut app, entity, Some(id), 2400);
    sample(&gain_deadzone, 512, [0.6 * hard, 0.0]);

    app.world.entity_mut(entity).insert(LocalTransform::from_translation(-Vec3::X * 10.0));
    let (_, far) = tick_pcm(&mut app, entity, Some(id), 3200);
    sample(&far, 0, [0.6 * hard * 479.0 / 480.0, 0.0]);
    sample(&far, 239, [0.3 * hard, 0.0]);
    assert_eq!(peak(&far[479 * 2..]), 0.0);
    let (_, still_far) = tick_pcm(&mut app, entity, Some(id), 4000);
    assert_eq!(peak(&still_far), 0.0);

    app.world.entity_mut(entity).insert(LocalTransform::from_translation(-Vec3::X));
    let (_, recovered) = tick_pcm(&mut app, entity, Some(id), 4800);
    sample(&recovered, 479, [0.60005 * hard, 0.0]);
    app.world.get_mut::<AudioSource>(entity).unwrap().spatial = false;
    app.world.entity_mut(entity).insert(LocalTransform::from_translation(Vec3::X * 50.0));
    let (_, centered) = tick_pcm(&mut app, entity, Some(id), 5600);
    sample(&centered, 512, [0.60005 * 0.25; 2]);
    assert_eq!(app.world.non_send::<AudioEngine>().stats().played_count, 1);
    assert_eq!(evaluate_source_spatial(Vec3::ZERO, Vec3::X, Vec3::new(f32::NAN, 0.0, 0.0), f32::INFINITY, f32::NAN), (1.0, 0.0));
    assert_eq!(evaluate_source_spatial(Vec3::ZERO, Vec3::X, Vec3::X * 1e-4, 1.0, 40.0), (1.0, 0.0));
}

#[test]
fn named_static_compatibility() {
    let mut engine = AudioEngine::new_headless();
    engine.set_cache_limits(1024 * 1024, 2);
    for id in ["first", "second", "third"] {
        let clip: StaticSoundData = generate_sine_clip(300.0, 0.1, MOCK_SAMPLE_RATE);
        engine.register_clip(id, clip);
    }
    assert_eq!(engine.cached_clip_count(), 2);
    assert!(matches!(engine.play_clip("first", 1.0, 0.0, 1.0), Err(AudioError::ClipNotFound(_))));
    engine.play_clip("second", 1.0, 0.0, 1.0).unwrap();
    assert!(peak(&render(&mut engine, 512)) > 0.24);
}

// Uses the original acceptance fixture when present in the integrated checkout,
// or its independently checked-out location for this crate's isolated test.
#[test]
fn original_ogg_preroll_matches_sequential_pcm_and_wraps() {
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-streaming-mvp/audio/bgm_horizon_stream.ogg");
    let path = std::env::var_os("ME_AUDIO_OGG_FIXTURE").map(PathBuf::from).unwrap_or(default);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && std::env::var_os("ME_AUDIO_OGG_FIXTURE").is_none() => return,
        Err(error) => panic!("could not read {}: {error}", path.display()),
    };
    let file = FileFixture::new(&bytes);
    let h = ogg_header(&bytes);
    let mut engine = AudioEngine::new_headless();
    let clip = add(&mut engine, h, &file, 0);
    let warm_registry = engine.play_ref(&clip, looping(AudioBus::Music)).unwrap();
    engine.stop_voice(warm_registry);
    render(&mut engine, 256);
    let initial_reads = engine.stats().file_bytes_read;
    allocation_probe::start();
    let id = engine.play_ref(&clip, looping(AudioBus::Music)).unwrap();
    let startup_reads = engine.stats().file_bytes_read - initial_reads;
    engine.advance_mock(10.0);
    let heap = allocation_probe::stop() as usize + engine.stats().stream_ring_allocated_bytes;
    let playing_reads = engine.stats().file_bytes_read - initial_reads;
    assert!(heap <= STREAM_SLOT_BUDGET_BYTES, "actual 10s Ogg heap {heap}");
    assert!(0 < startup_reads && startup_reads < playing_reads && playing_reads < bytes.len() as u64, "{startup_reads} -> {playing_reads}");
    println!("ogg_actual_heap={heap} startup_reads={startup_reads} playing_reads={playing_reads}");
    engine.stop_voice(id);
    render(&mut engine, 256);
    let id = engine.play_ref(&clip, looping(AudioBus::Music)).unwrap();
    let warm_read = voice(&engine, id).stream.unwrap().bytes_read;
    let sequential = render(&mut engine, 152_000);
    assert!(peak(&sequential) > 0.5);
    engine.seek_voice(id, 144_000).unwrap();
    let sought = render(&mut engine, 800);
    let error = sought[64..].iter().zip(&sequential[288_064..]).fold(0.0f32, |eps, (a, b)| eps.max((a - b).abs()));
    assert!(error < 0.000001, "Vorbis pre-roll PCM error {error}");
    engine.seek_voice(id, 2_976_000).unwrap();
    let wrapped = render(&mut engine, 240_000);
    let t = voice(&engine, id);
    assert_eq!((t.cursor, t.loop_count, t.underrun_count, t.error), (144_000, 1, 0, None));
    assert!(peak(&wrapped) > 0.5);
    assert!(warm_read < bytes.len() as u64);
    engine.stop_voice(id);
    assert_eq!(engine.stats().open_stream_files, 0);
    println!("ogg_start_read={warm_read} ogg_bytes={} seek_pcm_max_error={error:.9} loops=1 cursor=144000 underruns=0", bytes.len());
}

#[test]
fn starvation_freezes_cursor_then_ramps_actual_output() {
    let mut engine = AudioEngine::new_headless();
    let data = 8192i16.to_le_bytes().repeat(90_000);
    let file = FileFixture::new(&data);
    let clip = add(&mut engine, header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 90_000, data.len()), &file, 0);
    let id = engine.play_ref(&clip, VoiceParams::default()).unwrap();
    let mut output = vec![0.0; 4200 * 2];
    // Drive the same Kira renderer without its normal producer pump once.
    let backend = engine.mixer.headless().unwrap();
    backend.start_tick();
    for block in output.chunks_mut(crate::headless_backend::MIX_BLOCK * 2) {
        backend.render(block.len() / 2, Some(block));
    }
    assert_eq!(voice(&engine, id).cursor, 4096);
    assert_eq!(voice(&engine, id).underrun_count, 104);
    assert_eq!(peak(&output[8192..]), 0.0);
    let recovered = render(&mut engine, 64);
    assert_eq!((recovered[0], recovered[126], voice(&engine, id).cursor), (0.25 / 64.0, 0.25, 4160));
    println!("underruns=104 frozen=4096 recovery_frames=64");
}

#[test]
fn original_wav_envelope_and_exact_stereo_samples() {
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-streaming-mvp/audio/sfx_pulse_loop.wav");
    let path = std::env::var_os("ME_AUDIO_WAV_FIXTURE").map(PathBuf::from).unwrap_or(default);
    let data = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && std::env::var_os("ME_AUDIO_WAV_FIXTURE").is_none() => return,
        Err(error) => panic!("could not read {}: {error}", path.display()),
    };
    assert_eq!((&data[..4], &data[8..12], &data[36..40]), (&b"RIFF"[..], &b"WAVE"[..], &b"data"[..]));
    let source = FileFixture::new(&data);
    let mut h = header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 24_000, data.len() - 44);
    h.source_channels = 2;
    h.effective_channels = 2;
    let mut engine = AudioEngine::new_headless();
    let clip = add(&mut engine, h, &source, 44);
    let id = engine.play_ref(&clip, looping(AudioBus::Sfx)).unwrap();
    let samples = render(&mut engine, 24_000);
    assert_eq!(&samples[12_000..12_002], &[0.5, 0.25]);
    assert_eq!(&samples[24_000..24_002], &[0.0, -0.5]);
    assert_eq!(&samples[36_000..36_002], &[-0.5, 0.25]);
    assert_eq!((peak(&samples), voice(&engine, id).loop_count), (0.5, 1));
    engine.stop_voice(id);
    render(&mut engine, 256);
    let mut pcm = Vec::with_capacity(192_000);
    for sample in data[44..].chunks_exact(2) {
        pcm.extend_from_slice(&(i16::from_le_bytes(sample.try_into().unwrap()) as f32 / 32768.0).to_le_bytes());
    }
    let payload = zstd::bulk::compress(&pcm, 3).unwrap();
    let cooked = FileFixture::new(&payload);
    let mut h = header(AudioLoadType::DecompressOnLoad, AudioPayloadEncoding::PcmF32Le, 24_000, payload.len());
    h.source_channels = 2;
    h.effective_channels = 2;
    h.preload_audio_data = true;
    h.payload_compression = AudioPayloadCompression::Zstd;
    let clip = add(&mut engine, h, &cooked, 0);
    engine.play_ref(&clip, looping(AudioBus::Sfx)).unwrap();
    assert_eq!(engine.cached_bytes(), 192_000);
    assert_eq!(render(&mut engine, 24_000), samples);
    println!("original_wav exact_samples=3 peak=0.500000 loops=1 static_pcm_bytes=192000");
}

#[test]
fn vorbis_crc_damage_releases_and_fades_without_using_a_cursor_as_output() {
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-streaming-mvp/audio/bgm_horizon_stream.ogg");
    let path = std::env::var_os("ME_AUDIO_OGG_FIXTURE").map(PathBuf::from).unwrap_or(default);
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && std::env::var_os("ME_AUDIO_OGG_FIXTURE").is_none() => return,
        Err(error) => panic!("{error}"),
    };
    let file = FileFixture::new(&bytes);
    let h = ogg_header(&bytes);
    let mut engine = AudioEngine::new_headless();
    let clip = add(&mut engine, h, &file, 0);
    let id = engine.play_ref(&clip, VoiceParams::default()).unwrap();
    assert!(peak(&render(&mut engine, 200_000)) > 0.4);
    let mut page = 0;
    loop {
        let lacing = &bytes[page + 27..page + 27 + bytes[page + 26] as usize];
        let start = page + 27 + lacing.len();
        let granule = u64::from_le_bytes(bytes[page + 6..page + 14].try_into().unwrap());
        if granule >= 1_450_000 {
            use std::io::{Seek, SeekFrom, Write};
            let mut edit = fs::OpenOptions::new().write(true).open(&file.0).unwrap();
            edit.seek(SeekFrom::Start(start as u64)).unwrap();
            edit.write_all(&[bytes[start] ^ 32]).unwrap();
            break;
        }
        page = start + lacing.iter().map(|v| usize::from(*v)).sum::<usize>();
    }
    let output = render(&mut engine, 1_400_000);
    assert!(peak(&output[..480_000]) > 0.4);
    assert_eq!(peak(&output[2_600_000..]), 0.0);
    assert_eq!(engine.stats().open_stream_files, 0);
    assert_eq!(engine.stats().stream_failure_count, 1);
    assert!(matches!(voice(&engine, id).error, Some(AudioError::StreamDecodeFailed { .. })));
    println!("vorbis_crc_faults=1 stopped_files=0 pcm_tail_peak=0");
}

#[test]
fn dsp_and_spatial_apis_resist_nan_and_inf_poisoning() {
    use crate::{
        mixer_compressor::GroupCompressor, mixer_echo::GroupEcho, mixer_insert::InsertBoundary,
        mixer_low_pass::GroupLowPass, mixer_reverb::GroupReverb,
    };

    // Spatial gain/pan & one-shot 2D gain
    assert_eq!(compute_spatial_gain_pan(Vec3::splat(f32::NAN), Vec3::X, Vec3::ZERO, 1.0, 10.0), (0.0, 0.0));
    assert_eq!(compute_spatial_gain_pan(Vec3::ZERO, Vec3::X, Vec3::splat(f32::INFINITY), 1.0, 10.0), (0.0, 0.0));
    assert_eq!(compute_spatial_gain_pan(Vec3::ZERO, Vec3::X, Vec3::X, f32::NAN, 10.0), (0.0, 0.0));
    assert_eq!(compute_spatial_gain_pan(Vec3::ZERO, Vec3::X, Vec3::X, 1.0, f32::NAN), (0.0, 0.0));
    let source = AudioSource { volume: 0.5, clip: AudioClipRef::BuiltIn("beep".into()), ..Default::default() };
    assert_eq!(source.one_shot_2d_gain(f32::NAN), 0.0);
    assert_eq!(source.one_shot_2d_gain(f32::INFINITY), 0.0);

    // Controlled 2D voice rejects non-finite volume without blasting to 1.0
    let mut engine = AudioEngine::new_headless();
    let vm = std::sync::Arc::new(());
    let owner = std::sync::Arc::downgrade(&vm);
    let id = engine.play_controlled(&owner, 0, &source, 0.25, true, None).unwrap();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(engine.update_controlled_2d(id, bad, true), Err(AudioError::InvalidVoiceParameter("volume")));
    }
    assert_eq!(engine.controlled_voice(&owner, 0), Some((id, PlaybackState::Playing)));

    // DSP inserts must recover cleanly with finite history after NaN/Inf input samples
    let boundary = InsertBoundary::default();
    let make_poisoned = |len: usize| {
        let mut frames = vec![Frame::new(0.25, -0.25); len];
        frames[0] = Frame::new(f32::NAN, f32::INFINITY);
        frames[1] = Frame::new(f32::NEG_INFINITY, f32::NAN);
        frames
    };
    let tail_finite = |frames: &[Frame], skip: usize| {
        frames[skip..].iter().all(|f| f.left.is_finite() && f.right.is_finite())
    };

    let mut lp = GroupLowPass::new(MixerLowPassDef { cutoff_hz: 1000.0, bypass: false }, 0, 48_000);
    let mut lp_frames = make_poisoned(128);
    lp.process(&mut lp_frames, 128, boundary, None);
    assert!(tail_finite(&lp_frames, 0));

    let mut rev = GroupReverb::new(MixerReverbDef { wet: 0.5, decay_seconds: 0.5, bypass: false }, 0, 48_000);
    let mut rev_frames = make_poisoned(4_800);
    rev.process(&mut rev_frames, 4_800, boundary, None);
    assert!(tail_finite(&rev_frames, 2));

    let mut echo = GroupEcho::new(MixerEchoDef { delay_ms: 1.0, feedback: 0.5, wet: 0.5, bypass: false }, 0, 48_000);
    let mut echo_frames = make_poisoned(512);
    echo.process(&mut echo_frames, 512, boundary, None);
    assert!(tail_finite(&echo_frames, 2));

    let mut comp = GroupCompressor::new(MixerCompressorDef { threshold_db: -12.0, ratio: 4.0, attack_ms: 1.0, release_ms: 10.0, bypass: false }, 0, 48_000);
    let mut comp_frames = make_poisoned(128);
    comp.process(&mut comp_frames, 128, boundary, None);
    assert!(tail_finite(&comp_frames, 2));
}

#[test]
fn deactivating_active_spatial_voice_stops_before_no_listener_warning() {
    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    app.world.insert_resource(ExternalHeadlessAudioClock);
    let listener = app.world.spawn((WorldTransform::IDENTITY, AudioListener::default())).id();
    let entity = app.world.spawn((
        WorldTransform::IDENTITY,
        AudioSource {
            clip: AudioClipRef::BuiltIn("chime".into()),
            looping: true,
            spatial: true,
            play_on_awake: true,
            ..Default::default()
        },
    )).id();
    begin_play_session(&mut app.world);
    app.tick(1.0 / 60.0);
    assert!(app.world.non_send::<AudioEngine>().entity_voice(entity).is_some());
    assert_eq!(app.world.non_send::<AudioEngine>().totals.no_active_listener_warnings, 0);

    // Deactivate both listener and spatial voice in the same frame: voice must stop before fallback check.
    app.world.entity_mut(listener).insert(SceneActive(false));
    app.world.entity_mut(entity).insert(SceneActive(false));
    app.tick(1.0 / 60.0);
    let audio = app.world.non_send::<AudioEngine>();
    assert!(audio.entity_voice(entity).is_none(), "deactivated source voice must stop immediately");
    assert_eq!(audio.totals.no_active_listener_warnings, 0, "deactivated voice must not trigger NoActiveListener");
}

#[path = "mixer_tests.rs"] mod mixer_runtime;
#[path = "mixer_processing_tests.rs"] mod mixer_processing;
#[path = "mixer_echo_tests.rs"] mod mixer_echo;
#[path = "mixer_low_pass_tests.rs"] mod mixer_low_pass;
#[path = "mixer_compressor_tests.rs"] mod mixer_compressor;
#[path = "mixer_reverb_tests.rs"] mod mixer_reverb;
#[path = "mixer_sends_tests.rs"] mod mixer_sends;
#[path = "reverb_zone_tests.rs"] mod reverb_zone;
