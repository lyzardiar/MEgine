//! Shared 2D animation author data, pure sampling, and fixed-step clocks.

mod asset;
mod blend;
mod event_sweep;
mod events;
mod generic_property;
mod legacy;
mod playback;
mod track;
mod track_curves;

pub use asset::{AnimationClip2D, ClipDiagnostic2D, ClipError2D, ClipRef, ControllerRef, SpriteFrameRef, WrapMode2D};
pub use blend::{AnimatorBlendFrame2D, BlendCurve2D, TransitionBlend2D, MAX_BLEND_DURATION_2D};
pub use event_sweep::{ClipEventCursor2D, ClipEventSweep2D, sweep_initial_head_2d, sweep_interval_2d};
pub use events::{AnimationEventMarker2D, AnimationEventParam2D, ClipEventDiagnostic2D, ClipEventError2D, MAX_CLIP_EVENTS_2D,
    MAX_EVENT_FUNCTION_BYTES, MAX_EVENT_STRING_BYTES, MAX_EVENTS_PER_STEP_PER_PLAYER, is_reserved_animation_event_function};
pub use generic_property::{GenericDomain, GenericProperty, GenericValueKind};
pub use playback::{AnimatorClock2D, AnimatorError2D, AnimatorFrame2D, AnimatorStepPolicy2D, ClipTiming2D, FixedClock2D};
pub use track::{BonePoseKey2D, Key2D, Track2D, TrackDiagnostic2D, TrackError2D, TrackKind2D, TrackProperty2D, TrackSample2D, TrackValue2D, shortest_angle_delta_deg};
pub use track_curves::{KeyCurve2D, KeyCurveEntry2D, MAX_CURVE_AXES_2D, axis_count as track_axis_count, supports_key_curves, supports_tangent_axis};

#[cfg(all(test, feature = "ron-format"))]
mod curves_generic_tests;
#[cfg(all(test, feature = "ron-format"))]
mod event_tests;
#[cfg(all(test, feature = "ron-format"))]
mod tests;
#[cfg(all(test, feature = "ron-format"))]
mod blend_tests;
