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

/// The shared runtime state of an interactable Canvas control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectableVisualState {
    #[default]
    Normal,
    Hovered,
    Focused,
    Pressed,
    Disabled,
}

impl SelectableVisualState {
    /// Combine pointer or submit press, navigation focus, and hover in priority order.
    pub fn resolve(interactable: bool, pressed: bool, focused: bool, hovered: bool) -> Self {
        match (interactable, pressed, focused, hovered) {
            (false, _, _, _) => Self::Disabled,
            (true, true, _, _) => Self::Pressed,
            (true, false, true, _) => Self::Focused,
            (true, false, false, true) => Self::Hovered,
            _ => Self::Normal,
        }
    }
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

    pub fn selectable_state(&self, id: T, interactable: bool, focused: bool, submit_pressed: bool) -> SelectableVisualState {
        let hovered = self.hit == Some(id);
        let pointer_pressed = self.left_down && hovered && self.press == Some(id);
        SelectableVisualState::resolve(interactable, pointer_pressed || submit_pressed, focused, hovered)
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectable_binding_prioritizes_disabled_press_focus_and_hover() {
        use SelectableVisualState::*;
        let mut pointer = ButtonPointer::default();
        pointer.update(Some(1), PointerAction::Move);
        assert_eq!(pointer.selectable_state(1, true, false, false), Hovered);
        assert_eq!(pointer.selectable_state(2, true, false, false), Normal);
        assert_eq!(pointer.selectable_state(2, true, true, false), Focused);
        assert_eq!(pointer.selectable_state(1, true, true, false), Focused);
        pointer.update(Some(1), PointerAction::Press(MouseButton::Left));
        assert_eq!(pointer.selectable_state(1, true, true, false), Pressed);
        assert_eq!(pointer.selectable_state(1, false, true, true), Disabled);
        pointer.update(Some(2), PointerAction::Move);
        assert_eq!(pointer.selectable_state(1, true, true, false), Focused);
        assert_eq!(pointer.selectable_state(2, true, false, false), Hovered);
        assert_eq!(pointer.selectable_state(1, true, true, true), Pressed);
    }
}
