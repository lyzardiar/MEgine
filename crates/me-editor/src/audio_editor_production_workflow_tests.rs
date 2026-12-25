use super::*;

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
    importer::transport(&mut state, &mut app, Owner::Asset(clip.clone()), Transport::Play { spatialize_preview: false });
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
    let start = super::super::pitch_fraction(3.5) * rect.width;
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
