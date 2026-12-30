use super::*;
use crate::{control_actions::{click_asset, handle_unity_command}, state::{EditorState, FocusPanel}};
use me_audio::{AudioBus, AudioClipRef, AudioEngine, AudioListener, AudioSource, PlaybackState};
use me_ecs::{LocalTransform, WorldTransform};
use me_scene::{SceneName, TransactionLog};
use std::{fs, sync::atomic::{AtomicU64, Ordering}};

#[cfg(test)]
#[path = "audio_terminal_picker.rs"]
mod audio_terminal_picker;

#[path = "audio_asset_preview_ui_tests.rs"]
mod audio_asset_preview_ui_tests;

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn setup() -> (Project, EditorState, App, Entity) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/audio-streaming");
    let root = tmp.join(format!("editor-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let project = Project(root.clone());
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let entity = app.world.spawn((SceneName("Pulse".into()), LocalTransform::default(), WorldTransform::IDENTITY, AudioListener::default(), AudioSource::default())).id();
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Inspector;
    (project, state, app, entity)
}

pub(crate) fn wav(path: &Path, frames: u32) {
    wav_at_rate(path, frames, 48_000);
}

fn wav_at_rate(path: &Path, frames: u32, rate: u32) {
    let payload = frames * 4;
    let mut bytes = Vec::with_capacity((payload + 44) as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + payload).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(payload.to_le_bytes());
    for frame in 0..frames {
        let amplitude = if frame < frames / 2 { 1_000.0 } else { 16_384.0 };
        let sample = ((frame as f32 * 0.1).sin() * amplitude) as i16;
        bytes.extend(sample.to_le_bytes());
        bytes.extend(sample.to_le_bytes());
    }
    fs::write(path, bytes).unwrap();
}

fn action(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn audio(app: &App) -> &AudioEngine { app.world.get_non_send::<AudioEngine>().unwrap() }
fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn audio_editor_production_import_reject_apply_and_exclusive_preview() {
    let (project, mut state, mut app, entity) = setup();
    state.focus_panel = FocusPanel::Project;
    let broken = project.0.join("assets/broken.wav");
    fs::write(&broken, b"OggS broken container").unwrap();
    click_asset(&mut state, broken.clone(), false, false, &mut app, None);
    assert!(state.audio.draft.as_ref().unwrap().asset.is_err());
    assert!(!me_asset::AssetMeta::sidecar_path(&broken).exists());
    let cache = project.0.join("Library/Cache");
    assert_eq!(fs::read_dir(cache).unwrap().count(), 0, "rejected input published cache artifacts");

    let clip = project.0.join("assets/pulse.wav");
    wav(&clip, 24_000);
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    let original = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap().clone();
    assert_eq!(original.settings.load_type, LoadType::DecompressOnLoad);
    assert_eq!((original.clip.channels, original.clip.frames), (2, 24_000));
    assert!(original.clip.peaks[8] * 8.0 < original.clip.peaks[56], "waveform must follow source samples");
    action("AudioImportForceMonoToggle", &mut state, &mut app);
    action("AudioImportType_2", &mut state, &mut app);
    action("AudioImportApplyBtn", &mut state, &mut app);
    let applied = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap();
    assert_eq!(applied.guid, original.guid);
    assert_eq!(applied.clip.channels, 1, "{:?}", state.audio.draft.as_ref().unwrap().error);
    assert_eq!(me_asset::resolve_audio_backing(&project.0, original.guid).unwrap().header.load_type, me_audio::AudioLoadType::Streaming);

    action("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    assert_eq!((audio(&app).active_voice_count(), audio(&app).stats().open_stream_files), (1, 1));
    assert_eq!(production::residency_stats(&app).unwrap().live_leases, 1);
    let owner = Owner::Asset(clip);
    importer::transport(&mut state, &mut app, owner.clone(), Transport::Seek(6_000));
    assert_eq!(host(&app).unwrap().voice(&app, &owner).frame, 6_000);
    actions::select(&mut state, &mut app, Some(entity), FocusPanel::Hierarchy);
    assert_eq!(production::residency_stats(&app).unwrap(), Default::default());
    assert_eq!((audio(&app).active_voice_count(), audio(&app).stats().open_stream_files), (0, 0));
    app.world.get_mut::<AudioSource>(entity).unwrap().clip = AudioClipRef::BuiltIn("beep".into());
    action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert_eq!(audio(&app).active_voice_count(), 1);
    assert_eq!(host(&app).unwrap().voice(&app, &owner).playback, Playback::Stopped);
    action("AudioSrcPreviewStopBtn", &mut state, &mut app);
    assert_eq!(audio(&app).active_voice_count(), 0);
    assert!(!state.scene_dirty);
    assert_eq!(history(&app), 0);
}

#[test]
fn audio_editor_production_replacing_or_finishing_a_preview_releases_its_lease() {
    let (project, _, mut app, _) = setup();
    let host = host(&app).unwrap();
    for name in ["first.wav", "second.wav"] {
        let path = project.0.join("assets").join(name);
        wav(&path, 4_800);
        host.import(&mut app, &project.0, &path, None).unwrap();
        host.transport(&mut app, &project.0, &Owner::Asset(path), Transport::Play { spatialize_preview: false }).unwrap();
        let stats = production::residency_stats(&app).unwrap();
        assert_eq!((stats.slots, stats.live_leases), (1, 1));
    }
    production::advance_edit_preview(&mut app, 0.2);
    assert!(audio(&app).preview_slot().is_none());
    assert_eq!(production::residency_stats(&app).unwrap(), Default::default());
}

#[test]
fn relative_numeric_audio_uses_unrounded_volume_and_rejects_fractional_priority() {
    let (_project, mut state, mut app, entity) = setup();
    app.world.get_mut::<AudioSource>(entity).unwrap().volume = 0.12345;
    assert!(input::focus_number("AudioEdit_Volume", &mut state, &mut app));
    assert!(input::text_input(&mut state, "*=2"));
    input::finish_number(&mut state, &mut app, true);
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().volume, 0.2469);
    assert!(input::focus_number("AudioEdit_Priority", &mut state, &mut app));
    assert!(input::text_input(&mut state, "+=0.5"));
    input::finish_number(&mut state, &mut app, true);
    assert!(state.audio.number.as_ref().unwrap().rejected);
    assert_eq!(history(&app), 1);
    input::finish_number(&mut state, &mut app, false);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().volume, 0.12345);
}

#[test]
fn audio_source_spatial_audition_at_max_distance_is_silent_from_first_frame() {
    let (_project, mut state, mut app, entity) = setup();
    app.world.entity_mut(entity).remove::<AudioListener>().insert(LocalTransform::from_translation(me_base::Vec3::X * 40.0));
    app.world.spawn((AudioListener::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    {
        let mut source = app.world.get_mut::<AudioSource>(entity).unwrap();
        source.clip = AudioClipRef::BuiltIn("beep".into());
        source.max_distance = 40.0;
    }
    app.tick_edit_only();

    action("AudioSrcPreviewSpatialToggle", &mut state, &mut app);
    action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    let mut pcm = [0.0; 960];
    assert_eq!(app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut pcm), 480);
    assert_eq!(audio(&app).preview_telemetry().unwrap().cursor, 480);
    assert!(pcm.iter().all(|&sample| sample == 0.0));

    action("AudioSrcPreviewStopBtn", &mut state, &mut app);
    action("AudioSrcPreviewSpatialToggle", &mut state, &mut app);
    action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert_eq!(app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut pcm), 480);
    assert!(pcm.iter().any(|sample| sample.abs() > 0.01));
    assert!(!state.scene_dirty);
    assert_eq!(history(&app), 0);
}

#[test]
fn audio_import_apply_keeps_draft_and_external_sidecar_after_inspector_conflict() {
    check_external_audio_edit(false);
    check_external_audio_edit(true);
}

fn check_external_audio_edit(native: bool) {
    let (project, mut state, mut app, _) = setup();
    if native {
        production::install(&mut app, false);
        input::index_project(&mut state, &mut app);
    }
    state.focus_panel = FocusPanel::Project;
    let clip = project.0.join("assets/conflict.wav");
    wav(&clip, 24_000);
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    finish_native_inspection(&mut state, &mut app);
    action("AudioImportForceMonoToggle", &mut state, &mut app);
    let sidecar = me_asset::AssetMeta::sidecar_path(&clip);
    let mut external = me_asset::AssetMeta::read(&clip, "assets/conflict.wav", me_asset::ImporterKind::Audio).unwrap();
    external.guid = me_base::AssetGuid::from_hash(b"external audio GUID");
    external.audio.load_type = me_asset::AudioLoadType::Streaming;
    external.write(&clip).unwrap();
    let external_bytes = fs::read(&sidecar).unwrap();

    action("AudioImportApplyBtn", &mut state, &mut app);

    let draft = state.audio.draft.as_ref().unwrap();
    assert!(draft.dirty(), "conflict discarded the user's settings draft");
    assert!(draft.error.as_deref().is_some_and(|message| message.contains("changed")));
    assert_eq!(fs::read(&sidecar).unwrap(), external_bytes);
    assert_eq!(me_asset::AssetMeta::read(&clip, "assets/conflict.wav", me_asset::ImporterKind::Audio).unwrap().guid, external.guid);
    action("AudioImportRevertBtn", &mut state, &mut app);
    finish_native_inspection(&mut state, &mut app);
    let loaded = state.audio.draft.as_ref().unwrap();
    assert!(!loaded.dirty());
    assert_eq!(loaded.asset.as_ref().unwrap().guid, external.guid);
    assert_eq!(fs::read(&sidecar).unwrap(), external_bytes);
}

#[test]
fn audio_editor_production_play_pause_step_stop_restores_archive_and_history() {
    let (project, mut state, mut app, entity) = setup();
    let local = LocalTransform::from_translation(me_base::Vec3::new(-6.0, 0.0, 0.0));
    app.world.entity_mut(entity).insert((local, me_render::Camera3D { active: true, ..Default::default() }));
    let standby = app.world.spawn((SceneName("Standby".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY,
        me_render::Camera3D { active: false, ..Default::default() }, AudioListener { enabled: false })).id();
    let clip = project.0.join("assets/pulse.wav");
    wav(&clip, 24_000);
    let imported = host(&app).unwrap().import(&mut app, &project.0, &clip, None).unwrap();
    assert!(actions::drop_audio_asset(&mut state, &mut app, actions::DropAudioAsset { path: &clip, entity: Some(entity), position: [0.0; 3] }));
    let mut source = app.world.get_mut::<AudioSource>(entity).unwrap();
    (source.spatial, source.min_distance, source.max_distance) = (true, 2.0, 22.0);
    action("AudioPlayOnAwakeToggle", &mut state, &mut app);
    action("AudioLoopToggle", &mut state, &mut app);
    let source = app.world.get::<AudioSource>(entity).unwrap();
    assert!(source.play_on_awake && source.looping);
    assert_eq!(source.clip, AudioClipRef::Asset { guid: imported.guid, path: "assets/pulse.wav".into() });
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_Volume", "0.75"));
    assert_eq!(history(&app), 4);
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().volume, 0.75);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().volume, 1.0);
    state.redo(&mut app).unwrap();
    state.scene_dirty = false;
    action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert!(audio(&app).preview_slot().is_some());

    action("PlayButton", &mut state, &mut app);
    assert!(state.is_playing);
    assert!(audio(&app).preview_slot().is_none());
    for _ in 0..96 { app.tick_fixed_once(); }
    let voice = audio(&app).entity_voice_telemetry(entity).unwrap();
    assert_eq!((voice.state, voice.cursor, voice.loop_count), (PlaybackState::Playing, 4_800, 3));
    assert_eq!(audio(&app).stats().active_static_pcm_bytes, 192_000);
    action("PauseButton", &mut state, &mut app);
    app.tick_edit_only();
    assert_eq!(audio(&app).entity_voice_telemetry(entity).unwrap().cursor, 4_800);
    action("StepButton", &mut state, &mut app);
    let voice = audio(&app).entity_voice_telemetry(entity).unwrap();
    assert_eq!((voice.state, voice.cursor, voice.paused_by_editor_session), (PlaybackState::Paused, 5_600, true));
    assert_eq!(audio(&app).listener_telemetry().active, Some(entity));
    app.world.entity_mut(entity).remove::<AudioListener>();
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 12.0;
    app.world.get_mut::<AudioSource>(entity).unwrap().min_distance = 4.0;
    app.world.get_mut::<me_render::Camera3D>(entity).unwrap().active = false;
    app.world.get_mut::<me_render::Camera3D>(standby).unwrap().active = true;
    app.world.get_mut::<AudioListener>(standby).unwrap().enabled = true;
    action("StepButton", &mut state, &mut app);
    let after_switch = audio(&app).entity_voice_telemetry(entity).unwrap();
    assert_eq!((after_switch.id, after_switch.cursor), (voice.id, 6_400));
    assert_eq!(audio(&app).listener_telemetry().active, Some(standby));
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_Volume", "1.5"));
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().volume, 1.5);
    action("AudioBusMute_Sfx", &mut state, &mut app);
    let bus = audio(&app).bus_state(AudioBus::Sfx);
    action("GameMuteBtn", &mut state, &mut app);
    assert!(audio(&app).editor_mute());
    action("GameMuteBtn", &mut state, &mut app);
    assert!(!audio(&app).editor_mute());
    assert_eq!(audio(&app).bus_state(AudioBus::Sfx), bus);
    action("StopButton", &mut state, &mut app);

    let restored = state.selected.unwrap();
    let source = app.world.get::<AudioSource>(restored).unwrap();
    assert_eq!((source.volume, source.spatial, source.min_distance, source.max_distance), (0.75, true, 2.0, 22.0));
    assert_eq!(app.world.get::<LocalTransform>(restored), Some(&local));
    assert!(app.world.get::<me_render::Camera3D>(restored).unwrap().active);
    assert_eq!(app.world.get::<AudioListener>(restored).map(|listener| listener.enabled), Some(true));
    let restored_standby = app.world.query::<(&SceneName, &me_render::Camera3D, &AudioListener)>().iter(&app.world)
        .find(|(name, _, _)| name.0 == "Standby").unwrap();
    assert!(!restored_standby.1.active && !restored_standby.2.enabled);
    assert_eq!(history(&app), 4);
    assert!(!state.scene_dirty && !state.is_playing);
    assert_eq!((audio(&app).active_voice_count(), audio(&app).stats().open_stream_files), (0, 0));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(restored).unwrap().volume, 1.0);
}

