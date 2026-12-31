use super::*;
use crate::clip::CurveInterpMode;
use me_base::{AssetGuid, JointPose2D};

fn sample_frame(id: u32) -> SpriteFrameRef {
    SpriteFrameRef {
        sprite_guid: AssetGuid::from_bytes([42; 16]),
        sprite_path: "assets/Frames.png".into(),
        sprite_slice_id: id,
    }
}

fn curve_with_mode(mode: CurveInterpMode) -> KeyCurve2D {
    KeyCurve2D { mode: Some(mode), ..Default::default() }
}

fn generic_sample_value(prop: GenericProperty, s: f32) -> TrackValue2D {
    let v = match prop.domain() {
        GenericDomain::Unit01 => s.clamp(0.0, 1.0),
        GenericDomain::NonNegative => s * 2.5,
        GenericDomain::PositiveMin => (s * 5.0).max(0.25),
        GenericDomain::Light2DIntensity => s * 16.0,
        GenericDomain::Light2DRadius => (s * 12.0).max(0.25),
        GenericDomain::FovDeg => 45.0 + s * 45.0,
        GenericDomain::AudioVolume => s * 1.5,
        GenericDomain::AudioPitch => 0.5 + s * 2.0,
        GenericDomain::Unbounded => -10.0 + s * 25.0,
    };
    match prop.value_kind() {
        GenericValueKind::Scalar => TrackValue2D::Scalar(v),
        GenericValueKind::Vec2 => TrackValue2D::Vec2([v, v + 1.0]),
        GenericValueKind::Vec3 => {
            if prop.is_color() {
                TrackValue2D::Vec3([v, (1.0 - v).clamp(0.0, 1.0), (v * 0.5).clamp(0.0, 1.0)])
            } else {
                TrackValue2D::Vec3([v, v + 1.0, v + 2.0])
            }
        }
    }
}

#[test]
fn mixed_segment_modes_and_hermite_tps_scaling_match_formula() {
    let mut track = Track2D::new(
        1,
        TrackKind2D::LocalTranslation {
            interpolation: CurveInterpMode::Linear,
            keys: vec![
                Key2D { tick: 0, value: [0.0, 0.0, 0.0] },
                Key2D { tick: 30, value: [10.0, 0.0, 0.0] },
                Key2D { tick: 60, value: [20.0, 0.0, 0.0] },
                Key2D { tick: 120, value: [20.0, 0.0, 0.0] },
            ],
        },
    );
    // Segment 1: [0, 30] Stepped
    assert!(track.set_key_curve(0, curve_with_mode(CurveInterpMode::Stepped)));
    // Segment 2: [30, 60] Linear (inherited by default, explicitly set)
    assert!(track.set_key_curve(30, curve_with_mode(CurveInterpMode::Linear)));
    // Segment 3: [60, 120] Smooth with non-zero out/in slopes (in units per second)
    let mut c60 = curve_with_mode(CurveInterpMode::Smooth);
    c60.out_tangent[0] = Some(10.0);
    let mut c120 = KeyCurve2D::default();
    c120.in_tangent[0] = Some(-6.0);
    assert!(track.set_key_curve(60, c60));
    assert!(track.set_key_curve(120, c120));

    let clip = AnimationClip2D {
        ticks_per_second: 30,
        duration_ticks: 120,
        tracks: vec![track],
        ..Default::default()
    };
    clip.validate().unwrap();

    // Segment 1 holds left value at tick 15
    assert_eq!(clip.sample_at_tick(15.0).next().unwrap().value, TrackValue2D::LocalTranslation([0.0, 0.0, 0.0]));
    // Segment 2 interpolates linearly at tick 45
    assert_eq!(clip.sample_at_tick(45.0).next().unwrap().value, TrackValue2D::LocalTranslation([15.0, 0.0, 0.0]));
    // Segment 3: dt = 60 ticks / 30 tps = 2.0 sec; at tick 90 (u = 0.5):
    // base = 20.0, out_w = 0.5 * 0.25 * 2.0 = 0.25, in_w = -0.25 * 0.5 * 2.0 = -0.25
    // expected = 20.0 + 10.0 * 0.25 + (-6.0) * (-0.25) = 24.0
    let TrackValue2D::LocalTranslation(v) = clip.sample_at_tick(90.0).next().unwrap().value else { panic!("expected LocalTranslation") };
    assert!((v[0] - 24.0).abs() < 1e-5, "got {}", v[0]);

    // At 60 tps, dt = 1.0 sec => expected = 20.0 + 10.0 * 0.125 + (-6.0) * (-0.125) = 22.0
    let clip_60 = AnimationClip2D { ticks_per_second: 60, ..clip };
    let TrackValue2D::LocalTranslation(v60) = clip_60.sample_at_tick(90.0).next().unwrap().value else { panic!("expected LocalTranslation") };
    assert!((v60[0] - 22.0).abs() < 1e-5, "got {}", v60[0]);
}

