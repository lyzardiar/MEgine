use crate::{
    AudioEngine, AudioReverbZoneDef, ReverbZonePreset, evaluate_reverb_zones,
};
use me_ecs::World;
use me_project::audio_mixer::{AudioMixerAsset, MixerReverbDef};

#[test]
fn preset_parameters_are_calibrated_and_valid() {
    for preset in ReverbZonePreset::ALL {
        let (decay, wet) = preset.params();
        assert!(decay >= 0.05 && decay <= 20.0, "{preset:?} decay {decay}");
        assert!(wet >= 0.0 && wet <= 1.0, "{preset:?} wet {wet}");
        let zone = AudioReverbZoneDef::from_preset(1, [0.0; 3], 1.0, 5.0, 0, preset);
        zone.validate().unwrap();
    }
    assert_ne!(ReverbZonePreset::Room.params(), ReverbZonePreset::Cave.params());
    assert_ne!(ReverbZonePreset::Hall.params(), ReverbZonePreset::Underwater.params());
}

#[test]
fn validation_rejects_invalid_radii_wet_decay_and_non_finite_values() {
    let base = AudioReverbZoneDef::default();
    base.validate().unwrap();
    let cases = [
        AudioReverbZoneDef { inner_radius: -0.1, ..base },
        AudioReverbZoneDef { inner_radius: 12.0, outer_radius: 10.0, ..base },
        AudioReverbZoneDef { wet: -0.01, ..base },
        AudioReverbZoneDef { wet: 1.01, ..base },
        AudioReverbZoneDef { decay_seconds: 0.04, ..base },
        AudioReverbZoneDef { decay_seconds: 20.1, ..base },
        AudioReverbZoneDef { position: [f32::NAN, 0.0, 0.0], ..base },
        AudioReverbZoneDef { outer_radius: f32::INFINITY, ..base },
    ];
    for case in cases {
        assert!(case.validate().is_err(), "{case:?} should fail validation");
    }
}

#[test]
fn distance_falloff_inner_mid_outer_disabled_and_zero_radius() {
    let mut zone = AudioReverbZoneDef::from_preset(7, [0.0, 0.0, 0.0], 2.0, 10.0, 1, ReverbZonePreset::Custom);
    zone.decay_seconds = 3.0;
    zone.wet = 0.8;

    let inside = evaluate_reverb_zones([1.0, 0.0, 0.0], &[zone]);
    assert_eq!(inside.active_zone_count, 1);
    assert_eq!(inside.dominant_zone_id, Some(7));
    assert!((inside.wet - 0.8).abs() < 1e-6);
    assert!((inside.decay_seconds - 3.0).abs() < 1e-6);

    let mid = evaluate_reverb_zones([6.0, 0.0, 0.0], &[zone]);
    assert_eq!(mid.active_zone_count, 1);
    assert!((mid.wet - 0.4).abs() < 1e-6);
    assert!((mid.decay_seconds - 3.0).abs() < 1e-6);

    let outside = evaluate_reverb_zones([10.0, 0.0, 0.0], &[zone]);
    assert_eq!(outside.active_zone_count, 0);
    assert_eq!(outside.wet, 0.0);

    let disabled = AudioReverbZoneDef { enabled: false, ..zone };
    assert_eq!(evaluate_reverb_zones([0.0; 3], &[disabled]).active_zone_count, 0);

    let zero_radius = AudioReverbZoneDef { inner_radius: 0.0, outer_radius: 0.0, ..zone };
    assert_eq!(evaluate_reverb_zones([0.0; 3], &[zero_radius]).active_zone_count, 0);
}

