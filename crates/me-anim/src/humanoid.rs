//! Humanoid bone taxonomy, avatar rest-pose mapping, and cross-skeleton pose/clip retargeting.

use crate::clip::{AnimationClip, JointTrack};
use crate::skeleton::{JointPose, Skeleton, normalize_joint_rotation};
use me_base::{Mat4, Quat, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Standard 22-bone humanoid rig taxonomy for cross-skeleton retargeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub enum HumanoidBone {
    Hips,
    Spine,
    Chest,
    UpperChest,
    Neck,
    Head,
    LeftShoulder,
    LeftUpperArm,
    LeftLowerArm,
    LeftHand,
    RightShoulder,
    RightUpperArm,
    RightLowerArm,
    RightHand,
    LeftUpperLeg,
    LeftLowerLeg,
    LeftFoot,
    LeftToes,
    RightUpperLeg,
    RightLowerLeg,
    RightFoot,
    RightToes,
}

impl HumanoidBone {
    pub const COUNT: usize = 22;

    pub const ALL: [HumanoidBone; Self::COUNT] = [
        Self::Hips,
        Self::Spine,
        Self::Chest,
        Self::UpperChest,
        Self::Neck,
        Self::Head,
        Self::LeftShoulder,
        Self::LeftUpperArm,
        Self::LeftLowerArm,
        Self::LeftHand,
        Self::RightShoulder,
        Self::RightUpperArm,
        Self::RightLowerArm,
        Self::RightHand,
        Self::LeftUpperLeg,
        Self::LeftLowerLeg,
        Self::LeftFoot,
        Self::LeftToes,
        Self::RightUpperLeg,
        Self::RightLowerLeg,
        Self::RightFoot,
        Self::RightToes,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hips => "Hips",
            Self::Spine => "Spine",
            Self::Chest => "Chest",
            Self::UpperChest => "UpperChest",
            Self::Neck => "Neck",
            Self::Head => "Head",
            Self::LeftShoulder => "LeftShoulder",
            Self::LeftUpperArm => "LeftUpperArm",
            Self::LeftLowerArm => "LeftLowerArm",
            Self::LeftHand => "LeftHand",
            Self::RightShoulder => "RightShoulder",
            Self::RightUpperArm => "RightUpperArm",
            Self::RightLowerArm => "RightLowerArm",
            Self::RightHand => "RightHand",
            Self::LeftUpperLeg => "LeftUpperLeg",
            Self::LeftLowerLeg => "LeftLowerLeg",
            Self::LeftFoot => "LeftFoot",
            Self::LeftToes => "LeftToes",
            Self::RightUpperLeg => "RightUpperLeg",
            Self::RightLowerLeg => "RightLowerLeg",
            Self::RightFoot => "RightFoot",
            Self::RightToes => "RightToes",
        }
    }

    pub const fn parent_bone(self) -> Option<HumanoidBone> {
        match self {
            Self::Hips => None,
            Self::Spine => Some(Self::Hips),
            Self::Chest => Some(Self::Spine),
            Self::UpperChest => Some(Self::Chest),
            Self::Neck => Some(Self::UpperChest),
            Self::Head => Some(Self::Neck),
            Self::LeftShoulder => Some(Self::UpperChest),
            Self::LeftUpperArm => Some(Self::LeftShoulder),
            Self::LeftLowerArm => Some(Self::LeftUpperArm),
            Self::LeftHand => Some(Self::LeftLowerArm),
            Self::RightShoulder => Some(Self::UpperChest),
            Self::RightUpperArm => Some(Self::RightShoulder),
            Self::RightLowerArm => Some(Self::RightUpperArm),
            Self::RightHand => Some(Self::RightLowerArm),
            Self::LeftUpperLeg => Some(Self::Hips),
            Self::LeftLowerLeg => Some(Self::LeftUpperLeg),
            Self::LeftFoot => Some(Self::LeftLowerLeg),
            Self::LeftToes => Some(Self::LeftFoot),
            Self::RightUpperLeg => Some(Self::Hips),
            Self::RightLowerLeg => Some(Self::RightUpperLeg),
            Self::RightFoot => Some(Self::RightLowerLeg),
            Self::RightToes => Some(Self::RightFoot),
        }
    }
}

