use super::*;
use crate::transaction::{NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog, TxError};
use me_asset::{AssetMeta, AudioAssetIndex, AudioClipHeader, AudioLoadType, AudioPayloadCompression, AudioPayloadEncoding, AudioSourceFormat, ImporterKind};
use me_audio::{AudioBus, AudioClipRef, AudioEngine, AudioFileClip, AudioListener, AudioSource, MixerGroupRef, VoiceParams};
use me_base::AssetGuid;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupId, MixerSnapshotId};
use std::{fs, path::PathBuf};

#[test]
fn audio_scene_authoring_and_restore_contract() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures");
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
    assert_eq!(camera.camera_follow_2d.as_ref().unwrap().target, me_render::SceneEntityBinding::Entity(23));

    let guid = AssetGuid::from_hash(b"scene-audio");
    let original = SerializedAudioSource {
        clip: AudioClipRef::Asset { guid, path: "assets/missing.ogg".into() }, bus: AudioBus::Music, volume: 0.375,
        pitch: 1.25, looping: true, loop_region: Some([600, 1_200]), priority: 93,
        play_on_awake: true, spatial: false, min_distance: 2.0, max_distance: 75.0, output_group: None,
    };
    assert!(ron::from_str::<SerializedAudioSource>("()").unwrap().play_on_awake);
    assert!(!AudioSource::default().play_on_awake);

    let mut world = World::new();
    let mut live = AudioSource::from(&original);
    live.clip_id = "compatibility-key".into();
    live.play_requested = true;
    let entity = world.spawn((LocalTransform::IDENTITY, AudioListener { enabled: false }, live)).id();
    let mut document = capture_scene_document(&mut world, "Audio");
    let stable_id = document.entities[0].stable_id;
    assert_eq!(document.entities[0].audio_source.as_ref(), Some(&original));
    assert_eq!(document.entities[0].audio_listener, Some(SerializedAudioListener { enabled: false }));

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
    assert_eq!(reopened_world.get::<AudioListener>(reopened_entity).map(|listener| listener.enabled), Some(false));

    files.add_audio_asset("renamed.wav", guid);
    let assets = AudioAssetIndex::scan(&files.0).unwrap();
    assert_eq!(document.refresh_audio_clip_paths(&assets), 1);
    assert_eq!(document.refresh_audio_clip_paths(&assets), 0);
    assert_eq!(document.entities[0].audio_source.as_ref().unwrap().clip, AudioClipRef::Asset { guid, path: "assets/renamed.wav".into() });

    exercise_history(&mut world, entity, &original);
    exercise_switch(&mut world, stable_id, &original, &files);
    println!("MSCENE22/23/24 preserved, author round-trip and history verified, switch voices/streams/files (3/2/2) -> (0/0/0)");
}

#[test]
fn audio_scene_reads_legacy_ron_bus_defaults() {
    let ron = include_str!("../../../me-scene/src/format/fixtures/audio_legacy_v51.ron");
    let scene = decode_scene_ron(ron).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.audio_startup_snapshot.is_none());
    for (row, (bus, group)) in scene.entities.iter().zip([(AudioBus::Music, MixerGroupId::MUSIC), (AudioBus::Sfx, MixerGroupId::SFX)]) {
        let source = row.audio_source.as_ref().unwrap();
        assert_eq!(source.bus, bus);
        assert!(source.output_group.is_none());
        assert_eq!(MixerGroupId::from(source.bus), group);
    }
    assert_eq!(scene.entities.len(), 2);

    // This project scene has been unchanged since the streaming-audio release.
    let released = include_str!("../../../../assets/audio-streaming-mvp/scenes/Main.mscene.ron");
    let scene = decode_scene_ron(released).unwrap();
    assert!(scene.audio_startup_snapshot.is_none());
    for (id, bus) in [(2, AudioBus::Music), (3, AudioBus::Sfx), (5, AudioBus::Ui)] {
        let source = scene.entities.iter().find(|row| row.stable_id == id).unwrap().audio_source.as_ref().unwrap();
        assert_eq!(source.bus, bus);
        assert!(source.output_group.is_none());
    }
    assert!(scene.entities.iter().find(|row| row.stable_id == 4).unwrap().audio_listener.is_some());
    let v51 = include_bytes!("../../../me-scene/src/format/fixtures/particles_3d_legacy_v51.bin");
    let v51_ron = include_str!("../../../me-scene/src/format/fixtures/particles_3d_legacy_v51.ron");
    assert_eq!(&v51[..8], b"MSCENE51");
    assert_eq!(binary::decode_scene_bin(v51).unwrap(), decode_scene_ron(v51_ron).unwrap());
}

