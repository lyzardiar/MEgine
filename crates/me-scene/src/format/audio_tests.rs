use super::*;
use crate::transaction::{NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog};
use me_asset::{AssetMeta, AudioAssetIndex, AudioClipHeader, AudioLoadType, AudioPayloadCompression, AudioPayloadEncoding, AudioSourceFormat, ImporterKind};
use me_audio::{AudioBus, AudioClipRef, AudioEngine, AudioFileClip, AudioListener, AudioSource, VoiceParams};
use me_base::AssetGuid;
use std::{fs, path::PathBuf};

#[test]
fn audio_scene_authoring_and_restore_contract() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/format/fixtures");
    let load_frozen = |version: &[u8], name: &str| {
        let ron = fixtures.join(name).with_extension("ron");
        let bin = ron.with_extension("bin");
        let original = fs::read(&bin).unwrap();
        assert!(original.starts_with(version));
        let scene = load_scene_bin(&bin).unwrap();
        assert_eq!(scene, load_scene_ron(&ron).unwrap());
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(scene.entities.iter().all(|record| record.audio_source.is_none() && record.audio_listener.is_none()));
        assert_eq!(fs::read(&bin).unwrap(), original);
        scene
    };
    let v22 = load_frozen(b"MSCENE22", "camera_follow_v22");
    assert_eq!(v22.entities.iter().find(|rec| rec.stable_id == 23).unwrap().ui_image.as_ref().unwrap().fill.amount, 0.375);
    let v23 = load_frozen(b"MSCENE23", "camera_follow_v23");
    let flipbook = &v23.entities[0].particle_system_2d.as_ref().unwrap().flipbook;
    assert_eq!(flipbook.frames.len(), 2);
    assert_eq!(flipbook.mode, me_vfx::ParticleFlipbookMode2D::FixedFps { fps: 24.0 });
    // This MSCENE24 witness was frozen from the original writer in 548e686.
    let v24 = load_frozen(b"MSCENE24", "sprite-normal-legacy-v24");
    let camera = v24.entities.iter().find(|rec| rec.stable_id == 10).unwrap();
    assert_eq!(camera.camera.unwrap().orthographic_size, 7.25);
    assert_eq!(camera.camera.unwrap().pixel_perfect_2d.unwrap().reference_resolution, [320, 180]);
    assert_eq!(camera.camera_follow_2d.unwrap().target, me_render::SceneEntityBinding::Entity(23));

    let guid = AssetGuid::from_hash(b"scene-audio");
    let original = SerializedAudioSource {
        clip: AudioClipRef::Asset { guid, path: "assets/missing.ogg".into() }, bus: AudioBus::Music, volume: 0.375,
        pitch: 1.25, looping: true, loop_region: Some([600, 1_200]), priority: 93,
        play_on_awake: true, spatial: false, min_distance: 2.0, max_distance: 75.0,
    };
    assert!(ron::from_str::<SerializedAudioSource>("()").unwrap().play_on_awake);
    assert!(!AudioSource::default().play_on_awake);

    let mut world = World::new();
    let mut live = AudioSource::from(&original);
    live.clip_id = "compatibility-key".into();
    live.play_requested = true;
    let entity = world.spawn((LocalTransform::IDENTITY, AudioListener, live)).id();
    let mut document = capture_scene_document(&mut world, "Audio");
    let stable_id = document.entities[0].stable_id;
    assert_eq!(document.entities[0].audio_source.as_ref(), Some(&original));
    assert_eq!(document.entities[0].audio_listener, Some(SerializedAudioListener));

    let files = AudioArtifacts::new();
    files.add_audio_asset("missing.ogg", AssetGuid::from_hash(b"unrelated"));
    assert_eq!(document.refresh_audio_clip_paths(&AudioAssetIndex::scan(&files.0).unwrap()), 0);
    let ron_path = files.0.join("audio.mscene.ron");
    let bin_path = files.0.join("audio.mscene.bin");
    save_scene_ron(&ron_path, &document).unwrap();
    save_scene_bin(&bin_path, &document).unwrap();
    let text = fs::read_to_string(&ron_path).unwrap();
    for runtime in ["play_requested", "clip_id", "cursor", "handle", "compatibility-key"] {
        assert!(!text.contains(runtime));
    }
    assert!(fs::read(&bin_path).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron_path).unwrap(), document);
    let reopened = load_scene_bin(&bin_path).unwrap();
    assert_eq!(reopened, document);
    let mut reopened_world = World::new();
    let reopened_entity = try_restore_scene_snapshot(&mut reopened_world, &reopened).unwrap()[&stable_id];
    assert_eq!(reopened_world.get::<AudioSource>(reopened_entity), Some(&AudioSource::from(&original)));
    assert!(reopened_world.get::<AudioListener>(reopened_entity).is_some());

    files.add_audio_asset("renamed.wav", guid);
    let assets = AudioAssetIndex::scan(&files.0).unwrap();
    assert_eq!(document.refresh_audio_clip_paths(&assets), 1);
    assert_eq!(document.refresh_audio_clip_paths(&assets), 0);
    assert_eq!(document.entities[0].audio_source.as_ref().unwrap().clip, AudioClipRef::Asset { guid, path: "assets/renamed.wav".into() });

    exercise_history(&mut world, entity, &original);
    exercise_switch(&mut world, stable_id, &original, &files);
    println!("MSCENE22/23/24 preserved, author round-trip and history verified, switch voices/streams/files (3/2/2) -> (0/0/0)");
}