/// Bind/rest-pose reference mapping between a `Skeleton` and the 22 `HumanoidBone` slots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HumanoidAvatar {
    pub bones: [Option<usize>; HumanoidBone::COUNT],
    pub ref_global_rot: [Quat; HumanoidBone::COUNT],
    pub ref_parent_rot: [Quat; HumanoidBone::COUNT],
    pub hips_height: f32,
}

impl Default for HumanoidAvatar {
    fn default() -> Self {
        Self {
            bones: [None; HumanoidBone::COUNT],
            ref_global_rot: [Quat::IDENTITY; HumanoidBone::COUNT],
            ref_parent_rot: [Quat::IDENTITY; HumanoidBone::COUNT],
            hips_height: 1.0,
        }
    }
}

impl HumanoidAvatar {
    pub fn from_bone_indices(skeleton: &Skeleton, mut bones: [Option<usize>; HumanoidBone::COUNT]) -> Self {
        let count = skeleton.joints.len();
        for slot in &mut bones {
            if slot.is_some_and(|idx| idx >= count) {
                *slot = None;
            }
        }
        let rest_poses: Vec<JointPose> = skeleton.joints.iter().map(|j| j.rest_pose).collect();
        let (rest_pos, rest_rot) = compute_model_space(skeleton, &rest_poses);
        let mut ref_global_rot = [Quat::IDENTITY; HumanoidBone::COUNT];
        let mut ref_parent_rot = [Quat::IDENTITY; HumanoidBone::COUNT];
        for bone in HumanoidBone::ALL {
            if let Some(idx) = bones[bone.index()] {
                ref_global_rot[bone.index()] = rest_rot[idx];
                ref_parent_rot[bone.index()] = skeleton.joints[idx].parent.filter(|&p| p < idx).map_or(Quat::IDENTITY, |p| rest_rot[p]);
            }
        }
        let hips_height = bones[HumanoidBone::Hips.index()].map_or(1.0, |idx| rest_pos[idx].y.abs().max(0.01));
        Self { bones, ref_global_rot, ref_parent_rot, hips_height }
    }

    pub fn from_mapping(skeleton: &Skeleton, mapping: impl IntoIterator<Item = (HumanoidBone, usize)>) -> Self {
        let mut bones = [None; HumanoidBone::COUNT];
        for (bone, idx) in mapping {
            bones[bone.index()] = Some(idx);
        }
        Self::from_bone_indices(skeleton, bones)
    }

    pub fn from_bone_names(skeleton: &Skeleton, map: &[(HumanoidBone, String)]) -> Self {
        let mut bones = [None; HumanoidBone::COUNT];
        for (bone, name) in map {
            if let Some(idx) = skeleton.joints.iter().position(|j| j.name.eq_ignore_ascii_case(name)) {
                bones[bone.index()] = Some(idx);
            }
        }
        Self::from_bone_indices(skeleton, bones)
    }

