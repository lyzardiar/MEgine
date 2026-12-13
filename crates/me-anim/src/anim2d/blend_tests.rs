use super::*;
use crate::{AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorTransition, ConditionOp, ParamCondition};

fn graph() -> AnimatorController {
    let mut graph = AnimatorController::default();
    graph.transitions.clear();
    graph.parameters.clear();
    for state in &mut graph.states {
        state.speed = 1.0;
        state.looping = state.name == "Idle";
        state.motion_2d = Some(ClipRef { guid: Default::default(), path: state.name.clone() });
    }
    graph
}

fn timing(reference: &ClipRef) -> Option<ClipTiming2D> {
    let duration_ticks = if reference.path == "Run" { 30 } else { 60 };
    Some(ClipTiming2D { ticks_per_second: 60, duration_ticks, wrap_mode: WrapMode2D::Loop })
}

fn edge(from: &str, to: &str, duration_sec: f32) -> AnimatorTransition {
    AnimatorTransition { from_state: from.into(), to_state: to.into(), duration: 9.0,
        blend_2d: TransitionBlend2D { duration_sec, ..Default::default() }, has_exit_time: true, exit_time: 0.5, condition: None }
}

fn add_trigger_edge(graph: &mut AnimatorController, from: &str, to: &str, duration_sec: f32, param: &str) {
    graph.parameters.push(AnimatorParam { name: param.into(), value: AnimatorParamValue::Trigger(false) });
    graph.transitions.push(AnimatorTransition { has_exit_time: false,
        condition: Some(ParamCondition { param: param.into(), op: ConditionOp::IfTrue, threshold: 1.0 }), ..edge(from, to, duration_sec) });
}

#[test]
fn blend_author_data_round_trips_and_sanitizes_runtime_values() {
    let default = TransitionBlend2D::default();
    assert!(default.is_default_hard_cut());
    let blend: TransitionBlend2D = ron::from_str("(duration_sec: 0.5, curve: SmoothStep)").unwrap();
    assert_eq!(blend, TransitionBlend2D { duration_sec: 0.5, curve: BlendCurve2D::SmoothStep, ..default });
    let mut transition = edge("Idle", "Walk", 0.0);
    assert!(!ron::to_string(&transition).unwrap().contains("blend_2d"));
    transition.blend_2d = blend;
    assert_eq!(ron::from_str::<AnimatorTransition>(&ron::to_string(&transition).unwrap()).unwrap(), transition);
    for bad_duration in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        assert_eq!(TransitionBlend2D { duration_sec: bad_duration, discrete_switch_weight: f32::NAN, ..default }.sanitized(), default);
    }
    assert_eq!(TransitionBlend2D { duration_sec: 100.0, discrete_switch_weight: 2.0, ..default }.sanitized(),
        TransitionBlend2D { duration_sec: MAX_BLEND_DURATION_2D, discrete_switch_weight: 1.0, ..default });
    assert_eq!(TransitionBlend2D { discrete_switch_weight: -1.0, ..default }.sanitized().discrete_switch_weight, 0.0);
    assert_eq!(BlendCurve2D::Linear.weight(0.25), 0.25);
    assert_eq!(BlendCurve2D::SmoothStep.weight(0.25), 0.15625);
    assert_eq!(BlendCurve2D::SmoothStep.weight(0.5), 0.5);
    assert_eq!(BlendCurve2D::SmoothStep.weight(1.0), 1.0);
}

