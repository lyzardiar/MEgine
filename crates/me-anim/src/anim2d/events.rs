//! Typed v1 clip markers, strict author validation, and tolerant decode diagnostics.

pub use me_base::is_reserved_animation_event_function;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt};

pub const MAX_CLIP_EVENTS_2D: usize = 1024;
pub const MAX_EVENT_FUNCTION_BYTES: usize = 64;
pub const MAX_EVENT_STRING_BYTES: usize = 256;
pub const MAX_EVENTS_PER_STEP_PER_PLAYER: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum AnimationEventParam2D {
    #[default]
    None,
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimationEventMarker2D {
    pub tick: u32,
    #[serde(default)]
    pub slot: u32,
    pub function: String,
    #[serde(default)]
    pub param: AnimationEventParam2D,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ClipEventError2D {
    TickOutOfBounds,
    EmptyFunction,
    FunctionTooLong,
    InvalidFunctionIdentifier,
    ReservedFunction,
    NonFiniteFloat,
    StringParamTooLong,
    TooManyEvents { limit: usize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClipEventDiagnostic2D {
    pub slot: u32,
    pub tick: u32,
    pub function_preview_64b: String,
    pub reason: ClipEventError2D,
    pub skipped_count: usize,
}

impl fmt::Display for ClipEventDiagnostic2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let ClipEventError2D::TooManyEvents { limit } = self.reason {
            return write!(f, "2D clip exceeds the {limit} event limit ({} excess)", self.skipped_count);
        }
        write!(f, "2D clip event slot {} tick {} function {:?}: {:?} ({} entries)",
            self.slot, self.tick, self.function_preview_64b, self.reason, self.skipped_count)
    }
}

impl ClipEventDiagnostic2D {
    fn overflow(skipped_count: usize) -> Self {
        Self { slot: 0, tick: 0, function_preview_64b: String::new(),
            reason: ClipEventError2D::TooManyEvents { limit: MAX_CLIP_EVENTS_2D }, skipped_count }
    }
}

impl AnimationEventMarker2D {
    pub fn validate(&self, duration_ticks: u32) -> Result<(), ClipEventError2D> {
        use ClipEventError2D::*;
        if self.tick > duration_ticks { return Err(TickOutOfBounds); }
        if self.function.is_empty() { return Err(EmptyFunction); }
        if self.function.len() > MAX_EVENT_FUNCTION_BYTES { return Err(FunctionTooLong); }
        let (first, rest) = self.function.as_bytes().split_first().expect("validated nonempty function");
        let start = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$');
        if !start(*first) || !rest.iter().all(|&byte| start(byte) || byte.is_ascii_digit()) { return Err(InvalidFunctionIdentifier); }
        if is_reserved_animation_event_function(&self.function) { return Err(ReservedFunction); }
        match &self.param {
            AnimationEventParam2D::Float(value) if !value.is_finite() => Err(NonFiniteFloat),
            AnimationEventParam2D::String(value) if value.len() > MAX_EVENT_STRING_BYTES => Err(StringParamTooLong),
            _ => Ok(()),
        }
    }

    fn function_preview(&self) -> &str {
        &self.function[..self.function.floor_char_boundary(MAX_EVENT_FUNCTION_BYTES)]
    }

    fn diagnostic(&self, reason: ClipEventError2D, skipped_count: usize) -> ClipEventDiagnostic2D {
        ClipEventDiagnostic2D {
            slot: self.slot, tick: self.tick, function_preview_64b: self.function_preview().into(), reason, skipped_count,
        }
    }
}

pub(super) fn validate_events(events: &[AnimationEventMarker2D], duration_ticks: u32) -> Result<(), ClipEventDiagnostic2D> {
    if events.len() > MAX_CLIP_EVENTS_2D { return Err(ClipEventDiagnostic2D::overflow(events.len() - MAX_CLIP_EVENTS_2D)); }
    for event in events {
        event.validate(duration_ticks).map_err(|reason| event.diagnostic(reason, 1))?;
    }
    Ok(())
}

pub(super) fn canonicalize_events(events: &mut [AnimationEventMarker2D]) {
    for event in events.iter_mut() {
        if let AnimationEventParam2D::Float(value) = &mut event.param && *value == 0.0 { *value = 0.0; }
    }
    events.sort_by_key(|event| event.tick);
}

pub(super) fn sanitize_events(events: &mut Vec<AnimationEventMarker2D>, duration_ticks: u32) -> Vec<ClipEventDiagnostic2D> {
    let mut diagnostics = Vec::new();
    let mut positions = HashMap::new();
    let (mut kept, mut overflow) = (0, 0);
    events.retain(|event| {
        if let Err(reason) = event.validate(duration_ticks) {
            let key = (event.slot, event.tick, event.function_preview().to_owned(), reason);
            let index = *positions.entry(key).or_insert(diagnostics.len());
            if index == diagnostics.len() { diagnostics.push(event.diagnostic(reason, 0)); }
            diagnostics[index].skipped_count += 1;
            false
        } else if kept == MAX_CLIP_EVENTS_2D {
            overflow += 1;
            false
        } else {
            kept += 1;
            true
        }
    });
    if overflow != 0 { diagnostics.push(ClipEventDiagnostic2D::overflow(overflow)); }
    canonicalize_events(events);
    diagnostics
}