#[test]
fn overshoot_clamps_unit_channels_but_not_unbounded_properties() {
    let make_overshoot_curves = |axis: usize| {
        let mut c0 = curve_with_mode(CurveInterpMode::Smooth);
        c0.out_tangent[axis] = Some(500.0);
        let mut c60 = KeyCurve2D::default();
        c60.in_tangent[axis] = Some(-500.0);
        (c0, c60)
    };
    let (c0, c60) = make_overshoot_curves(0);

    // Color RGB clamps to 0.0..=1.0
    let mut rgb = Track2D::new(0, TrackKind2D::SpriteRgb {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: [0.5; 3] }, Key2D { tick: 60, value: [0.5; 3] }],
    });
    let mut c0_rgb = curve_with_mode(CurveInterpMode::Smooth);
    c0_rgb.out_tangent = [Some(500.0), Some(-500.0), Some(0.0), None, None];
    assert!(rgb.set_key_curve(0, c0_rgb));
    let TrackValue2D::Rgb(color) = rgb.sample_value_at_tick(20.0, 60).unwrap() else { panic!() };
    assert_eq!(color, [1.0, 0.0, 0.5]);

    // Opacity clamps to 0.0..=1.0
    let mut opacity = Track2D::new(0, TrackKind2D::ImageOpacity {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: 0.5 }, Key2D { tick: 60, value: 0.5 }],
    });
    assert!(opacity.set_key_curve(0, c0));
    assert!(opacity.set_key_curve(60, c60));
    assert_eq!(opacity.sample_value_at_tick(30.0, 60), Some(TrackValue2D::Opacity(1.0)));

    // ImageFillAmount clamps to 0.0..=1.0
    let mut fill = Track2D::new(0, TrackKind2D::ImageFillAmount {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: 0.5 }, Key2D { tick: 60, value: 0.5 }],
    });
    assert!(fill.set_key_curve(0, c0));
    assert!(fill.set_key_curve(60, c60));
    assert_eq!(fill.sample_value_at_tick(30.0, 60), Some(TrackValue2D::ImageFillAmount(1.0)));

    // Unbounded properties are NOT clamped to [0, 1]
    let mut anchored = Track2D::new(0, TrackKind2D::AnchoredPosition {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: [0.0, 0.0] }, Key2D { tick: 60, value: [0.0, 0.0] }],
    });
    assert!(anchored.set_key_curve(0, c0));
    let TrackValue2D::AnchoredPosition(pos) = anchored.sample_value_at_tick(20.0, 60).unwrap() else { panic!() };
    assert!(pos[0] > 10.0, "expected overshoot > 10.0, got {}", pos[0]);

    let mut scale = Track2D::new(0, TrackKind2D::GenericVec3 {
        property: GenericProperty::LocalScale,
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: [1.0; 3] }, Key2D { tick: 60, value: [1.0; 3] }],
    });
    assert!(scale.set_key_curve(0, c0));
    let TrackValue2D::Vec3(sc) = scale.sample_value_at_tick(20.0, 60).unwrap() else { panic!() };
    assert!(sc[0] > 10.0, "expected scale overshoot > 10.0, got {}", sc[0]);

    let mut rot_z = Track2D::new(0, TrackKind2D::GenericScalar {
        property: GenericProperty::LocalRotationZ,
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: 0.0 }, Key2D { tick: 60, value: 0.0 }],
    });
    assert!(rot_z.set_key_curve(0, c0));
    let TrackValue2D::Scalar(rz) = rot_z.sample_value_at_tick(20.0, 60).unwrap() else { panic!() };
    assert!(rz > 10.0, "expected rotation overshoot > 10.0, got {rz}");
}