    /// Heuristic auto-mapping supporting Unity, Mixamo, VRM, Unreal, and Blender joint naming.
    pub fn auto_map(skeleton: &Skeleton) -> Self {
        let normalized: Vec<(String, String)> = skeleton.joints.iter().map(|j| normalize_joint_name(&j.name)).collect();
        let mut bones = [None; HumanoidBone::COUNT];
        let mut used = vec![false; skeleton.joints.len()];

        // Match more specific bones before general ones (e.g. UpperChest before Chest, ForeArm before Arm).
        const ORDER: [HumanoidBone; HumanoidBone::COUNT] = [
            HumanoidBone::Hips,
            HumanoidBone::UpperChest,
            HumanoidBone::Chest,
            HumanoidBone::Spine,
            HumanoidBone::Neck,
            HumanoidBone::Head,
            HumanoidBone::LeftShoulder,
            HumanoidBone::RightShoulder,
            HumanoidBone::LeftLowerArm,
            HumanoidBone::RightLowerArm,
            HumanoidBone::LeftUpperArm,
            HumanoidBone::RightUpperArm,
            HumanoidBone::LeftHand,
            HumanoidBone::RightHand,
            HumanoidBone::LeftToes,
            HumanoidBone::RightToes,
            HumanoidBone::LeftFoot,
            HumanoidBone::RightFoot,
            HumanoidBone::LeftLowerLeg,
            HumanoidBone::RightLowerLeg,
            HumanoidBone::LeftUpperLeg,
            HumanoidBone::RightUpperLeg,
        ];

        for bone in ORDER {
            let aliases = bone_aliases(bone);
            let mut best: Option<((usize, usize, usize), usize)> = None;
            for (joint_idx, (stripped, compact)) in normalized.iter().enumerate() {
                if used[joint_idx] {
                    continue;
                }
                for (alias_rank, alias) in aliases.iter().enumerate() {
                    let matched = if compact == alias {
                        Some(0_usize)
                    } else if stripped.ends_with(alias) {
                        Some(1_usize)
                    } else {
                        None
                    };
                    if let Some(match_kind) = matched {
                        let score = (match_kind, alias_rank, stripped.len());
                        if best.is_none_or(|(prev, _)| score < prev) {
                            best = Some((score, joint_idx));
                        }
                    }
                }
            }
            if let Some((_, joint_idx)) = best {
                bones[bone.index()] = Some(joint_idx);
                used[joint_idx] = true;
            }
        }
        Self::from_bone_indices(skeleton, bones)
    }

    pub fn mapped_count(&self) -> usize {
        self.bones.iter().filter(|b| b.is_some()).count()
    }

    pub fn is_valid(&self) -> bool {
        self.bones[HumanoidBone::Hips.index()].is_some()
    }
}

fn normalize_joint_name(raw: &str) -> (String, String) {
    let tail = raw.rsplit(':').next().unwrap_or(raw).trim().to_ascii_lowercase();
    let compact: String = tail.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    (tail, compact)
}

fn bone_aliases(bone: HumanoidBone) -> &'static [&'static str] {
    match bone {
        HumanoidBone::Hips => &["hips", "pelvis", "hip", "roothips"],
        HumanoidBone::Spine => &["spine", "spine01", "spine1", "lowerback", "abdomen"],
        HumanoidBone::Chest => &["chest", "spine02", "spine2", "torso"],
        HumanoidBone::UpperChest => &["upperchest", "spine03", "spine3"],
        HumanoidBone::Neck => &["neck", "neck01", "neck1"],
        HumanoidBone::Head => &["head"],
        HumanoidBone::LeftShoulder => &["leftshoulder", "shoulderl", "lshoulder", "claviclel", "lclavicle", "leftclavicle"],
        HumanoidBone::LeftUpperArm => &["leftupperarm", "leftarm", "upperarml", "lupperarm", "arml", "larm"],
        HumanoidBone::LeftLowerArm => &["leftlowerarm", "leftforearm", "lowerarml", "llowerarm", "forearml", "lforearm"],
        HumanoidBone::LeftHand => &["lefthand", "handl", "lhand", "wristl", "lwrist"],
        HumanoidBone::RightShoulder => &["rightshoulder", "shoulderr", "rshoulder", "clavicler", "rclavicle", "rightclavicle"],
        HumanoidBone::RightUpperArm => &["rightupperarm", "rightarm", "upperarmr", "rupperarm", "armr", "rarm"],
        HumanoidBone::RightLowerArm => &["rightlowerarm", "rightforearm", "lowerarmr", "rlowerarm", "forearmr", "rforearm"],
        HumanoidBone::RightHand => &["righthand", "handr", "rhand", "wristr", "rwrist"],
        HumanoidBone::LeftUpperLeg => &["leftupperleg", "leftupleg", "leftthigh", "upperlegl", "uplegl", "thighl", "lthigh", "lupperleg"],
        HumanoidBone::LeftLowerLeg => &["leftlowerleg", "leftleg", "leftcalf", "leftshin", "lowerlegl", "calfl", "shinl", "lcalf", "lshin", "llowerleg"],
        HumanoidBone::LeftFoot => &["leftfoot", "footl", "lfoot", "anklel", "lankle"],
        HumanoidBone::LeftToes => &["lefttoes", "lefttoebase", "lefttoe", "toesl", "toebasel", "toel", "balll", "ltoe", "ltoes"],
        HumanoidBone::RightUpperLeg => &["rightupperleg", "rightupleg", "rightthigh", "upperlegr", "uplegr", "thighr", "rthigh", "rupperleg"],
        HumanoidBone::RightLowerLeg => &["rightlowerleg", "rightleg", "rightcalf", "rightshin", "lowerlegr", "calfr", "shinr", "rcalf", "rshin", "rlowerleg"],
        HumanoidBone::RightFoot => &["rightfoot", "footr", "rfoot", "ankler", "rankle"],
        HumanoidBone::RightToes => &["righttoes", "righttoebase", "righttoe", "toesr", "toebaser", "toer", "ballr", "rtoe", "rtoes"],
    }
}

