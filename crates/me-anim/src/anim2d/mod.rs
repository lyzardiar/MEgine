//! Shared 2D animation author data, pure sampling, and fixed-step clocks.

mod asset;
mod blend;
mod event_sweep;
mod events;
mod playback;
mod track;

pub use asset::{AnimationClip2D, ClipDiagnostic2D, ClipError2D, ClipRef, ControllerRef, SpriteFrameRef, WrapMode2D};
pub use blend::{AnimatorBlendFrame2D, BlendCurve2D, TransitionBlend2D, MAX_BLEND_DURATION_2D};
pub use event_sweep::{ClipEventCursor2D, ClipEventSweep2D, sweep_initial_head_2d, sweep_interval_2d};
pub use events::{AnimationEventMarker2D, AnimationEventParam2D, ClipEventDiagnostic2D, ClipEventError2D, MAX_CLIP_EVENTS_2D,
    MAX_EVENT_FUNCTION_BYTES, MAX_EVENT_STRING_BYTES, MAX_EVENTS_PER_STEP_PER_PLAYER, is_reserved_animation_event_function};
pub use playback::{AnimatorClock2D, AnimatorError2D, AnimatorFrame2D, AnimatorStepPolicy2D, ClipTiming2D, FixedClock2D};
pub use track::{BonePoseKey2D, Key2D, Track2D, TrackDiagnostic2D, TrackError2D, TrackKind2D, TrackProperty2D, TrackSample2D, TrackValue2D, shortest_angle_delta_deg};

#[cfg(all(test, feature = "ron-format"))]
mod event_tests;
#[cfg(all(test, feature = "ron-format"))]
mod tests;
#[cfg(all(test, feature = "ron-format"))]
mod blend_tests;
