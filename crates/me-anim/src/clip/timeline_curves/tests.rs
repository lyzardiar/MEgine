use super::*;
use me_base::Quat;
use me_ecs::LocalTransform;

fn timeline() -> TimelinePlayer {
    TimelinePlayer {
        duration: 5.0,
        curve_mode: CurveInterpMode::Linear,
        translation_keys: [(0.0, 0.0), (2.0, 8.0), (3.0, 12.0), (5.0, 20.0)].map(|(time, value)| (time, Vec3::splat(value))).into(),
        rotation_keys: vec![(0.0, Quat::IDENTITY), (2.0, Quat::from_rotation_y(1.0))],
        scale_keys: vec![(0.0, Vec3::ONE), (2.0, Vec3::splat(2.0))],
        ..Default::default()
    }
}

#[test]
fn timeline_curve_mixes_segments_and_scales_hermite_tangents_by_seconds() {
    let mut player = timeline();
    let rotation = player.evaluate_rotation_at(0.5);
    assert!(player.set_key_curve(0, 0, TimelineKeyCurve { mode: Some(CurveInterpMode::Stepped), out_tangent: [Some(50.0); 3], ..Default::default() }));
    assert!(player.set_key_curve(0, 2, TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), out_tangent: [Some(8.0), None, Some(-4.0)], ..Default::default() }));
    assert!(player.set_key_curve(0, 3, TimelineKeyCurve { in_tangent: [None, Some(4.0), None], ..Default::default() }));
    assert_eq!(player.evaluate_translation_at(1.0), Some(Vec3::ZERO));
    assert_eq!(player.evaluate_translation_at(2.0), Some(Vec3::splat(8.0)));
    assert_eq!(player.evaluate_translation_at(2.25), Some(Vec3::splat(9.0)));
    assert_eq!(player.evaluate_translation_at(4.0), Some(Vec3::new(18.0, 15.0, 15.0)));
    assert_eq!(player.evaluate_translation_at(5.0), Some(Vec3::splat(20.0)));
    assert_eq!(player.evaluate_scale_at(1.0), Some(Vec3::splat(1.5)));
    assert_eq!(player.evaluate_rotation_at(0.5), rotation);
    assert!(player.set_key_curve(2, 0, TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), out_tangent: [None, Some(2.0), None], ..Default::default() }));
    let mut pose = LocalTransform::IDENTITY;
    player.apply_at(1.0, &mut pose);
    assert_eq!(pose.translation, [0.0; 3]);
    assert_eq!(pose.scale, [1.5, 2.0, 1.5]);
    assert_eq!(pose.rotation, player.evaluate_rotation_at(1.0).unwrap().to_array());
}

#[test]
fn timeline_curve_follows_retimed_keys_survives_recording_and_clears_with_key() {
    let mut player = timeline();
    let step = TimelineKeyCurve { mode: Some(CurveInterpMode::Stepped), ..Default::default() };
    let ease = TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), in_tangent: [None, None, Some(2.0)], ..Default::default() };
    assert!(player.set_key_curve(0, 1, step));
    assert!(player.set_key_curve(0, 2, ease));
    assert!(player.set_key_curve(2, 1, step));
    assert!(!player.set_key_curve(1, 0, step));
    assert!(!player.set_key_curve(0, 1, step));
    assert!(!player.set_key_curve(0, 1, TimelineKeyCurve { out_tangent: [Some(f32::INFINITY), None, None], ..Default::default() }));
    assert_eq!(player.key_curve(1, 0), None);
    assert_eq!(player.key_curve(0, 4), None);
    let before = player.clone();
    assert_eq!(player.move_key(0, 1, 3.0), None);
    assert_eq!(player, before);
    assert_eq!(player.move_key(0, 1, 4.0), Some(2));
    assert_eq!(player.key_curve(0, 1), Some(ease));
    assert_eq!(player.key_curve(0, 2), Some(step));
    assert_eq!(player.key_curve(2, 1), Some(step));
    player.time = 1.0;
    player.record_transform(&LocalTransform::IDENTITY);
    player.time = 4.0;
    player.record_transform(&LocalTransform { translation: [5.0; 3], ..LocalTransform::IDENTITY });
    assert_eq!(player.translation_keys[3], (4.0, Vec3::splat(5.0)));
    assert_eq!(player.key_curve(0, 2), Some(ease));
    assert_eq!(player.key_curve(0, 3), Some(step));
    assert!(player.delete_key(0, 3));
    assert_eq!(player.key_curve(0, 3), Some(TimelineKeyCurve::default()));
    assert!(player.set_key_curve(0, 2, TimelineKeyCurve::default()));
    assert!(player.key_curves.position.is_empty());
    player.validate_asset().unwrap();
    player.clear_keys();
    assert!(player.key_curves.is_empty());
    assert!(player.translation_keys.is_empty() && player.scale_keys.is_empty() && player.rotation_keys.is_empty());
    assert_eq!(before.key_curve(0, 1), Some(step));
}

#[test]
fn timeline_curve_retains_cropped_keys_and_rejects_invalid_metadata() {
    let mut player = timeline();
    let step = TimelineKeyCurve { mode: Some(CurveInterpMode::Stepped), ..Default::default() };
    player.duration = 4.0;
    assert_eq!(player.evaluate_translation_at(4.0), Some(Vec3::splat(16.0)));
    assert_eq!(player.translation_keys[3].0, 5.0);
    player.validate_asset().unwrap();
    assert!(player.set_key_curve(0, 2, step));
    assert!(player.set_key_curve(0, 3, step));
    player.validate_asset().unwrap();
    let mut malformed = player.clone();
    malformed.key_curves.position[1].time = 4.0;
    assert!(malformed.validate_asset().unwrap_err().contains("Invalid Position key curve #1"));
    let mut malformed = player.clone();
    malformed.key_curves.position[1].time = 3.0;
    assert!(malformed.validate_asset().is_err());
    let mut malformed = player;
    malformed.key_curves.position[1].curve.in_tangent[0] = Some(f32::NAN);
    assert!(malformed.validate_asset().is_err());
}

#[cfg(feature = "ron-format")]
#[test]
fn timeline_curve_ron_keeps_legacy_input_and_roundtrips_authored_slopes() {
    let legacy: TimelinePlayer = ron::from_str(include_str!("../../../../../assets/sprite-canvas-animation/Legacy/Frozen.timeline.ron")).unwrap();
    assert!(legacy.key_curves.is_empty());
    assert!(!ron::to_string(&legacy).unwrap().contains("key_curves"));
    let mut player = timeline();
    assert!(player.set_key_curve(0, 1, TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), out_tangent: [None, Some(2.0), None], ..Default::default() }));
    assert!(player.set_key_curve(0, 2, TimelineKeyCurve { in_tangent: [Some(3.0), None, None], ..Default::default() }));
    let encoded = ron::to_string(&player).unwrap();
    let decoded: TimelinePlayer = ron::from_str(&encoded).unwrap();
    decoded.validate_asset().unwrap();
    assert_eq!(decoded, player);
    assert_eq!(decoded.evaluate_translation_at(2.5), player.evaluate_translation_at(2.5));
}