/// Reusable scratch buffers for zero-allocation humanoid pose retargeting.
#[derive(Clone, Debug, Default)]
pub struct RetargetScratch {
    src_rest_pos: Vec<Vec3>,
    dst_rest_pos: Vec<Vec3>,
    src_anim_pos: Vec<Vec3>,
    src_anim_rot: Vec<Quat>,
    mats: Vec<Mat4>,
    dst_joint_to_bone: Vec<Option<HumanoidBone>>,
    dst_global_rot: Vec<Quat>,
    dst_global_mat: Vec<Mat4>,
}

fn compute_model_space_into(
    skeleton: &Skeleton,
    poses: Option<&[JointPose]>,
    out_pos: &mut Vec<Vec3>,
    out_rot: Option<&mut Vec<Quat>>,
    mats: &mut Vec<Mat4>,
) {
    let n = skeleton.joints.len();
    out_pos.clear();
    out_pos.resize(n, Vec3::ZERO);
    mats.clear();
    mats.resize(n, Mat4::IDENTITY);
    let mut out_rot = out_rot;
    if let Some(rot) = out_rot.as_deref_mut() {
        rot.clear();
        rot.resize(n, Quat::IDENTITY);
    }
    for i in 0..n {
        let joint = &skeleton.joints[i];
        let local = poses.and_then(|p| p.get(i).copied()).unwrap_or(joint.rest_pose);
        let local_rot = normalize_joint_rotation(local.rotation);
        let local_mat = Mat4::from_scale_rotation_translation(local.scale, local_rot, local.translation);
        match joint.parent {
            Some(p) if p < i => {
                mats[i] = mats[p] * local_mat;
                out_pos[i] = mats[i].w_axis.truncate();
                if let Some(rot) = out_rot.as_deref_mut() {
                    rot[i] = normalize_joint_rotation(rot[p] * local_rot);
                }
            }
            _ => {
                mats[i] = local_mat;
                out_pos[i] = local.translation;
                if let Some(rot) = out_rot.as_deref_mut() {
                    rot[i] = local_rot;
                }
            }
        }
    }
}

fn compute_model_space(skeleton: &Skeleton, poses: &[JointPose]) -> (Vec<Vec3>, Vec<Quat>) {
    let (mut pos, mut rot, mut mats) = (Vec::new(), Vec::new(), Vec::new());
    compute_model_space_into(skeleton, Some(poses), &mut pos, Some(&mut rot), &mut mats);
    (pos, rot)
}

