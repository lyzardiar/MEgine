//! Shared physical gamepad snapshots and Canvas direction timing.

use me_base::Vec2;
use std::time::Duration;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::NativeGamepads;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::NativeGamepads;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::NativeGamepads;

/// Hosts on other platforms can still supply synthetic snapshots.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[derive(Default)]
pub struct NativeGamepads;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
impl NativeGamepads {
    pub fn new() -> Self { Self }
    pub fn poll(&mut self) -> &[(GamepadId, GamepadState)] { &[] }
}

#[cfg(not(windows))]
impl NativeGamepads {
    pub fn vibrate(&mut self, _id: GamepadId, _low: f32, _high: f32, _duration: Duration) -> bool { false }

    pub fn stop_vibration(&mut self) {}
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct GamepadId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[repr(u8)]
pub enum GamepadButton {
    South, East, West, North,
    DPadUp, DPadDown, DPadLeft, DPadRight,
    LeftShoulder, RightShoulder, Start, Select,
}

impl GamepadButton {
    pub const ALL: [Self; 12] = {
        use GamepadButton::*;
        [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
    };
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GamepadAxis { LeftX, LeftY, RightX, RightY, LeftTrigger, RightTrigger }

impl GamepadAxis {
    pub const ALL: [Self; 6] = {
        use GamepadAxis::*;
        [LeftX, LeftY, RightX, RightY, LeftTrigger, RightTrigger]
    };

    pub fn value(self, state: &GamepadState) -> f32 {
        match self {
            Self::LeftX => state.left_stick.x,
            Self::LeftY => state.left_stick.y,
            Self::RightX => state.right_stick.x,
            Self::RightY => state.right_stick.y,
            Self::LeftTrigger => state.left_trigger,
            Self::RightTrigger => state.right_trigger,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum AxisDirection { Negative, Positive }

impl AxisDirection {
    pub fn directed(self, value: f32) -> f32 {
        match self { Self::Negative => -value, Self::Positive => value }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GamepadButtonSet(u16);

impl GamepadButtonSet {
    pub const EMPTY: Self = Self(0);
    pub fn contains(self, button: GamepadButton) -> bool { self.0 & (1 << button as u8) != 0 }
    pub fn insert(&mut self, button: GamepadButton) { self.0 |= 1 << button as u8; }
    pub fn remove(&mut self, button: GamepadButton) { self.0 &= !(1 << button as u8); }
}

impl FromIterator<GamepadButton> for GamepadButtonSet {
    fn from_iter<T: IntoIterator<Item = GamepadButton>>(buttons: T) -> Self {
        let mut set = Self::EMPTY;
        for button in buttons { set.insert(button); }
        set
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadState {
    pub connected: bool,
    pub pressed: GamepadButtonSet,
    pub just_pressed: GamepadButtonSet,
    pub just_released: GamepadButtonSet,
    /// +X points right and +Y points up on both sticks.
    pub left_stick: Vec2,
    pub right_stick: Vec2,
    /// Analog trigger values in the inclusive range 0–1.
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub can_vibrate: bool,
}

impl GamepadState {
    pub fn is_neutral(&self) -> bool {
        self.pressed == GamepadButtonSet::EMPTY && self.left_stick.length() < STICK_EXIT_THRESHOLD && self.right_stick.length() < STICK_EXIT_THRESHOLD
            && self.left_trigger < STICK_EXIT_THRESHOLD && self.right_trigger < STICK_EXIT_THRESHOLD
    }

    pub fn begin_frame(&mut self) {
        self.just_pressed = GamepadButtonSet::EMPTY;
        self.just_released = GamepadButtonSet::EMPTY;
    }

    /// Apply a native or synthetic sample. Multiple samples preserve both edges of a tap.
    pub fn update(&mut self, pressed: GamepadButtonSet, left_stick: Vec2) {
        self.connected = true;
        self.just_pressed.0 |= pressed.0 & !self.pressed.0;
        self.just_released.0 |= self.pressed.0 & !pressed.0;
        self.pressed = pressed;
        self.left_stick = normalize_stick(left_stick);
    }

    pub fn update_with_axes(&mut self, pressed: GamepadButtonSet, left_stick: Vec2, right_stick: Vec2, triggers: [f32; 2]) {
        self.update(pressed, left_stick);
        self.right_stick = normalize_stick(right_stick);
        let [left, right] = triggers.map(|value| if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 });
        self.left_trigger = left;
        self.right_trigger = right;
    }

    /// A disconnected snapshot cancels pending actions. Its release edges are cleanup signals.
    pub fn disconnect(&mut self) {
        self.connected = false;
        self.can_vibrate = false;
        self.just_pressed = GamepadButtonSet::EMPTY;
        self.just_released.0 |= self.pressed.0;
        self.pressed = GamepadButtonSet::EMPTY;
        self.left_stick = Vec2::ZERO;
        self.right_stick = Vec2::ZERO;
        self.left_trigger = 0.0;
        self.right_trigger = 0.0;
    }
}

fn normalize_stick(stick: Vec2) -> Vec2 {
    let x = if stick.x.is_finite() { f64::from(stick.x) } else { 0.0 };
    let y = if stick.y.is_finite() { f64::from(stick.y) } else { 0.0 };
    let scale = x.hypot(y).max(1.0);
    Vec2::new((x / scale) as f32, (y / scale) as f32)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum NavDirection { Up, Down, Left, Right }

pub const STICK_ENTER_THRESHOLD: f32 = 0.50;
pub const STICK_EXIT_THRESHOLD: f32 = 0.35;
pub const STICK_AXIS_DOMINANCE_RATIO: f32 = 1.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StickCardinalState {
    current: Option<NavDirection>,
}

impl StickCardinalState {
    pub fn current(&self) -> Option<NavDirection> { self.current }
    pub fn reset(&mut self) { self.current = None; }

    /// Returns the rising edge, including a switch directly to a different axis.
    pub fn update(&mut self, stick: Vec2) -> Option<NavDirection> {
        use NavDirection::*;
        let Vec2 { x, y } = normalize_stick(stick);
        let (ax, ay) = (x.abs(), y.abs());
        let (major, minor, candidate) = if ax >= ay {
            (ax, ay, if x >= 0.0 { Right } else { Left })
        } else {
            (ay, ax, if y >= 0.0 { Up } else { Down })
        };
        if self.current != Some(candidate) && major >= STICK_ENTER_THRESHOLD && major >= STICK_AXIS_DOMINANCE_RATIO * minor {
            self.current = Some(candidate);
            return self.current;
        }
        let projection = match self.current {
            Some(Up) => y,
            Some(Down) => -y,
            Some(Left) => -x,
            Some(Right) => x,
            None => 0.0,
        };
        if projection < STICK_EXIT_THRESHOLD { self.reset(); }
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum NavMove { Up, Down, Left, Right, Next, Prev }

impl From<NavDirection> for NavMove {
    fn from(direction: NavDirection) -> Self {
        match direction {
            NavDirection::Up => Self::Up,
            NavDirection::Down => Self::Down,
            NavDirection::Left => Self::Left,
            NavDirection::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NavMoveSet(u8);

impl NavMoveSet {
    pub const EMPTY: Self = Self(0);
    pub fn contains(self, movement: NavMove) -> bool { self.0 & (1 << movement as u8) != 0 }
    pub fn insert(&mut self, movement: NavMove) { self.0 |= 1 << movement as u8; }
    pub fn remove(&mut self, movement: NavMove) { self.0 &= !(1 << movement as u8); }
    fn first(self) -> Option<NavMove> {
        use NavMove::*;
        [Up, Down, Left, Right, Next, Prev].into_iter().find(|&movement| self.contains(movement))
    }
}

impl FromIterator<NavMove> for NavMoveSet {
    fn from_iter<T: IntoIterator<Item = NavMove>>(movements: T) -> Self {
        let mut set = Self::EMPTY;
        for movement in movements { set.insert(movement); }
        set
    }
}

const INITIAL_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(120);
pub const NAV_REPEAT_INITIAL_DELAY_SEC: f64 = INITIAL_DELAY.as_secs_f64();
pub const NAV_REPEAT_INTERVAL_SEC: f64 = REPEAT_INTERVAL.as_secs_f64();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectionRepeatState {
    current: Option<NavMove>,
    remaining: Duration,
}

impl DirectionRepeatState {
    pub fn reset(&mut self) { *self = Self::default(); }

    /// Held includes all sources; digital_held includes only digital directions.
    /// New edges win over held input. Excess time is discarded after a repeat.
    pub fn update(&mut self, elapsed: Duration, mut held: NavMoveSet, just_pressed: NavMoveSet, digital_held: NavMoveSet) -> Option<NavMove> {
        use NavMove::*;
        for (first, opposite) in [(Up, Down), (Left, Right)] {
            if digital_held.contains(first) && digital_held.contains(opposite) {
                held.remove(first);
                held.remove(opposite);
            }
        }
        if let Some(movement) = just_pressed.first() {
            self.current = held.contains(movement).then_some(movement);
            self.remaining = INITIAL_DELAY;
            return Some(movement);
        }
        let Some(movement) = self.current.filter(|&movement| held.contains(movement)).or_else(|| held.first()) else {
            self.reset();
            return None;
        };
        if self.current != Some(movement) {
            self.current = Some(movement);
            self.remaining = INITIAL_DELAY;
            return None;
        }
        self.remaining = self.remaining.saturating_sub(elapsed);
        if !self.remaining.is_zero() { return None; }
        self.remaining = REPEAT_INTERVAL;
        Some(movement)
    }
}

#[cfg(test)]
mod tests;
