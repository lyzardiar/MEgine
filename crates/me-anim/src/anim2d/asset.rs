//! Author data and validation for v1 `*.anim2d.ron` clips.

use super::events::{AnimationEventMarker2D, ClipEventDiagnostic2D, canonicalize_events, sanitize_events, validate_events};
use super::track::{TrackDiagnostic2D, Track2D, TrackSample2D};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct ClipRef {
    pub guid: AssetGuid,
    #[serde(default)]
    pub path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct ControllerRef {
    pub guid: AssetGuid,
    #[serde(default)]
    pub path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SpriteFrameRef {
    pub sprite_guid: AssetGuid,
    #[serde(default)]
    pub sprite_path: String,
    #[serde(default)]
    pub sprite_slice_id: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum WrapMode2D {
    #[default]
    Once,
    Loop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationClip2D {
    pub version: u32,
    pub name: String,
    pub ticks_per_second: u32,
    pub duration_ticks: u32,
    pub wrap_mode: WrapMode2D,
    pub tracks: Vec<Track2D>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<AnimationEventMarker2D>,
}

impl Default for AnimationClip2D {
    fn default() -> Self {
        Self {
            version: 1,
            name: "Animation 2D".into(),
            ticks_per_second: 60,
            duration_ticks: 60,
            wrap_mode: WrapMode2D::Once,
            tracks: Vec::new(),
            events: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClipDiagnostic2D {
    Track(TrackDiagnostic2D),
    Event(ClipEventDiagnostic2D),
}

impl fmt::Display for ClipDiagnostic2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Track(diagnostic) => diagnostic.fmt(f),
            Self::Event(diagnostic) => diagnostic.fmt(f),
        }
    }
}

#[derive(Debug)]
pub enum ClipError2D {
    Decode(ron::error::SpannedError),
    Encode(ron::Error),
    UnsupportedVersion(u32),
    InvalidTickRate(u32),
    InvalidDuration(u32),
    InvalidTrack(TrackDiagnostic2D),
    InvalidEvent(ClipEventDiagnostic2D),
}

impl fmt::Display for ClipError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(err) => write!(f, "invalid 2D clip RON: {err}"),
            Self::Encode(err) => write!(f, "could not encode 2D clip: {err}"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported 2D clip version {version}"),
            Self::InvalidTickRate(rate) => write!(f, "2D clip tick rate {rate} is outside 1..=240"),
            Self::InvalidDuration(ticks) => write!(f, "2D clip duration {ticks} is outside 1 tick to 1 hour"),
            Self::InvalidTrack(diagnostic) => diagnostic.fmt(f),
            Self::InvalidEvent(diagnostic) => diagnostic.fmt(f),
        }
    }
}

impl std::error::Error for ClipError2D {}

impl AnimationClip2D {
    /// Decode author data, preserving valid tracks and the first 1024 valid events.
    pub fn from_ron(source: &str) -> Result<(Self, Vec<ClipDiagnostic2D>), ClipError2D> {
        let mut clip: Self = ron::from_str(source).map_err(ClipError2D::Decode)?;
        clip.validate_header()?;

        let mut seen = HashSet::new();
        let mut diagnostics = Vec::new();
        let mut track_index = 0;
        clip.tracks.retain(|track| {
            let diagnostic = track.diagnostic(track_index, clip.duration_ticks, &mut seen);
            track_index += 1;
            if let Some(diagnostic) = diagnostic {
                diagnostics.push(ClipDiagnostic2D::Track(diagnostic));
                return false;
            }
            true
        });
        diagnostics.extend(sanitize_events(&mut clip.events, clip.duration_ticks).into_iter().map(ClipDiagnostic2D::Event));
        Ok((clip, diagnostics))
    }

    /// Author saves are strict. The caller can publish the resulting text atomically.
    pub fn to_ron(&self) -> Result<String, ClipError2D> {
        self.validate()?;
        let mut normalized;
        let clip = if self.events.is_empty() { self } else {
            normalized = self.clone();
            canonicalize_events(&mut normalized.events);
            &normalized
        };
        ron::ser::to_string_pretty(clip, ron::ser::PrettyConfig::default()).map_err(ClipError2D::Encode)
    }

    pub fn validate(&self) -> Result<(), ClipError2D> {
        self.validate_header()?;
        let mut seen = HashSet::new();
        for (index, track) in self.tracks.iter().enumerate() {
            if let Some(diagnostic) = track.diagnostic(index, self.duration_ticks, &mut seen) {
                return Err(ClipError2D::InvalidTrack(diagnostic));
            }
        }
        validate_events(&self.events, self.duration_ticks).map_err(ClipError2D::InvalidEvent)
    }

    fn validate_header(&self) -> Result<(), ClipError2D> {
        if self.version != 1 {
            return Err(ClipError2D::UnsupportedVersion(self.version));
        }
        if !(1..=240).contains(&self.ticks_per_second) {
            return Err(ClipError2D::InvalidTickRate(self.ticks_per_second));
        }
        if !(1..=self.ticks_per_second * 3600).contains(&self.duration_ticks) {
            return Err(ClipError2D::InvalidDuration(self.duration_ticks));
        }
        Ok(())
    }

    /// Sample a position on the ruler, including the terminal tick of a looping clip.
    pub fn sample_at_tick(&self, tick: f64) -> impl Iterator<Item = TrackSample2D> + '_ {
        let tick = tick.clamp(0.0, f64::from(self.duration_ticks));
        self.tracks.iter().filter_map(move |track| track.sample_at_tick(tick))
    }

    /// Visit even future frame keys for asset preflight.
    pub fn sprite_frames(&self) -> impl Iterator<Item = &SpriteFrameRef> {
        self.tracks.iter().flat_map(|track| track.kind.sprite_frames())
    }
}
