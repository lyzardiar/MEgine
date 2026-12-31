use super::*;

pub(super) fn voice(engine: &AudioEngine, id: VoiceId) -> VoiceTelemetry {
    engine.voice_telemetry(id).unwrap()
}

#[test]
fn controlled_voice_spatial_tracks_listener_and_restores_2d_channels() {
    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    app.world.insert_resource(ExternalHeadlessAudioClock);
    let vm = std::sync::Arc::new(());
    let id = {
        let mut engine = app.world.non_send_mut::<AudioEngine>();
        engine.register_clip("constant", StaticSoundData { sample_rate: MOCK_SAMPLE_RATE,
            frames: vec![Frame::from_mono(0.25); 4800].into(), settings: Default::default(), slice: None });
        let source = AudioSource { clip_id: "constant".into(), ..Default::default() };
        let spatial = VoiceSpatial { position: Vec3::X * 5.0, min_distance: 1.0, max_distance: 9.0 };
        engine.play_controlled(&std::sync::Arc::downgrade(&vm), 1, &source, 1.0, true, Some(spatial)).unwrap()
    };
    let samples = |app: &mut App| {
        let pcm = render(&mut app.world.non_send_mut::<AudioEngine>(), 600);
        [pcm[1198], pcm[1199]]
    };
    let move_listener = |app: &mut App, x| {
        app.world.insert_resource(ListenerFrame(ListenerTelemetry { position: Vec3::X * x, ..Default::default() }));
        app.tick(1.0 / 60.0);
    };
    let [left, right] = samples(&mut app);
    assert!(left.abs() < 0.0001 && right > 0.08, "{left} {right}");
    move_listener(&mut app, 4.0);
    let [left, near_right] = samples(&mut app);
    assert!(left.abs() < 0.0001 && (near_right - right * 2.0).abs() < 0.0001, "{left} {near_right}");
    move_listener(&mut app, 6.0);
    let [left, right] = samples(&mut app);
    assert!((left - near_right).abs() < 0.0001 && right.abs() < 0.0001, "{left} {right}");
    move_listener(&mut app, 14.0);
    assert_eq!(samples(&mut app), [0.0, 0.0]);
    let moved = VoiceSpatial { position: Vec3::X * 15.0, min_distance: 1.0, max_distance: 9.0 };
    app.world.non_send_mut::<AudioEngine>().set_voice_spatial(id, Some(moved)).unwrap();
    let [left, right] = samples(&mut app);
    assert!(left.abs() < 0.0001 && (right - near_right).abs() < 0.0001, "{left} {right}");
    app.world.non_send_mut::<AudioEngine>().set_voice_spatial(id, None).unwrap();
    let [left, right] = samples(&mut app);
    assert!((left - 0.25).abs() < 0.0001 && (right - 0.25).abs() < 0.0001, "{left} {right}");
    let engine = app.world.non_send::<AudioEngine>();
    assert_eq!(engine.controlled_voice(&std::sync::Arc::downgrade(&vm), 1), Some((id, PlaybackState::Playing)));
}

#[test]
fn controlled_voice_fade_tracks_samples_and_survives_paused_seek() {
    let mut engine = AudioEngine::new_headless();
    let vm = std::sync::Arc::new(());
    let owner = std::sync::Arc::downgrade(&vm);
    engine.register_clip("constant", StaticSoundData { sample_rate: MOCK_SAMPLE_RATE,
        frames: vec![Frame::from_mono(0.25); 24_000].into(), settings: Default::default(), slice: None });
    let source = AudioSource { clip_id: "constant".into(), volume: 0.5, ..Default::default() };
    let id = engine.play_controlled(&owner, 1, &source, 0.8, true, None).unwrap();
    let rate = f64::from(MOCK_SAMPLE_RATE);
    let near = |actual: f32, expected: f32| assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
    engine.fade_voice(id, Some(0.0), 1.0, 4800.0 / rate).unwrap();
    let fade_in = render(&mut engine, 2400);
    near(fade_in[0], 0.0);
    near(fade_in[2398], 0.025);
    near(fade_in[4798], 0.05);
    engine.pause_voice(id);
    let seek = 12_000.5 / rate;
    engine.seek_voice_seconds(id, seek).unwrap();
    assert_eq!(engine.controlled_voice(&owner, 1), Some((id, PlaybackState::Paused)));
    assert!(peak(&render(&mut engine, 1200)) < 0.0001);
    assert!((engine.voice_position_seconds(id).unwrap() - seek).abs() < 1e-10);
    engine.resume_voice(id);
    let resumed = render(&mut engine, 2400);
    near(resumed[2398], 0.075);
    near(resumed[4798], 0.1);
    engine.fade_voice(id, None, 0.0, 2400.0 / rate).unwrap();
    let fade_out = render(&mut engine, 1200);
    near(fade_out[0], 0.1);
    near(fade_out[2398], 0.05);
    engine.fade_voice(id, None, 0.25, 1200.0 / rate).unwrap();
    let redirected = render(&mut engine, 1200);
    near(redirected[0], 0.05);
    near(redirected[2398], 0.025);
    engine.fade_voice(id, None, 0.0, 0.0).unwrap();
    assert_eq!(render(&mut engine, 1), [0.0, 0.0]);
    assert_eq!(engine.controlled_voice(&owner, 1), Some((id, PlaybackState::Playing)));
}