#[test]
fn audio_scene_reads_original_mscene53_writer_archive() {
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/audio_released_v53.bin");
    let ron = include_str!("../../../me-scene/src/format/fixtures/audio_released_v53.ron");
    assert_eq!(&bytes[..8], b"MSCENE53");
    let scene = binary::decode_scene_bin(bytes).unwrap();
    assert_eq!(scene, decode_scene_ron(ron).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.audio_startup_snapshot.is_none());
    let [row] = scene.entities.as_slice() else { panic!("expected the historical audio scene record"); };
    assert_eq!(row.audio_listener, Some(SerializedAudioListener::default()));
    let source = row.audio_source.as_ref().unwrap();
    assert_eq!((source.bus, source.volume, source.pitch, source.loop_region), (AudioBus::Music, 0.375, 1.25, Some([600, 1_200])));
    assert!(source.output_group.is_none());
    assert_eq!(MixerGroupId::from(source.bus), MixerGroupId::MUSIC);
}

#[test]
fn audio_scene_mixer_archive_migrates_legacy_and_preserves_authored_routing() {
    let files = AudioArtifacts::named("mixer-archive");
    let older = SerializedAudioSource {
        clip: AudioClipRef::Asset { guid: AssetGuid::from_hash(b"v51-clip"), path: "assets/room.ogg".into() },
        bus: AudioBus::Music, volume: 0.375, pitch: 1.25, looping: true, loop_region: Some([11, 29]), priority: 93,
        play_on_awake: false, spatial: true, min_distance: 2.0, max_distance: 75.0, output_group: None,
    };
    assert_eq!(AudioSource::default().bus, AudioBus::Sfx);
    assert!(AudioSource::default().output_group.is_none());

    let v51 = legacy::encode_v51_audio_for_test(older.clone());
    let v51_path = files.0.join("legacy.mscene.bin");
    fs::write(&v51_path, &v51).unwrap();
    let legacy_mtime = fs::metadata(&v51_path).unwrap().modified().unwrap();
    let mut scene = load_scene_bin(&v51_path).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.audio_startup_snapshot.is_none());
    assert_eq!(scene.entities[0].audio_source.as_ref(), Some(&older));
    assert_eq!(scene.entities[0].audio_listener, Some(SerializedAudioListener::default()));
    assert!(scene.entities[0].sorting_group.is_some());
    assert!(scene.entities[1].audio_source.is_none());
    let v50 = binary::decode_scene_bin(&legacy::encode_v50_for_test(scene.clone())).unwrap();
    assert_eq!(v50, scene);
    let v49 = binary::decode_scene_bin(&legacy::encode_v49_for_test(scene.clone())).unwrap();
    assert_eq!(v49, scene);

    let resolved = MixerGroupRef { id: MixerGroupId::MUSIC, name_hint: "Previous".into() };
    let orphan = MixerGroupRef { id: MixerGroupId(AssetGuid::from_hash(b"deleted-mixer-group")), name_hint: "Renamed".into() };
    scene.entities[0].audio_source.as_mut().unwrap().output_group = Some(resolved);
    scene.entities[1].audio_source = Some(SerializedAudioSource { output_group: Some(orphan.clone()), ..Default::default() });
    let fallback = AudioMixerAsset::builtin_default();
    assert_eq!(fallback.resolve_group(&orphan), MixerGroupId::MASTER);
    let mut authored = fallback.clone();
    authored.groups.iter_mut().find(|group| group.id == MixerGroupId::MUSIC).unwrap().name = "Renamed".into();
    assert_eq!(scene.refresh_audio_group_name_hints(&authored), 1);
    assert_eq!(scene.refresh_audio_group_name_hints(&authored), 0);
    let refreshed = scene.entities[0].audio_source.as_ref().unwrap().output_group.as_ref().unwrap();
    assert_eq!((refreshed.id, refreshed.name_hint.as_str()), (MixerGroupId::MUSIC, "Renamed"));
    assert_eq!(scene.entities[1].audio_source.as_ref().unwrap().output_group.as_ref(), Some(&orphan));

    let snapshot = MixerSnapshotId(AssetGuid::from_hash(b"authored-startup-snapshot"));
    scene.audio_startup_snapshot = Some(snapshot);
    let bin_path = files.0.join("routed.mscene.bin");
    let ron_path = files.0.join("routed.mscene.ron");
    save_scene_bin(&bin_path, &scene).unwrap();
    save_scene_ron(&ron_path, &scene).unwrap();
    let bin = fs::read(&bin_path).unwrap();
    let ron = fs::read(&ron_path).unwrap();
    assert!(bin.starts_with(super::binary::SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&bin_path).unwrap(), scene);
    let reopened = load_scene_ron(&ron_path).unwrap();
    assert_eq!(reopened, scene);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &reopened).unwrap();
    assert_eq!(world.get_resource::<crate::SceneStartupSnapshot>().unwrap().0, snapshot);
    let entity = ids[&2];
    let original = scene.entities[1].audio_source.as_ref().unwrap();
    assert_eq!(SerializedAudioSource::from(world.get::<AudioSource>(entity).unwrap()), *original);
    let mut history = TransactionLog::default();
    let changed = SerializedAudioSource { output_group: None, ..original.clone() };
    let op = SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value: Some(changed.clone()) };
    assert_ne!(history.apply(&mut world, TransactionBatch { label: "Clear output group".into(), ops: vec![op] }).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(SerializedAudioSource::from(world.get::<AudioSource>(entity).unwrap()), changed);
    history.undo(&mut world).unwrap();
    assert_eq!(SerializedAudioSource::from(world.get::<AudioSource>(entity).unwrap()), *original);
    assert_eq!(capture_scene_document(&mut world, "Recaptured").audio_startup_snapshot, Some(snapshot));
    try_restore_scene_snapshot(&mut world, &v49).unwrap();
    assert!(world.get_resource::<crate::SceneStartupSnapshot>().is_none());

    assert_eq!(fs::read(&v51_path).unwrap(), v51);
    assert_eq!(fs::metadata(&v51_path).unwrap().modified().unwrap(), legacy_mtime);
    assert_eq!(fs::read(&bin_path).unwrap(), bin);
    assert_eq!(fs::read(&ron_path).unwrap(), ron);
    let names: std::collections::BTreeSet<_> = fs::read_dir(&files.0).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names, ["assets", "legacy.mscene.bin", "routed.mscene.bin", "routed.mscene.ron"].map(String::from).into());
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
    assert_eq!(world.get::<AudioListener>(restored).map(|listener| listener.enabled), Some(false));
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
    assert_eq!(world.get::<AudioListener>(restored).map(|listener| listener.enabled), Some(false));
    assert_eq!(crate::scene_record_id(world, restored), Some(stable_id));
}

