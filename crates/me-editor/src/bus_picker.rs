use super::*;
use crate::state::OpenMenu;

#[test]
fn audio_bus_picker_changes_authored_and_play_routes_and_restores_on_stop() {
    let (_project, mut state, mut app, source) = setup();
    app.world.entity_mut(source).insert(AudioSource {
        bus: AudioBus::Ui,
        clip: AudioClipRef::BuiltIn("beep".into()),
        looping: true,
        ..Default::default()
    });
    let buses = [
        ("AudioBusPick_Master", AudioBus::Master),
        ("AudioBusPick_Music", AudioBus::Music),
        ("AudioBusPick_Sfx", AudioBus::Sfx),
        ("AudioBusPick_Ui", AudioBus::Ui),
    ];
    let before = history(&app);
    for (id, bus) in buses {
        let old = app.world.get::<AudioSource>(source).unwrap().bus;
        action("AudioBusPickBtn", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::AudioBusPick);
        action(id, &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert_eq!(app.world.get::<AudioSource>(source).unwrap().bus, bus);
        let depth = history(&app);
        action(id, &mut state, &mut app);
        assert_eq!(history(&app), depth);
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<AudioSource>(source).unwrap().bus, old);
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<AudioSource>(source).unwrap().bus, bus);
    }
    assert_eq!(history(&app), before + 4);
    state.scene_dirty = false;
    action("PlayButton", &mut state, &mut app);
    action("AudioRuntimePlayBtn", &mut state, &mut app);
    let play_depth = history(&app);
    let live_id = audio(&app).entity_voice(source).unwrap();
    for (id, bus) in buses {
        action(id, &mut state, &mut app);
        assert_eq!(app.world.get::<AudioSource>(source).unwrap().bus, bus);
        let voice = audio(&app).voice_telemetry(live_id).unwrap();
        assert_eq!((voice.bus, voice.state), (bus, PlaybackState::Playing));
        assert_eq!(audio(&app).mixer_voice_routes().collect::<Vec<_>>(), [me_project::audio_mixer::MixerGroupId::from(bus)]);
        assert_eq!(history(&app), play_depth);
    }
    action("AudioBusPick_Music", &mut state, &mut app);
    action("StopButton", &mut state, &mut app);
    let restored = state.selected.unwrap();
    assert_eq!(app.world.get::<AudioSource>(restored).unwrap().bus, AudioBus::Ui);
    assert_eq!(history(&app), before + 4);
    assert!(!state.scene_dirty && !state.is_playing);
    assert_eq!(audio(&app).active_voice_count(), 0);
}
