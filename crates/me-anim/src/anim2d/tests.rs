use super::*;
use crate::{AnimatorController, AnimatorParamValue, AnimatorTransition, ConditionOp, CurveInterpMode, ParamCondition, TimelinePlayer};
use me_base::{AssetGuid, JointPose2D, Mat4, Quat, Vec3};

fn frame(id: u32) -> SpriteFrameRef {
    SpriteFrameRef { sprite_guid: AssetGuid::from_bytes([17; 16]), sprite_path: "assets/Frames.png".into(), sprite_slice_id: id }
}

fn track_diagnostic(diagnostic: &ClipDiagnostic2D) -> &TrackDiagnostic2D {
    let ClipDiagnostic2D::Track(track) = diagnostic else { panic!("expected track diagnostic, got {diagnostic:?}") };
    track
}

fn track(slot: u32, property: TrackProperty2D, keys: impl IntoIterator<Item = (u32, TrackValue2D)>) -> Track2D {
    let mut kind = property.empty_kind();
    for (tick, value) in keys {
        assert!(kind.upsert_key(tick, value));
    }
    Track2D::new(slot, kind)
}

fn motion_clip(wrap_mode: WrapMode2D) -> AnimationClip2D {
    use TrackProperty2D as Property;
    use TrackValue2D as Value;

    AnimationClip2D {
        wrap_mode,
        tracks: vec![
            track(1, Property::SpriteFrame, [3, 7, 11, 19, 23].into_iter().enumerate().map(|(index, id)| (index as u32 * 15, Value::SpriteFrame(frame(id))))),
            track(2, Property::ImageRgb, [(0, Value::Rgb([1.0, 0.0, 0.0])), (30, Value::Rgb([0.0, 1.0, 0.0])), (60, Value::Rgb([0.0, 0.0, 1.0]))]),
            track(2, Property::ImageOpacity, [(0, Value::Opacity(0.25)), (30, Value::Opacity(0.75)), (60, Value::Opacity(0.25))]),
            track(2, Property::AnchoredPosition, [(0, Value::AnchoredPosition([0.0, 0.0])), (60, Value::AnchoredPosition([120.0, 60.0]))]),
        ],
        ..Default::default()
    }
}

fn fixed_clock() -> FixedClock2D {
    FixedClock2D::new(FixedClock2D::host_fixed_dt(1.0_f32 / 60.0))
}

#[test]
fn fixed_step_samples_sprite_and_overlay_at_approved_frames() {
    type Expected = (u32, f64, u32, [f32; 3], f32, [f32; 2]);
    let loop_samples: [Expected; 6] = [
        (0, 0.0, 3, [1.0, 0.0, 0.0], 0.25, [0.0, 0.0]),
        (15, 15.0, 7, [0.5, 0.5, 0.0], 0.5, [30.0, 15.0]),
        (30, 30.0, 11, [0.0, 1.0, 0.0], 0.75, [60.0, 30.0]),
        (45, 45.0, 19, [0.0, 0.5, 0.5], 0.5, [90.0, 45.0]),
        (60, 0.0, 3, [1.0, 0.0, 0.0], 0.25, [0.0, 0.0]),
        (75, 15.0, 7, [0.5, 0.5, 0.0], 0.5, [30.0, 15.0]),
    ];
    let expected_end = (60, 60.0, 23, [0.0, 0.0, 1.0], 0.25, [120.0, 60.0]);
    let once_samples = [expected_end, (75, 60.0, 23, [0.0, 0.0, 1.0], 0.25, [120.0, 60.0])];
    for (wrap_mode, expected) in [(WrapMode2D::Loop, &loop_samples[..]), (WrapMode2D::Once, &once_samples)] {
        let clip = motion_clip(wrap_mode);
        let mut clock = fixed_clock();
        for step in 0..=75 {
            let tick = clip.timing().playback_tick(clock.seconds());
            let values: Vec<_> = clip.sample_at_tick(tick).map(|sample| sample.value).collect();
            if step == 14 {
                assert_eq!(tick, 14.0);
                assert_eq!(values[0], TrackValue2D::SpriteFrame(frame(3)));
            }
            if let Some(&(_, expected_tick, id, rgb, opacity, position)) = expected.iter().find(|row| row.0 == step) {
                assert_eq!(tick, expected_tick, "{wrap_mode:?} F{step}");
                assert_eq!(values, [
                    TrackValue2D::SpriteFrame(frame(id)), TrackValue2D::Rgb(rgb),
                    TrackValue2D::Opacity(opacity), TrackValue2D::AnchoredPosition(position),
                ], "{wrap_mode:?} F{step}");
            }
            clock.advance(1.0);
        }
        assert_eq!(clip.sample_at_tick(60.0).next().unwrap().value, TrackValue2D::SpriteFrame(frame(23)));
    }
}

