//! Prefab override anchors for the Sprite IK and skinning Inspectors.

pub(super) const SOLVERS: &str = "sprite_ik_2d.solvers";
pub(super) const FIELDS: &[(&str, &[&str])] = &[
    ("sprite_ik_2d.enabled", &["Chk_Ik2dEnabled"]),
    ("sprite_ik_2d.weight", &["Input_IkGlobalWeight", "Slider_IkGlobalWeight", "Input_IkGlobalWeight::readOnly"]),
    (SOLVERS, &["Btn_IkAddChain", "Btn_IkFromTip"]),
    ("sprite_skin_2d.enabled", &["Chk_Skin2dEnabled", "Chk_Skin2dEnabled::readonly"]),
    ("sprite_skin_2d.binding", &["Slot_Skin2dRig", "SkinSwapMode", "SkinSwapGroupRoot", "SkinSwapCategory", "SkinSwapAuthorPart"]),
    ("shared_sprite_skeleton_2d.library", &["SkinSwapLibrary"]),
];

// Match only serialized chain edits. Display toggles, foldouts and selection are editor state.
pub(super) fn solver_control(name: &str) -> bool {
    let Some((prefix, id)) = name.rsplit_once('_') else { return false; };
    id.parse::<u32>().is_ok() && matches!(prefix,
        "Chk_IkChainEnabled" | "Input_IkChainName" | "Btn_IkChainUp" | "Btn_IkChainDown" | "Btn_IkChainDelete"
        | "Pick_IkRootJoint" | "Pick_IkMidJoint" | "Pick_IkTipJoint" | "Pick_IkMirrorMode" | "Slot_IkTarget"
        | "Btn_IkEffModeJoint" | "Btn_IkEffModeOffset" | "Input_IkOffsetX" | "Input_IkOffsetY" | "Btn_IkResetOffsetUnitX"
        | "Btn_IkClearTarget" | "Btn_IkCreateTarget" | "Seg_IkBendCcw" | "Seg_IkBendCw" | "Btn_IkFlipBend"
        | "Chk_IkConstrainRot" | "Input_IkChainWeight" | "Slider_IkChainWeight")
}