#[test]
fn priority_override_and_equal_priority_weighted_blend() {
    let low = AudioReverbZoneDef {
        id: 1, enabled: true, position: [0.0; 3], inner_radius: 10.0, outer_radius: 20.0,
        priority: 0, preset: ReverbZonePreset::Custom, decay_seconds: 1.0, wet: 0.2,
    };
    let high = AudioReverbZoneDef {
        id: 2, enabled: true, position: [0.0; 3], inner_radius: 5.0, outer_radius: 10.0,
        priority: 5, preset: ReverbZonePreset::Custom, decay_seconds: 4.0, wet: 0.9,
    };
    let overridden = evaluate_reverb_zones([0.0; 3], &[low, high]);
    assert_eq!(overridden.active_zone_count, 1);
    assert_eq!(overridden.dominant_priority, Some(5));
    assert_eq!(overridden.dominant_zone_id, Some(2));
    assert!((overridden.wet - 0.9).abs() < 1e-6);
    assert!((overridden.decay_seconds - 4.0).abs() < 1e-6);

    // Equal-priority overlap: zone A at weight 0.75, zone B at weight 0.25.
    let a = AudioReverbZoneDef {
        id: 10, enabled: true, position: [0.0; 3], inner_radius: 0.0, outer_radius: 4.0,
        priority: 2, preset: ReverbZonePreset::Custom, decay_seconds: 4.0, wet: 0.8,
    };
    let b = AudioReverbZoneDef {
        id: 11, enabled: true, position: [4.0, 0.0, 0.0], inner_radius: 0.0, outer_radius: 4.0,
        priority: 2, preset: ReverbZonePreset::Custom, decay_seconds: 1.0, wet: 0.4,
    };
    let blended = evaluate_reverb_zones([1.0, 0.0, 0.0], &[a, b]);
    assert_eq!(blended.active_zone_count, 2);
    assert_eq!(blended.dominant_zone_id, Some(10));
    assert!((blended.decay_seconds - 3.25).abs() < 1e-5);
    assert!((blended.wet - 0.70 * 0.75).abs() < 1e-5);
}

#[test]
fn engine_updates_effective_reverb_zone_and_target_insert_on_listener_move() {
    let mut engine = AudioEngine::new_headless();
    let mut asset = AudioMixerAsset::builtin_default();
    asset.groups[2].reverb = Some(MixerReverbDef { bypass: false, wet: 0.0, decay_seconds: 1.2 });
    engine.apply_mixer_asset(asset).unwrap();
    engine.set_reverb_zone_target_group(Some(me_project::audio_mixer::MixerGroupId::SFX)).unwrap();

    let cave = AudioReverbZoneDef::from_preset(42, [10.0, 0.0, 0.0], 2.0, 10.0, 1, ReverbZonePreset::Cave);
    engine.set_reverb_zones(vec![cave]).unwrap();
    assert_eq!(engine.effective_reverb_zone().active_zone_count, 0);
    assert_eq!(engine.mixer_group_reverb(me_project::audio_mixer::MixerGroupId::SFX).unwrap().wet, 0.0);

    // Move listener inside the cave zone and trigger refresh via listener telemetry update.
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    engine.listener.active = Some(entity);
    engine.listener.position = me_base::Vec3::new(10.0, 0.0, 0.0);
    engine.refresh_reverb_zone();
    let resolved = engine.effective_reverb_zone();
    assert_eq!(resolved.active_zone_count, 1);
    assert_eq!(resolved.dominant_zone_id, Some(42));
    assert!((resolved.wet - ReverbZonePreset::Cave.params().1).abs() < 1e-6);
    let insert = engine.mixer_group_reverb(me_project::audio_mixer::MixerGroupId::SFX).unwrap();
    assert!((insert.wet - ReverbZonePreset::Cave.params().1).abs() < 1e-6);
    assert!((insert.decay_seconds - ReverbZonePreset::Cave.params().0).abs() < 1e-6);

    engine.clear_reverb_zones();
    assert_eq!(engine.effective_reverb_zone().active_zone_count, 0);
    assert_eq!(engine.mixer_group_reverb(me_project::audio_mixer::MixerGroupId::SFX).unwrap().wet, 0.0);
}