#[test]
fn v1_defaults_and_all_builtin_tracks_round_trip() {
    let (default, diagnostics) = AnimationClip2D::from_ron("()").unwrap();
    assert_eq!(default, AnimationClip2D::default());
    assert!(diagnostics.is_empty());

    let clip = AnimationClip2D {
        tracks: TrackProperty2D::ALL.into_iter().map(|property| {
            use TrackProperty2D as Property;
            let value = match property {
                Property::SpriteFrame | Property::ImageFrame => TrackValue2D::SpriteFrame(frame(7)),
                Property::SpriteRgb | Property::ImageRgb | Property::TextRgb => TrackValue2D::Rgb([0.25, 0.5, 0.75]),
                Property::SpriteOpacity | Property::ImageOpacity | Property::TextOpacity => TrackValue2D::Opacity(0.25),
                Property::ImageFillAmount => TrackValue2D::ImageFillAmount(0.25),
                Property::AnchoredPosition => TrackValue2D::AnchoredPosition([120.0, 60.0]),
                Property::LocalTranslation => TrackValue2D::LocalTranslation([1.0, 2.0, 3.0]),
                Property::BonePose2D(_) | Property::Generic(_) => unreachable!("dynamic and generic properties are not in ALL"),
            };
            track(0, property, [(14, value)])
        }).collect(),
        ..default
    };
    let (decoded, diagnostics) = AnimationClip2D::from_ron(&clip.to_ron().unwrap()).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(decoded, clip);
    assert_eq!(decoded.sample_at_tick(0.0).map(|sample| sample.property).collect::<Vec<_>>(), TrackProperty2D::ALL);
    assert_eq!(decoded.sprite_frames().collect::<Vec<_>>(), [&frame(7), &frame(7)]);

    let frame_only = "(tracks: [(slot: 0, kind: ImageFrame(keys: [(tick: 0, value: (sprite_guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 0, 4))))]))])";
    let (decoded, diagnostics) = AnimationClip2D::from_ron(frame_only).unwrap();
    assert!(diagnostics.is_empty());
    let reference = decoded.sprite_frames().next().unwrap();
    assert_eq!(reference.sprite_slice_id, 0);
    assert_eq!(reference.sprite_path, "");
}

fn bone_pose(rotation_deg: f32) -> TrackValue2D {
    TrackValue2D::BonePose2D(JointPose2D { translation: [rotation_deg, -rotation_deg], rotation_deg, scale: [1.0 + rotation_deg / 90.0, 1.0] })
}

#[test]
fn bone_pose_samples_fixed_steps_and_preserves_adjacent_keys() {
    let mut clip = motion_clip(WrapMode2D::Once);
    let root = TrackProperty2D::BonePose2D(1);
    let forearm = TrackProperty2D::BonePose2D(2);
    clip.tracks.push(track(1, root, [(15, bone_pose(3.0)), (14, bone_pose(2.0))]));
    clip.tracks.push(track(1, forearm, [(0, bone_pose(0.0)), (30, bone_pose(90.0))]));
    let source = clip.to_ron().unwrap();
    let (clip, diagnostics) = AnimationClip2D::from_ron(&source).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(clip.version, 1);
    assert_eq!(clip.tracks[4].kind.key_ticks(), [14, 15]);
    assert_eq!(clip.tracks[4].kind.sample_at_tick(14.0), Some(bone_pose(2.0)));
    assert_eq!(clip.tracks[4].kind.sample_at_tick(15.0), Some(bone_pose(3.0)));

    let mut clock = fixed_clock();
    for step in 0..=30 {
        let tick = clip.timing().playback_tick(clock.seconds());
        if let Some((rotation, frame_id)) = match step { 0 => Some((0.0, 3)), 15 => Some((45.0, 7)), 30 => Some((90.0, 11)), _ => None } {
            let samples: Vec<_> = clip.sample_at_tick(tick).collect();
            assert_eq!(samples[0].value, TrackValue2D::SpriteFrame(frame(frame_id)));
            assert_eq!((samples[5].slot, samples[5].property, &samples[5].value), (1, forearm, &bone_pose(rotation)));
        }
        clock.advance(1.0);
    }

    let mut kind = clip.tracks[4].kind.clone();
    assert!(kind.move_key(14, 15));
    assert_eq!(kind.key_ticks(), [15]);
    assert_eq!(kind.sample_at_tick(15.0), Some(bone_pose(2.0)));
    assert!(kind.delete_key(15));
    assert_eq!(kind.sample_at_tick(15.0), None);
}

