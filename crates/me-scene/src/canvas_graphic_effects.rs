//! Author component contracts consumed by shared Canvas extraction.

use bevy_ecs::prelude::*;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiShadow {
    pub enabled: bool,
    pub color: [f32; 4],
    pub offset: [f32; 2],
}

impl Default for UiShadow {
    fn default() -> Self { Self { enabled: true, color: [0.0, 0.0, 0.0, 0.5], offset: [2.0, 2.0] } }
}

impl UiShadow {
    pub fn is_valid(&self) -> bool {
        self.color.iter().all(|value| (0.0..=1.0).contains(value)) && self.offset.iter().all(|value| (-32.0..=32.0).contains(value))
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiOutline {
    pub enabled: bool,
    pub color: [f32; 4],
    pub width: f32,
}

impl Default for UiOutline {
    fn default() -> Self { Self { enabled: true, color: [0.0, 0.0, 0.0, 1.0], width: 1.0 } }
}

impl UiOutline {
    pub fn is_valid(&self) -> bool {
        self.color.iter().all(|value| (0.0..=1.0).contains(value)) && (0.0..=16.0).contains(&self.width)
    }
}
