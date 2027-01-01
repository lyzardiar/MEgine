//! Author data and validation for v1 `*.anim2d.ron` clips.

#[cfg(feature = "ron-format")]
use super::events::canonicalize_events;
use super::events::{AnimationEventMarker2D, ClipEventDiagnostic2D, sanitize_events, validate_events};
use super::track::{TrackDiagnostic2D, Track2D, TrackSample2D};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize, rancor::Error};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

const MEBIN02_MAGIC: &[u8; 8] = b"MEBIN02\0";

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

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct SpriteFrameRef {
    pub sprite_guid: AssetGuid,
    #[serde(default)]
    pub sprite_path: String,
    #[serde(default)]
    pub sprite_slice_id: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub enum WrapMode2D {
    #[default]
    Once,
    Loop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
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
    #[cfg(feature = "ron-format")]
    Decode(ron::error::SpannedError),
    #[cfg(feature = "ron-format")]
    Encode(ron::Error),
    Binary(String),
    UnsupportedVersion(u32),
    InvalidTickRate(u32),
    InvalidDuration(u32),
    InvalidTrack(TrackDiagnostic2D),
    InvalidEvent(ClipEventDiagnostic2D),
}

impl fmt::Display for ClipError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "ron-format")]
            Self::Decode(err) => write!(f, "invalid 2D clip RON: {err}"),
            #[cfg(feature = "ron-format")]
            Self::Encode(err) => write!(f, "could not encode 2D clip: {err}"),
            Self::Binary(err) => write!(f, "invalid 2D clip binary: {err}"),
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
    pub fn encode_bin(&self) -> Result<Vec<u8>, ClipError2D> {
        let payload = rkyv::to_bytes::<Error>(self).map_err(|err| ClipError2D::Binary(err.to_string()))?;
        let mut out = Vec::with_capacity(MEBIN02_MAGIC.len() + payload.len());
        out.extend_from_slice(MEBIN02_MAGIC);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<(Self, Vec<ClipDiagnostic2D>), ClipError2D> {
        if let Some(payload) = bytes.strip_prefix(MEBIN02_MAGIC) {
            let mut aligned = rkyv::util::AlignedVec::<16>::new();
            let payload = if payload.as_ptr().align_offset(16) == 0 {
                payload
            } else {
                aligned.extend_from_slice(payload);
                aligned.as_slice()
            };
            return rkyv::from_bytes::<Self, Error>(payload)
                .map_err(|err| ClipError2D::Binary(err.to_string()))?
                .sanitize();
        }
        #[cfg(feature = "ron-format")]
        {
            let source = std::str::from_utf8(bytes).map_err(|err| ClipError2D::Binary(err.to_string()))?;
            return Self::from_ron(source);
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err(ClipError2D::Binary("RON format support is disabled; expected MEBIN02 binary 2D clip".into()))
        }
    }

    /// Decode author data, preserving valid tracks and the first 1024 valid events.
    #[cfg(feature = "ron-format")]
    pub fn from_ron(source: &str) -> Result<(Self, Vec<ClipDiagnostic2D>), ClipError2D> {
        let clip: Self = ron::from_str(source).map_err(ClipError2D::Decode)?;
        clip.sanitize()
    }

    fn sanitize(mut self) -> Result<(Self, Vec<ClipDiagnostic2D>), ClipError2D> {
        self.validate_header()?;

        let mut seen = HashSet::new();
        let mut diagnostics = Vec::new();
        let mut track_index = 0;
        self.tracks.retain(|track| {
            let diagnostic = track.diagnostic(track_index, self.duration_ticks, &mut seen);
            track_index += 1;
            if let Some(diagnostic) = diagnostic {
                diagnostics.push(ClipDiagnostic2D::Track(diagnostic));
                return false;
            }
            true
        });
        diagnostics.extend(sanitize_events(&mut self.events, self.duration_ticks).into_iter().map(ClipDiagnostic2D::Event));
        Ok((self, diagnostics))
    }

    /// Author saves are strict. The caller can publish the resulting text atomically.
    #[cfg(feature = "ron-format")]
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
        let tps = self.ticks_per_second;
        self.tracks.iter().filter_map(move |track| track.sample_at_tick_with_tps(tick, tps))
    }

    /// Visit even future frame keys for asset preflight.
    pub fn sprite_frames(&self) -> impl Iterator<Item = &SpriteFrameRef> {
        self.tracks.iter().flat_map(|track| track.kind.sprite_frames())
    }
}