fn exercise_history(world: &mut World, entity: Entity, original: &SerializedAudioSource) {
    let mut log = TransactionLog::default();
    let source = |entity: Entity, value: Option<SerializedAudioSource>| SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value };
    let listener = |entity: Entity, present| SceneOp::SetAudioListener { entity_bits: entity.to_bits(), present };
    let batch = |ops| TransactionBatch { label: "Audio author edit".into(), ops };
    let same = batch(vec![source(entity, Some(original.clone())), listener(entity, true)]);
    assert!(log.dry_run(world, &same).valid);
    assert_eq!(log.apply(world, same).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(log.undo_len(), 0);
    assert!(world.get::<AudioSource>(entity).unwrap().play_requested);

    let invalid = world.spawn_empty().id();
    let changed = SerializedAudioSource { volume: 0.625, pitch: 0.75, ..original.clone() };
    let rejected = batch(vec![source(entity, Some(changed.clone())), listener(invalid, true)]);
    assert!(!log.dry_run(world, &rejected).valid);
    assert!(log.apply(world, rejected).is_err());
    assert_eq!(log.undo_len(), 0);
    assert_eq!(SerializedAudioSource::from(world.get::<AudioSource>(entity).unwrap()), *original);

    let edit = batch(vec![source(entity, Some(changed.clone())), listener(entity, false)]);
    log.apply(world, edit).unwrap();
    assert_eq!(log.undo_len(), 1);
    assert_eq!(world.get::<AudioSource>(entity), Some(&AudioSource::from(&changed)));
    assert!(world.get::<AudioListener>(entity).is_none());

    let remove = batch(vec![source(entity, None), listener(entity, true)]);
    log.apply(world, remove).unwrap();
    assert!(world.get::<AudioSource>(entity).is_none());
    assert!(world.get::<AudioListener>(entity).is_some());
    log.undo(world).unwrap();
    assert_eq!(world.get::<AudioSource>(entity), Some(&AudioSource::from(&changed)));
    assert!(world.get::<AudioListener>(entity).is_none());
    log.redo(world).unwrap();
    assert!(world.get::<AudioSource>(entity).is_none());
    log.undo(world).unwrap();

    log.apply(world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let restored = log.undo_with_restored(world).unwrap().1[0];
    assert_ne!(restored, entity);
    log.undo(world).unwrap();
    assert_eq!(world.get::<AudioSource>(restored), Some(&AudioSource::from(original)));
    assert!(world.get::<AudioListener>(restored).is_some());
    log.redo(world).unwrap();
    assert_eq!(world.get::<AudioSource>(restored), Some(&AudioSource::from(&changed)));
    assert!(world.get::<AudioListener>(restored).is_none());
    log.undo(world).unwrap();
}

fn exercise_switch(world: &mut World, stable_id: u64, original: &SerializedAudioSource, files: &AudioArtifacts) {
    let backup = capture_scene_snapshot(world, "Before Play");
    let entity = Entity::from_bits(backup.entities[0].stable_id);
    assert_eq!(backup.entities[0].audio_source.as_ref(), Some(original));
    let guid = AssetGuid::from_hash(b"audio-scene-stream");
    let clip = AudioClipRef::Asset { guid, path: "assets/stream.wav".into() };
    let total_frames = 9_600;
    let pcm = 8_192i16.to_le_bytes().repeat(total_frames);
    let path = files.0.join("stream.pcm");
    fs::write(&path, &pcm).unwrap();
    let header = AudioClipHeader {
        header_version: 1, guid, source_format: AudioSourceFormat::WavPcmS16Le, load_type: AudioLoadType::Streaming,
        encoding: AudioPayloadEncoding::PcmI16Le, payload_compression: AudioPayloadCompression::None,
        source_channels: 1, effective_channels: 1, force_to_mono: false, preload_audio_data: false,
        sample_rate_hz: 48_000, total_frames: total_frames as u64, duration_sec: total_frames as f64 / 48_000.0,
        linear_peak: 0.25, peak_dbfs: -12.0, payload_byte_len: pcm.len() as u64, ogg_setup_byte_len: 0, seek_table: Vec::new(),
    };
    let mut audio = AudioEngine::new_headless();
    audio.register_file_clip(AudioFileClip::new(header, &path, 0)).unwrap();
    let preview = audio.play_preview(&clip, VoiceParams::default()).unwrap();
    let live = AudioSource { clip, volume: 0.8, play_requested: true, ..AudioSource::default() };
    let stream = audio.play_entity_voice(entity, &live, 1.0, 0.0).unwrap();
    let voice = audio.play_ref(&AudioClipRef::BuiltIn("beep".into()), VoiceParams::default()).unwrap();
    assert_eq!(audio.render_mock_into(&mut [0.0; 128]), 64);
    assert!(audio.voice_telemetry(voice).unwrap().cursor > 0);
    assert!(audio.voice_telemetry(stream).unwrap().cursor > 0);
    assert_eq!(audio.preview_slot(), Some(preview));
    assert_eq!((audio.active_voice_count(), audio.active_stream_count(), audio.stats().open_stream_files), (3, 2, 2));
    world.entity_mut(entity).insert(live).remove::<AudioListener>();
    world.insert_non_send(audio);

    let switched = SceneAsset { name: "Switch".into(), entities: Vec::new(), ..backup.clone() };
    assert!(try_restore_scene_snapshot(world, &switched).unwrap().is_empty());
    let audio = world.get_non_send::<AudioEngine>().unwrap();
    assert!(audio.preview_slot().is_none() && audio.entity_voice(entity).is_none());
    assert_eq!((audio.active_voice_count(), audio.active_stream_count(), audio.stats().open_stream_files), (0, 0, 0));
    fs::remove_file(path).unwrap();

    let restored = try_restore_scene_snapshot(world, &backup).unwrap()[&entity.to_bits()];
    assert_eq!(world.get::<AudioSource>(restored), Some(&AudioSource::from(original)));
    assert!(world.get::<AudioListener>(restored).is_some());
    assert_eq!(crate::scene_record_id(world, restored), Some(stable_id));
}

struct AudioArtifacts(PathBuf);

impl AudioArtifacts {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts")
            .join(format!("scene-audio-test-{}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn add_audio_asset(&self, file: &str, guid: AssetGuid) {
        let relative = format!("assets/{file}");
        let path = self.0.join(&relative);
        fs::write(&path, []).unwrap();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Audio);
        meta.guid = guid;
        meta.write(&path).unwrap();
    }
}

impl Drop for AudioArtifacts {
    fn drop(&mut self) {
        for name in ["audio.mscene.ron", "audio.mscene.bin", "stream.pcm"] { let _ = fs::remove_file(self.0.join(name)); }
        for name in ["missing.ogg", "renamed.wav"] {
            let path = self.0.join("assets").join(name);
            let _ = fs::remove_file(AssetMeta::sidecar_path(&path));
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(self.0.join("assets"));
        let _ = fs::remove_dir(&self.0);
    }
}