#[test]
fn bone_pose_interpolates_shortest_arc_with_shared_curve_modes() {
    let left = JointPose2D { translation: [0.0, 8.0], rotation_deg: 170.0, scale: [1.0, 2.0] };
    let right = JointPose2D { translation: [16.0, 0.0], rotation_deg: -170.0, scale: [5.0, 10.0] };
    for (interpolation, weight) in [(CurveInterpMode::Stepped, 0.0), (CurveInterpMode::Linear, 0.25), (CurveInterpMode::Smooth, 0.15625)] {
        let kind = TrackKind2D::BonePose2D { joint_id: 2, interpolation, keys: vec![BonePoseKey2D::new(0, left), BonePoseKey2D::new(20, right)] };
        let pose = JointPose2D { translation: [16.0 * weight, 8.0 - 8.0 * weight], rotation_deg: 170.0 + 20.0 * weight, scale: [1.0 + 4.0 * weight, 2.0 + 8.0 * weight] };
        assert_eq!(kind.sample_at_tick(5.0), Some(TrackValue2D::BonePose2D(pose)));
        assert_eq!(kind.sample_at_tick(20.0), Some(TrackValue2D::BonePose2D(right)));
    }
    assert_eq!(shortest_angle_delta_deg(-170.0, 170.0), -20.0);
    assert_eq!(shortest_angle_delta_deg(0.0, 180.0), -180.0);
    assert_eq!(shortest_angle_delta_deg(170.0, -170.0), 20.0);
}

#[test]
fn bone_pose_feeds_shared_skin_matrices_with_bind_fallback() {
    use crate::{Joint, JointPose, Skeleton, SkinMatrices};

    let rest = JointPose2D { translation: [1.0, 0.0], rotation_deg: 0.0, scale: [1.0; 2] };
    let root = JointPose::default();
    let forearm = JointPose::from(rest);
    let skeleton = Skeleton { joints: vec![
        Joint { name: "Root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: root },
        Joint { name: "Forearm".into(), parent: Some(0), inverse_bind_matrix: forearm.to_mat4().inverse(), rest_pose: forearm },
    ] };
    let mut matrices = SkinMatrices::default();
    let tip = Vec3::new(2.0, 0.0, 0.0);
    matrices.evaluate(&skeleton, &[root, JointPose::from(JointPose2D { rotation_deg: 450.0, ..rest })]);
    let bent = Mat4::from_cols_array_2d(&matrices.palette[1].cols).transform_point3(tip);
    assert!(bent.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1.0e-5));
    matrices.evaluate(&skeleton, &[root]);
    let bind = Mat4::from_cols_array_2d(&matrices.palette[1].cols).transform_point3(tip);
    assert!(bind.abs_diff_eq(tip, 1.0e-5));
}

#[test]
fn bone_pose_load_validates_ids_and_keys_and_scopes_duplicates_to_slot() {
    let source = r#"(tracks: [
        (slot: 1, kind: BonePose2D(joint_id: 0, keys: [])),
        (slot: 1, kind: BonePose2D(joint_id: 2, keys: [(tick: 0, translation: (0.0, 0.0), rotation_deg: NaN, scale: (1.0, 1.0))])),
        (slot: 1, kind: BonePose2D(joint_id: 2, keys: [(tick: 14, translation: (0.0, 0.0), rotation_deg: 45.0, scale: (1.0, 1.0))])),
        (slot: 1, kind: BonePose2D(joint_id: 2, keys: [])),
        (slot: 1, kind: BonePose2D(joint_id: 3, keys: [(tick: 61, translation: (0.0, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0))])),
        (slot: 1, kind: BonePose2D(joint_id: 3, keys: [(tick: 4, translation: (0.0, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0)), (tick: 4, translation: (0.0, 0.0), rotation_deg: 90.0, scale: (1.0, 1.0))])),
        (slot: 2, kind: BonePose2D(joint_id: 2, keys: [])),
        (slot: 1, kind: BonePose2D(joint_id: 3, keys: [])),
    ])"#;
    let raw: AnimationClip2D = ron::from_str(source).unwrap();
    assert!(matches!(raw.to_ron(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::InvalidJointId, .. }))));
    let (clip, diagnostics) = AnimationClip2D::from_ron(source).unwrap();
    assert_eq!(diagnostics.iter().map(|diag| track_diagnostic(diag).reason).collect::<Vec<_>>(), [
        TrackError2D::InvalidJointId, TrackError2D::InvalidValue(0), TrackError2D::DuplicateTrack,
        TrackError2D::TickOutOfBounds(61), TrackError2D::KeysNotStrictlyIncreasing(4),
    ]);
    assert_eq!(clip.tracks.iter().map(|track| (track.slot, track.kind.property())).collect::<Vec<_>>(), [(1, TrackProperty2D::BonePose2D(2)), (2, TrackProperty2D::BonePose2D(2)), (1, TrackProperty2D::BonePose2D(3))]);
    assert!(clip.to_ron().is_ok());
    assert!(matches!(AnimationClip2D::from_ron(&source.replace("tick: 14", "tick: 14.5")), Err(ClipError2D::Decode(_))));
}