#[test]
fn bone_pose_supports_xy_and_scale_tangents_but_rejects_rotation_and_discrete_tracks() {
    let bone_prop = TrackProperty2D::BonePose2D(2);
    assert!(supports_key_curves(bone_prop));
    assert_eq!(track_axis_count(bone_prop), 5);
    assert_eq!(
        (0..6).map(|axis| supports_tangent_axis(bone_prop, axis)).collect::<Vec<_>>(),
        [true, true, false, true, true, false]
    );

    let mut bone = Track2D::new(
        1,
        TrackKind2D::BonePose2D {
            joint_id: 2,
            interpolation: CurveInterpMode::Smooth,
            keys: vec![
                BonePoseKey2D::new(0, JointPose2D { translation: [0.0, 0.0], rotation_deg: 170.0, scale: [1.0, 1.0] }),
                BonePoseKey2D::new(60, JointPose2D { translation: [0.0, 0.0], rotation_deg: -170.0, scale: [1.0, 1.0] }),
            ],
        },
    );
    // Rotation axis 2 must be rejected
    let mut bad_rot = KeyCurve2D::default();
    bad_rot.out_tangent[2] = Some(90.0);
    assert!(!bad_rot.valid_for(bone_prop));
    assert!(!bone.set_key_curve(0, bad_rot));

    // Translation XY (0, 1) and Scale XY (3, 4) accepted
    let mut valid_bone = curve_with_mode(CurveInterpMode::Smooth);
    valid_bone.out_tangent[0] = Some(16.0);
    valid_bone.out_tangent[1] = Some(-8.0);
    valid_bone.out_tangent[3] = Some(4.0);
    valid_bone.out_tangent[4] = Some(8.0);
    assert!(bone.set_key_curve(0, valid_bone));

    // At tick 30 (dt=1s, u=0.5, out_w=0.125): translation=(2, -1), scale=(1.5, 2.0), rotation=180 (shortest arc)
    let TrackValue2D::BonePose2D(pose) = bone.sample_value_at_tick(30.0, 60).unwrap() else { panic!() };
    assert!((pose.translation[0] - 2.0).abs() < 1e-5);
    assert!((pose.translation[1] + 1.0).abs() < 1e-5);
    assert!((pose.scale[0] - 1.5).abs() < 1e-5);
    assert!((pose.scale[1] - 2.0).abs() < 1e-5);
    assert!((pose.rotation_deg - 180.0).abs() < 1e-5);

    // Discrete tracks reject any key_curves
    for prop in [TrackProperty2D::SpriteFrame, TrackProperty2D::ImageFrame] {
        assert!(!supports_key_curves(prop));
        assert_eq!(track_axis_count(prop), 0);
        let mut discrete = Track2D::new(0, prop.empty_kind());
        assert!(discrete.kind.upsert_key(0, TrackValue2D::SpriteFrame(sample_frame(1))));
        assert!(!discrete.set_key_curve(0, curve_with_mode(CurveInterpMode::Stepped)));
        discrete.key_curves.push(KeyCurveEntry2D { tick: 0, curve: KeyCurve2D::default() });
        let clip = AnimationClip2D { tracks: vec![discrete], ..Default::default() };
        assert!(matches!(clip.validate(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidKeyCurve(0), .. }))));
    }
}

