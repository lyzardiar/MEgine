use super::*;
use crate::state::OpenMenu;

#[test]
fn audio_import_load_choices_stay_in_draft_until_applied_and_reopen_with_cooked_mode() {
    let (project, mut state, mut app, _) = setup();
    let path = project.0.join("assets/modes.wav");
    wav(&path, 3_200);
    let imported = host(&app).unwrap().import(&mut app, &project.0, &path, None).unwrap();
    state.focus_panel = FocusPanel::Project;
    click_asset(&mut state, path.clone(), false, false, &mut app, None);
    action("AudioImportType_2", &mut state, &mut app);
    action("AudioImportApplyBtn", &mut state, &mut app);
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let mode = |state: &EditorState| state.audio.draft.as_ref().unwrap().settings.unwrap().load_type;
    let before = history(&app);
    for (id, expected, cooked) in [
        ("AudioImportType_0", LoadType::DecompressOnLoad, me_audio::AudioLoadType::DecompressOnLoad),
        ("AudioImportType_1", LoadType::CompressedInMemory, me_audio::AudioLoadType::CompressedInMemory),
    ] {
        let bytes = fs::read(&sidecar).unwrap();
        let old = mode(&state);
        assert_ne!(old, expected);
        action("AudioImportLoadTypePickBtn", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::AudioLoadTypePick);
        action(id, &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert_eq!(mode(&state), expected);
        assert_eq!(fs::read(&sidecar).unwrap(), bytes);
        assert!(importer::history(&mut state, false));
        assert_eq!(mode(&state), old);
        assert!(importer::history(&mut state, true));
        assert_eq!(mode(&state), expected);
        action("AudioImportRevertBtn", &mut state, &mut app);
        assert_eq!(mode(&state), old);
        assert!(!state.audio.draft.as_ref().unwrap().dirty());
        action("AudioImportLoadTypePickBtn", &mut state, &mut app);
        action(id, &mut state, &mut app);
        action("AudioImportApplyBtn", &mut state, &mut app);
        assert!(!state.audio.draft.as_ref().unwrap().dirty());
        assert_eq!(me_asset::resolve_audio_backing(&project.0, imported.guid).unwrap().header.load_type, cooked);
        state.audio.draft = None;
        importer::inspect(&mut state, &mut app, &path);
        assert_eq!(mode(&state), expected);
        assert_eq!(state.audio.draft.as_ref().unwrap().asset.as_ref().unwrap().guid, imported.guid);
        assert_eq!(history(&app), before);
    }
    state.is_playing = true;
    action("AudioImportType_0", &mut state, &mut app);
    state.is_playing = false;
    state.audio.draft.as_mut().unwrap().loading = true;
    action("AudioImportType_0", &mut state, &mut app);
    assert_eq!(mode(&state), LoadType::CompressedInMemory);
    assert!(!state.audio.draft.as_ref().unwrap().dirty());
}

#[test]
fn audio_builtin_clip_choices_update_preview_length_undo_and_reject_stale_owner() {
    let (_project, mut state, mut app, owner) = setup();
    let choices = [
        ("AudioClip_BuiltIn_beep", AudioClipRef::BuiltIn("beep".into()), 7200),
        ("AudioClip_BuiltIn_chime", AudioClipRef::BuiltIn("chime".into()), 12000),
        ("AudioClip_None", AudioClipRef::None, 0),
    ];
    let before = history(&app);
    for (id, expected, frames) in choices {
        let old = app.world.get::<AudioSource>(owner).unwrap().clip.clone();
        action("AudioClipPickBtn", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::AudioClipPick);
        action(id, &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert_eq!(app.world.get::<AudioSource>(owner).unwrap().clip, expected);
        let selection = actions::source(&app, owner).unwrap();
        let view = actions::clip_view(&app, &state, &selection.clip);
        assert_eq!(view.frames, frames);
        if frames > 0 {
            assert_eq!(view.sample_rate, 48000);
            action("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
            assert_eq!(audio(&app).preview_telemetry().unwrap().total_frames, frames);
        }
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<AudioSource>(owner).unwrap().clip, old);
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<AudioSource>(owner).unwrap().clip, expected);
    }
    assert_eq!(history(&app), before + 3);
    action("AudioClipPickBtn", &mut state, &mut app);
    let other = app.world.spawn((LocalTransform::IDENTITY, SceneName("Other source".into()), AudioSource::default())).id();
    state.select_entity(Some(other), &app);
    action("AudioClip_BuiltIn_beep", &mut state, &mut app);
    assert_eq!(app.world.get::<AudioSource>(other).unwrap().clip, AudioClipRef::None);
    assert_eq!(history(&app), before + 3);
}
