//! Authored scene bindings, frozen assets and shared 2D animation playback.

mod assets;
mod binding;
#[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
pub mod blend_tree_evidence;
mod events;
mod pose;
mod property;
pub(crate) mod property_generic;
mod runtime;

pub use assets::*;
pub use binding::{AnimationDriver2D, AnimationPlayer2D, AnimationTarget2D, RuntimeAnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D};
pub use events::{AnimationEventDelivery2D, AnimationEventLayer2D, AnimationEventSummary2D};
pub(crate) use binding::valid_speed;
pub use pose::*;
pub use property::{AnimationChannel2D, AnimationValue2D};
pub use runtime::*;

#[cfg(test)]
mod generic_curves_tests;
#[cfg(test)]
mod tests;