#[test]
fn audio_editor_production_switch_mounts_new_scene_clips_before_next_script_tick() {
    use me_scene::scene_switch::{SceneChangeKind, verify};
    use me_script::{SceneSwitchQueue, SceneSwitchTarget};
    for (target, expected) in [
        (SceneSwitchTarget::Index(1), SceneChangeKind::Single),
        (SceneSwitchTarget::AdditiveIndex(1), SceneChangeKind::AdditiveLoad),
    ] {
        let (temp, _, mut app, _) = setup();
        let root = verify::prepare(&temp.0).unwrap();
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        let clip = root.join("assets/battle.wav");
        wav(&clip, 24_000);
        let imported = host(&app).unwrap().import(&mut app, &root, &clip, None).unwrap();
        let source = AudioSource {
            clip: AudioClipRef::Asset { guid: imported.guid, path: "assets/battle.wav".into() },
            spatial: false, play_on_awake: false, ..Default::default()
        };
        let mut next = me_ecs::World::new();
        for name in ["First", "Second"] {
            next.spawn((SceneName(name.into()), LocalTransform::IDENTITY, source.clone()));
        }
        me_scene::save_scene_ron(&root.join("assets/scenes/Sanctum.mscene.ron"),
            &me_scene::capture_scene_snapshot(&mut next, "Sanctum")).unwrap();
        state.open_scene_document(&root.join(verify::OUTPOST), &mut app).unwrap();
        state.enter_play_mode(&mut app);
        assert!(state.is_playing);
        assert_eq!(audio(&app).source_clip_duration(&source), None);
        assert!(app.world.resource_mut::<SceneSwitchQueue>().request(target));
        let actual = crate::play_scene_switch::advance_with(&mut app.world, |_, _| Ok(()));
        assert_eq!(actual, Some(expected), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
        assert_eq!(audio(&app).source_clip_duration(&source), Some(0.5));
        let stats = production::residency_stats(&app).unwrap();
        assert_eq!((stats.slots, stats.resident_slots, stats.live_leases), (1, 1, 1));
        assert!(stats.resident_payload_bytes > 0);
        if expected == SceneChangeKind::AdditiveLoad {
            assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::UnloadAdditive));
            assert_eq!(crate::play_scene_switch::advance_with(&mut app.world, |_, _| Err("rejected".into())), None);
            assert_eq!(production::residency_stats(&app), Some(stats));
            assert_eq!(audio(&app).source_clip_duration(&source), Some(0.5));
            assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::UnloadAdditive));
            assert_eq!(crate::play_scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(SceneChangeKind::AdditiveUnload));
            assert_eq!(audio(&app).source_clip_duration(&source), None);
            assert_eq!(production::residency_stats(&app).unwrap(), Default::default());
        }
        state.exit_play_mode(&mut app);
        assert_eq!(production::residency_stats(&app).unwrap(), Default::default());
    }
}