/// Retargets a local-space pose using caller-owned scratch buffers (zero heap allocations in steady state).
pub fn retarget_pose_with_scratch(
    src_skeleton: &Skeleton,
    src_avatar: &HumanoidAvatar,
    src_poses: &[JointPose],
    dst_skeleton: &Skeleton,
    dst_avatar: &HumanoidAvatar,
    dst_out: &mut [JointPose],
    scratch: &mut RetargetScratch,
) {
    let dst_len = dst_skeleton.joints.len();
    for (i, slot) in dst_out.iter_mut().enumerate().take(dst_len) {
        *slot = dst_skeleton.joints[i].rest_pose;
    }
    if !src_avatar.is_valid() || !dst_avatar.is_valid() {
        return;
    }

    compute_model_space_into(src_skeleton, None, &mut scratch.src_rest_pos, None, &mut scratch.mats);
    compute_model_space_into(dst_skeleton, None, &mut scratch.dst_rest_pos, None, &mut scratch.mats);
    compute_model_space_into(src_skeleton, Some(src_poses), &mut scratch.src_anim_pos, Some(&mut scratch.src_anim_rot), &mut scratch.mats);

    scratch.dst_joint_to_bone.clear();
    scratch.dst_joint_to_bone.resize(dst_len, None);
    for bone in HumanoidBone::ALL {
        if let Some(dst_idx) = dst_avatar.bones[bone.index()]
            && dst_idx < dst_len
        {
            scratch.dst_joint_to_bone[dst_idx] = Some(bone);
        }
    }

    let scale_ratio = dst_avatar.hips_height.max(0.01) / src_avatar.hips_height.max(0.01);
    scratch.dst_global_rot.clear();
    scratch.dst_global_rot.resize(dst_len, Quat::IDENTITY);
    scratch.dst_global_mat.clear();
    scratch.dst_global_mat.resize(dst_len, Mat4::IDENTITY);

    for dst_idx in 0..dst_len {
        let joint = &dst_skeleton.joints[dst_idx];
        let parent = joint.parent.filter(|&p| p < dst_idx);
        let parent_g = parent.map_or(Quat::IDENTITY, |p| scratch.dst_global_rot[p]);
        let parent_mat = parent.map_or(Mat4::IDENTITY, |p| scratch.dst_global_mat[p]);
        let mut pose = joint.rest_pose;
        pose.rotation = normalize_joint_rotation(pose.rotation);

        if let Some(bone) = scratch.dst_joint_to_bone[dst_idx]
            && let Some(src_idx) = src_avatar.bones[bone.index()]
            && src_idx < src_skeleton.joints.len()
        {
            let b = bone.index();
            let delta_g = normalize_joint_rotation(scratch.src_anim_rot[src_idx] * src_avatar.ref_global_rot[b].conjugate());
            let desired_g = normalize_joint_rotation(delta_g * dst_avatar.ref_global_rot[b]);
            pose.rotation = normalize_joint_rotation(parent_g.conjugate() * desired_g);

            if bone == HumanoidBone::Hips {
                let desired_pos = scratch.dst_rest_pos[dst_idx]
                    + (scratch.src_anim_pos[src_idx] - scratch.src_rest_pos[src_idx]) * scale_ratio;
                pose.translation = if parent.is_some() && parent_mat.determinant().abs() > 1e-8 {
                    parent_mat.inverse().transform_point3(desired_pos)
                } else {
                    desired_pos
                };
            }
        }

        if let Some(slot) = dst_out.get_mut(dst_idx) {
            *slot = pose;
        }
        scratch.dst_global_rot[dst_idx] = normalize_joint_rotation(parent_g * pose.rotation);
        scratch.dst_global_mat[dst_idx] = parent_mat * pose.to_mat4_normalized();
    }
}

/// Retargets a local-space pose from `src_skeleton`/`src_avatar` to `dst_skeleton`/`dst_avatar`.
pub fn retarget_pose(
    src_skeleton: &Skeleton,
    src_avatar: &HumanoidAvatar,
    src_poses: &[JointPose],
    dst_skeleton: &Skeleton,
    dst_avatar: &HumanoidAvatar,
    dst_out: &mut [JointPose],
) {
    thread_local! {
        static SCRATCH: std::cell::RefCell<RetargetScratch> = std::cell::RefCell::new(RetargetScratch::default());
    }
    SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        retarget_pose_with_scratch(src_skeleton, src_avatar, src_poses, dst_skeleton, dst_avatar, dst_out, &mut scratch);
    });
}

