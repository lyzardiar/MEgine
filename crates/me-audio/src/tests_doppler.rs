use super::*;
use me_ecs::Entity;
use std::sync::Arc;

fn spatial(x: f32) -> VoiceSpatial { VoiceSpatial { position: Vec3::X * x, min_distance: 1.0, max_distance: 40.0 } }

fn setup() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true });
    app.world.insert_resource(ExternalHeadlessAudioClock);
    let listener = app.world.spawn_empty().id();
    (app, listener)
}

fn sample(app: &mut App, listener: Option<Entity>, x: f32, dt: f32) {
    app.world.insert_resource(ListenerFrame(ListenerTelemetry { active: listener, position: Vec3::X * x, ..Default::default() }));
    app.tick(dt);
}

fn move_source(app: &mut App, id: VoiceId, x: f32, reset: bool) {
    app.world.non_send_mut::<AudioEngine>().set_voice_spatial_with_motion_reset(id, Some(spatial(x)), reset).unwrap();
}

fn assert_pitch(engine: &mut AudioEngine, id: VoiceId, expected: f64) {
    render(engine, 600);
    let before = engine.voice_position_seconds(id).unwrap();
    render(engine, 480);
    let pitch = (engine.voice_position_seconds(id).unwrap() - before) * f64::from(MOCK_SAMPLE_RATE) / 480.0;
    assert!((pitch - expected).abs() < 0.0001, "pitch {pitch}, expected {expected}");
}

#[test]
fn doppler_tracks_radial_motion_and_rebases_on_discontinuities() {
    let (mut app, listener) = setup();
    let other = app.world.spawn_empty().id();
    let owner = Arc::new(());
    let id = {
        let mut engine = app.world.non_send_mut::<AudioEngine>();
        engine.register_clip("doppler", StaticSoundData { sample_rate: MOCK_SAMPLE_RATE,
            frames: vec![Frame::from_mono(0.25); 48_000].into(), settings: Default::default(), slice: None });
        let source = AudioSource { clip_id: "doppler".into(), ..Default::default() };
        engine.play_controlled(&Arc::downgrade(&owner), 1, &source, 1.0, true, Some(spatial(5.0))).unwrap()
    };
    let check = |app: &mut App, expected| assert_pitch(&mut app.world.non_send_mut::<AudioEngine>(), id, expected);
    let dt = 0.02;
    sample(&mut app, Some(listener), 0.0, dt);
    move_source(&mut app, id, 4.6, false);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 1.0);

    app.world.non_send_mut::<AudioEngine>().set_voice_doppler(id, true).unwrap();
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 1.0);
    move_source(&mut app, id, 4.2, false);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 343.0 / 323.0);
    move_source(&mut app, id, 4.6, false);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 343.0 / 363.0);
    sample(&mut app, Some(listener), 0.4, dt);
    check(&mut app, 363.0 / 343.0);
    sample(&mut app, Some(other), 0.8, dt);
    check(&mut app, 1.0);
    sample(&mut app, None, 1.2, dt);
    check(&mut app, 1.0);

    sample(&mut app, Some(listener), 0.0, dt);
    move_source(&mut app, id, 3.0, false);
    sample(&mut app, Some(listener), 0.0, 0.2);
    check(&mut app, 1.0);
    sample(&mut app, Some(listener), 0.0, dt);
    move_source(&mut app, id, 8.0, false);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 1.0);
    move_source(&mut app, id, 7.6, false);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 343.0 / 323.0);

    move_source(&mut app, id, 7.2, true);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 1.0);
    move_source(&mut app, id, 6.8, false);
    sample(&mut app, Some(listener), 0.0, dt);
    {
        let mut engine = app.world.non_send_mut::<AudioEngine>();
        engine.set_voice_pitch(id, 1.5).unwrap();
        assert_pitch(&mut engine, id, 1.5 * 343.0 / 323.0);
        engine.pause_voice(id);
    }
    move_source(&mut app, id, 6.4, false);
    app.world.non_send_mut::<AudioEngine>().resume_voice(id);
    sample(&mut app, Some(listener), 0.0, dt);
    check(&mut app, 1.5);
}

#[test]
fn doppler_preserves_effective_pitch_across_static_and_streaming_seek() {
    let (mut app, listener) = setup();
    let owner = Arc::new(());
    let static_pcm = 0.125f32.to_le_bytes().repeat(48_000);
    let stream_pcm = 4096i16.to_le_bytes().repeat(48_000);
    let static_file = FileFixture::new(&static_pcm);
    let stream_file = FileFixture::new(&stream_pcm);
    for (load_type, encoding, file, byte_len) in [
        (AudioLoadType::DecompressOnLoad, AudioPayloadEncoding::PcmF32Le, &static_file, static_pcm.len()),
        (AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, &stream_file, stream_pcm.len()),
    ] {
        let id = {
            let mut engine = app.world.non_send_mut::<AudioEngine>();
            let clip = add(&mut engine, header(load_type, encoding, 48_000, byte_len), file, 0);
            let source = AudioSource { clip, ..Default::default() };
            let id = engine.play_controlled(&Arc::downgrade(&owner), 1, &source, 1.0, true, Some(spatial(5.0))).unwrap();
            engine.set_voice_doppler(id, true).unwrap();
            id
        };
        sample(&mut app, Some(listener), 0.0, 0.02);
        move_source(&mut app, id, 4.6, false);
        sample(&mut app, Some(listener), 0.0, 0.02);
        let mut engine = app.world.non_send_mut::<AudioEngine>();
        engine.seek_voice_seconds(id, 0.25).unwrap();
        assert!((engine.voice_position_seconds(id).unwrap() - 0.25).abs() < 1e-9);
        assert_pitch(&mut engine, id, 343.0 / 323.0);
    }
}
