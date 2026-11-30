//! Pointer capture for Canvas controls.

use me_platform::MouseButton;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerAction {
    Move,
    Press(MouseButton),
    Release(MouseButton),
    Cancel,
}

impl PointerAction {
    pub fn cancels_capture(self) -> bool {
        !matches!(self, Self::Move | Self::Press(MouseButton::Left) | Self::Release(MouseButton::Left))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    Hovered,
    Pressed,
    Disabled,
}

pub struct ButtonPointer<T> {
    hit: Option<T>,
    press: Option<T>,
    left_down: bool,
}

impl<T> Default for ButtonPointer<T> {
    fn default() -> Self {
        Self { hit: None, press: None, left_down: false }
    }
}

impl<T: Copy + Eq> ButtonPointer<T> {
    /// Supply the enabled button reached by hit testing, or None for empty/blocked space.
    pub fn update(&mut self, target: Option<T>, action: PointerAction) -> Option<T> {
        self.hit = target;
        match action {
            PointerAction::Move => None,
            PointerAction::Press(MouseButton::Left) => {
                if !self.left_down {
                    self.press = target;
                    self.left_down = true;
                }
                None
            }
            PointerAction::Release(MouseButton::Left) => {
                self.left_down = false;
                self.press.take().filter(|pressed| Some(*pressed) == target)
            }
            _ => {
                *self = Self::default();
                None
            }
        }
    }

    pub fn retain_capture(&mut self, is_enabled: impl FnOnce(T) -> bool) {
        self.press = self.press.filter(|target| is_enabled(*target));
    }

    pub fn captured(&self) -> Option<T> { self.press }

    pub fn capture(&mut self, target: T) {
        self.press = Some(target);
        self.left_down = true;
    }

    pub fn release_capture(&mut self) -> Option<T> { self.press.take() }

    pub fn state(&self, id: T, interactable: bool) -> ButtonState {
        if !interactable {
            ButtonState::Disabled
        } else if self.hit != Some(id) {
            ButtonState::Normal
        } else if !self.left_down {
            ButtonState::Hovered
        } else if self.press == Some(id) {
            ButtonState::Pressed
        } else {
            ButtonState::Normal
        }
    }
}
