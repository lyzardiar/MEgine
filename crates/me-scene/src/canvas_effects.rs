//! Authored hard-edge effects for a Canvas Image or Text.

use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Copy, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiShadow {
    pub enabled: bool,
    pub color: [f32; 4],
    /// Canvas logical units, positive X right and positive Y down.
    pub offset: [f32; 2],
    #[serde(default, skip_serializing_if = "is_zero_softness")]
    pub softness: f32,
}

fn is_zero_softness(value: &f32) -> bool { *value == 0.0 }

impl Default for UiShadow {
    fn default() -> Self { Self { enabled: true, color: [0.0, 0.0, 0.0, 0.5], offset: [2.0, 2.0], softness: 0.0 } }
}

impl UiShadow {
    pub fn is_valid(self) -> bool { valid_color(self.color) && valid_offset(self.offset) && valid_softness(self.softness) }

    pub fn normalized(self) -> Self {
        if !self.is_valid() { return self; }
        Self { color: self.color.map(positive_zero), offset: self.offset.map(positive_zero), softness: positive_zero(self.softness), ..self }
    }

    pub(crate) fn bits(self) -> (bool, [u32; 4], [u32; 2], u32) {
        (self.enabled, self.color.map(f32::to_bits), self.offset.map(f32::to_bits), self.softness.to_bits())
    }
}

impl PartialEq for UiShadow {
    fn eq(&self, other: &Self) -> bool { self.bits() == other.bits() }
}

#[derive(Component, Clone, Copy, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiOutline {
    pub enabled: bool,
    pub color: [f32; 4],
    /// Square dilation radius in Canvas logical units.
    pub width: f32,
}

impl Default for UiOutline {
    fn default() -> Self { Self { enabled: true, color: [0.0, 0.0, 0.0, 1.0], width: 1.0 } }
}

impl UiOutline {
    pub fn is_valid(self) -> bool { valid_color(self.color) && valid_width(self.width) }

    pub fn normalized(self) -> Self {
        if !self.is_valid() { return self; }
        Self { color: self.color.map(positive_zero), width: positive_zero(self.width), ..self }
    }

    pub(crate) fn bits(self) -> (bool, [u32; 4], u32) { (self.enabled, self.color.map(f32::to_bits), self.width.to_bits()) }
}

impl PartialEq for UiOutline {
    fn eq(&self, other: &Self) -> bool { self.bits() == other.bits() }
}

pub(crate) fn valid_color(color: [f32; 4]) -> bool { color.into_iter().all(|value| (0.0..=1.0).contains(&value)) }
pub(crate) fn valid_offset(offset: [f32; 2]) -> bool { offset.into_iter().all(|value| (-32.0..=32.0).contains(&value)) }
pub(crate) fn valid_width(width: f32) -> bool { (0.0..=16.0).contains(&width) }
pub(crate) fn valid_softness(softness: f32) -> bool { (0.0..=16.0).contains(&softness) }
pub(crate) fn positive_zero(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }
