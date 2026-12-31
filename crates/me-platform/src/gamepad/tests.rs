use super::*;
use GamepadButton::South;

#[test]
fn synthetic_gamepad_preserves_taps_and_disconnect_cancels_holds() {
    let mut state = GamepadState::default();
    let south = [South].into_iter().collect();
    state.update(south, Vec2::new(f32::NAN, 1.0));
    assert_eq!(state.left_stick, Vec2::Y);
    state.update(GamepadButtonSet::EMPTY, Vec2::ZERO);
    assert_eq!(state.just_pressed, south);
    assert_eq!(state.just_released, south);

    state.begin_frame();
    state.update_with_axes(south, Vec2::splat(f32::MAX), Vec2::X, [f32::NAN, 1.5]);
    assert!((state.left_stick.length() - 1.0).abs() < 1e-6);
    assert_eq!(state.right_stick, Vec2::X);
    assert_eq!([state.left_trigger, state.right_trigger], [0.0, 1.0]);
    state.begin_frame();
    state.disconnect();
    assert!(!state.connected);
    assert_eq!(state.pressed, GamepadButtonSet::EMPTY);
    assert_eq!(state.left_stick, Vec2::ZERO);
    assert_eq!(state.right_stick, Vec2::ZERO);
    assert_eq!([state.left_trigger, state.right_trigger], [0.0, 0.0]);
    assert_eq!(state.just_released, south);
    assert_eq!(state.just_pressed, GamepadButtonSet::EMPTY);

    state.begin_frame();
    state.update(GamepadButtonSet::EMPTY, Vec2::ZERO);
    assert!(state.connected);
    assert_eq!(state.just_pressed, GamepadButtonSet::EMPTY);
    assert_eq!(state.just_released, GamepadButtonSet::EMPTY);
}

#[test]
fn stick_hysteresis_respects_y_up_thresholds_and_axis_dominance() {
    use NavDirection::*;
    let mut stick = StickCardinalState::default();
    assert_eq!(stick.update(Vec2::new(0.49, 0.0)), None);
    assert_eq!(stick.update(Vec2::new(0.50, 0.43)), None);
    assert_eq!(stick.update(Vec2::new(0.50, 0.40)), Some(Right));
    assert_eq!(stick.update(Vec2::new(0.35, 0.42)), None);
    assert_eq!(stick.current(), Some(Right));
    assert_eq!(stick.update(Vec2::new(0.35, 0.50)), Some(Up));
    assert_eq!(stick.update(Vec2::new(0.0, 0.42)), None);
    assert_eq!(stick.update(Vec2::new(0.0, 0.35)), None);
    assert_eq!(stick.current(), Some(Up));
    assert_eq!(stick.update(Vec2::new(0.0, 0.349)), None);
    assert_eq!(stick.current(), None);
    assert_eq!(stick.update(Vec2::new(0.0, -0.50)), Some(Down));
    stick.reset();
    assert_eq!(stick.current(), None);
}

fn moves(moves: &[NavMove]) -> NavMoveSet { moves.iter().copied().collect() }

#[test]
fn repeat_uses_exact_delays_and_never_catches_up_more_than_one_step() {
    use NavMove::*;
    let mut repeat = DirectionRepeatState::default();
    let right = moves(&[Right]);
    let none = NavMoveSet::EMPTY;
    let ms = Duration::from_millis;

    assert_eq!(repeat.update(ms(0), right, right, right), Some(Right));
    assert_eq!(repeat.update(ms(399), right, none, right), None);
    assert_eq!(repeat.update(ms(1), right, none, right), Some(Right));
    assert_eq!(repeat.update(ms(119), right, none, right), None);
    assert_eq!(repeat.update(ms(1), right, none, right), Some(Right));
    assert_eq!(repeat.update(ms(2_000), right, none, right), Some(Right));
    assert_eq!(repeat.update(ms(0), right, none, right), None);
    assert_eq!(repeat.update(ms(120), none, none, none), None);
    let prev = moves(&[Prev]);
    assert_eq!(repeat.update(ms(0), prev, prev, prev), Some(Prev));
    assert_eq!(repeat.update(ms(400), prev, none, prev), Some(Prev));
}

#[test]
fn digital_opposites_cancel_idle_repeats_and_same_frame_edges_follow_priority() {
    use NavMove::*;
    let mut repeat = DirectionRepeatState::default();
    let none = NavMoveSet::EMPTY;
    let opposites = moves(&[Down, Up]);
    let ms = Duration::from_millis;
    assert_eq!(repeat.update(ms(0), opposites, moves(&[Prev, Down, Up]), opposites), Some(Up));
    assert_eq!(repeat.update(ms(800), opposites, none, opposites), None);
    assert_eq!(repeat.update(ms(0), opposites, moves(&[Down]), opposites), Some(Down));
    let down = moves(&[Down]);
    assert_eq!(repeat.update(ms(0), down, none, down), None);
    assert_eq!(repeat.update(ms(399), down, none, down), None);
    assert_eq!(repeat.update(ms(1), down, none, down), Some(Down));
    assert_eq!(repeat.update(ms(0), none, moves(&[Next]), none), Some(Next));
    assert_eq!(repeat.update(ms(400), none, none, none), None);
}