#[test]
fn asset_refs_round_trip_for_scene_archives() {
    let guid_only = "(guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 0, 4)))";
    let clip = ron::from_str::<ClipRef>(guid_only).unwrap();
    let controller = ron::from_str::<ControllerRef>(guid_only).unwrap();
    assert!(clip.path.is_empty());
    assert!(controller.path.is_empty());

    let references = (
        ClipRef { path: "assets/Idle.anim2d.ron".into(), ..clip },
        ControllerRef { path: "assets/Hud.controller.ron".into(), ..controller },
    );
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&references).unwrap();
    let decoded = rkyv::from_bytes::<(ClipRef, ControllerRef), rkyv::rancor::Error>(&bytes).unwrap();
    assert_eq!(decoded, references);
}

#[test]
fn integer_key_edit_keeps_neighbors_and_replaces_drag_destination() {
    let mut clip = AnimationClip2D::default();
    clip.tracks.push(track(1, TrackProperty2D::SpriteFrame, [
        (15, TrackValue2D::SpriteFrame(frame(7))),
        (14, TrackValue2D::SpriteFrame(frame(3))),
    ]));
    let (mut clip, diagnostics) = AnimationClip2D::from_ron(&clip.to_ron().unwrap()).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(clip.tracks[0].kind.key_ticks(), [14, 15]);

    let kind = &mut clip.tracks[0].kind;
    assert!(kind.upsert_key(14, TrackValue2D::SpriteFrame(frame(11))));
    let before_drag = kind.clone();
    assert!(kind.move_key(14, 15));
    assert_eq!(kind.key_ticks(), [15]);
    assert_eq!(kind.sample_at_tick(15.0), Some(TrackValue2D::SpriteFrame(frame(11))));
    assert!(!kind.move_key(14, 15));
    assert!(!kind.move_key(15, 15));
    *kind = before_drag;
    assert_eq!(kind.key_ticks(), [14, 15]);
    assert_eq!(kind.sample_at_tick(14.0), Some(TrackValue2D::SpriteFrame(frame(11))));
    assert_eq!(kind.sample_at_tick(15.0), Some(TrackValue2D::SpriteFrame(frame(7))));
}

#[test]
fn load_isolates_bad_tracks_and_save_rejects_them() {
    let source = r#"(
        tracks: [
            (slot: 1, kind: ImageOpacity(keys: [(tick: 0, value: NaN)])),
            (slot: 1, kind: ImageOpacity(keys: [(tick: 0, value: 0.25)])),
            (slot: 1, kind: ImageOpacity(keys: [(tick: 0, value: 0.75)])),
            (slot: 2, kind: TextRgb(keys: [(tick: 61, value: (0.0, 0.0, 0.0))])),
            (slot: 3, kind: TextOpacity(keys: [(tick: 15, value: 0.5), (tick: 15, value: 0.0)])),
            (slot: 4, kind: AnchoredPosition(keys: [(tick: 0, value: (0.0, inf))])),
            (slot: 5, kind: SpriteRgb(keys: [(tick: 0, value: (0.0, 1.01, 0.0))])),
            (slot: 6, kind: TextOpacity(keys: [(tick: 1, value: 1.0), (tick: 0, value: 0.0)])),
            (slot: 7, kind: TextRgb(keys: [])),
            (slot: 8, kind: TextOpacity(keys: [(tick: 0, value: 0.5)])),
        ],
    )"#;
    let raw: AnimationClip2D = ron::from_str(source).unwrap();
    assert!(matches!(raw.to_ron(), Err(ClipError2D::InvalidTrack(_))));
    let (clip, diagnostics) = AnimationClip2D::from_ron(source).unwrap();
    assert_eq!(diagnostics.iter().map(track_diagnostic).map(|item| (item.track_index, item.reason)).collect::<Vec<_>>(), [
        (0, TrackError2D::InvalidValue(0)),
        (2, TrackError2D::DuplicateTrack),
        (3, TrackError2D::TickOutOfBounds(61)),
        (4, TrackError2D::KeysNotStrictlyIncreasing(15)),
        (5, TrackError2D::InvalidValue(0)),
        (6, TrackError2D::InvalidValue(0)),
        (7, TrackError2D::KeysNotStrictlyIncreasing(0)),
    ]);
    assert_eq!(clip.tracks.len(), 3);
    assert_eq!(clip.sample_at_tick(30.0).map(|sample| (sample.slot, sample.value)).collect::<Vec<_>>(), [
        (1, TrackValue2D::Opacity(0.25)), (8, TrackValue2D::Opacity(0.5)),
    ]);
    assert_eq!(clip.tracks[0].kind.interpolation(), CurveInterpMode::Linear);
    assert!(clip.to_ron().is_ok());

    let duplicate = AnimationClip2D { tracks: vec![clip.tracks[0].clone(); 2], ..clip };
    assert!(matches!(duplicate.to_ron(), Err(ClipError2D::InvalidTrack(TrackDiagnostic2D { reason: TrackError2D::DuplicateTrack, .. }))));
}

