use super::*;
use AnimationEventParam2D as Param;
use ClipEventError2D as Reason;

fn marker(tick: u32, function: &str, param: Param) -> AnimationEventMarker2D {
    AnimationEventMarker2D { tick, slot: 0, function: function.into(), param }
}

fn invalid_reason(clip: &AnimationClip2D) -> Reason {
    let Err(ClipError2D::InvalidEvent(diagnostic)) = clip.to_ron() else { panic!("strict save must reject the invalid event") };
    diagnostic.reason
}

#[test]
fn v1_legacy_clip_keeps_tracks_and_has_no_event_changes_or_diagnostics() {
    let source = include_str!("../../../../assets/sprite-canvas-animation/Animations/Once.anim2d.ron");
    let (clip, diagnostics) = AnimationClip2D::from_ron(source).unwrap();
    assert_eq!(clip.version, 1);
    assert!(!clip.tracks.is_empty() && clip.events.is_empty() && diagnostics.is_empty());
    // The old serializer used these six fields in this order.
    #[derive(serde::Serialize)]
    struct OldClip<'a> {
        version: u32,
        name: &'a str,
        ticks_per_second: u32,
        duration_ticks: u32,
        wrap_mode: WrapMode2D,
        tracks: &'a [Track2D],
    }
    let old = ron::ser::to_string_pretty(&OldClip {
        version: clip.version, name: &clip.name, ticks_per_second: clip.ticks_per_second,
        duration_ticks: clip.duration_ticks, wrap_mode: clip.wrap_mode, tracks: &clip.tracks,
    }, ron::ser::PrettyConfig::default()).unwrap();
    assert_eq!(clip.to_ron().unwrap(), old);
}

#[test]
fn event_authoring_enforces_priority_and_the_shared_hook_names() {
    for (event, expected) in [
        (marker(61, "", Param::Float(f32::NAN)), Reason::TickOutOfBounds),
        (marker(0, "", Param::Float(f32::NAN)), Reason::EmptyFunction),
        (marker(0, &"1".repeat(65), Param::None), Reason::FunctionTooLong),
        (marker(0, " onAwake", Param::None), Reason::InvalidFunctionIdentifier),
        (marker(0, "fields", Param::Float(f32::NAN)), Reason::ReservedFunction),
        (marker(0, "onPulse", Param::Float(f32::INFINITY)), Reason::NonFiniteFloat),
        (marker(0, "onPulse", Param::String("é".repeat(129))), Reason::StringParamTooLong),
    ] {
        let clip = AnimationClip2D { events: vec![event], ..Default::default() };
        assert_eq!(invalid_reason(&clip), expected);
    }
    for (index, hook) in me_base::ScriptHook::ALL.into_iter().enumerate() {
        assert_eq!(index, hook as usize);
        assert!(is_reserved_animation_event_function(hook.name()));
        assert_eq!(marker(0, hook.name(), Param::None).validate(60), Err(Reason::ReservedFunction));
    }
    assert!(marker(60, "$pulse_2", Param::String("é".repeat(128))).validate(60).is_ok());
    assert!(marker(0, "Fields", Param::None).validate(60).is_ok());
    assert!(marker(0, &"a".repeat(64), Param::None).validate(60).is_ok());
}