#[test]
fn legacy_controller_asset_hard_cuts_from_slice_7_to_19_at_f30() {
    let source = include_str!("../../../../assets/sprite-canvas-animation/Animations/Animation.controller.ron");
    let (idle, _) = AnimationClip2D::from_ron(include_str!("../../../../assets/sprite-canvas-animation/Animations/Loop.anim2d.ron")).unwrap();
    let (alert, _) = AnimationClip2D::from_ron(include_str!("../../../../assets/sprite-canvas-animation/Animations/Alert.anim2d.ron")).unwrap();
    let graph: AnimatorController = ron::from_str(source).unwrap();
    let ron = ron::to_string(&graph).unwrap();
    assert!(!ron.contains("blend_2d"));
    let mut graph: AnimatorController = ron::from_str(&ron).unwrap();
    assert_eq!(graph.transitions[0].duration, 0.25);
    assert_eq!(graph.transitions[0].blend_2d, TransitionBlend2D::default());

    let resolve = |reference: &ClipRef| match reference.path.rsplit('/').next() {
        Some("Loop.anim2d.ron") => Some(idle.timing()),
        Some("Alert.anim2d.ron") => Some(alert.timing()),
        _ => None,
    };
    let slice = |clip: &AnimationClip2D, tick: f64| clip.sample_at_tick(tick).find_map(|sample| match sample.value {
        TrackValue2D::SpriteFrame(frame) if sample.slot == 1 => Some(frame.sprite_slice_id),
        _ => None,
    });
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for _ in 1..29 {
        assert!(!clock.step(&mut graph, 1.0, resolve).unwrap().switched);
    }
    let f29 = clock.step(&mut graph, 1.0, resolve).unwrap();
    assert_eq!((graph.current_state.as_str(), f29.tick, f29.blend), ("Idle", Some(29.0), None));
    assert_eq!(slice(&idle, f29.tick.unwrap()), Some(7));
    let f30 = clock.step(&mut graph, 1.0, resolve).unwrap();
    assert_eq!((graph.current_state.as_str(), f30.tick, f30.blend), ("Alert", Some(0.0), None));
    assert_eq!((f30.started_transition, f30.completed_transition), (Some(0), Some(0)));
    assert_eq!(slice(&alert, f30.tick.unwrap()), Some(19));
}

#[test]
fn blend_dual_keeps_exact_fixed_frame_readouts() {
    let mut graph = graph();
    graph.transitions.push(edge("Idle", "Walk", 0.5));
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    assert_eq!(clock.sample(&graph, timing).unwrap(), AnimatorFrame2D { tick: Some(0.0), ..Default::default() });
    for f in 1..=60 {
        let frame = clock.step(&mut graph, 1.0, timing).unwrap();
        match f {
            1..=29 => assert_eq!(frame, AnimatorFrame2D { tick: Some(f64::from(f)), ..Default::default() }),
            30..=58 => {
                let blend = frame.blend.unwrap();
                assert_eq!(graph.current_state, "Walk");
                assert_eq!(blend.transition_index, 0);
                assert_eq!(blend.source_state_index, 0);
                assert_eq!(blend.steps, u64::try_from(f - 29).unwrap());
                assert_eq!(blend.source_tick, Some(f64::from(f)));
                assert_eq!(blend.target_tick, Some(f64::from(f - 30)));
                assert_eq!(frame.tick, blend.target_tick);
                assert!(!blend.source_is_frozen);
                assert!((blend.progress - f64::from(f - 29) / 30.0).abs() < 1e-12);
                assert_eq!(blend.weight, blend.progress);
                assert_eq!(graph.active_transition, Some((0, blend.weight as f32)));
                assert_eq!(frame.started_transition, (f == 30).then_some(0));
                assert_eq!(frame.completed_transition, None);
                assert_eq!(frame.switched, f == 30);
                if f == 44 {
                    assert_eq!(blend.weight, 0.5);
                }
            }
            59 => {
                assert_eq!(frame, AnimatorFrame2D { tick: Some(29.0), completed_transition: Some(0), ..Default::default() });
                assert_eq!(graph.active_transition, None);
            }
            _ => assert_eq!(frame, AnimatorFrame2D { tick: Some(30.0), ..Default::default() }),
        }
    }
}