#[test]
fn audio_editor_production_switch_releases_stream_and_missing_reference_survives_save() {
    let (project, mut state, mut app, entity) = setup();
    let clip = project.0.join("assets/pulse.wav");
    wav(&clip, 24_000);
    let host = host(&app).unwrap();
    let settings = ImportSettings { load_type: LoadType::Streaming, force_to_mono: false, preload: true };
    host.import(&mut app, &project.0, &clip, None).unwrap();
    let imported = host.import(&mut app, &project.0, &clip, Some(settings)).unwrap();
    let reference = AudioClipRef::Asset { guid: imported.guid, path: "assets/pulse.wav".into() };
    app.world.entity_mut(entity).insert(AudioSource { clip: reference.clone(), play_on_awake: true, ..Default::default() });
    let scene = project.0.join("assets/Audio.mscene.ron");
    state.active_scene_path = Some(scene.clone());
    state.save_current_scene(&mut app);

    let replacement = project.0.join("assets/Replacement.mscene.ron");
    me_scene::save_scene_ron(&replacement, &crate::canvas_ops::new_2d_template()).unwrap();
    action("PlayButton", &mut state, &mut app);
    assert_eq!(audio(&app).stats().open_stream_files, 1);
    state.open_scene_document(&replacement, &mut app).unwrap();
    assert_eq!((audio(&app).active_voice_count(), audio(&app).stats().open_stream_files), (0, 0));
    let backing = me_asset::resolve_audio_backing(&project.0, imported.guid).unwrap();
    fs::remove_file(backing.path).unwrap();
    fs::remove_file(&clip).unwrap();

    state.open_scene_document(&scene, &mut app).unwrap();
    assert!(host.resolve(&app, &project.0, imported.guid).is_none());
    state.save_current_scene(&mut app);
    let saved = me_scene::load_scene_ron(&scene).unwrap();
    assert_eq!(saved.entities.iter().find_map(|entity| entity.audio_source.as_ref()).unwrap().clip, reference);
}