#[test]
fn save_and_load_canonicalize_same_tick_order_and_negative_zero() {
    let clip = AnimationClip2D { events: vec![
        marker(60, "tail", Param::Bool(true)),
        marker(15, "first", Param::Float(-0.0)),
        marker(0, "head", Param::None),
        marker(15, "second", Param::Int(-2)),
    ], ..Default::default() };
    let text = clip.to_ron().unwrap();
    for source in [text.clone(), ron::to_string(&clip).unwrap()] {
        let (decoded, diagnostics) = AnimationClip2D::from_ron(&source).unwrap();
        assert!(diagnostics.is_empty());
        assert_eq!(decoded.events.iter().map(|event| event.function.as_str()).collect::<Vec<_>>(), ["head", "first", "second", "tail"]);
        assert!(matches!(decoded.events[1].param, Param::Float(value) if value.to_bits() == 0));
        assert_eq!(decoded.to_ron().unwrap(), text);
    }
    assert!(matches!(clip.events[1].param, Param::Float(value) if value.to_bits() == (-0.0_f32).to_bits()));
    let (decoded, diagnostics) = AnimationClip2D::from_ron(r#"(events: [(tick: 0, function: "head")])"#).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(decoded.events, [marker(0, "head", Param::None)]);
}

#[test]
fn tolerant_load_counts_only_valid_events_and_aggregates_diagnostics() {
    let (mut clip, _) = AnimationClip2D::from_ron(include_str!("../../../../assets/sprite-canvas-animation/Animations/Once.anim2d.ron")).unwrap();
    let tracks = clip.tracks.clone();
    let common = "a".repeat(63);
    clip.events = vec![
        marker(0, &format!("{common}é_a"), Param::None),
        marker(0, &format!("{common}é_b"), Param::None),
        AnimationEventMarker2D { slot: 2, ..marker(0, &format!("{common}é_a"), Param::None) },
        marker(0, "onCanvasInput", Param::None),
    ];
    clip.events.extend((0..MAX_CLIP_EVENTS_2D + 2).map(|index| marker(15, "onMark", Param::Int(index as i32))));
    clip.events.push(marker(61, "onLate", Param::None));
    assert_eq!(invalid_reason(&clip), Reason::TooManyEvents { limit: MAX_CLIP_EVENTS_2D });
    let (loaded, diagnostics) = AnimationClip2D::from_ron(&ron::to_string(&clip).unwrap()).unwrap();
    assert_eq!(loaded.tracks, tracks);
    assert_eq!(loaded.events.len(), MAX_CLIP_EVENTS_2D);
    assert!(loaded.events.iter().enumerate().all(|(index, event)| event.param == Param::Int(index as i32)));
    let events: Vec<_> = diagnostics.iter().map(|diagnostic| {
        let ClipDiagnostic2D::Event(event) = diagnostic else { panic!("unexpected track diagnostic") };
        event
    }).collect();
    assert_eq!(events.iter().map(|event| (event.slot, event.reason, event.skipped_count)).collect::<Vec<_>>(), [
        (0, Reason::FunctionTooLong, 2), (2, Reason::FunctionTooLong, 1), (0, Reason::ReservedFunction, 1),
        (0, Reason::TickOutOfBounds, 1), (0, Reason::TooManyEvents { limit: MAX_CLIP_EVENTS_2D }, 2),
    ]);
    assert_eq!(events[0].function_preview_64b, common);
    assert!(loaded.validate().is_ok());
    assert!(matches!(AnimationClip2D::from_ron(r#"(events: [(tick: 1.5, function: "onMark")])"#), Err(ClipError2D::Decode(_))));
}

fn sweep_clip(wrap_mode: WrapMode2D) -> AnimationClip2D {
    let events = [(0, "headA"), (0, "headB"), (15, "midA"), (15, "midB"), (60, "tailA"), (60, "tailB")]
        .into_iter().map(|(tick, name)| marker(tick, name, Param::None)).collect();
    AnimationClip2D { wrap_mode, events, ..Default::default() }
}

#[test]
fn f0_only_dispatches_head_and_once_sweeps_exact_ticks_once() {
    let clip = sweep_clip(WrapMode2D::Once);
    let mut cursor = ClipEventCursor2D::default();
    assert_eq!(sweep_initial_head_2d(&clip.events, &mut cursor, 64).event_indices, [0, 1]);
    assert!(cursor.head_dispatched && cursor.swept_raw_tick == 0.0);
    assert_eq!(sweep_initial_head_2d(&clip.events, &mut cursor, 64), ClipEventSweep2D::default());
    for (end, expected) in [(14.75, &[][..]), (15.0 - 5e-9, &[2, 3]), (15.25, &[]), (61.0, &[4, 5]), (62.0, &[])] {
        let sweep = sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, end, true, 64);
        assert_eq!(sweep.event_indices, expected);
        assert!(!sweep.truncated);
    }
    assert_eq!(cursor.swept_raw_tick, 62.0);
}

#[test]
fn loop_tail_precedes_head_and_exit_boundary_excludes_source_reentry() {
    let clip = sweep_clip(WrapMode2D::Loop);
    for (reentry, expected) in [(true, &[4, 5, 0, 1][..]), (false, &[4, 5])] {
        let mut cursor = ClipEventCursor2D { swept_raw_tick: 59.0, head_dispatched: true };
        let sweep = sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, 60.0, reentry, 64);
        assert_eq!(sweep.event_indices, expected);
        assert_eq!(cursor.swept_raw_tick, 60.0);
        assert_eq!(sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, 61.0, true, 64), ClipEventSweep2D::default());
    }
    let mut source = ClipEventCursor2D { swept_raw_tick: 59.0, head_dispatched: true };
    assert_eq!(sweep_interval_2d(&clip.events, clip.timing(), &mut source, 120.0, false, 64).event_indices, [4, 5, 0, 1, 2, 3, 4, 5]);
    let mut target = ClipEventCursor2D::default();
    assert_eq!(sweep_initial_head_2d(&clip.events, &mut target, 64).event_indices, [0, 1]);
}

#[test]
fn cap_keeps_early_events_and_consumes_every_cycle_even_at_large_ticks() {
    let clip = sweep_clip(WrapMode2D::Loop);
    let mut cursor = ClipEventCursor2D::default();
    sweep_initial_head_2d(&clip.events, &mut cursor, 64);
    let end = 60.0 * 100_000.0;
    let result = sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, end, true, usize::MAX);
    assert_eq!(result.event_indices, [2, 3, 4, 5, 0, 1].into_iter().cycle().take(64).collect::<Vec<_>>());
    assert!(result.truncated && cursor.swept_raw_tick == end);
    assert_eq!(sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, end + 1.0, true, 64), ClipEventSweep2D::default());
    assert_eq!(sweep_interval_2d(&clip.events, clip.timing(), &mut cursor, end + 15.0, true, 2),
        ClipEventSweep2D { event_indices: vec![2, 3], truncated: false });

    let tiny = AnimationClip2D { duration_ticks: 1, wrap_mode: WrapMode2D::Loop,
        events: vec![marker(0, "head", Param::None), marker(1, "tail", Param::None)], ..Default::default() };
    let previous = 2.0_f64.powi(56);
    let mut far = ClipEventCursor2D { swept_raw_tick: previous, head_dispatched: true };
    let result = sweep_interval_2d(&tiny.events, tiny.timing(), &mut far, previous + 32.0, true, 64);
    assert_eq!(result.event_indices, [1, 0].into_iter().cycle().take(64).collect::<Vec<_>>());
    assert!(!result.truncated && far.swept_raw_tick == previous + 32.0);
}