#[test]
fn track_key_edits_sync_curves_and_validate_catches_invalid_entries() {
    let mut track = Track2D::new(0, TrackKind2D::ImageOpacity {
        interpolation: CurveInterpMode::Linear,
        keys: vec![Key2D { tick: 0, value: 0.0 }, Key2D { tick: 30, value: 0.5 }, Key2D { tick: 60, value: 1.0 }],
    });
    let c0 = curve_with_mode(CurveInterpMode::Stepped);
    let mut c30 = curve_with_mode(CurveInterpMode::Smooth);
    c30.out_tangent[0] = Some(2.0);
    assert!(track.set_key_curve(0, c0));
    assert!(track.set_key_curve(30, c30));
    // Moving 0 -> 30 replaces key 30 and its curve
    assert!(track.move_key(0, 30));
    assert_eq!(track.key_curve(0), KeyCurve2D::default());
    assert_eq!(track.key_curve(30), c0);
    // Deleting key 30 removes its curve
    assert!(track.delete_key(30));
    assert!(track.key_curves.is_empty());

    // clamp_duration prunes both keys and curves past max_tick
    assert!(track.set_key_curve(60, c30));
    track.clamp_duration(40);
    assert!(track.kind.key_ticks().is_empty());
    assert!(track.key_curves.is_empty());

    // Orphan, unordered, out-of-bounds, and NaN tangents rejected
    let base_keys = || Track2D::new(0, TrackKind2D::ImageOpacity {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 10, value: 0.2 }, Key2D { tick: 20, value: 0.8 }],
    });
    let mut orphan = base_keys();
    orphan.key_curves.push(KeyCurveEntry2D { tick: 15, curve: c0 });
    assert!(matches!(AnimationClip2D { tracks: vec![orphan], ..Default::default() }.validate(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidKeyCurve(15), .. }))));

    let mut unordered = base_keys();
    unordered.key_curves.push(KeyCurveEntry2D { tick: 20, curve: c0 });
    unordered.key_curves.push(KeyCurveEntry2D { tick: 10, curve: c0 });
    assert!(matches!(AnimationClip2D { tracks: vec![unordered], ..Default::default() }.validate(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidKeyCurve(10), .. }))));

    let mut nan_curve = base_keys();
    let mut nan_c = KeyCurve2D::default();
    nan_c.out_tangent[0] = Some(f32::NAN);
    nan_curve.key_curves.push(KeyCurveEntry2D { tick: 10, curve: nan_c });
    assert!(matches!(AnimationClip2D { tracks: vec![nan_curve], ..Default::default() }.validate(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidKeyCurve(10), .. }))));
}

#[test]
fn all_24_generic_properties_round_trip_ron_and_mebin02_and_validate() {
    assert_eq!(GenericProperty::ALL.len(), 24);
    assert_eq!(TrackProperty2D::ALL.len(), 11);

    let mut tracks = Vec::new();
    for (idx, prop) in GenericProperty::ALL.into_iter().enumerate() {
        assert!(!prop.label().is_empty());
        assert!(!prop.category().is_empty());
        assert!(!prop.component_name().is_empty());
        assert_eq!(prop.axis_labels().len(), prop.axis_count());
        let mut t = Track2D::new(idx as u32, TrackProperty2D::Generic(prop).empty_kind());
        assert!(t.kind.upsert_key(0, generic_sample_value(prop, 0.25)));
        assert!(t.kind.upsert_key(60, generic_sample_value(prop, 0.75)));
        tracks.push(t);
    }

    let clip = AnimationClip2D { tracks, ..Default::default() };
    clip.validate().unwrap();

    // RON round-trip
    let ron_text = clip.to_ron().unwrap();
    let (from_ron, diags) = AnimationClip2D::from_ron(&ron_text).unwrap();
    assert!(diags.is_empty());
    assert_eq!(from_ron, clip);

    // MEBIN02 round-trip
    let bin = clip.encode_bin().unwrap();
    assert!(bin.starts_with(b"MEBIN02\0"));
    let (from_bin, diags) = AnimationClip2D::from_bytes(&bin).unwrap();
    assert!(diags.is_empty());
    assert_eq!(from_bin, clip);

    // Mismatched value_kind rejected by both validate and sampling
    let bad_kind = Track2D::new(0, TrackKind2D::GenericVec3 {
        property: GenericProperty::CameraFov,
        interpolation: CurveInterpMode::Linear,
        keys: vec![Key2D { tick: 0, value: [60.0; 3] }],
    });
    assert!(bad_kind.sample_value_at_tick(0.0, 60).is_none());
    assert!(matches!(
        AnimationClip2D { tracks: vec![bad_kind], ..Default::default() }.validate(),
        Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::MismatchedPropertyKind, .. }))
    ));

    // MeshEmissive is HDR Vec3 (>= 0.0 per channel), AudioPitch allows 0.05..=4.0, Light2D enforces caps
    assert_eq!(GenericProperty::MeshEmissive.value_kind(), GenericValueKind::Vec3);
    assert!(!GenericProperty::MeshEmissive.is_color());
    assert!(GenericProperty::AudioPitch.is_valid_scalar(0.05));
    assert!(!GenericProperty::AudioPitch.is_valid_scalar(0.04));
    assert_eq!(GenericProperty::Light2DIntensity.clamp_scalar(128.0), 64.0);
    assert_eq!(GenericProperty::Light2DRadius.clamp_scalar(2048.0), 1024.0);

    // Negative zero slopes normalize to +0.0
    let mut neg_zero_track = Track2D::new(0, TrackKind2D::SpriteOpacity {
        interpolation: CurveInterpMode::Smooth,
        keys: vec![Key2D { tick: 0, value: 0.5 }],
    });
    let mut nz = KeyCurve2D::default();
    nz.out_tangent[0] = Some(-0.0);
    assert!(neg_zero_track.set_key_curve(0, nz));
    assert!(!neg_zero_track.key_curve(0).out_tangent[0].unwrap().is_sign_negative());

    // Out-of-domain key values rejected
    let bad_values = [
        (GenericProperty::CameraFov, 180.0),
        (GenericProperty::CameraFov, 0.5),
        (GenericProperty::AudioPitch, 0.04),
        (GenericProperty::AudioPitch, 4.1),
        (GenericProperty::AudioVolume, 2.5),
        (GenericProperty::PostProcessWeight, 1.1),
        (GenericProperty::PointLightRange, 0.0),
        (GenericProperty::Light2DIntensity, 64.5),
        (GenericProperty::Light2DRadius, 1025.0),
    ];
    for (prop, bad) in bad_values {
        let t = Track2D::new(0, TrackKind2D::GenericScalar {
            property: prop,
            interpolation: CurveInterpMode::Linear,
            keys: vec![Key2D { tick: 0, value: bad }],
        });
        assert!(matches!(
            AnimationClip2D { tracks: vec![t], ..Default::default() }.validate(),
            Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidValue(0), .. }))
        ));
    }
    let bad_emissive = Track2D::new(0, TrackKind2D::GenericVec3 {
        property: GenericProperty::MeshEmissive,
        interpolation: CurveInterpMode::Linear,
        keys: vec![Key2D { tick: 0, value: [1.0, -0.1, 0.0] }],
    });
    assert!(matches!(
        AnimationClip2D { tracks: vec![bad_emissive], ..Default::default() }.validate(),
        Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidValue(0), .. }))
    ));
}

