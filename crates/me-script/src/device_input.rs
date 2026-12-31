//! Script input snapshots shared by the native and Web VMs.

use me_platform::{GamepadId, InputState, MouseButton};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GamepadVibration {
    pub id: GamepadId,
    pub low: f32,
    pub high: f32,
    pub duration_ms: u32,
}

impl GamepadVibration {
    pub(crate) fn from_values([id, low, high, duration]: [f64; 4]) -> Option<Self> {
        if !(0.0..=f64::from(u32::MAX)).contains(&id) || id.fract() != 0.0
            || !(0.0..=1.0).contains(&low) || !(0.0..=1.0).contains(&high)
            || !(0.0..=5000.0).contains(&duration) || duration.fract() != 0.0 { return None; }
        Some(Self { id: GamepadId(id as u32), low: low as f32, high: high as f32, duration_ms: duration as u32 })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptPointerInput {
    pub position: Option<[f32; 2]>,
    pub wheel: [f32; 2],
    pub delta: [f32; 2],
    pub buttons_down: Vec<MouseButton>,
    pub buttons_pressed: Vec<MouseButton>,
    pub buttons_released: Vec<MouseButton>,
}

impl ScriptPointerInput {
    pub fn from_state(state: &InputState, position: Option<[f32; 2]>, visible: impl Fn(MouseButton) -> bool) -> Self {
        let mut snapshot = Self { position, wheel: state.scroll_delta.to_array(), delta: state.cursor_delta.to_array(), ..Self::default() };
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward].into_iter().filter(|&button| visible(button)) {
            if state.is_mouse_down(button) { snapshot.buttons_down.push(button); }
            if state.is_mouse_just_pressed(button) { snapshot.buttons_pressed.push(button); }
            if state.is_mouse_just_released(button) { snapshot.buttons_released.push(button); }
        }
        snapshot
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptTouchInput {
    pub touches: Vec<ScriptTouch>,
    pub touch_events: Vec<ScriptTouch>,
    pub gestures: Vec<ScriptTouchGesture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptTouch {
    pub id: u64,
    pub position: [f32; 2],
    pub phase: ScriptTouchPhase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptTouchPhase { Down, Move, Up, Cancel }

impl ScriptTouchPhase {
    pub(crate) fn as_str(self) -> &'static str {
        match self { Self::Down => "down", Self::Move => "move", Self::Up => "up", Self::Cancel => "cancel" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptTouchGesture {
    Tap { id: u64, position: [f32; 2] },
    Swipe { id: u64, delta: [f32; 2] },
    Transform { ids: [u64; 2], center: [f32; 2], scale: f32, rotation: f32 },
}
