//! Frozen MEBIN01 layout and versioned MEBIN02 encoding for `AnimationClip2D`.

use super::asset::{AnimationClip2D, ClipError2D, SpriteFrameRef, WrapMode2D};
use super::events::AnimationEventMarker2D;
use super::track::{BonePoseKey2D, Key2D, Track2D, TrackKind2D};
use crate::clip::CurveInterpMode;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize, rancor::Error};

pub(super) const MEBIN02_MAGIC: &[u8; 8] = b"MEBIN02\0";

#[derive(Archive, RkyvDeserialize, RkyvSerialize)]
struct AnimationClip2DV1 {
    version: u32,
    name: String,
    ticks_per_second: u32,
    duration_ticks: u32,
    wrap_mode: WrapMode2D,
    tracks: Vec<Track2DV1>,
    events: Vec<AnimationEventMarker2D>,
}

#[derive(Archive, RkyvDeserialize, RkyvSerialize)]
struct Track2DV1 {
    slot: u32,
    kind: TrackKind2DV1,
}

#[derive(Archive, RkyvDeserialize, RkyvSerialize)]
enum TrackKind2DV1 {
    SpriteFrame { keys: Vec<Key2D<SpriteFrameRef>> },
    ImageFrame { keys: Vec<Key2D<SpriteFrameRef>> },
    SpriteRgb { interpolation: CurveInterpMode, keys: Vec<Key2D<[f32; 3]>> },
    ImageRgb { interpolation: CurveInterpMode, keys: Vec<Key2D<[f32; 3]>> },
    TextRgb { interpolation: CurveInterpMode, keys: Vec<Key2D<[f32; 3]>> },
    SpriteOpacity { interpolation: CurveInterpMode, keys: Vec<Key2D<f32>> },
    ImageOpacity { interpolation: CurveInterpMode, keys: Vec<Key2D<f32>> },
    TextOpacity { interpolation: CurveInterpMode, keys: Vec<Key2D<f32>> },
    AnchoredPosition { interpolation: CurveInterpMode, keys: Vec<Key2D<[f32; 2]>> },
    BonePose2D { joint_id: u32, interpolation: CurveInterpMode, keys: Vec<BonePoseKey2D> },
    ImageFillAmount { interpolation: CurveInterpMode, keys: Vec<Key2D<f32>> },
    LocalTranslation { interpolation: CurveInterpMode, keys: Vec<Key2D<[f32; 3]>> },
}