#[test]
fn broken_structure_and_clip_headers_reject_the_whole_asset() {
    for source in [
        "(tracks: [(slot: 0, kind: Unknown(keys: []))])",
        "(tracks: [(slot: 0, kind: SpriteFrame(keys: [(tick: 0, value: (sprite_slice_id: 7))]))])",
        "(tracks: [(slot: 0, kind: ImageOpacity(keys: [(tick: 0, value: \"bad\")]))])",
    ] {
        assert!(matches!(AnimationClip2D::from_ron(source), Err(ClipError2D::Decode(_))));
    }
    assert!(matches!(AnimationClip2D::from_ron("(version: 2)"), Err(ClipError2D::UnsupportedVersion(2))));
    for rate in [0, 241] {
        assert!(matches!(AnimationClip2D::from_ron(&format!("(ticks_per_second: {rate})")), Err(ClipError2D::InvalidTickRate(_))));
    }
    for duration in [0, 3601] {
        assert!(matches!(AnimationClip2D::from_ron(&format!("(ticks_per_second: 1, duration_ticks: {duration})")), Err(ClipError2D::InvalidDuration(_))));
    }
    assert!(AnimationClip2D::from_ron("(ticks_per_second: 1, duration_ticks: 3600)").is_ok());
}

#[test]
fn continuous_curves_hold_endpoints_and_follow_the_selected_interpolation() {
    for (interpolation, quarter) in [(CurveInterpMode::Stepped, 0.0), (CurveInterpMode::Linear, 0.25), (CurveInterpMode::Smooth, 0.15625)] {
        let kind = TrackKind2D::TextOpacity { interpolation, keys: vec![Key2D { tick: 5, value: 0.0 }, Key2D { tick: 15, value: 1.0 }] };
        for (tick, expected) in [(0.0, 0.0), (5.0, 0.0), (7.5, quarter), (15.0, 1.0), (60.0, 1.0)] {
            assert_eq!(kind.sample_at_tick(tick), Some(TrackValue2D::Opacity(expected)));
        }
    }
    let kind = track(0, TrackProperty2D::AnchoredPosition, [
        (0, TrackValue2D::AnchoredPosition([f32::MAX, -f32::MAX])),
        (60, TrackValue2D::AnchoredPosition([-f32::MAX, f32::MAX])),
    ]).kind;
    assert_eq!(kind.sample_at_tick(30.0), Some(TrackValue2D::AnchoredPosition([0.0, 0.0])));
}

#[test]
fn fixed_clock_rebases_speed_and_snaps_only_near_integer_ticks() {
    let clip = motion_clip(WrapMode2D::Loop);
    let timing = clip.timing();
    let mut clock = fixed_clock();
    for _ in 0..14 {
        clock.advance(1.0);
    }
    assert_eq!(timing.playback_tick(clock.advance(0.0)), 14.0);
    assert_eq!(timing.playback_tick(clock.advance(0.5)), 14.5);
    assert_eq!(timing.playback_tick(clock.advance(0.0)), 14.5);
    assert_eq!(timing.playback_tick(clock.advance(0.5)), 15.0);
    assert_eq!(timing.playback_tick((60.0 - 1e-9) / 60.0), 0.0);
    assert!(timing.playback_tick((60.0 - 1e-7) / 60.0) > 59.99);
    clock.reset();
    assert_eq!(clock.seconds(), 0.0);
}

