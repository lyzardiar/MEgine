//! Per-world color encoding and missing-frame overrides for transient 2D poses.

use crate::sprite_assets::SpriteReference;
use me_ecs::{Entity, Resource};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum QuadChannel2D {
    Sprite,
    Image,
    Text,
}

#[derive(Default, Resource)]
pub struct QuadVisualOverrides2D {
    linear_rgb: HashSet<(Entity, QuadChannel2D)>,
    missing_frames: HashMap<(Entity, QuadChannel2D), SpriteReference>,
}

impl QuadVisualOverrides2D {
    pub fn mark_linear_rgb(&mut self, entity: Entity, channel: QuadChannel2D) {
        self.linear_rgb.insert((entity, channel));
    }

    pub fn mark_missing_frame(&mut self, entity: Entity, channel: QuadChannel2D, reference: SpriteReference) {
        self.missing_frames.entry((entity, channel)).or_insert(reference);
    }

    pub fn missing_frame(&self, entity: Entity, channel: QuadChannel2D) -> Option<&SpriteReference> {
        self.missing_frames.get(&(entity, channel))
    }

    pub fn is_empty(&self) -> bool { self.linear_rgb.is_empty() && self.missing_frames.is_empty() }

    /// Quad materials accept sRGB tint. Encode only the transient linear channels.
    pub fn tint(&self, entity: Entity, channel: QuadChannel2D, mut color: [f32; 4]) -> [f32; 4] {
        if self.linear_rgb.contains(&(entity, channel)) {
            for value in &mut color[..3] {
                *value = if *value <= 0.0031308 { *value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
            }
        }
        color
    }
}