#[test]
fn blend_interrupt_supplies_advanced_old_readout_and_completes_the_graph_cycle() {
    let mut graph = graph();
    add_trigger_edge(&mut graph, "Idle", "Walk", 0.5, "GoCharge");
    add_trigger_edge(&mut graph, "Walk", "Run", 0.25, "GoDash");
    graph.transitions[1].blend_2d.discrete_switch_weight = 0.0;
    graph.transitions.push(AnimatorTransition { exit_time: 1.0, ..edge("Run", "Idle", 0.25) });
    add_trigger_edge(&mut graph, "Any State", "Jump", 0.0, "DoCancel");
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for f in 1..=71 {
        match f {
            1 | 65 => graph.fire_trigger("GoCharge"),
            15 => graph.fire_trigger("GoDash"),
            70 | 71 => graph.fire_trigger("DoCancel"),
            _ => {}
        }
        let frame = clock.step(&mut graph, 1.0, timing).unwrap();
        match f {
            14 => assert_eq!(frame.blend.unwrap().steps, 14),
            15 => {
                let old = frame.interrupted.unwrap();
                assert_eq!((old.transition_index, old.steps, old.weight), (0, 15, 0.5));
                assert_eq!((old.source_tick, old.target_tick), (Some(15.0), Some(14.0)));
                let new = frame.blend.unwrap();
                assert_eq!(frame.started_transition, Some(1));
                assert_eq!(frame.completed_transition, None);
                assert!(new.source_is_frozen);
                assert_eq!((new.source_state_index, new.source_tick, new.target_tick), (1, None, Some(0.0)));
                assert_eq!(new.weight, 1.0 / 15.0);
            }
            19 => {
                let new = frame.blend.unwrap();
                assert_eq!((new.weight, new.source_tick, new.target_tick), (1.0 / 3.0, None, Some(4.0)));
                assert_eq!(frame.interrupted, None);
            }
            29 => assert_eq!(frame, AnimatorFrame2D { tick: Some(14.0), completed_transition: Some(1), ..Default::default() }),
            45 => {
                let blend = frame.blend.unwrap();
                assert_eq!(frame.started_transition, Some(2));
                assert_eq!((blend.weight, blend.source_tick, blend.target_tick), (1.0 / 15.0, Some(30.0), Some(0.0)));
                assert_eq!(graph.current_state, "Idle");
            }
            52 => assert!(frame.blend.unwrap().weight >= 0.5),
            59 => assert_eq!(frame, AnimatorFrame2D { tick: Some(14.0), completed_transition: Some(2), ..Default::default() }),
            70 => {
                let interrupted = frame.interrupted.unwrap();
                assert_eq!((interrupted.transition_index, interrupted.steps, interrupted.target_tick), (0, 6, Some(5.0)));
                assert_eq!((frame.tick, frame.started_transition, frame.completed_transition), (Some(0.0), Some(3), Some(3)));
                assert_eq!((frame.blend, graph.active_transition), (None, None));
                assert_eq!(graph.current_state, "Jump");
                assert_eq!(graph.parameters[2].value, AnimatorParamValue::Trigger(false));
            }
            71 => {
                assert!(!frame.switched);
                assert_eq!(graph.parameters[2].value, AnimatorParamValue::Trigger(true));
            }
            _ => {}
        }
    }
}

#[test]
fn blend_uses_independent_state_rates_wrap_modes_and_player_speed() {
    let mut graph = graph();
    graph.states[0].speed = 2.0;
    graph.states[1].speed = 0.5;
    graph.transitions.push(AnimatorTransition { exit_time: 0.75, ..edge("Idle", "Walk", 0.25) });
    let short = |_: &ClipRef| Some(ClipTiming2D { ticks_per_second: 60, duration_ticks: 8, wrap_mode: WrapMode2D::Loop });
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for _ in 0..2 {
        clock.step(&mut graph, 1.0, short).unwrap();
    }
    let first = clock.step(&mut graph, 1.0, short).unwrap().blend.unwrap();
    assert_eq!((first.source_tick, first.target_tick, first.weight), (Some(6.0), Some(0.0), 1.0 / 15.0));
    let second = clock.step(&mut graph, 1.0, short).unwrap().blend.unwrap();
    assert_eq!((second.source_tick, second.target_tick), (Some(0.0), Some(0.5)));
    let faster = clock.step(&mut graph, 3.0, short).unwrap().blend.unwrap();
    assert_eq!((faster.source_tick, faster.target_tick, faster.steps), (Some(6.0), Some(2.0), 3));
    assert!((faster.weight - 1.0 / 3.0).abs() < 1e-12);
    for _ in 0..3 {
        clock.step(&mut graph, 3.0, short).unwrap();
    }
    let clamped = clock.step(&mut graph, 3.0, short).unwrap();
    assert_eq!((clamped.tick, clamped.completed_transition), (Some(8.0), Some(0)));
}