impl TrackKind2DV1 {
    fn from_kind(kind: &TrackKind2D) -> Option<Self> {
        Some(match kind {
            TrackKind2D::SpriteFrame { keys } => Self::SpriteFrame { keys: keys.clone() },
            TrackKind2D::ImageFrame { keys } => Self::ImageFrame { keys: keys.clone() },
            TrackKind2D::SpriteRgb { interpolation, keys } => Self::SpriteRgb { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::ImageRgb { interpolation, keys } => Self::ImageRgb { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::TextRgb { interpolation, keys } => Self::TextRgb { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::SpriteOpacity { interpolation, keys } => Self::SpriteOpacity { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::ImageOpacity { interpolation, keys } => Self::ImageOpacity { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::TextOpacity { interpolation, keys } => Self::TextOpacity { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::AnchoredPosition { interpolation, keys } => Self::AnchoredPosition { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::BonePose2D { joint_id, interpolation, keys } => Self::BonePose2D { joint_id: *joint_id, interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::ImageFillAmount { interpolation, keys } => Self::ImageFillAmount { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::LocalTranslation { interpolation, keys } => Self::LocalTranslation { interpolation: *interpolation, keys: keys.clone() },
            TrackKind2D::GenericScalar { .. } | TrackKind2D::GenericVec2 { .. } | TrackKind2D::GenericVec3 { .. } => return None,
        })
    }

    fn into_kind(self) -> TrackKind2D {
        match self {
            Self::SpriteFrame { keys } => TrackKind2D::SpriteFrame { keys },
            Self::ImageFrame { keys } => TrackKind2D::ImageFrame { keys },
            Self::SpriteRgb { interpolation, keys } => TrackKind2D::SpriteRgb { interpolation, keys },
            Self::ImageRgb { interpolation, keys } => TrackKind2D::ImageRgb { interpolation, keys },
            Self::TextRgb { interpolation, keys } => TrackKind2D::TextRgb { interpolation, keys },
            Self::SpriteOpacity { interpolation, keys } => TrackKind2D::SpriteOpacity { interpolation, keys },
            Self::ImageOpacity { interpolation, keys } => TrackKind2D::ImageOpacity { interpolation, keys },
            Self::TextOpacity { interpolation, keys } => TrackKind2D::TextOpacity { interpolation, keys },
            Self::AnchoredPosition { interpolation, keys } => TrackKind2D::AnchoredPosition { interpolation, keys },
            Self::BonePose2D { joint_id, interpolation, keys } => TrackKind2D::BonePose2D { joint_id, interpolation, keys },
            Self::ImageFillAmount { interpolation, keys } => TrackKind2D::ImageFillAmount { interpolation, keys },
            Self::LocalTranslation { interpolation, keys } => TrackKind2D::LocalTranslation { interpolation, keys },
        }
    }
}

impl From<AnimationClip2DV1> for AnimationClip2D {
    fn from(legacy: AnimationClip2DV1) -> Self {
        Self {
            version: legacy.version,
            name: legacy.name,
            ticks_per_second: legacy.ticks_per_second,
            duration_ticks: legacy.duration_ticks,
            wrap_mode: legacy.wrap_mode,
            tracks: legacy
                .tracks
                .into_iter()
                .map(|track| Track2D::new(track.slot, track.kind.into_kind()))
                .collect(),
            events: legacy.events,
        }
    }
}

fn try_freeze_v1(clip: &AnimationClip2D) -> Option<AnimationClip2DV1> {
    let mut tracks = Vec::with_capacity(clip.tracks.len());
    for track in &clip.tracks {
        if !track.key_curves.is_empty() {
            return None;
        }
        tracks.push(Track2DV1 { slot: track.slot, kind: TrackKind2DV1::from_kind(&track.kind)? });
    }
    Some(AnimationClip2DV1 {
        version: clip.version,
        name: clip.name.clone(),
        ticks_per_second: clip.ticks_per_second,
        duration_ticks: clip.duration_ticks,
        wrap_mode: clip.wrap_mode,
        tracks,
        events: clip.events.clone(),
    })
}

fn align16<T>(payload: &[u8], f: impl FnOnce(&[u8]) -> Result<T, ClipError2D>) -> Result<T, ClipError2D> {
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    f(payload)
}

pub(super) fn encode_clip_bin(clip: &AnimationClip2D) -> Result<Vec<u8>, ClipError2D> {
    if let Some(legacy) = try_freeze_v1(clip) {
        let payload = rkyv::to_bytes::<Error>(&legacy).map_err(|err| ClipError2D::Binary(err.to_string()))?;
        let mut out = Vec::with_capacity(me_base::MEBIN_MAGIC.len() + payload.len());
        out.extend_from_slice(me_base::MEBIN_MAGIC);
        out.extend_from_slice(&payload);
        return Ok(out);
    }
    let payload = rkyv::to_bytes::<Error>(clip).map_err(|err| ClipError2D::Binary(err.to_string()))?;
    let mut out = Vec::with_capacity(MEBIN02_MAGIC.len() + payload.len());
    out.extend_from_slice(MEBIN02_MAGIC);
    out.extend_from_slice(&payload);
    Ok(out)
}

pub(super) fn decode_clip_bin(bytes: &[u8]) -> Option<Result<AnimationClip2D, ClipError2D>> {
    if let Some(payload) = bytes.strip_prefix(MEBIN02_MAGIC) {
        return Some(align16(payload, |aligned| {
            rkyv::from_bytes::<AnimationClip2D, Error>(aligned).map_err(|err| ClipError2D::Binary(err.to_string()))
        }));
    }
    if let Some(payload) = bytes.strip_prefix(me_base::MEBIN_MAGIC) {
        return Some(align16(payload, |aligned| {
            rkyv::from_bytes::<AnimationClip2DV1, Error>(aligned)
                .map(Into::into)
                .map_err(|err| ClipError2D::Binary(err.to_string()))
        }));
    }
    None
}