/// Retargets every mapped humanoid bone track of `src_clip` onto `dst_skeleton`/`dst_avatar`.
pub fn retarget_clip(
    src_clip: &AnimationClip,
    src_skeleton: &Skeleton,
    src_avatar: &HumanoidAvatar,
    dst_skeleton: &Skeleton,
    dst_avatar: &HumanoidAvatar,
) -> AnimationClip {
    let mut times = Vec::new();
    for track in &src_clip.tracks {
        track.collect_key_times(&mut times);
    }
    times.retain(|t| t.is_finite());
    times.sort_by(f32::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() <= 1e-5);
    if times.is_empty() {
        times.push(0.0);
    }

    let mapped: Vec<usize> = HumanoidBone::ALL
        .iter()
        .filter_map(|&bone| {
            let _ = src_avatar.bones[bone.index()]?;
            let dst_idx = dst_avatar.bones[bone.index()]?;
            (dst_idx < dst_skeleton.joints.len()).then_some(dst_idx)
        })
        .collect();

    let mut per_joint_poses: Vec<Vec<JointPose>> = vec![Vec::with_capacity(times.len()); mapped.len()];
    let src_rest: Vec<JointPose> = src_skeleton.joints.iter().map(|j| j.rest_pose).collect();
    let mut src_poses = src_rest.clone();
    let mut dst_poses = vec![JointPose::default(); dst_skeleton.joints.len()];
    let mut scratch = RetargetScratch::default();

    for &t in &times {
        src_poses.clone_from(&src_rest);
        src_clip.sample_into(t, &mut src_poses);
        retarget_pose_with_scratch(src_skeleton, src_avatar, &src_poses, dst_skeleton, dst_avatar, &mut dst_poses, &mut scratch);
        for (slot, &dst_idx) in per_joint_poses.iter_mut().zip(&mapped) {
            slot.push(dst_poses[dst_idx]);
        }
    }

    let tracks = mapped
        .into_iter()
        .zip(per_joint_poses)
        .map(|(dst_idx, poses)| JointTrack::from_poses(dst_idx, times.clone(), poses))
        .collect();

    AnimationClip {
        name: src_clip.name.clone(),
        duration: src_clip.duration,
        looping: src_clip.looping,
        tracks,
        morph_tracks: src_clip.morph_tracks.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::Joint;
    use std::f32::consts::FRAC_PI_2;

    fn joint(name: &str, parent: Option<usize>, translation: Vec3, rotation: Quat) -> Joint {
        Joint { name: name.into(), parent, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose { translation, rotation, scale: Vec3::ONE } }
    }

    fn simple_humanoid(prefix: &str, hips_y: f32, arm_rest_rot: Quat) -> Skeleton {
        Skeleton {
            joints: vec![
                joint(&format!("{prefix}Hips"), None, Vec3::new(0.0, hips_y, 0.0), Quat::IDENTITY),
                joint(&format!("{prefix}Spine"), Some(0), Vec3::new(0.0, 0.2, 0.0), Quat::IDENTITY),
                joint(&format!("{prefix}Chest"), Some(1), Vec3::new(0.0, 0.2, 0.0), Quat::IDENTITY),
                joint(&format!("{prefix}LeftArm"), Some(2), Vec3::new(-0.2, 0.1, 0.0), arm_rest_rot),
                joint(&format!("{prefix}LeftForeArm"), Some(3), Vec3::new(-0.3, 0.0, 0.0), Quat::IDENTITY),
            ],
        }
    }

    #[test]
    fn auto_map_recognizes_mixamo_and_unity_names() {
        let mixamo = simple_humanoid("mixamorig:", 1.0, Quat::IDENTITY);
        let av = HumanoidAvatar::auto_map(&mixamo);
        assert!(av.is_valid());
        assert_eq!(av.bones[HumanoidBone::Hips.index()], Some(0));
        assert_eq!(av.bones[HumanoidBone::LeftUpperArm.index()], Some(3));
        assert_eq!(av.bones[HumanoidBone::LeftLowerArm.index()], Some(4));
        assert_eq!(av.mapped_count(), 5);

        let unity = Skeleton {
            joints: vec![
                joint("Hips", None, Vec3::Y, Quat::IDENTITY),
                joint("UpperChest", Some(0), Vec3::Y * 0.3, Quat::IDENTITY),
                joint("LeftUpperArm", Some(1), Vec3::X * -0.2, Quat::IDENTITY),
                joint("RightUpperArm", Some(1), Vec3::X * 0.2, Quat::IDENTITY),
                joint("LeftLowerLeg", Some(0), Vec3::Y * -0.5, Quat::IDENTITY),
            ],
        };
        let uav = HumanoidAvatar::auto_map(&unity);
        assert_eq!(uav.bones[HumanoidBone::UpperChest.index()], Some(1));
        assert_eq!(uav.bones[HumanoidBone::Chest.index()], None);
        assert_eq!(uav.bones[HumanoidBone::LeftUpperArm.index()], Some(2));
        assert_eq!(uav.bones[HumanoidBone::RightUpperArm.index()], Some(3));
        assert_eq!(uav.bones[HumanoidBone::LeftLowerLeg.index()], Some(4));
    }

    #[test]
    fn identity_and_cross_skeleton_retarget_match_expectations() {
        let src = simple_humanoid("", 1.0, Quat::IDENTITY);
        let dst = simple_humanoid("", 2.0, Quat::from_rotation_z(-FRAC_PI_2));
        let src_av = HumanoidAvatar::auto_map(&src);
        let dst_av = HumanoidAvatar::auto_map(&dst);

        let src_rest: Vec<JointPose> = src.joints.iter().map(|j| j.rest_pose).collect();
        let mut out = vec![JointPose::default(); dst.joints.len()];
        retarget_pose(&src, &src_av, &src_rest, &dst, &dst_av, &mut out);
        for (i, pose) in out.iter().enumerate() {
            assert!(pose.translation.abs_diff_eq(dst.joints[i].rest_pose.translation, 1e-5));
            assert!(pose.rotation.abs_diff_eq(dst.joints[i].rest_pose.rotation, 1e-5));
        }

        // Lift hips by +0.1 on src (1.0 -> 2.0 height ratio => +0.2 on dst), rotate LeftArm +90 deg Z.
        let mut anim = src_rest.clone();
        anim[0].translation.y += 0.1;
        anim[3].rotation = Quat::from_rotation_z(FRAC_PI_2);
        retarget_pose(&src, &src_av, &anim, &dst, &dst_av, &mut out);
        assert!((out[0].translation.y - 2.2).abs() < 1e-5);
        let (_, dst_rot) = compute_model_space(&dst, &out);
        // Delta (+90Z) * dst rest (-90Z) = identity in model space.
        assert!(dst_rot[3].abs_diff_eq(Quat::IDENTITY, 1e-5));
    }

    #[test]
    fn retarget_clip_produces_valid_target_tracks_and_preserves_morphs() {
        let src = simple_humanoid("", 1.0, Quat::IDENTITY);
        let dst = simple_humanoid("", 2.0, Quat::from_rotation_y(FRAC_PI_2));
        let src_av = HumanoidAvatar::auto_map(&src);
        let dst_av = HumanoidAvatar::auto_map(&dst);
        let mut clip = AnimationClip {
            name: "Wave".into(),
            duration: 1.0,
            looping: false,
            tracks: vec![JointTrack::from_poses(
                3,
                vec![0.0, 1.0],
                vec![JointPose::default(), JointPose { rotation: Quat::from_rotation_z(FRAC_PI_2), ..Default::default() }],
            )],
            morph_tracks: vec![crate::morph::MorphWeightTrack {
                target_index: 0,
                channel: crate::clip::JointChannel { mode: crate::clip::CurveInterpMode::Linear, keys: vec![(0.0, 0.0), (1.0, 1.0)] },
            }],
        };
        clip.tracks.push(JointTrack::from_poses(0, vec![0.0, 1.0], vec![
            JointPose { translation: Vec3::Y, ..Default::default() },
            JointPose { translation: Vec3::Y * 1.25, ..Default::default() },
        ]));
        let out_clip = retarget_clip(&clip, &src, &src_av, &dst, &dst_av);
        assert_eq!(out_clip.morph_tracks.len(), 1);
        assert_eq!(out_clip.tracks.len(), dst_av.mapped_count());
        let mut poses: Vec<JointPose> = dst.joints.iter().map(|j| j.rest_pose).collect();
        out_clip.sample_into(1.0, &mut poses);
        assert!((poses[0].translation.y - 2.5).abs() < 1e-4);
    }
}
