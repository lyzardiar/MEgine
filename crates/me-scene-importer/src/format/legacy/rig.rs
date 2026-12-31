//! Frozen v106 3D rig layout before rig constraints and foot grounding IK.

use rkyv::{Archive, Deserialize};

/// 3D rig layout embedded in scene archives v98 through v106.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
pub(in crate::format) struct SerializedRig3DV106 {
    pub(in crate::format) layers: Vec<me_scene::RigLayer3D>,
    pub(in crate::format) root_motion: Option<me_scene::RigRootMotion3D>,
    pub(in crate::format) two_bone_ik: Option<me_scene::RigTwoBoneIk3D>,
}

impl From<SerializedRig3DV106> for me_scene::SerializedRig3D {
    fn from(rig: SerializedRig3DV106) -> Self {
        Self {
            layers: rig.layers,
            root_motion: rig.root_motion,
            two_bone_ik: rig.two_bone_ik,
            constraints: Vec::new(),
            foot_ik: None,
        }
    }
}