struct AudioArtifacts(PathBuf);

impl AudioArtifacts {
    fn new() -> Self {
        Self::named("authoring")
    }

    fn named(case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts")
            .join(format!("scene-audio-test-{case}-{}", std::process::id()));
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
        for name in ["audio.mscene.ron", "audio.mscene.bin", "stream.pcm", "legacy.mscene.bin", "routed.mscene.bin", "routed.mscene.ron"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        for name in ["missing.ogg", "renamed.wav"] {
            let path = self.0.join("assets").join(name);
            let _ = fs::remove_file(AssetMeta::sidecar_path(&path));
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(self.0.join("assets"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn audio_scene_reads_original_mscene54_and_mscene55_and_rewrites_current() {
    use crate::SelectableTransition;
    use me_render::{SceneEntityBinding, VirtualCamera2D};

    for (magic, bytes, ron) in [
        (b"MSCENE54", include_bytes!("../../../me-scene/src/format/fixtures/audio_released_v54.bin").as_slice(), include_str!("../../../me-scene/src/format/fixtures/audio_released_v54.ron")),
        (b"MSCENE55", include_bytes!("../../../me-scene/src/format/fixtures/audio_released_v55.bin").as_slice(), include_str!("../../../me-scene/src/format/fixtures/audio_released_v55.ron")),
    ] {
        assert_eq!(&bytes[..8], magic);
        let mut scene = binary::decode_scene_bin(bytes).unwrap();
        assert_eq!(scene, decode_scene_ron(ron).unwrap());
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(scene.audio_startup_snapshot.is_none());
        let [controls, camera] = scene.entities.as_mut_slice() else { panic!("expected the two historical scene records"); };
        assert_eq!((controls.stable_id, camera.stable_id), (101, 102));
        let button = controls.ui_button.as_ref().unwrap();
        let toggle = controls.ui_toggle.as_ref().unwrap();
        assert_eq!((button.transition, toggle.transition), (SelectableTransition::SpriteSwap, SelectableTransition::SpriteSwap));
        assert!(toggle.is_on);
        for sprite in [&button.sprites.hovered, &toggle.sprites.disabled, &toggle.on_sprites.pressed] {
            let sprite = sprite.as_ref().unwrap();
            assert_eq!((sprite.path.as_str(), sprite.slice_id), ("assets/Probe.png", 17));
        }
        if magic == b"MSCENE55" {
            assert_eq!(camera.virtual_camera_2d, Some(VirtualCamera2D { enabled: true, priority: 19, orthographic_size: 7.5 }));
            assert_eq!(controls.virtual_camera_rig_2d, Some(SerializedVirtualCameraRig2D {
                enabled: true, cameras: [SceneEntityBinding::Entity(102), SceneEntityBinding::Missing(103)], blend_ticks: 23,
            }));
        } else {
            assert!(camera.virtual_camera_2d.is_none() && controls.virtual_camera_rig_2d.is_none());
        }
        let source = controls.audio_source.as_mut().unwrap();
        assert_eq!((source.bus, source.volume, source.output_group.as_ref()), (AudioBus::Music, 0.375, None));
        let orphan = MixerGroupRef { id: MixerGroupId(AssetGuid::from_hash(b"archive-orphan")), name_hint: "Removed group".into() };
        source.output_group = Some(orphan.clone());
        scene.audio_startup_snapshot = Some(MixerSnapshotId(AssetGuid::from_hash(b"archive-startup")));
        let cooked = binary::encode_scene_bin(&scene).unwrap();
        assert!(cooked.starts_with(super::binary::SCENE_BIN_MAGIC));
        let reopened = binary::decode_scene_bin(&cooked).unwrap();
        assert_eq!(reopened, scene);
        let route = reopened.entities[0].audio_source.as_ref().unwrap().output_group.as_ref().unwrap();
        assert_eq!(route, &orphan);
        assert_eq!(AudioMixerAsset::builtin_default().resolve_group(route), MixerGroupId::MASTER);
    }
}

#[test]
fn audio_scene_migrates_frozen_archives_and_round_trips_listener_state() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let released = root.join("../../assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron");
    let fixtures = root.join("../me-scene/src/format/fixtures");
    let mut scene = load_scene_ron(&released).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].audio_listener, Some(SerializedAudioListener::default()));
    assert!(scene.entities[1..].iter().all(|row| row.audio_listener.is_none()));
    scene.audio_startup_snapshot = Some(MixerSnapshotId(AssetGuid::from_hash(b"audio-listener-v57")));
    let frozen = fixtures.join("audio_listener_v57.bin");
    assert!(fs::read(&frozen).unwrap().starts_with(b"MSCENE57"));
    assert_eq!(load_scene_bin(&frozen).unwrap(), scene);
    assert_eq!(scene.entities[1].audio_source.as_ref().unwrap().output_group.as_ref().unwrap().name_hint, "Weapons");
    assert!(scene.entities[4].audio_source.as_ref().unwrap().output_group.is_none());
    let orphan = scene.entities[5].audio_source.as_ref().unwrap().output_group.as_ref().unwrap();
    assert_eq!(orphan.id, MixerGroupId(AssetGuid::from_bytes([140, 35, 84, 11, 191, 40, 90, 137, 153, 79, 200, 63, 88, 71, 94, 60])));

    let guid = AssetGuid::from_hash(b"legacy-rt-and-mixer");
    let target = me_asset::RenderTextureRef { guid: Some(guid), path: "assets/View.rendertexture.ron".into() };
    let snapshot = MixerSnapshotId(guid);
    scene.audio_startup_snapshot = Some(snapshot);
    let mut image = load_scene_ron(&fixtures.join("render_texture_v57.ron")).unwrap().entities.remove(0).ui_image.unwrap();
    image.set_render_texture(target.clone());
    scene.entities[0].ui_image = Some(image);
    scene.entities[0].camera_target_texture = Some(crate::CameraTargetTexture { target_guid: target.guid, target_path: target.path.clone() });
    let frozen = fixtures.join("audio_render_texture_v58.bin");
    assert!(fs::read(&frozen).unwrap().starts_with(b"MSCENE58"));
    assert_eq!(load_scene_bin(&frozen).unwrap(), scene);

    let disabled = SerializedAudioListener { enabled: false };
    scene.entities[0].audio_listener = Some(disabled);
    scene.entities[1].audio_listener = Some(SerializedAudioListener::default());
    let spatial = scene.entities[1].audio_source.as_mut().unwrap();
    (spatial.spatial, spatial.min_distance, spatial.max_distance) = (true, 2.0, 22.0);
    let artifacts = root.join("../../tmp/docs-artifacts/spatial-audio/task_e407d15c");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let ron_path = stage.path().join("Current.mscene.ron");
    let bin_path = stage.path().join("Current.mscene.bin");
    save_scene_ron(&ron_path, &scene).unwrap();
    let ron = fs::read_to_string(&ron_path).unwrap();
    assert_eq!(ron.matches("audio_listener:").count(), 2);
    assert!(ron.contains("enabled: false"));
    assert!(ron.contains("enabled: true"));
    assert_eq!(load_scene_ron(&ron_path).unwrap(), scene);
    save_scene_bin(&bin_path, &scene).unwrap();
    assert!(fs::read(&bin_path).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&bin_path).unwrap(), scene);

    let mut legacy_prefab: PrefabAsset = ron::from_str(&fs::read_to_string(released).unwrap()).unwrap();
    for row in &mut legacy_prefab.entities[1..] { row.parent_id = Some(1); }
    let legacy_prefab = crate::prefab_instance::upgrade_prefab(legacy_prefab).unwrap();
    assert_eq!(legacy_prefab.entities[0].audio_listener, Some(SerializedAudioListener::default()));
    assert!(legacy_prefab.entities[1].audio_listener.is_none());

    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Mixer".into(), entities: scene.entities.clone() };
    for row in &mut prefab.entities[1..] { row.parent_id = Some(1); }
    let authored = prefab.clone();
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let prefab = crate::prefab_instance::upgrade_prefab(prefab).unwrap();
    assert_eq!(prefab, authored);
    let mut world = World::new();
    let ids = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(world.get::<AudioListener>(ids[&1]).map(|listener| listener.enabled), Some(false));
    assert_eq!(world.get::<AudioListener>(ids[&2]).map(|listener| listener.enabled), Some(true));
    assert!(world.get::<AudioListener>(ids[&3]).is_none());
    assert_eq!(world.get::<crate::CameraTargetTexture>(ids[&1]).unwrap().target(), target);
    assert_eq!(world.get::<UiImage>(ids[&1]).unwrap().render_texture(), target);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    let backup = capture_scene_snapshot(&mut world, &scene.name);
    world.entity_mut(ids[&1]).insert(AudioListener::default());
    world.entity_mut(ids[&2]).remove::<AudioListener>().remove::<AudioSource>();
    world.remove_resource::<crate::SceneStartupSnapshot>();
    let restored = try_restore_scene_snapshot(&mut world, &backup).unwrap();
    let recaptured = capture_scene_document(&mut world, &scene.name);
    assert_eq!(recaptured.audio_startup_snapshot, Some(snapshot));
    for (actual, original) in recaptured.entities.iter().zip(&scene.entities) {
        assert_eq!((actual.stable_id, actual.parent_id, actual.sibling_index), (original.stable_id, original.parent_id, original.sibling_index));
        assert_eq!(actual.audio_listener, original.audio_listener);
        assert_eq!(actual.audio_source, original.audio_source);
        assert_eq!(actual.camera_target_texture, original.camera_target_texture);
        assert_eq!(actual.ui_image, original.ui_image);
    }
    assert_eq!(recaptured.entities.len(), scene.entities.len());
    assert_eq!(world.get::<AudioListener>(restored[&ids[&1].to_bits()]).map(|listener| listener.enabled), Some(false));
}

#[test]
fn audio_scene_listener_state_transaction_undo_and_redo() {
    let mut world = World::new();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::default();
    let apply = |log: &mut TransactionLog, world: &mut World, value| {
        let batch = TransactionBatch { label: "Listener state".into(), ops: vec![SceneOp::SetAudioListenerState { entity_bits: entity.to_bits(), value }] };
        assert!(log.dry_run(world, &batch).valid);
        log.apply(world, batch).unwrap().0
    };
    let disabled = SerializedAudioListener { enabled: false };
    let enabled = SerializedAudioListener::default();
    assert_ne!(apply(&mut log, &mut world, Some(disabled)), NOOP_TRANSACTION_ID);
    assert_ne!(apply(&mut log, &mut world, Some(enabled)), NOOP_TRANSACTION_ID);
    assert_eq!(apply(&mut log, &mut world, Some(enabled)), NOOP_TRANSACTION_ID);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AudioListener>(entity).map(|listener| listener.enabled), Some(false));
    log.undo(&mut world).unwrap();
    assert!(world.get::<AudioListener>(entity).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AudioListener>(entity).map(|listener| listener.enabled), Some(false));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AudioListener>(entity).map(|listener| listener.enabled), Some(true));

    world.entity_mut(entity).insert(crate::TransientSceneEntity);
    let entity_bits = entity.to_bits();
    let batch = TransactionBatch { label: "Transient listener state".into(), ops: vec![SceneOp::SetAudioListenerState { entity_bits, value: Some(disabled) }] };
    assert!(!log.dry_run(&world, &batch).valid);
    assert!(matches!(log.apply(&mut world, batch), Err(TxError::TransientEntityUnsupported(bits)) if bits == entity_bits));
    assert_eq!(world.get::<AudioListener>(entity).map(|listener| listener.enabled), Some(true));
}