#[test]
fn audio_editor_production_listener_creation_undo_and_winner_are_consistent() {
    let (_project, mut state, mut app, first) = setup();
    action("CreateAudioListenerBtn", &mut state, &mut app);
    let second = state.selected.unwrap();
    assert_ne!(second, first);
    assert!(app.world.get::<AudioListener>(second).is_some());
    assert_eq!(history(&app), 1);

    app.world.entity_mut(first).insert(me_ecs::SiblingIndex(9));
    app.world.entity_mut(second).insert(me_ecs::SiblingIndex(3));
    app.tick_edit_only();
    assert_eq!(audio(&app).listener_telemetry().active, Some(second));
    assert_eq!(audio(&app).listener_telemetry().conflicts, vec![first]);
    assert_eq!(actions::active_listeners(&app), vec![second, first]);
    state.undo(&mut app).unwrap();
    app.tick_edit_only();
    assert_eq!(audio(&app).listener_telemetry().active, Some(first));
    assert!(audio(&app).listener_telemetry().conflicts.is_empty());
    state.redo(&mut app).unwrap();
    assert_eq!(actions::active_listeners(&app).len(), 2);
}

#[test]
fn audio_editor_production_spatial_inspector_transactions_and_narrow_layout() {
    use crate::keyboard::EditorKeyInput;
    use me_render::Camera3D;
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use winit::keyboard::KeyCode;

    let (_project, mut state, mut app, entity) = setup();
    let standby = app.world.spawn((SceneName("Inactive Camera Listener".into()), LocalTransform::default(), WorldTransform::IDENTITY,
        Camera3D { active: false, ..Default::default() }, AudioListener::default())).id();
    let camera = app.world.spawn((SceneName("Active Camera Without Listener".into()), LocalTransform::default(), WorldTransform::IDENTITY, Camera3D::default())).id();
    let group = me_audio::MixerGroupRef { id: AudioBus::Music.into(), name_hint: "Music".into() };
    app.world.get_mut::<AudioSource>(entity).unwrap().min_distance = f32::NAN;
    action("AudioSrcPreviewStopBtn", &mut state, &mut app);
    assert!(app.world.get::<AudioSource>(entity).unwrap().min_distance.is_nan());
    assert!(!state.scene_dirty && history(&app) == 0);
    {
        let mut source = app.world.get_mut::<AudioSource>(entity).unwrap();
        (source.min_distance, source.max_distance) = (15.0, 5.0);
        source.output_group = Some(group.clone());
    }
    let build = |state: &EditorState, app: &App, entity| {
        let mut tree = UiTree::new();
        let root = tree.spawn("TestInspector", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
        tree.set_root(root);
        ui::build(&mut tree, app, state, root, entity, 200.0);
        tree.compute_layout(200.0, 1500.0);
        tree
    };
    let node = |tree: &UiTree, name: &str| tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing {name}")).1.computed_rect;
    let tree = build(&state, &app, entity);
    for id in ["AudioEdit_MinDist", "AudioEdit_MaxDist", "AudioFixRangeBtn", "AudioOutputGroupPickBtn", "AudioAttenCurveBox"] {
        let rect = node(&tree, id);
        assert!(rect.x >= 0.0 && rect.x + rect.width <= 200.0 && rect.height >= 20.0, "{id} {rect:?}");
    }
    assert_eq!(node(&tree, "AudioEdit_MinDist").width, 80.0);
    assert_eq!(node(&tree, "AudioAttenCurveBox").height, 36.0);
    let tree = build(&state, &app, standby);
    assert!(!tree.iter().any(|(_, node)| node.name == "AudioLstDisableOthersBtn" || node.name == "AudioLstMakeOnlyActiveBtn"));
    assert!(tree.iter().any(|(_, node)| node.name == "AudioLstSelectWinnerBtn"));
    assert!(!state.scene_dirty && history(&app) == 0);

    let key = |state: &mut EditorState, app: &mut App, code| input::key(state, app, EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, [false; 3]);
    action("AudioEdit_MinDist", &mut state, &mut app);
    assert!(input::text_input(&mut state, "NaN"));
    assert!(key(&mut state, &mut app, KeyCode::KeyF));
    assert!(key(&mut state, &mut app, KeyCode::Enter));
    assert!(state.audio.number.as_ref().unwrap().rejected);
    assert!(key(&mut state, &mut app, KeyCode::Escape));
    assert!(state.audio.number.is_none() && !state.scene_dirty && history(&app) == 0);

    action("AudioFixRangeBtn", &mut state, &mut app);
    assert_eq!(history(&app), 1);
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().max_distance, 15.01);
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_MinDist", "99"));
    assert_eq!(history(&app), 2);
    let source = app.world.get::<AudioSource>(entity).unwrap();
    assert_eq!((source.min_distance, source.max_distance), (99.0, 99.01));
    assert_eq!(source.output_group.as_ref(), Some(&group));
    state.undo(&mut app).unwrap();
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_MaxDist", "-9"));
    assert_eq!(history(&app), 1);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().max_distance, 5.0);
    action("AudioSpatialToggle", &mut state, &mut app);
    assert!(!build(&state, &app, entity).iter().any(|(_, node)| node.name == "AudioAttenCurveBox"));
    state.undo(&mut app).unwrap();

    action("AudioLstEnabledToggle", &mut state, &mut app);
    state.select_entity(Some(standby), &app);
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).tier, Some(1));
    action("AudioLstActivateCamBtn", &mut state, &mut app);
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).tier, Some(0));
    state.undo(&mut app).unwrap();
    assert!(!app.world.get::<Camera3D>(standby).unwrap().active);
    action("AudioLstEnabledToggle", &mut state, &mut app);
    state.select_entity(Some(entity), &app);
    assert!(me_scene::resolve_scene_audio_listener(&app.world).active.is_none());
    let tree = build(&state, &app, entity);
    for id in ["AudioFixAttachToCamBtn", "AudioFixEnableExistingLstBtn", "CreateAudioListenerBtn"] {
        let rect = node(&tree, id);
        assert!(rect.x + rect.width <= 200.0 && rect.height >= 20.0);
        assert_eq!(crate::controls_ctx::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
    }
    action("AudioFixAttachToCamBtn", &mut state, &mut app);
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).active, Some(camera));
    action("AudioLstEnabledToggle", &mut state, &mut app);
    let duplicate = me_scene::resolve_scene_audio_listener(&app.world).conflicts[0];
    state.select_entity(Some(duplicate), &app);
    let depth = history(&app);
    action("AudioLstMakeOnlyActiveBtn", &mut state, &mut app);
    assert_eq!(history(&app), depth + 1);
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).active, Some(duplicate));
    state.undo(&mut app).unwrap();
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).conflicts, vec![duplicate]);
}