#[test]
fn mebin01_freeze_and_legacy_ron_without_key_curves_remain_compatible() {
    let legacy_clip = AnimationClip2D {
        tracks: vec![Track2D::new(1, TrackKind2D::SpriteOpacity {
            interpolation: CurveInterpMode::Linear,
            keys: vec![Key2D { tick: 0, value: 0.2 }, Key2D { tick: 60, value: 0.8 }],
        })],
        ..Default::default()
    };
    let bin_v1 = legacy_clip.encode_bin().unwrap();
    assert!(bin_v1.starts_with(me_base::MEBIN_MAGIC));
    let (decoded_v1, diags) = AnimationClip2D::from_bytes(&bin_v1).unwrap();
    assert!(diags.is_empty());
    assert_eq!(decoded_v1, legacy_clip);

    // Adding a key curve switches encoding to MEBIN02
    let mut curved_clip = legacy_clip.clone();
    assert!(curved_clip.tracks[0].set_key_curve(0, curve_with_mode(CurveInterpMode::Smooth)));
    let bin_v2 = curved_clip.encode_bin().unwrap();
    assert!(bin_v2.starts_with(b"MEBIN02\0"));
    let (decoded_v2, diags) = AnimationClip2D::from_bytes(&bin_v2).unwrap();
    assert!(diags.is_empty());
    assert_eq!(decoded_v2, curved_clip);

    // Legacy RON without key_curves decodes cleanly and omits key_curves on re-serialize
    let legacy_ron = "(version: 1, tracks: [(slot: 1, kind: SpriteOpacity(keys: [(tick: 0, value: 0.2), (tick: 60, value: 0.8)]))])";
    let (from_legacy_ron, diags) = AnimationClip2D::from_ron(legacy_ron).unwrap();
    assert!(diags.is_empty());
    assert_eq!(from_legacy_ron, legacy_clip);
    assert!(!from_legacy_ron.to_ron().unwrap().contains("key_curves"));
}
