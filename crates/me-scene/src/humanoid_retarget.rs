//! Humanoid avatar metadata component and cross-skeleton clip retargeting helpers.

use bevy_ecs::prelude::Component;
use me_anim::{AnimationClip, AnimatorStateMachine, HumanoidAvatar, HumanoidBone, Skeleton, retarget_clip};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Authored humanoid bone mapping attached to a skinned 3D entity for clip retargeting.
#[derive(
    Component, Clone, Debug, PartialEq, Default, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
#[serde(default)]
pub struct HumanoidAvatar3D {
    pub auto_mapped: bool,
    pub bone_names: Vec<(HumanoidBone, String)>,
    pub source_model_guid: Option<AssetGuid>,
    pub source_model_path: String,
}

impl HumanoidAvatar3D {
    /// Returns true if every bone name entry is non-empty and trimmed cleanly.
    pub fn is_valid(&self) -> bool {
        self.bone_names.iter().all(|(_, name)| !name.trim().is_empty())
    }
}

/// Builds a runtime [`HumanoidAvatar`] bound to `skeleton`.
///
/// Uses `HumanoidAvatar::from_bone_names` when explicit `bone_names` are provided and
/// `auto_mapped` is false; otherwise runs `HumanoidAvatar::auto_map` overlaid with any
/// manual `bone_names` overrides.
pub fn build_avatar(avatar: &HumanoidAvatar3D, skeleton: &Skeleton) -> HumanoidAvatar {
    if !avatar.bone_names.is_empty() && !avatar.auto_mapped {
        return HumanoidAvatar::from_bone_names(skeleton, &avatar.bone_names);
    }
    let mut mapped = HumanoidAvatar::auto_map(skeleton);
    if !avatar.bone_names.is_empty() {
        let mut bones = mapped.bones;
        for (bone, name) in &avatar.bone_names {
            if let Some(idx) = skeleton.joints.iter().position(|j| j.name.eq_ignore_ascii_case(name)) {
                bones[bone.index()] = Some(idx);
            }
        }
        mapped = HumanoidAvatar::from_bone_indices(skeleton, bones);
    }
    mapped
}

/// Retargets `src_clip` from `(src_skeleton, src_avatar)` onto `(dst_skeleton, dst_avatar)`
/// and inserts the resulting clip into `animator`. Returns the inserted clip name.
pub fn retarget_clip_into_animator(
    src_clip: &AnimationClip,
    src_skeleton: &Skeleton,
    src_avatar: &HumanoidAvatar,
    dst_skeleton: &Skeleton,
    dst_avatar: &HumanoidAvatar,
    clip_name: Option<String>,
    animator: &mut AnimatorStateMachine,
) -> Result<String, String> {
    if !src_avatar.is_valid() {
        return Err("source humanoid avatar is missing Hips mapping".into());
    }
    if !dst_avatar.is_valid() {
        return Err("destination humanoid avatar is missing Hips mapping".into());
    }
    let mut retargeted = retarget_clip(src_clip, src_skeleton, src_avatar, dst_skeleton, dst_avatar);
    let final_name = clip_name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| src_clip.name.clone());
    if final_name.trim().is_empty() {
        return Err("retargeted clip name must not be empty".into());
    }
    retargeted.name = final_name.clone();
    animator.add_clip(retargeted);
    Ok(final_name)
}