fn clip_ref(id: u8) -> ClipRef {
    ClipRef { guid: AssetGuid::from_bytes([id; 16]), path: format!("assets/{id}.anim2d.ron") }
}

fn controller() -> AnimatorController {
    let mut controller = AnimatorController::default();
    controller.states[0].motion_2d = Some(clip_ref(1));
    controller.states[1].motion_2d = Some(clip_ref(2));
    controller.states[1].name = "Alert".into();
    controller.states[1].speed = 1.0;
    controller.transitions = vec![AnimatorTransition {
        from_state: "Idle".into(), to_state: "Alert".into(), duration: 9.0,
        blend_2d: TransitionBlend2D::default(),
        has_exit_time: true, exit_time: 0.5, condition: None,
    }];
    controller
}

#[test]
fn animator_hard_cuts_at_f30_and_samples_only_the_new_pose() {
    let idle = motion_clip(WrapMode2D::Loop);
    let alert = AnimationClip2D { tracks: vec![track(1, TrackProperty2D::SpriteFrame, [
        (0, TrackValue2D::SpriteFrame(frame(19))), (1, TrackValue2D::SpriteFrame(frame(23))),
    ])], ..Default::default() };
    let resolve = |reference: &ClipRef| match reference.guid {
        guid if guid == clip_ref(1).guid => Some(idle.timing()),
        guid if guid == clip_ref(2).guid => Some(alert.timing()),
        _ => None,
    };
    let mut graph = controller();
    graph.current_state = "Run".into();
    graph.fire_trigger("Jump");
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    assert_eq!(graph.current_state, "Idle");
    assert_eq!(graph.parameters[2].value, AnimatorParamValue::Trigger(false));
    assert_eq!(clock.sample(&graph, resolve).unwrap().tick, Some(0.0));
    for frame_index in 1..30 {
        let sample = clock.step(&mut graph, 1.0, resolve).unwrap();
        assert_eq!(sample, AnimatorFrame2D { tick: Some(f64::from(frame_index)), ..Default::default() });
    }
    assert_eq!(graph.current_state, "Idle");

    let sample = clock.step(&mut graph, 1.0, resolve).unwrap();
    assert_eq!(sample, AnimatorFrame2D { tick: Some(0.0), switched: true, started_transition: Some(0), completed_transition: Some(0), ..Default::default() });
    assert_eq!(graph.current_state, "Alert");
    assert_eq!(graph.active_transition, None);
    assert_eq!(graph.state_time, 0.0);
    assert_eq!(alert.sample_at_tick(sample.tick.unwrap()).map(|sample| (sample.slot, sample.value)).collect::<Vec<_>>(), [
        (1, TrackValue2D::SpriteFrame(frame(19))),
    ]);
    assert_eq!(clock.step(&mut graph, 1.0, resolve).unwrap().tick, Some(1.0));
}

#[test]
fn animator_cross_tail_respects_order_and_keeps_triggers_when_frozen() {
    let mut graph = controller();
    graph.states[0].speed = 2.0;
    let resolve = |_: &ClipRef| Some(AnimationClip2D::default().timing());
    graph.transitions[0].exit_time = 1.0;
    graph.transitions[0].from_state = "Any State".into();
    graph.transitions[0].condition = Some(ParamCondition { param: "Jump".into(), op: ConditionOp::IfTrue, threshold: 1.0 });
    graph.transitions.push(AnimatorTransition { from_state: "Idle".into(), to_state: "Run".into(), condition: None, ..graph.transitions[0].clone() });
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);

    for _ in 0..9 {
        clock.step(&mut graph, 3.5, resolve).unwrap();
    }
    // Loop crossed its tail without the trigger. The second transition won.
    assert_eq!(graph.current_state, "Run");
    clock.reset(&mut graph);
    for _ in 0..8 {
        assert!(!clock.step(&mut graph, 3.5, resolve).unwrap().switched);
    }
    assert_eq!(graph.current_state, "Idle");
    graph.fire_trigger("Jump");
    assert_eq!(clock.step(&mut graph, 0.0, resolve).unwrap(), AnimatorFrame2D { tick: Some(56.0), ..Default::default() });
    assert_eq!(graph.parameters[2].value, AnimatorParamValue::Trigger(true));
    assert_eq!(clock.step(&mut graph, 3.5, resolve).unwrap(), AnimatorFrame2D { tick: Some(0.0), switched: true, started_transition: Some(0), completed_transition: Some(0), ..Default::default() });
    assert_eq!(graph.current_state, "Alert");
    assert_eq!(graph.parameters[2].value, AnimatorParamValue::Trigger(false));
}

