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

fn wav(path: &Path, frames: u32) {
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
    let owner = Owner::Asset(clip);
    importer::transport(&mut state, &mut app, owner.clone(), Transport::Seek(6_000));
    assert_eq!(host(&app).unwrap().voice(&app, &owner).frame, 6_000);
    actions::select(&mut state, &mut app, Some(entity), FocusPanel::Hierarchy);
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
        state.exit_play_mode(&mut app);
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

#[test]
fn native_audio_inspection_cold_warm_corrupt_cache_and_same_name_replacement() {
    let (project, mut state, mut app, _) = setup();
    // Enable native scheduling while keeping the deterministic mock device installed by setup.
    production::install(&mut app, false);
    input::index_project(&mut state, &mut app);
    state.focus_panel = FocusPanel::Project;
    let clip = project.0.join("assets/selected.wav");
    let other = project.0.join("assets/other.wav");
    wav(&clip, 4096);
    wav(&other, 1024);
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    assert!(state.audio.draft.as_ref().unwrap().loading);
    assert!(!me_asset::AssetMeta::sidecar_path(&clip).exists(), "selection must only enqueue");
    importer::transport(&mut state, &mut app, Owner::Asset(clip.clone()), Transport::Play);
    assert!(audio(&app).preview_slot().is_none());
    finish_native_inspection(&mut state, &mut app);
    let first = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap().clone();
    assert!(first.clip.waveform_warning.is_none());
    assert!(first.clip.peaks[8] * 8.0 < first.clip.peaks[56]);
    let cache = first.backing.with_extension("audio-peaks-v2");
    let bytes = fs::read(&cache).unwrap();
    let modified = fs::metadata(&cache).unwrap().modified().unwrap();
    let reimport = |state: &mut EditorState, app: &mut App| {
        action("AudioImportReimportBtn", state, app);
        assert!(state.audio.draft.as_ref().unwrap().loading);
        finish_native_inspection(state, app);
    };
    reimport(&mut state, &mut app);
    assert_eq!(fs::metadata(&cache).unwrap().modified().unwrap(), modified);
    fs::write(&cache, [0xff; 256]).unwrap();
    reimport(&mut state, &mut app);
    assert_eq!(fs::read(&cache).unwrap(), bytes);
    // Changing the file between display and Play invalidates the audition immediately.
    fs::rename(&other, &clip).unwrap();
    action("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().loading);
    assert!(audio(&app).preview_slot().is_none());
    finish_native_inspection(&mut state, &mut app);
    let updated = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap();
    assert_eq!(updated.guid, first.guid);
    assert_ne!(updated.backing, first.backing);
    assert_eq!(updated.clip.frames, 1024);
    assert!(audio(&app).preview_slot().is_none(), "a stale Play must never auto-start");
    action("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    assert!(audio(&app).preview_slot().is_some());
}

#[test]
fn step_frame_menu_and_shortcut_preserve_intent_after_audio_import_conflict() {
    use crate::{
        controls::EditorInputController,
        keyboard::EditorKeyInput,
        state::OpenMenu,
    };
    use winit::keyboard::{KeyCode, ModifiersState};

    for keyboard in [false, true] {
        let (project, mut state, mut app, _) = setup();
        state.focus_panel = FocusPanel::Project;
        let clip = project.0.join("assets/step.wav");
        wav(&clip, 512);
        click_asset(&mut state, clip.clone(), false, false, &mut app, None);
        let sidecar = me_asset::AssetMeta::sidecar_path(&clip);
        let saved = fs::read(&sidecar).unwrap();
        action("AudioImportForceMonoToggle", &mut state, &mut app);
        assert!(state.audio.draft.as_ref().unwrap().dirty());

        let mut input = EditorInputController::default();
        input.modifiers = ModifiersState::CONTROL | ModifiersState::ALT;
        let mut step = |state: &mut EditorState, app: &mut App| {
            if keyboard {
                for pressed in [true, false] {
                    input.route_key(
                        EditorKeyInput {
                            code: Some(KeyCode::KeyP),
                            pressed,
                            repeat: false,
                            text: None,
                        },
                        state,
                        app,
                        None,
                    );
                }
            } else {
                action("StepButton", state, app);
            }
        };

        if keyboard {
            state.open_menu = OpenMenu::AddComponent;
            step(&mut state, &mut app);
            assert_eq!(state.open_menu, OpenMenu::AddComponent);
            assert!(!state.is_playing && state.audio.deferred.is_none());
            state.close_menus();
        }

        step(&mut state, &mut app);
        assert!(!state.is_playing && state.audio.deferred.is_some());
        wav(&clip, 1024);
        action("AudioImportDirtyApplyBtn", &mut state, &mut app);
        let draft = state.audio.draft.as_ref().unwrap();
        assert!(draft.dirty() && draft.error.as_deref().is_some_and(|error| error.contains("changed")));
        assert!(!state.is_playing && state.audio.deferred.is_some());
        assert_eq!(fs::read(&sidecar).unwrap(), saved);

        action("AudioImportDirtyStayBtn", &mut state, &mut app);
        assert!(!state.is_playing && state.audio.deferred.is_none());
        assert!(state.audio.draft.as_ref().unwrap().dirty());
        assert_eq!(state.play_step_count, 0);
        assert_eq!(fs::read(&sidecar).unwrap(), saved);

        step(&mut state, &mut app);
        assert!(!state.is_playing && state.audio.deferred.is_some());
        action("AudioImportDirtyDiscardBtn", &mut state, &mut app);
        assert!(state.audio.deferred.is_none());
        assert!(!state.audio.draft.as_ref().unwrap().dirty());
        assert!(state.is_playing && state.is_paused);
        assert_eq!(state.play_step_count, 1);
        state.exit_play_mode(&mut app);
    }
}

#[test]
fn native_audio_preview_preserves_dirty_settings_and_rejects_a_broken_replacement() {
    let (project, mut state, mut app, _) = setup();
    production::install(&mut app, false);
    state.focus_panel = FocusPanel::Project;
    let clip = project.0.join("assets/dirty.wav");
    wav(&clip, 512);
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    finish_native_inspection(&mut state, &mut app);
    let sidecar = me_asset::AssetMeta::sidecar_path(&clip);
    let saved = fs::read(&sidecar).unwrap();
    action("AudioImportForceMonoToggle", &mut state, &mut app);
    fs::write(&clip, b"broken").unwrap();
    action("AudioImportApplyBtn", &mut state, &mut app);
    let draft = state.audio.draft.as_ref().unwrap();
    assert!(draft.dirty());
    assert!(draft.error.as_deref().unwrap().contains("changed"));
    assert_eq!(fs::read(&sidecar).unwrap(), saved);
    action("AssetReimportBtn", &mut state, &mut app);
    assert!(matches!(state.audio.deferred, Some(importer::Deferred::Reimport(_))));
    action("AudioImportDirtyStayBtn", &mut state, &mut app);
    assert!(state.audio.deferred.is_none() && state.audio.draft.as_ref().unwrap().dirty());
    action("AudioImportReimportBtn", &mut state, &mut app);
    action("AudioImportDirtyDiscardBtn", &mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().loading);
    finish_native_inspection(&mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().dirty(), "failed background reimport lost the draft");
    assert_eq!(fs::read(&sidecar).unwrap(), saved);
    assert!(importer::history(&mut state, false));
    assert!(!state.audio.draft.as_ref().unwrap().dirty(), "failed reimport lost audio undo history");
    assert!(importer::history(&mut state, true));
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    action("AudioImportRevertBtn", &mut state, &mut app);
    action("AudioImportReimportBtn", &mut state, &mut app);
    finish_native_inspection(&mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap_err().retained_cook);
    action("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    assert!(audio(&app).preview_slot().is_none());
}

#[test]
fn audio_import_summary_distinguishes_44100_hz_source_cook_and_draft_in_play() {
    use me_ui::{UiTree, WidgetKind};
    let (project, mut state, mut app, _) = setup();
    state.focus_panel = FocusPanel::Project;
    let clip = project.0.join("assets/stereo.wav");
    wav_at_rate(&clip, 512, 44_100);
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    action("AudioImportForceMonoToggle", &mut state, &mut app);
    let view = |state: &EditorState, app: &App| {
        let mut tree = UiTree::new();
        let root = importer_ui::build(&mut tree, app, state, &clip, 420.0, 720.0);
        tree.set_root(root);
        tree
    };
    let labels = |tree: &UiTree, id: &str| tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.clone()),
        _ => None,
    }).unwrap_or_default();
    let tree = view(&state, &app);
    assert!(labels(&tree, "AudioClipFormat").ends_with("44.1 kHz"));
    assert_eq!(labels(&tree, "AudioClipChannels"), "Imported: Stereo (2 ch)");
    assert_eq!(labels(&tree, "AudioClipDraftChannels"), "After Apply: Mono (1 ch)");
    action("AudioImportApplyBtn", &mut state, &mut app);
    let tree = view(&state, &app);
    assert_eq!(labels(&tree, "AudioClipSourceChannels"), "Source: Stereo (2 ch)");
    assert_eq!(labels(&tree, "AudioClipChannels"), "Imported: Mono (1 ch)");
    assert!(labels(&tree, "AudioClipDraftChannels").is_empty());

    state.is_playing = true;
    state.audio.focus_order.borrow_mut().clear();
    let tree = view(&state, &app);
    let node = tree.iter().find(|(_, node)| node.name == "AudioImportLoadTypePickBtn").unwrap().1;
    assert!(matches!(node.kind, WidgetKind::Panel));
    assert!(!state.audio.focus_order.borrow().iter().any(|id| id == &node.name));
    let sidecar = me_asset::AssetMeta::sidecar_path(&clip);
    let saved = fs::read(&sidecar).unwrap();
    action("AssetReimportBtn", &mut state, &mut app);
    action("AudioImportType_2", &mut state, &mut app);
    assert_eq!(fs::read(sidecar).unwrap(), saved);
    assert!(!state.audio.draft.as_ref().unwrap().dirty());
}

#[test]
fn audio_pitch_drag_reaches_numeric_bounds_and_undo_restores_value() {
    let (_, mut state, mut app, entity) = setup();
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_Pitch", "3.5"));
    let rect = me_ui::UiRect { x: 0.0, y: 0.0, width: 100.0, height: 16.0 };
    let start = super::pitch_fraction(3.5) * rect.width;
    assert!(input::begin_drag("Slider_AudioPitch", rect, start, &mut state, &mut app));
    let pitch = |app: &App| app.world.get::<AudioSource>(entity).unwrap().pitch;
    assert!((pitch(&app) - 3.5).abs() < 0.001);
    assert!(input::finish_drag(&mut state, &mut app, rect.width));
    assert_eq!(pitch(&app), 4.0);
    state.undo(&mut app).unwrap();
    assert_eq!(pitch(&app), 3.5);
    assert!(input::begin_drag("Slider_AudioPitch", rect, 0.0, &mut state, &mut app));
    assert!(input::finish_drag(&mut state, &mut app, 0.0));
    // The Inspector and scene both store f32. The runtime widens this to f64.
    let minimum = pitch(&app);
    assert_eq!(minimum, f64::from(me_audio::MIN_PITCH as f32));
    state.undo(&mut app).unwrap();
    assert_eq!(pitch(&app), 3.5);
    assert!(actions::write_number(&mut state, &mut app, "AudioEdit_Pitch", "0.05"));
    assert_eq!(pitch(&app), minimum);
}

#[test]
fn audio_clip_picker_project_refresh_import_bind_preview_and_duplicate_identity() {
    use me_ui::{UiStyle, UiTree, WidgetKind};

    let (project, mut state, mut app, entity) = setup();
    let source = project.0.join("assets/new.wav");
    wav(&source, 512);
    let id_in_picker = |state: &EditorState, app: &App| {
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
        let anchor = tree.spawn("AudioClipPickBtn", WidgetKind::Panel, UiStyle::default());
        tree.add_child(root, anchor);
        tree.set_root(root);
        tree.compute_layout(500.0, 650.0);
        input::clip_popup(&mut tree, root, state, app, [500.0, 650.0]);
        let id = tree.iter().find(|(_, node)| node.name.starts_with("AudioClip_Asset_")
            && matches!(node.kind, WidgetKind::Button { .. })).map(|(_, node)| node.name.clone());
        id
    };

    state.request_asset_refresh(&mut app);
    crate::control_actions::route_dynamic_click("Fav_Audio", false, &mut state, &mut app, None);
    assert_eq!(state.project_favorite, Some(crate::theme_ext::AssetFavorite::AllAudio));
    assert_eq!(state.project_items().first().map(|item| &item.path), Some(&source));
    assert!(!me_asset::AssetMeta::sidecar_path(&source).exists());
    action("AudioClipPickBtn", &mut state, &mut app);
    assert!(id_in_picker(&state, &app).is_none());

    state.close_menus();
    click_asset(&mut state, source.clone(), false, false, &mut app, None);
    let guid = state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap().guid;
    actions::select(&mut state, &mut app, Some(entity), FocusPanel::Inspector);
    action("AudioClipPickBtn", &mut state, &mut app);
    let id = id_in_picker(&state, &app).expect("imported clip appears without opening a fresh index");
    action(&id, &mut state, &mut app);
    let clip = || AudioClipRef::Asset { guid, path: "assets/new.wav".into() };
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().clip, clip());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().clip, AudioClipRef::None);
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().clip, clip());
    action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert_eq!(state.audio.preview_owner, Some(Owner::Source(entity)));
    assert_eq!(audio(&app).active_voice_count(), 1);
    action("AudioSrcPreviewStopBtn", &mut state, &mut app);
    assert_eq!(audio(&app).active_voice_count(), 0);

    let copy = project.0.join("assets/copied.wav");
    fs::copy(&source, &copy).unwrap();
    fs::copy(me_asset::AssetMeta::sidecar_path(&source), me_asset::AssetMeta::sidecar_path(&copy)).unwrap();
    state.request_asset_refresh(&mut app);
    action("AudioClipPickBtn", &mut state, &mut app);
    assert!(id_in_picker(&state, &app).is_none());
    assert!(host(&app).unwrap().resolve(&app, &state.project_root, guid).is_none());
    action(&id, &mut state, &mut app);
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().clip, clip());
}

