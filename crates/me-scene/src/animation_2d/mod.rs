//! Authored scene bindings, frozen assets and shared 2D animation playback.

mod assets;
mod binding;
pub mod blend_tree_evidence;
mod events;
mod pose;
mod property;
mod runtime;

pub use assets::*;
pub use binding::{AnimationDriver2D, AnimationPlayer2D, AnimationTarget2D, RuntimeAnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D};
pub use events::AnimationEventSummary2D;
pub(crate) use binding::valid_speed;
pub use pose::*;
pub use property::{AnimationChannel2D, AnimationValue2D};
pub use runtime::{AnimationFrame2D, AnimationPlugin2D, AnimationRuntime2D};

#[cfg(test)]
mod tests;