#[test]
fn animator_uses_state_wrap_and_models_empty_or_missing_poses() {
    let mut graph = controller();
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    let resolve = |_: &ClipRef| Some(motion_clip(WrapMode2D::Loop).timing());
    graph.states[0].looping = false;
    graph.transitions.clear();
    for _ in 0..75 {
        clock.step(&mut graph, 1.0, resolve).unwrap();
    }
    assert_eq!(clock.sample(&graph, resolve).unwrap().tick, Some(60.0));
    assert_eq!(graph.normalized_time, 1.0);

    let mut graph = controller();
    graph.states[0].motion_2d = None;
    graph.states[0].duration = 0.5;
    clock.reset(&mut graph);
    for _ in 0..14 {
        assert_eq!(clock.step(&mut graph, 1.0, resolve).unwrap().tick, None);
    }
    let missing = graph.states[1].motion_2d.clone().unwrap();
    assert_eq!(clock.step(&mut graph, 1.0, |_| None), Err(AnimatorError2D::MissingClip(missing)));
    assert_eq!(graph.current_state, "Alert");
    assert_eq!(graph.state_time, 0.0);
    assert!(clock.step(&mut graph, 1.0, |_| None).is_err());
    assert_eq!(clock.sample(&graph, resolve).unwrap().tick, Some(0.0));
}

#[test]
fn legacy_ron_timeline_retains_transform_sampling_and_merge_window() {
    let legacy = r#"(
        duration: 1.0, time: 0.5, playing: false, looping: true,
        translation_keys: [(0.0, (0.0, 0.0, 0.0)), (1.0, (2.0, 4.0, 6.0))],
        rotation_keys: [(0.0, (0.0, 0.0, 0.0, 1.0)), (1.0, (0.0, 1.0, 0.0, 0.0))],
        scale_keys: [(0.0, (1.0, 1.0, 1.0)), (1.0, (3.0, 3.0, 3.0))],
        curve_mode: Linear,
    )"#;
    let timeline: TimelinePlayer = ron::from_str(legacy).unwrap();
    let mut timeline: TimelinePlayer = ron::from_str(&ron::to_string(&timeline).unwrap()).unwrap();
    assert_eq!(timeline.evaluate_translation(), Some(Vec3::new(1.0, 2.0, 3.0)));
    assert_eq!(timeline.evaluate_scale(), Some(Vec3::splat(2.0)));
    assert!(timeline.evaluate_rotation().unwrap().abs_diff_eq(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), 1e-5));
    crate::upsert_key(&mut timeline.translation_keys, 1.0 / 60.0, Vec3::ONE);
    assert_eq!(timeline.translation_keys.len(), 2);
    assert_eq!(timeline.evaluate_translation_at(0.0), Some(Vec3::ONE));
}

#[test]
fn legacy_ron_controller_retains_motion_and_trigger_crossfade() {
    let legacy = r#"(
        controller_name: "Old", entry_pos: (0.0, 0.0), any_state_pos: (0.0, 1.0), exit_pos: (1.0, 0.0),
        default_state: "Idle", current_state: "Idle", state_time: 0.0, normalized_time: 0.0, active_transition: None,
        states: [
            (name: "Idle", motion: "idle.anim", speed: 1.0, duration: 1.0, looping: true, position: (0.0, 0.0), bob_amp: 0.0, spin_deg: 0.0),
            (name: "Jump", motion: "jump.anim", speed: 1.0, duration: 1.0, looping: false, position: (1.0, 0.0), bob_amp: 0.0, spin_deg: 0.0),
        ],
        parameters: [(name: "Jump", value: Trigger(false))],
        transitions: [(from_state: "Any State", to_state: "Jump", duration: 0.5, has_exit_time: false, exit_time: 0.0,
                       condition: Some((param: "Jump", op: IfTrue, threshold: 1.0)))],
    )"#;
    let graph: AnimatorController = ron::from_str(legacy).unwrap();
    assert!(graph.states.iter().all(|state| state.motion_2d.is_none()));
    let serialized = ron::to_string(&graph).unwrap();
    assert!(!serialized.contains("motion_2d"));
    assert!(!serialized.contains("blend_2d"));
    assert!(!serialized.contains("blend_tree_1d"));
    let mut graph: AnimatorController = ron::from_str(&serialized).unwrap();
    assert_eq!(graph.states[0].motion, "idle.anim");
    assert_eq!(graph.transitions[0].duration, 0.5);
    graph.transitions[0].blend_2d.duration_sec = 10.0;
    graph.fire_trigger("Jump");
    assert_eq!(graph.advance(0.01, None), Some(("Jump".into(), 0.5)));
    assert_eq!(graph.active_transition, Some((0, 0.0)));
    assert_eq!(graph.parameters[0].value, AnimatorParamValue::Trigger(false));
    assert_eq!(graph.advance(0.25, None), None);
    assert_eq!(graph.active_transition, Some((0, 0.5)));
    assert_eq!(graph.advance(0.25, None), None);
    assert_eq!(graph.active_transition, None);

    graph.states[1].motion_2d = Some(clip_ref(2));
    let graph: AnimatorController = ron::from_str(&ron::to_string(&graph).unwrap()).unwrap();
    assert_eq!(graph.states[1].motion_2d, Some(clip_ref(2)));
    assert_eq!(graph.states[1].motion, "jump.anim");
}

