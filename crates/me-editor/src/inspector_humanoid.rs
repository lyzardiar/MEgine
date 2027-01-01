//! Inspector UI and TransactionLog actions for `HumanoidAvatar3D` bone mapping.

use crate::insp_widgets::{component_header, prop_row, section_body};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_anim::{HumanoidAvatar, HumanoidBone, Skeleton};
use me_app::App;
use me_ecs::Entity;
use me_scene::{HumanoidAvatar3D, SceneOp, TransactionBatch, build_avatar};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) const FOLD_ID: &str = "Fold_HumanoidAvatar3D";
pub(crate) const AUTO_MAP_BTN: &str = "Btn_Humanoid_AutoMap";
pub(crate) const REMOVE_BTN: &str = "Btn_Humanoid_Remove";

/// Commits an updated `HumanoidAvatar3D` component through the scene transaction log.
pub(crate) fn set_humanoid_avatar(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    avatar: Option<HumanoidAvatar3D>,
    label: &str,
) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return false;
    }
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: label.into(),
                ops: vec![SceneOp::SetHumanoidAvatar3D {
                    entity_bits: entity.to_bits(),
                    avatar: avatar.map(Box::new),
                }],
            },
        )
        .is_some()
}

/// Runs `HumanoidAvatar::auto_map` on `skeleton` and builds a serializable `HumanoidAvatar3D`.
pub(crate) fn auto_map_from_skeleton(skeleton: &Skeleton) -> HumanoidAvatar3D {
    let mapped = HumanoidAvatar::auto_map(skeleton);
    let mut bone_names = Vec::new();
    for bone in HumanoidBone::ALL {
        if let Some(joint_idx) = mapped.bones[bone.index()]
            && let Some(joint) = skeleton.joints.get(joint_idx)
        {
            bone_names.push((bone, joint.name.clone()));
        }
    }
    HumanoidAvatar3D {
        auto_mapped: true,
        bone_names,
        source_model_guid: None,
        source_model_path: String::new(),
    }
}

pub(crate) fn build(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    entity: Entity,
) {
    let skeleton = app.world.get::<Skeleton>(entity);
    let avatar = app.world.get::<HumanoidAvatar3D>(entity);
    if skeleton.is_none() && avatar.is_none() {
        return;
    }
    let open = !state.canvas_fields_folded.contains(FOLD_ID);
    component_header(
        tree,
        state,
        parent,
        FOLD_ID,
        Some((ic::ACTIVITY, pk::IC_ANIM)),
        "Humanoid Avatar",
        open,
        Some(("CompMenu_HumanoidAvatar3D", ic::MORE_VERTICAL)),
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspHumanoidAvatarBody");
    tree.add_child(parent, sec);

    let (mapped_count, hips_height, status_text, status_color) = match (skeleton, avatar) {
        (Some(skel), Some(av)) => {
            let runtime = build_avatar(av, skel);
            let valid = runtime.is_valid();
            (
                runtime.mapped_count(),
                Some(runtime.hips_height),
                if valid {
                    if av.auto_mapped { "Mapped (Auto)" } else { "Mapped (Manual)" }
                } else {
                    "Missing Hips"
                },
                if valid { pk::INFO } else { pk::WARN },
            )
        }
        (Some(_), None) => (0, None, "Unmapped", pk::MUTED),
        (None, Some(av)) => (av.bone_names.len(), None, "No Skeleton", pk::WARN),
        (None, None) => unreachable!(),
    };

    let bones_row = prop_row(tree, sec, "HumanoidBonesRow", "Mapped Bones");
    let bones_lbl = kit::text_grow(
        tree,
        "HumanoidBonesVal",
        &format!("{mapped_count} / {} bones", HumanoidBone::COUNT),
        11.5,
        pk::HI,
        FontKind::Sans,
    );
    tree.add_child(bones_row, bones_lbl);

    let hips_row = prop_row(tree, sec, "HumanoidHipsRow", "Hips Height");
    let hips_text = hips_height.map_or_else(|| "—".into(), |h| format!("{h:.3} m"));
    let hips_lbl = kit::text_grow(tree, "HumanoidHipsVal", &hips_text, 11.5, pk::HI, FontKind::Mono);
    tree.add_child(hips_row, hips_lbl);

    let status_row = prop_row(tree, sec, "HumanoidStatusRow", "Status");
    let status_lbl = kit::text_grow(tree, "HumanoidStatusVal", status_text, 11.5, status_color, FontKind::Sans);
    tree.add_child(status_row, status_lbl);

    let actions = kit::row(tree, "HumanoidActions", 24.0, 6.0, [0.0; 2]);
    tree.add_child(sec, actions);
    if skeleton.is_some() {
        let auto_btn = kit::text_btn(
            tree,
            state,
            AUTO_MAP_BTN,
            None,
            "Auto-Map",
            false,
            22.0,
            true,
            false,
            pk::PINK,
        );
        tree.add_child(actions, auto_btn);
    }
    if avatar.is_some() {
        let remove_btn = kit::text_btn(
            tree,
            state,
            REMOVE_BTN,
            None,
            "Remove",
            false,
            22.0,
            true,
            false,
            pk::MUTED,
        );
        tree.add_child(actions, remove_btn);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD_ID {
        if !state.canvas_fields_folded.remove(FOLD_ID) {
            state.canvas_fields_folded.insert(FOLD_ID);
        }
        return true;
    }
    if !matches!(name, AUTO_MAP_BTN | REMOVE_BTN) {
        return false;
    }
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    if name == REMOVE_BTN {
        if app.world.get::<HumanoidAvatar3D>(entity).is_some() {
            set_humanoid_avatar(state, app, entity, None, "Remove Humanoid Avatar");
        }
        return true;
    }
    let Some(skeleton) = app.world.get::<Skeleton>(entity).cloned() else {
        state.status_message = "Humanoid auto-map requires a Skeleton component".into();
        return true;
    };
    let avatar = auto_map_from_skeleton(&skeleton);
    let count = avatar.bone_names.len();
    if set_humanoid_avatar(state, app, entity, Some(avatar), "Auto-Map Humanoid Avatar") {
        state.status_message = format!("Auto-mapped {count} / {} humanoid bones", HumanoidBone::COUNT);
    }
    true
}
