use super::{CookedAnimChannel, CookedAnimClip, CookedJointTrack, CookedSkeleton, CurveInterpMode, GltfSkinDiagnostic, GltfSkinDiagnosticCode as Code, finite, normalize_rotation, normalized};
use gltf::animation::{Interpolation, Property, util::ReadOutputs};
use std::collections::{BTreeMap, HashSet};

pub(crate) fn cook_clips(doc: &gltf::Document, buffers: &[gltf::buffer::Data], skeleton: &CookedSkeleton, diagnostics: &mut Vec<GltfSkinDiagnostic>) -> Result<Vec<CookedAnimClip>, GltfSkinDiagnostic> {
    let by_node: BTreeMap<_, _> = skeleton.joints.iter().enumerate().map(|(index, joint)| (joint.node_index, index)).collect();
    let mut clips = Vec::new();
    let mut names = HashSet::new();
    for animation in doc.animations() {
        let mut tracks = BTreeMap::new();
        let mut duration = 0.0_f32;
        for channel in animation.channels() {
            let target = channel.target();
            let Some(&joint_index) = by_node.get(&target.node().index()) else { continue };
            let property = target.property();
            if property == Property::MorphTargetWeights { continue; }

            let diagnostic = |code, message| {
                let mut diagnostic = GltfSkinDiagnostic::new(code, skeleton.skin_index, message);
                diagnostic.animation_index = Some(animation.index() as u32);
                diagnostic.channel_index = Some(channel.index() as u32);
                diagnostic.joint_index = skeleton.gltf_joint_to_topo.iter().position(|&mapped| usize::from(mapped) == joint_index).map(|index| index as u32);
                diagnostic
            };
            let invalid = || diagnostic(Code::InvalidAnimation, "invalid joint channel accessor, timeline, value or duplicate target");
            use gltf::accessor::{DataType, Dimensions};
            let sampler = channel.sampler();
            let input = sampler.input();
            let output = sampler.output();
            let valid_output = match property {
                Property::Rotation => output.dimensions() == Dimensions::Vec4 && match output.data_type() {
                    DataType::F32 => !output.normalized(),
                    DataType::I8 | DataType::U8 | DataType::I16 | DataType::U16 => output.normalized(),
                    _ => false,
                },
                _ => output.dimensions() == Dimensions::Vec3 && output.data_type() == DataType::F32 && !output.normalized(),
            };
            if input.dimensions() != Dimensions::Scalar || input.data_type() != DataType::F32 || input.normalized()
                || !valid_output || matches!(target.node().transform(), gltf::scene::Transform::Matrix { .. }) {
                return Err(invalid());
            }

            let interpolation = sampler.interpolation();
            let reader = channel.reader(|buffer| Some(&buffers[buffer.index()]));
            let times: Vec<_> = reader.read_inputs().ok_or_else(&invalid)?.collect();
            if !valid_times(&times) { return Err(invalid()); }
            duration = duration.max(*times.last().expect("nonempty timeline"));
            let track = tracks.entry(joint_index).or_insert_with(|| CookedJointTrack { joint_index, translation: None, rotation: None, scale: None });
            let accepted = match reader.read_outputs().ok_or_else(&invalid)? {
                ReadOutputs::Translations(values) => insert_channel(&mut track.translation, times, values, interpolation, finite_value),
                ReadOutputs::Rotations(values) => insert_channel(&mut track.rotation, times, values.into_f32(), interpolation, normalize_rotation),
                ReadOutputs::Scales(values) => insert_channel(&mut track.scale, times, values, interpolation, finite_value),
                ReadOutputs::MorphTargetWeights(_) => false,
            };
            if !accepted { return Err(invalid()); }
            if interpolation == Interpolation::CubicSpline && !diagnostics.iter().any(|item| item.code == Code::CubicSplineDowngraded) {
                diagnostics.push(diagnostic(Code::CubicSplineDowngraded, "CUBICSPLINE center values retained with linear interpolation"));
            }
        }
        if tracks.is_empty() { continue; }
        let base_name = animation.name().filter(|name| !name.is_empty()).map(str::to_owned).unwrap_or_else(|| format!("Animation {}", animation.index()));
        let mut name = base_name.clone();
        let mut suffix = 2;
        while !names.insert(name.clone()) {
            name = format!("{base_name} ({suffix})");
            suffix += 1;
        }
        clips.push(CookedAnimClip { name, duration, tracks: tracks.into_values().collect() });
    }
    Ok(clips)
}

fn insert_channel<const N: usize>(
    destination: &mut Option<CookedAnimChannel<N>>, times: Vec<f32>, values: impl ExactSizeIterator<Item = [f32; N]>,
    source_interpolation: Interpolation, convert: impl Fn([f32; N]) -> Option<[f32; N]>,
) -> bool {
    let cubic_spline_downgraded = source_interpolation == Interpolation::CubicSpline;
    let stride = if cubic_spline_downgraded { 3 } else { 1 };
    if destination.is_some() || times.len().checked_mul(stride) != Some(values.len()) { return false; }
    let center = usize::from(cubic_spline_downgraded);
    let Some(values) = values.skip(center).step_by(stride).map(convert).collect::<Option<Vec<_>>>() else { return false };
    let interpolation = if source_interpolation == Interpolation::Step { CurveInterpMode::Stepped } else { CurveInterpMode::Linear };
    *destination = Some(CookedAnimChannel { interpolation, times, values, cubic_spline_downgraded });
    true
}

fn finite_value<const N: usize>(value: [f32; N]) -> Option<[f32; N]> { finite(&value).then_some(value) }

fn valid_times(times: &[f32]) -> bool {
    times.first().is_some_and(|&time| time >= 0.0) && times.iter().all(|time| time.is_finite())
        && times.windows(2).all(|pair| pair[0] < pair[1])
}

fn valid_channel<const N: usize>(channel: &CookedAnimChannel<N>, check_value: impl Fn(&[f32; N]) -> bool) -> bool {
    valid_times(&channel.times) && channel.times.len() == channel.values.len() && channel.values.iter().all(check_value)
        && (!channel.cubic_spline_downgraded || channel.interpolation == CurveInterpMode::Linear)
}

pub(crate) fn valid_clips(clips: &[CookedAnimClip], joint_count: usize) -> bool {
    let mut names = HashSet::new();
    clips.iter().all(|clip| {
        if clip.name.is_empty() || !names.insert(&clip.name) || clip.tracks.is_empty()
            || !clip.tracks.windows(2).all(|pair| pair[0].joint_index < pair[1].joint_index) {
            return false;
        }
        let mut duration = 0.0_f32;
        for track in &clip.tracks {
            if track.joint_index >= joint_count
                || (track.translation.is_none() && track.rotation.is_none() && track.scale.is_none()) {
                return false;
            }
            for channel in [track.translation.as_ref(), track.scale.as_ref()].into_iter().flatten() {
                if !valid_channel(channel, finite) { return false; }
                duration = duration.max(*channel.times.last().expect("validated timeline"));
            }
            if let Some(channel) = &track.rotation {
                if !valid_channel(channel, normalized) { return false; }
                duration = duration.max(*channel.times.last().expect("validated timeline"));
            }
        }
        clip.duration == duration
    })
}
