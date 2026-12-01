//! Shared 2D animation author data, pure sampling, and fixed-step clocks.

mod asset;
mod blend;
mod playback;
mod track;

pub use asset::{AnimationClip2D, ClipError2D, ClipRef, ControllerRef, SpriteFrameRef, WrapMode2D};
pub use blend::{AnimatorBlendFrame2D, BlendCurve2D, TransitionBlend2D, MAX_BLEND_DURATION_2D};
pub use playback::{AnimatorClock2D, AnimatorError2D, AnimatorFrame2D, AnimatorStepPolicy2D, ClipTiming2D, FixedClock2D};
pub use track::{BonePoseKey2D, Key2D, Track2D, TrackDiagnostic2D, TrackError2D, TrackKind2D, TrackProperty2D, TrackSample2D, TrackValue2D, shortest_angle_delta_deg};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod blend_tests;