#[test]
fn audio_clip_picker_narrow_mixer_add_snapshot_is_keyboard_reachable() {
    use crate::keyboard::EditorKeyInput;
    use me_project::audio_mixer::{MixerGroupId, MixerGroupOverride, MixerSnapshotDef, MixerSnapshotId, PROJECT_AUDIO_MIXER_REL_PATH};
    use me_ui::UiTree;
    use winit::keyboard::KeyCode;

    fn layout(state: &EditorState, app: &App) {
        state.mixer.focus_order.borrow_mut().clear();
        let mut tree = UiTree::new();
        let root = crate::audio_mixer_panel::build(&mut tree, app, state, 200.0, 650.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 650.0);
    }

    fn key(code: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
        layout(state, app);
        crate::audio_mixer_input::key(EditorKeyInput {
            code: Some(code), pressed: true, repeat: false, text: None,
        }, false, shift, state, app)
    }

    fn activate(id: &str, code: KeyCode, state: &mut EditorState, app: &mut App) {
        layout(state, app);
        let count = state.mixer.focus_order.borrow().len();
        for _ in 0..count {
            if state.mixer.focus.as_deref() == Some(id) { break; }
            assert!(key(KeyCode::Tab, false, state, app));
        }
        assert_eq!(state.mixer.focus.as_deref(), Some(id));
        assert!(key(code, false, state, app));
    }

    let (project, mut state, mut app, _) = setup();
    let clip = project.0.join("assets/mixer-draft.wav");
    wav(&clip, 512);
    state.focus_panel = FocusPanel::Project;
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    action("AudioImportForceMonoToggle", &mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    let sidecar = me_asset::AssetMeta::sidecar_path(&clip);
    let saved_import = fs::read(&sidecar).unwrap();

    let group = MixerGroupId::MUSIC;
    let first = MixerSnapshotId::new_v4().unwrap();
    let second = MixerSnapshotId::new_v4().unwrap();
    state.mixer.edit(|asset| {
        for (id, name, volume) in [(first, "First", 0.25), (second, "Second", 0.75)] {
            asset.snapshots.push(MixerSnapshotDef {
                id, name: name.into(), overrides: [(group, MixerGroupOverride { volume, muted: None })].into(),
            });
        }
    }).unwrap();
    state.mixer.save(&project.0).unwrap();
    state.mixer.sync(&mut app).unwrap();
    let mixer_path = project.0.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let saved_mixer = fs::read(&mixer_path).unwrap();
    let mixer_history = state.mixer.history_depths();
    let scene_history = history(&app);
    action("Win_AudioMixer", &mut state, &mut app);
    let select = |id: MixerSnapshotId, state: &mut EditorState, app: &mut App| {
        activate("MixerSnapshotPick", KeyCode::Space, state, app);
        activate(&format!("MixerSelectSnap_{}", id.0), KeyCode::Enter, state, app);
        assert_eq!(state.mixer.selected, id);
    };
    let preview = |id: MixerSnapshotId, state: &mut EditorState, app: &mut App| {
        activate("MixerSnapshotPick", KeyCode::Space, state, app);
        activate(&format!("Btn_MixerPreviewSnap_{}", id.0), KeyCode::Space, state, app);
        assert_eq!(audio(app).active_mixer_snapshot().0, id);
        assert!(audio(app).is_snapshot_transitioning());
    };

    select(first, &mut state, &mut app);
    assert_eq!(audio(&app).mixer_group_target_volume(group), Some(0.25));
    assert!(key(KeyCode::Escape, false, &mut state, &mut app));
    activate(&format!("MixerStripSelect_{}", group.0), KeyCode::Enter, &mut state, &mut app);
    activate("MixerAuditionPlayBtn", KeyCode::Enter, &mut state, &mut app);
    let audition_voice = audio(&app).preview_slot().unwrap();
    preview(second, &mut state, &mut app);
    assert_eq!(state.mixer.selected, first);
    assert_eq!(audio(&app).mixer_group_target_volume(group), Some(0.75));
    assert!(key(KeyCode::Escape, false, &mut state, &mut app));
    assert_eq!(state.mixer.focus.as_deref(), Some("MixerSnapshotPick"));
    assert_eq!(audio(&app).active_mixer_snapshot().0, first);
    assert_eq!(audio(&app).mixer_group_target_volume(group), Some(0.25));
    assert!(!audio(&app).is_snapshot_transitioning());
    assert_eq!(audio(&app).preview_slot(), Some(audition_voice));

    preview(second, &mut state, &mut app);
    select(second, &mut state, &mut app);
    assert_eq!(audio(&app).mixer_group_target_volume(group), Some(0.75));
    assert!(!audio(&app).is_snapshot_transitioning());
    assert!(key(KeyCode::Escape, false, &mut state, &mut app));
    assert_eq!(state.mixer.history_depths(), mixer_history);

    preview(first, &mut state, &mut app);
    app.world.get_non_send_mut::<AudioEngine>().unwrap().advance_mock(0.5);
    assert!(!audio(&app).is_snapshot_transitioning());
    let fader = format!("MixerFader_{}", group.0);
    activate(&fader, KeyCode::ArrowRight, &mut state, &mut app);
    let edited = state.mixer.selected_snapshot().overrides[&group].volume;
    assert!(edited > 0.75);
    activate(&format!("MixerGainEdit_{}", group.0), KeyCode::Enter, &mut state, &mut app);
    assert!(state.mixer.draft.is_some());
    assert!(key(KeyCode::Escape, false, &mut state, &mut app));
    assert!(state.mixer.draft.is_none());
    assert_eq!(audio(&app).active_mixer_snapshot().0, first);
    activate("MixerCancelSnapshotPreview", KeyCode::Space, &mut state, &mut app);
    assert_eq!(state.mixer.focus.as_deref(), Some("MixerSnapshotPick"));
    assert_eq!(audio(&app).active_mixer_snapshot().0, second);
    assert_eq!(audio(&app).mixer_group_target_volume(group), Some(edited));
    assert_eq!(audio(&app).preview_slot(), Some(audition_voice));
    assert_eq!(state.mixer.history_depths(), [mixer_history[0] + 1, 0]);
    assert_eq!(fs::read(&mixer_path).unwrap(), saved_mixer);
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    assert_eq!(fs::read(sidecar).unwrap(), saved_import);
    assert_eq!(history(&app), scene_history);

    activate("MixerAuditionStopBtn", KeyCode::Enter, &mut state, &mut app);
    assert!(audio(&app).preview_slot().is_none());
    state.is_playing = true;
    crate::audio_mixer_input::mode_changed(&mut state, true);
    preview(first, &mut state, &mut app);
    layout(&state, &app);
    assert!(!state.mixer.focus_order.borrow().iter().any(|id| {
        matches!(id.as_str(), "MixerCancelSnapshotPreview" | "Btn_MixerAddSnapshot")
    }));
    assert!(!key(KeyCode::Escape, false, &mut state, &mut app));
    assert_eq!(audio(&app).active_mixer_snapshot().0, first);
    state.is_playing = false;
    crate::audio_mixer_input::mode_changed(&mut state, false);
    assert!(!crate::audio_mixer_input::snapshot_preview_active(&state, &app));
    state.mixer.sync(&mut app).unwrap();

    activate("MixerSnapshotPick", KeyCode::Space, &mut state, &mut app);
    assert!(key(KeyCode::Tab, true, &mut state, &mut app));
    assert_eq!(state.mixer.focus.as_deref(), Some("Btn_MixerAddSnapshot"));
    let before = state.mixer.asset.snapshots.len();
    assert!(key(KeyCode::NumpadEnter, false, &mut state, &mut app));
    assert_eq!(state.mixer.asset.snapshots.len(), before + 1);
}

fn audio_drop_scene_tree() -> me_ui::UiTree {
    use me_ui::{UiStyle, UiTree, WidgetKind};
    let mut tree = UiTree::new();
    let viewport = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(600.0), height: Some(360.0), ..Default::default() });
    tree.set_root(viewport);
    tree.compute_layout(600.0, 360.0);
    tree
}