#[test]
fn audio_editor_production_ogg_playback_keeps_stream_budget_and_fixed_cursor() {
    let (project, mut state, mut app, entity) = setup();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-asset/tests/fixtures/bgm_horizon_stream.ogg");
    let clip = project.0.join("assets/horizon.ogg");
    fs::copy(fixture, &clip).unwrap();
    production::install(&mut app, false);
    input::index_project(&mut state, &mut app);
    state.focus_panel = FocusPanel::Project;
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    assert!(state.audio.draft.as_ref().unwrap().loading);
    assert!(!me_asset::AssetMeta::sidecar_path(&clip).exists());
    finish_native_inspection(&mut state, &mut app);
    assert_eq!(audio(&app).stats().active_static_pcm_bytes, 0);
    assert_eq!(audio(&app).active_voice_count(), 0);
    let info = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap();
    assert_eq!(info.settings.load_type, LoadType::Streaming);
    assert_eq!((info.clip.frames, info.clip.sample_rate), (3_072_000, 48_000));
    assert!(info.clip.peaks.iter().any(|&value| value > 0.1));
    let guid = info.guid;

    action("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    let asset = Owner::Asset(clip);
    importer::transport(&mut state, &mut app, asset.clone(), Transport::Seek(768_000));
    assert_eq!(host(&app).unwrap().voice(&app, &asset).frame, 768_000);
    actions::select(&mut state, &mut app, Some(entity), FocusPanel::Hierarchy);
    let source = AudioSource {
        clip: AudioClipRef::Asset { guid, path: "assets/horizon.ogg".into() },
        bus: AudioBus::Music, play_on_awake: true, looping: true, ..Default::default()
    };
    app.world.entity_mut(entity).insert(source);
    action("PlayButton", &mut state, &mut app);
    for _ in 0..600 { app.tick_fixed_once(); }
    let runtime = Owner::Runtime(entity);
    let host = host(&app).unwrap();
    assert_eq!(host.voice(&app, &runtime).frame, 480_000);
    assert_eq!(audio(&app).stats().active_static_pcm_bytes, 0);
    assert_eq!(audio(&app).active_stream_count(), 1);
    assert!(audio(&app).stream_pool_reserved_bytes() <= 524_288);

    action("PauseButton", &mut state, &mut app);
    let bytes = audio(&app).stats().file_bytes_read;
    app.tick_edit_only();
    assert_eq!(audio(&app).stats().file_bytes_read, bytes);
    assert_eq!(host.voice(&app, &runtime).frame, 480_000);
    action("StepButton", &mut state, &mut app);
    assert_eq!(host.voice(&app, &runtime).frame, 480_800);
    action("PauseButton", &mut state, &mut app);
    for _ in 0..120 { app.tick_fixed_once(); }
    assert_eq!(host.voice(&app, &runtime).frame, 576_800);
    importer::transport(&mut state, &mut app, runtime.clone(), Transport::Seek(62 * 48_000));
    for _ in 0..300 { app.tick_fixed_once(); }
    let voice = host.voice(&app, &runtime);
    assert_eq!((voice.loops, voice.frame), (1, 144_000));
    action("StopButton", &mut state, &mut app);
    assert_eq!((audio(&app).active_voice_count(), audio(&app).stats().open_stream_files), (0, 0));
    assert!(!state.scene_dirty);
    assert_eq!(history(&app), 0);
}

fn finish_native_inspection(state: &mut EditorState, app: &mut App) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.audio.draft.as_ref().is_some_and(|draft| draft.loading) {
        inspection::poll(state, app);
        assert!(Instant::now() < deadline, "audio preview did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
#[path = "audio_editor_production_workflow_tests.rs"]
mod workflow_tests;

#[cfg(test)]
#[path = "bus_picker.rs"]
mod bus_picker;
