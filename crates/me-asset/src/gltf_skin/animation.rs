use super::morph::{self, MorphLayout};
use super::skeleton::{Rig, normalized_rotation};
use super::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedJointTrack, CookedMorphTrack, SkinDiagnostic, SkinDiagnosticCode::*, SkinDiagnosticLocation, Source, warn_once};
use gltf::accessor::{DataType::*, Dimensions::*};
use gltf::animation::{Interpolation, Property, util::ReadOutputs};
use gltf::json::validation::Checked::Valid;
use me_base::Vec3;

pub(super) fn cook(
    source: &Source, rig: &Rig, morph_layout: &MorphLayout, location: SkinDiagnosticLocation, warnings: &mut Vec<SkinDiagnostic>,
) -> Result<Vec<CookedAnimClip>, SkinDiagnostic> {
    let mut clips = Vec::new();
    for animation in source.document.animations() {
        let animation_index = animation.index();
        let raw = &source.document.as_json().animations[animation_index];
        let mut tracks = vec![CookedJointTrack::default(); rig.joints.len()];
        let mut morph_tracks: Vec<CookedMorphTrack> = Vec::new();
        let mut duration = 0.0f32;
        let mut cubic_spline_downgraded = false;
        for (channel, raw_channel) in animation.channels().zip(&raw.channels) {
            let node_index = raw_channel.target.node.value();
            let location = SkinDiagnosticLocation {
                node_index: Some(node_index), animation_index: Some(animation_index), channel_index: Some(channel.index()), ..location
            };
            let error = || location.diagnostic(InvalidAnimation, "invalid animation sampler, times or keyframes");
            let Valid(property) = raw_channel.target.path else { return Err(error()) };
            if property == Property::MorphTargetWeights {
                if let Some((end_time, cubic)) = morph::cook_morph_channel(
                    source, &channel, raw, raw_channel, morph_layout, location, warnings, &mut morph_tracks,
                )? {
                    duration = duration.max(end_time);
                    cubic_spline_downgraded |= cubic;
                }
                continue;
            }
            let joint = rig.by_node.get(node_index).ok_or_else(|| location.diagnostic(InvalidAnimation, "animation targets a missing node"))?;
            let Some(joint_index) = *joint else { continue };
            let (dimensions, types) = match property {
                Property::Translation | Property::Scale => (Vec3, &[F32][..]),
                Property::Rotation => (Vec4, &[F32, I8, U8, I16, U16][..]),
                Property::MorphTargetWeights => unreachable!(),
            };
            let sampler = raw.samplers.get(raw_channel.sampler.value()).ok_or_else(error)?;
            let Valid(interpolation) = sampler.interpolation else { return Err(error()) };
            let cubic = interpolation == Interpolation::CubicSpline;
            let input = source.checked_accessor(sampler.input, Scalar, &[F32]).ok_or_else(error)?;
            let output = source.checked_accessor(sampler.output, dimensions, types).ok_or_else(error)?;
            if input.normalized() || output.normalized() != (output.data_type() != F32)
                || input.count().checked_mul(if cubic { 3 } else { 1 }) != Some(output.count())
            {
                return Err(error());
            }
            let reader = channel.reader(|buffer| Some(&source.buffers[buffer.index()]));
            let times: Vec<_> = reader.read_inputs().ok_or_else(error)?.collect();
            if !valid_times(&times) {
                return Err(error());
            }
            duration = duration.max(*times.last().unwrap());
            let interpolation = if interpolation == Interpolation::Step { CookedAnimInterpolation::Step } else { CookedAnimInterpolation::Linear };
            if cubic {
                cubic_spline_downgraded = true;
                warn_once(warnings, location.diagnostic(CubicSplineDowngraded, "cubic spline keyframe centers were converted to linear interpolation"));
            }
            let prefix = rig.prefixes[joint_index];
            let track = &mut tracks[joint_index];
            track.joint_index = joint_index;
            match reader.read_outputs().ok_or_else(error)? {
                ReadOutputs::Translations(values) if track.translation.is_none() => {
                    let values = finite_values(centers(values, cubic).map(|value| prefix.matrix.transform_point3(Vec3::from_array(value)).to_array()))
                        .ok_or_else(error)?;
                    track.translation = Some(CookedAnimChannel { times, values, interpolation });
                }
                ReadOutputs::Rotations(values) if track.rotation.is_none() => {
                    let values = centers(values.into_f32(), cubic)
                        .map(|value| normalized_rotation(value).and_then(|rotation| prefix.rotation(rotation)).map(|rotation| rotation.to_array()))
                        .collect::<Option<Vec<_>>>().ok_or_else(error)?;
                    track.rotation = Some(CookedAnimChannel { times, values, interpolation });
                }
                ReadOutputs::Scales(values) if track.scale.is_none() => {
                    let values = finite_values(centers(values, cubic).map(|value| (prefix.scale * Vec3::from_array(value)).to_array()))
                        .ok_or_else(error)?;
                    track.scale = Some(CookedAnimChannel { times, values, interpolation });
                }
                _ => return Err(error()),
            }
        }
        tracks.retain(|track| track.translation.is_some() || track.rotation.is_some() || track.scale.is_some());
        if !tracks.is_empty() || !morph_tracks.is_empty() {
            let name = animation.name().map(str::to_owned).unwrap_or_else(|| format!("Animation_{animation_index}"));
            clips.push(CookedAnimClip { name, duration, tracks, source_animation_index: animation_index, cubic_spline_downgraded, morph_tracks });
        }
    }
    Ok(clips)
}

fn centers<T>(values: impl Iterator<Item = T>, cubic: bool) -> impl Iterator<Item = T> {
    let (skip, step) = if cubic { (1, 3) } else { (0, 1) };
    values.skip(skip).step_by(step)
}

fn finite_values(values: impl Iterator<Item = [f32; 3]>) -> Option<Vec<[f32; 3]>> {
    values.map(|value| value.iter().all(|value| value.is_finite()).then_some(value)).collect()
}

pub(super) fn valid_times(times: &[f32]) -> bool {
    !times.is_empty() && times[0] >= 0.0 && times.iter().all(|time| time.is_finite())
        && times.windows(2).all(|pair| pair[0] < pair[1])
}

pub(super) fn valid_channel<const N: usize>(channel: &CookedAnimChannel<N>) -> bool {
    channel.times.len() == channel.values.len() && valid_times(&channel.times)
        && channel.values.iter().flatten().all(|value| value.is_finite())
}