#[test]
fn target_exit_time_can_interrupt_a_blend_with_a_frozen_source() {
    let mut graph = graph();
    graph.states[2].looping = true;
    graph.transitions.push(AnimatorTransition { exit_time: 0.0, ..edge("Idle", "Walk", 1.0) });
    graph.transitions.push(AnimatorTransition { exit_time: 0.25, ..edge("Walk", "Run", 1.0) });
    graph.transitions[1].blend_2d.curve = BlendCurve2D::SmoothStep;
    graph.transitions.push(AnimatorTransition { exit_time: 1.0, ..edge("Run", "Jump", 0.25) });
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for _ in 1..16 {
        let frame = clock.step(&mut graph, 1.0, timing).unwrap();
        assert_eq!(frame.blend.unwrap().transition_index, 0);
    }
    let first_interrupt = clock.step(&mut graph, 1.0, timing).unwrap();
    assert_eq!((first_interrupt.started_transition, first_interrupt.interrupted.unwrap().target_tick), (Some(1), Some(15.0)));
    for _ in 1..30 {
        let frame = clock.step(&mut graph, 1.0, timing).unwrap();
        let blend = frame.blend.unwrap();
        assert!(blend.source_is_frozen);
        assert_eq!(blend.source_tick, None);
        assert_eq!(blend.weight, BlendCurve2D::SmoothStep.weight(blend.progress));
    }
    let second_interrupt = clock.step(&mut graph, 1.0, timing).unwrap();
    assert_eq!(second_interrupt.started_transition, Some(2));
    let old = second_interrupt.interrupted.unwrap();
    assert!(old.source_is_frozen);
    assert_eq!((old.transition_index, old.steps, old.target_tick), (1, 31, Some(0.0)));
    assert_eq!(second_interrupt.tick, Some(0.0));
    assert_eq!(graph.current_state, "Jump");
}

#[test]
fn explicit_self_transition_keeps_the_old_clock_through_wrap() {
    let mut graph = graph();
    add_trigger_edge(&mut graph, "Idle", "Idle", 0.25, "Restart");
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for _ in 1..59 {
        clock.step(&mut graph, 1.0, timing).unwrap();
    }
    graph.fire_trigger("Restart");
    let new = clock.step(&mut graph, 1.0, timing).unwrap().blend.unwrap();
    assert_eq!((new.source_tick, new.target_tick, graph.current_state.as_str()), (Some(59.0), Some(0.0), "Idle"));
    let wrap = clock.step(&mut graph, 1.0, timing).unwrap().blend.unwrap();
    assert_eq!((wrap.source_tick, wrap.target_tick), (Some(0.0), Some(1.0)));
}

#[test]
fn zero_and_substep_durations_finish_at_target_tick_zero() {
    for duration in [0.0, 0.001, 0.125, f32::NAN] {
        let mut graph = graph();
        graph.transitions.push(AnimatorTransition { exit_time: 0.0, ..edge("Idle", "Walk", duration) });
        let mut clock = AnimatorClock2D::new(&mut graph, 0.125);
        let cut = clock.step(&mut graph, 1.0, timing).unwrap();
        assert_eq!(cut, AnimatorFrame2D { tick: Some(0.0), switched: true, started_transition: Some(0), completed_transition: Some(0), ..Default::default() });
        assert_eq!(graph.active_transition, None);
        assert_eq!(clock.step(&mut graph, 1.0, timing).unwrap().tick, Some(7.5));
    }
}

