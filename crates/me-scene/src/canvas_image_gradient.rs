//! Author values shared by the Canvas Image renderer and Inspector.
use crate::canvas_effects::{positive_zero, valid_color};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const UI_IMAGE_LINEAR_GRADIENT_KEY: &str = "ui_image.linear_gradient";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum UiImageGradientDirection {
    #[default]
    Horizontal,
    Vertical,
    /// An unrecognized archived direction disables gradient evaluation.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct UiImageLinearGradient {
    pub direction: UiImageGradientDirection,
    pub reverse: bool,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
}

impl UiImageLinearGradient {
    pub const DEFAULT: Self = Self { direction: UiImageGradientDirection::Horizontal, reverse: false, start_color: [1.0; 4], end_color: [0.0, 0.0, 0.0, 1.0] };

    pub fn is_valid(self) -> bool {
        self.direction != UiImageGradientDirection::Unknown && valid_color(self.start_color) && valid_color(self.end_color)
    }

    /// Normalize a proposed edit while leaving historical values intact on load.
    pub fn normalized_for_authoring(self) -> Option<Self> {
        self.is_valid().then(|| Self { start_color: self.start_color.map(positive_zero), end_color: self.end_color.map(positive_zero), ..self })
    }
}

impl Default for UiImageLinearGradient {
    fn default() -> Self { Self::DEFAULT }
}

impl PartialEq for UiImageLinearGradient {
    fn eq(&self, other: &Self) -> bool {
        self.direction == other.direction && self.reverse == other.reverse
            && self.start_color.iter().chain(&self.end_color).zip(other.start_color.iter().chain(&other.end_color))
                .all(|(left, right)| left == right || left.to_bits() == right.to_bits())
    }
}