#[test]
fn audio_drop_scene_uses_cursor_plane_and_imports_only_on_release() {
    let (project, mut state, mut app, _) = setup();
    let path = project.0.join("assets/first.wav");
    wav(&path, 512);
    state.scene_is_2d = false;
    state.cam_target = me_base::Vec3::new(3.0, -2.0, 5.0);
    state.cam_yaw = 0.7;
    state.cam_pitch = -0.35;
    let tree = audio_drop_scene_tree();
    let rect = crate::controls_ctx::find_named_rect(&tree, "scene_view").unwrap();
    let before = history(&app);
    let cache = project.0.join("Library/Cache");
    let cache_entries = || fs::read_dir(&cache).map_or(0, |entries| entries.count());
    let before_hover = cache_entries();
    let mut positions = Vec::new();
    let mut second = None;
    for point in [[185.0, 120.0], [415.0, 210.0]] {
        input::hover_drop(&tree, point, &mut state, &app, &path);
        assert_eq!(state.audio.drop_feedback.as_ref().map(|(id, valid)| (id.as_str(), *valid)), Some(("scene_view", true)));
        assert_eq!(history(&app), before + positions.len());
        if positions.is_empty() {
            assert!(!me_asset::AssetMeta::sidecar_path(&path).exists());
            assert_eq!(cache_entries(), before_hover);
        }
        assert!(input::drop_asset(&tree, point, &mut state, &mut app, &path));
        assert!(state.audio.drop_feedback.is_none());
        assert!(me_asset::AssetMeta::sidecar_path(&path).is_file());
        let entity = state.selected.unwrap();
        let position = me_base::Vec3::from_array(app.world.get::<LocalTransform>(entity).unwrap().translation);
        let source = app.world.get::<AudioSource>(entity).unwrap();
        assert!(matches!(&source.clip, AudioClipRef::Asset { .. }));

        let camera = state.build_scene_camera(rect.width / rect.height);
        let clip = camera.proj * camera.view * position.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        let pixel = [rect.x + (ndc.x + 1.0) * rect.width * 0.5, rect.y + (1.0 - ndc.y) * rect.height * 0.5];
        assert!((point[0] - pixel[0]).abs() < 0.01 && (point[1] - pixel[1]).abs() < 0.01);
        let normal = (camera.position - state.cam_target).normalize();
        assert!((position - state.cam_target).dot(normal).abs() < 0.001);
        positions.push(position);
        second = Some(entity);
    }
    assert!(positions[0].distance(positions[1]) > 0.01);
    assert_eq!(history(&app), before + 2);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get_entity(second.unwrap()).is_err());
    assert_eq!(history(&app), before + 1);
}