#[test]
fn controlled_voice_seconds_seek_and_pitch_render_stream_samples() {
    let mut engine = AudioEngine::new_headless();
    let mut pcm = 4096i16.to_le_bytes().repeat(10_000);
    pcm.extend(8192i16.to_le_bytes().repeat(10_000));
    let file = FileFixture::new(&pcm);
    let clip = add(&mut engine, header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 20_000, pcm.len()), &file, 0);
    let source = AudioSource { clip, ..Default::default() };
    let vm = std::sync::Arc::new(());
    let owner = std::sync::Arc::downgrade(&vm);
    let id = engine.play_controlled(&owner, 1, &source, 1.0, true, None).unwrap();
    let rate = f64::from(MOCK_SAMPLE_RATE);
    let at_frame = |engine: &AudioEngine, frame: f64| assert!((engine.voice_position_seconds(id).unwrap() * rate - frame).abs() < 1e-6);
    assert!((render(&mut engine, 600)[1198] - 0.125).abs() < 0.0001);
    at_frame(&engine, 600.0);
    engine.seek_voice_seconds(id, 32_000.5 / rate).unwrap();
    at_frame(&engine, 12_000.5);
    assert_eq!(engine.controlled_voice(&owner, 1), Some((id, PlaybackState::Playing)));
    assert!((render(&mut engine, 600)[1198] - 0.25).abs() < 0.0001);
    at_frame(&engine, 12_600.5);
    engine.set_voice_pitch(id, 2.0).unwrap();
    render(&mut engine, 600); // Let the existing 10 ms resampler transition settle.
    let before = engine.voice_position_seconds(id).unwrap() * rate;
    render(&mut engine, 600);
    at_frame(&engine, before + 1200.0);
    assert_eq!(engine.active_stream_count(), 1);
}

#[test]
fn controlled_voice_rejects_invalid_parameters_and_stale_ids() {
    let mut engine = AudioEngine::new_headless();
    let source = AudioSource { clip: AudioClipRef::BuiltIn("beep".into()), ..Default::default() };
    let vm = std::sync::Arc::new(());
    let owner = std::sync::Arc::downgrade(&vm);
    let id = engine.play_controlled(&owner, 1, &source, 1.0, false, None).unwrap();
    let invalid = |result: Result<(), AudioError>| assert!(matches!(result, Err(AudioError::InvalidVoiceParameter(_))), "{result:?}");
    for pitch in [0.0, f64::NAN, f64::INFINITY, MAX_PITCH + 1.0] { invalid(engine.set_voice_pitch(id, pitch)); }
    for seconds in [-1.0, f64::NAN, f64::INFINITY, f64::MAX] { invalid(engine.seek_voice_seconds(id, seconds)); }
    invalid(engine.fade_voice(id, None, 1.0, -0.1));
    invalid(engine.fade_voice(id, None, 1.0, f64::INFINITY));
    invalid(engine.fade_voice(id, Some(f32::NAN), 1.0, 0.1));
    invalid(engine.fade_voice(id, None, 1.1, 0.1));
    let spatial = VoiceSpatial { position: Vec3::new(f32::NAN, 0.0, 0.0), min_distance: 1.0, max_distance: 2.0 };
    invalid(engine.set_voice_spatial(id, Some(spatial)));
    invalid(engine.set_voice_spatial(id, Some(VoiceSpatial { position: Vec3::ZERO, min_distance: 2.0, max_distance: 1.0 })));
    assert!(matches!(engine.play_controlled(&owner, 1, &source, 1.0, false, Some(spatial)), Err(AudioError::InvalidVoiceParameter(_))));
    assert_eq!(engine.controlled_voice(&owner, 1), Some((id, PlaybackState::Playing)));
    assert_eq!(engine.voice_position_seconds(id), Ok(0.0));
    assert!(peak(&render(&mut engine, 600)) > 0.1);
    engine.stop_voice(id);
    assert_eq!(engine.set_voice_pitch(id, 1.0), Err(AudioError::InvalidVoice(id)));
    assert_eq!(engine.fade_voice(id, None, 0.0, 0.1), Err(AudioError::InvalidVoice(id)));
    assert_eq!(engine.seek_voice_seconds(id, 0.0), Err(AudioError::InvalidVoice(id)));
    assert_eq!(engine.voice_position_seconds(id), Err(AudioError::InvalidVoice(id)));
    assert_eq!(engine.set_voice_spatial(id, None), Err(AudioError::InvalidVoice(id)));
    assert!(engine.controlled_voice(&owner, 1).is_none());
    let id = engine.play_controlled(&owner, 1, &source, 1.0, true, None).unwrap();
    drop(vm);
    assert_eq!(engine.voice_position_seconds(id), Err(AudioError::InvalidVoice(id)));
}
