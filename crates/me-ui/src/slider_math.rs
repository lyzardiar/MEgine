//! Shared Slider value normalization for authoring, serialization and input.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SliderDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderValues {
    pub effective_min: f32,
    pub effective_max: f32,
    pub effective_value: f32,
    pub normalized: f32,
    pub effective_step: f32,
}

fn canon_zero(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }

pub fn normalize_slider(min_value: f32, max_value: f32, whole_numbers: bool, value: f32, step_size: f32) -> SliderValues {
    let bound = |value: f32, fallback| {
        let value = if value.is_finite() { value } else { fallback };
        canon_zero(if whole_numbers { value.round() } else { value })
    };
    let effective_min = bound(min_value, 0.0);
    let effective_max = bound(max_value, 1.0).max(effective_min);
    if effective_max == effective_min {
        return SliderValues { effective_min, effective_max, effective_value: effective_min, normalized: 0.0, effective_step: 0.0 };
    }
    let value = if value.is_nan() { effective_min } else { value }.clamp(effective_min, effective_max);
    let effective_value = canon_zero(if whole_numbers { value.round().clamp(effective_min, effective_max) } else { value });
    let span = f64::from(effective_max) - f64::from(effective_min);
    let normalized = ((f64::from(effective_value) - f64::from(effective_min)) / span).clamp(0.0, 1.0) as f32;
    let effective_step = if step_size.is_finite() && step_size > 0.0 {
        if whole_numbers { step_size.round().max(1.0) } else { step_size }
    } else if whole_numbers {
        1.0
    } else {
        (span * 0.1) as f32
    };
    SliderValues { effective_min, effective_max, effective_value, normalized, effective_step }
}