#[test]
fn image_fill_interpolation_and_key_edits_stay_in_the_scalar_domain() {
    use TrackValue2D::ImageFillAmount as Amount;
    let mut kind = TrackProperty2D::ImageFillAmount.empty_kind();
    assert!(kind.upsert_key(0, Amount(0.0)));
    assert!(kind.upsert_key(60, Amount(1.0)));
    for value in [-0.01, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(!kind.upsert_key(30, Amount(value)));
    }
    assert!(!kind.upsert_key(30, TrackValue2D::Opacity(0.5)));
    assert_eq!(kind.key_ticks(), [0, 60]);
    assert_eq!(kind.sample_at_tick(15.0), Some(Amount(0.25)));
    assert!(kind.move_key(60, 30));
    assert_eq!(kind.sample_at_tick(15.0), Some(Amount(0.5)));
    let TrackKind2D::ImageFillAmount { interpolation, keys } = &kind else { unreachable!() };
    assert_eq!(*interpolation, CurveInterpMode::Linear);
    for (interpolation, expected) in [(CurveInterpMode::Smooth, 0.15625), (CurveInterpMode::Stepped, 0.0)] {
        let curve = TrackKind2D::ImageFillAmount { interpolation, keys: keys.clone() };
        assert_eq!(curve.sample_at_tick(7.5), Some(Amount(expected)));
        assert_eq!(curve.sample_at_tick(30.0), Some(Amount(1.0)));
    }
    assert!(kind.delete_key(30));
    assert_eq!(kind.sample_at_tick(60.0), Some(Amount(0.0)));
}

#[test]
fn image_fill_v1_ron_filters_bad_keys_and_keeps_existing_tracks() {
    let source = "(version: 1, tracks: [
        (slot: 1, kind: ImageOpacity(keys: [(tick: 0, value: 0.75)])),
        (slot: 1, kind: ImageFillAmount(keys: [(tick: 0, value: 1.01)])),
        (slot: 1, kind: ImageFillAmount(keys: [(tick: 0, value: 0.25), (tick: 60, value: 0.75)])),
    ])";
    let raw: AnimationClip2D = ron::from_str(source).unwrap();
    assert!(matches!(raw.to_ron(), Err(ClipError2D::InvalidTrack(_))));
    let (clip, diagnostics) = AnimationClip2D::from_ron(source).unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(track_diagnostic(&diagnostics[0]).property, TrackProperty2D::ImageFillAmount);
    assert_eq!(track_diagnostic(&diagnostics[0]).reason, TrackError2D::InvalidValue(0));
    assert_eq!(clip.tracks[0].kind.sample_at_tick(30.0), Some(TrackValue2D::Opacity(0.75)));
    assert_eq!(clip.tracks[1].kind.sample_at_tick(30.0), Some(TrackValue2D::ImageFillAmount(0.5)));
    assert_eq!(AnimationClip2D::from_ron(&clip.to_ron().unwrap()).unwrap(), (clip, Vec::new()));
}

#[test]
fn fixed_clock_step_change_preserves_playhead_and_changes_future_rate() {
    let mut clock = FixedClock2D::new(0.125);
    for _ in 0..4 { clock.advance(1.0); }
    assert_eq!(clock.seconds(), 0.5);
    clock.set_fixed_dt(0.25);
    assert_eq!(clock.seconds(), 0.5);
    clock.advance(1.0);
    assert_eq!(clock.seconds(), 0.75);
    clock.set_fixed_dt(0.0625);
    clock.advance(2.0);
    assert_eq!(clock.seconds(), 0.875);
}