#[test]
fn paused_and_non_interruptible_blends_keep_triggers_for_the_next_step() {
    let mut graph = graph();
    graph.transitions.push(AnimatorTransition { exit_time: 0.0, ..edge("Idle", "Walk", 0.125) });
    graph.transitions[0].blend_2d.interruptible = false;
    add_trigger_edge(&mut graph, "Walk", "Run", 0.0, "Go");
    let mut clock = AnimatorClock2D::new(&mut graph, 0.0625);
    let first = clock.step(&mut graph, 1.0, timing).unwrap();
    graph.fire_trigger("Go");
    let paused = clock.step_with_policy(&mut graph, 0.0, AnimatorStepPolicy2D::Force(1), timing).unwrap();
    assert_eq!(paused, clock.sample(&graph, timing).unwrap());
    assert_eq!(paused.blend, first.blend);
    assert_eq!(paused.started_transition, None);
    assert_eq!(graph.state_time, 0.0);
    assert_eq!(graph.active_transition, Some((0, 0.5)));
    assert_eq!(graph.parameters[0].value, AnimatorParamValue::Trigger(true));

    let end = clock.step(&mut graph, 1.0, timing).unwrap();
    assert_eq!(end, AnimatorFrame2D { tick: Some(3.75), completed_transition: Some(0), ..Default::default() });
    assert_eq!(graph.parameters[0].value, AnimatorParamValue::Trigger(true));
    let next = clock.step(&mut graph, 1.0, timing).unwrap();
    assert_eq!((next.started_transition, next.completed_transition, next.tick), (Some(1), Some(1), Some(0.0)));
    assert_eq!(graph.parameters[0].value, AnimatorParamValue::Trigger(false));
}

#[test]
fn only_looping_2d_states_can_match_multi_loop_exit_times() {
    for looping in [true, false] {
        let mut graph = graph();
        graph.states[0].looping = looping;
        graph.transitions.push(AnimatorTransition { exit_time: 2.5, ..edge("Idle", "Walk", 0.0) });
        let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
        for _ in 1..150 {
            assert!(!clock.step(&mut graph, 1.0, timing).unwrap().switched);
        }
        let frame = clock.step(&mut graph, 1.0, timing).unwrap();
        assert_eq!(frame.switched, looping);
        assert_eq!(frame.tick, Some(if looping { 0.0 } else { 60.0 }));
    }
}

#[test]
fn preview_policy_uses_the_same_step_and_start_path() {
    let mut graph = graph();
    graph.transitions.push(edge("Idle", "Walk", 0.25));
    let mut reference_graph = graph.clone();
    let mut reference = AnimatorClock2D::new(&mut reference_graph, FixedClock2D::DEFAULT_DT);
    let mut clock = AnimatorClock2D::new(&mut graph, FixedClock2D::DEFAULT_DT);
    for _ in 1..30 {
        assert_eq!(clock.step_with_policy(&mut graph, 1.0, AnimatorStepPolicy2D::Suppress, timing).unwrap(),
            reference.step(&mut reference_graph, 1.0, timing).unwrap());
    }
    graph.transitions[0].exit_time = 1.0;
    let forced = clock.step_with_policy(&mut graph, 1.0, AnimatorStepPolicy2D::Force(0), timing).unwrap();
    assert_eq!(forced, reference.step(&mut reference_graph, 1.0, timing).unwrap());
    assert_eq!(clock.step_with_policy(&mut graph, 1.0, AnimatorStepPolicy2D::Force(0), timing).unwrap(),
        reference.step(&mut reference_graph, 1.0, timing).unwrap());
    assert_eq!(clock.step_with_policy(&mut graph, 1.0, AnimatorStepPolicy2D::Force(99), timing).unwrap(),
        reference.step(&mut reference_graph, 1.0, timing).unwrap());
}

#[test]
fn changing_fixed_step_retimes_target_source_and_active_blend_without_jumps() {
    let mut graph = graph();
    add_trigger_edge(&mut graph, "Idle", "Walk", 1.0, "Go");
    let mut clock = AnimatorClock2D::new(&mut graph, 0.125);
    clock.step(&mut graph, 1.0, timing).unwrap();
    graph.fire_trigger("Go");
    let before = clock.step(&mut graph, 1.0, timing).unwrap().blend.unwrap();
    clock.set_fixed_dt(0.25);
    let unchanged = clock.sample(&graph, timing).unwrap().blend.unwrap();
    assert_eq!(before.progress, unchanged.progress);
    assert_eq!(before.source_seconds, unchanged.source_seconds);
    assert_eq!(before.target_tick, unchanged.target_tick);
    let after = clock.step(&mut graph, 1.0, timing).unwrap().blend.unwrap();
    assert!((after.progress - before.progress - 0.25).abs() < 1e-12);
    assert!((after.source_seconds.unwrap() - before.source_seconds.unwrap() - 0.25).abs() < 1e-12);
    assert!((after.target_tick.unwrap() - before.target_tick.unwrap() - 15.0).abs() < 1e-12);
}
