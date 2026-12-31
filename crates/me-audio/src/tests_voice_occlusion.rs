use super::*;
use std::sync::Arc;

#[test]
fn controlled_voice_occlusion_filters_only_opted_in_voice_across_seek_pause_and_spatial_changes() {
    let mut engine = AudioEngine::new_headless();
    let mut world = me_ecs::World::new();
    let emitter = world.spawn_empty().id();
    let listener = world.spawn_empty().id();
    let frame = ListenerTelemetry { active: Some(listener), ..Default::default() };
    let vm = Arc::new(());
    let owner = Arc::downgrade(&vm);
    let samples = (0..48_000).map(|index| Frame::from_mono(if index % 2 == 0 { 0.25 } else { 0.0 })).collect::<Vec<_>>();
    engine.register_clip("occlusion", StaticSoundData { sample_rate: MOCK_SAMPLE_RATE, frames: samples.into(), settings: Default::default(), slice: None });
    let source = AudioSource { clip_id: "occlusion".into(), ..Default::default() };
    let right = VoiceSpatial { position: Vec3::X, min_distance: 2.0, max_distance: 10.0 };
    let left = VoiceSpatial { position: Vec3::NEG_X, ..right };
    let opt_in = engine.play_controlled(&owner, 1, &source, 1.0, true, Some(right)).unwrap();
    engine.play_controlled(&owner, 2, &source, 1.0, true, Some(left)).unwrap();
    let options = VoiceOcclusion { source: emitter, layer_mask: 1 << 31, blocked_gain: 0.25, cutoff_hz: 800.0 };
    let render_tail = |engine: &mut AudioEngine| render(engine, 1200).split_off(1200);
    let channel_peak = |pcm: &[f32], channel| pcm[channel..].iter().step_by(2).fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    engine.update_voice_occlusion(&frame, |_, _, _, _| panic!("default voices may not query physics"));
    let dry = render_tail(&mut engine);
    let dry_right = channel_peak(&dry, 1);
    let dry_left = channel_peak(&dry, 0);
    assert!(dry_right > 0.2 && dry_left > 0.2);
    let verify_blocked = |engine: &mut AudioEngine| {
        let block = render_tail(engine);
        assert!((channel_peak(&block, 0) - dry_left).abs() < 0.0001);
        let right = block[1..].iter().step_by(2);
        let mean = right.clone().sum::<f32>() / 600.0;
        let (min, max) = right.fold((f32::MAX, f32::MIN), |(min, max), &sample| (min.min(sample), max.max(sample)));
        assert!((mean - dry_right * 0.125).abs() < 0.001 && max - min < dry_right * 0.02, "right {min}..{max}, mean {mean}");
    };
    engine.set_voice_occlusion(opt_in, Some(options)).unwrap();
    let mut calls = 0;
    let update = |engine: &mut AudioEngine, calls: &mut usize| engine.update_voice_occlusion(&frame, |candidate, ear, direction, distance| {
        assert_eq!((candidate, ear, direction, distance), (options, listener, Vec3::X, 1.0));
        *calls += 1;
        true
    });
    update(&mut engine, &mut calls);
    assert_eq!(calls, 1);
    verify_blocked(&mut engine);
    engine.seek_voice_seconds(opt_in, 0.25).unwrap();
    verify_blocked(&mut engine);

    engine.pause_voice(opt_in);
    engine.update_voice_occlusion(&frame, |_, _, _, _| panic!("paused voice queried physics"));
    assert!(channel_peak(&render_tail(&mut engine), 1) < 0.0001);
    engine.resume_voice(opt_in);
    update(&mut engine, &mut calls);
    verify_blocked(&mut engine);

    engine.set_voice_spatial(opt_in, None).unwrap();
    engine.update_voice_occlusion(&frame, |_, _, _, _| panic!("2D voice queried physics"));
    assert!((channel_peak(&render_tail(&mut engine), 1) * 2.0_f32.sqrt() - dry_right).abs() < 0.001);
    engine.set_voice_spatial(opt_in, Some(right)).unwrap();
    update(&mut engine, &mut calls);
    verify_blocked(&mut engine);

    engine.update_voice_occlusion(&ListenerTelemetry::default(), |_, _, _, _| panic!("missing listener queried physics"));
    assert!((channel_peak(&render_tail(&mut engine), 1) - dry_right).abs() < 0.0001);
    drop(vm);
    engine.update_voice_occlusion(&frame, |_, _, _, _| panic!("retired VM voice queried physics"));
    engine.reap_finished();
    assert_eq!(engine.active_voice_count(), 0);
}