#[test]
fn audio_drop_rechecks_file_and_refuses_invalid_targets_before_import() {
    let (project, mut state, mut app, _) = setup();
    let path = project.0.join("assets/changing.wav");
    wav(&path, 512);
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let tree = audio_drop_scene_tree();
    let point = [200.0, 150.0];
    let before = history(&app);
    input::hover_drop(&tree, point, &mut state, &app, &path);
    assert!(state.audio.drop_feedback.as_ref().is_some_and(|(_, valid)| *valid));
    fs::write(&path, b"OggS corrupt WAV").unwrap();
    assert!(!input::drop_asset(&tree, point, &mut state, &mut app, &path));
    input::hover_drop(&tree, point, &mut state, &app, &path);
    assert!(state.audio.drop_feedback.as_ref().is_some_and(|(_, valid)| !valid));
    assert!(!sidecar.exists());
    assert_eq!(history(&app), before);

    fs::write(&path, b"RIFF\x24\0\0\0WAVE").unwrap();
    input::hover_drop(&tree, point, &mut state, &app, &path);
    assert!(state.audio.drop_feedback.as_ref().is_some_and(|(_, valid)| *valid));
    assert!(!input::drop_asset(&tree, point, &mut state, &mut app, &path));
    assert!(!sidecar.exists());
    assert_eq!(history(&app), before);

    wav(&path, 512);
    let stale = app.world.spawn_empty().id();
    app.world.despawn(stale);
    assert!(!actions::drop_audio_asset(&mut state, &mut app,
        actions::DropAudioAsset { path: &path, entity: Some(stale), position: [0.0; 3] }));
    assert!(!sidecar.exists());
    assert_eq!(history(&app), before);
}

#[cfg(test)]
#[path = "bus_picker.rs"]
mod bus_picker;
