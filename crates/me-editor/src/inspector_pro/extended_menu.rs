//! Routing and Reset/Remove/Copy-Path handlers for the 24 Wave 2C `CompMenu_*` triggers.

use crate::inspector_actions::components;
use crate::state::{CompKind, EditorState};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch};

/// Map any of the 23 additional Wave 2C `CompMenu_*` triggers (plus `CompMenu_Decal`) to `CompKind`.
pub(crate) fn comp_from_trigger(name: &str) -> Option<CompKind> {
    Some(match name {
        "CompMenu_Decal" | "Fold_DecalProjector" => CompKind::Decal,
        "CompMenu_AdvancedPbr3D" | "Fold_AdvancedPbr3D" => CompKind::AdvancedPbr3D,
        "CompMenu_ReflectionProbe3D" | "Fold_ReflectionProbe3D" => CompKind::ReflectionProbe3D,
        "CompMenu_PostProcessVolume3D" | "Fold_PostProcessVolume3D" => CompKind::PostProcessVolume3D,
        "CompMenu_VirtualCamera2D" | "Virtual2D_Fold" => CompKind::VirtualCamera2D,
        "CompMenu_AnimationPlayer2D" | "Fold_AnimPlayer2D" => CompKind::AnimationPlayer2D,
        "CompMenu_TimelineDirector" | "Fold_TimelineDirector" => CompKind::TimelineDirector,
        "CompMenu_HumanoidAvatar3D" | "Fold_HumanoidAvatar3D" => CompKind::HumanoidAvatar3D,
        "CompMenu_Tilemap" | "Fold_Tilemap" => CompKind::Tilemap,
        "CompMenu_SpriteSkin2D" | "Fold_SpriteSkin2D" => CompKind::SpriteSkin2D,
        "CompMenu_WaterSurface3D" | "Fold_WaterSurface3D" => CompKind::WaterSurface3D,
        "CompMenu_FoliageSway3D" | "Fold_FoliageSway3D" => CompKind::FoliageSway3D,
        "CompMenu_InstancedFoliage3D" | "Fold_InstancedFoliage3D" => CompKind::InstancedFoliage3D,
        "CompMenu_Terrain3D" | "Fold_Terrain3D" => CompKind::Terrain3D,
        "CompMenu_BakedLightmap3D" | "Fold_BakedLightmap3D" => CompKind::BakedLightmap3D,
        "CompMenu_BehaviorTreeAgent3D" | "Fold_BehaviorTreeAgent3D" => CompKind::BehaviorTreeAgent3D,
        "CompMenu_AiPerception3D" | "Fold_AiPerception3D" => CompKind::AiPerception3D,
        "CompMenu_AiStimulusSource3D" | "Fold_AiStimulusSource3D" => CompKind::AiStimulusSource3D,
        "CompMenu_Vehicle3D" | "Fold_Vehicle3D" => CompKind::Vehicle3D,
        "CompMenu_Cloth3D" | "Fold_Cloth3D" => CompKind::Cloth3D,
        "CompMenu_SoftBody3D" | "Fold_SoftBody3D" => CompKind::SoftBody3D,
        "CompMenu_NetworkObject3D" | "Fold_NetworkObject3D" => CompKind::NetworkObject3D,
        "CompMenu_NetworkTransform3D" | "Fold_NetworkTransform3D" => CompKind::NetworkTransform3D,
        "CompMenu_TilemapCollider2D" | "Fold_TilemapCollider2D" => CompKind::TilemapCollider2D,
        _ => return None,
    })
}

pub(crate) fn is_extended(kind: CompKind) -> bool {
    matches!(
        kind,
        CompKind::Decal
            | CompKind::AdvancedPbr3D
            | CompKind::ReflectionProbe3D
            | CompKind::PostProcessVolume3D
            | CompKind::VirtualCamera2D
            | CompKind::AnimationPlayer2D
            | CompKind::TimelineDirector
            | CompKind::HumanoidAvatar3D
            | CompKind::Tilemap
            | CompKind::SpriteSkin2D
            | CompKind::WaterSurface3D
            | CompKind::FoliageSway3D
            | CompKind::InstancedFoliage3D
            | CompKind::Terrain3D
            | CompKind::BakedLightmap3D
            | CompKind::BehaviorTreeAgent3D
            | CompKind::AiPerception3D
            | CompKind::AiStimulusSource3D
            | CompKind::Vehicle3D
            | CompKind::Cloth3D
            | CompKind::SoftBody3D
            | CompKind::NetworkObject3D
            | CompKind::NetworkTransform3D
            | CompKind::TilemapCollider2D
    )
}

pub(crate) fn has_component(world: &World, entity: Entity, kind: CompKind) -> bool {
    match kind {
        CompKind::Decal => world.get::<me_render::DecalProjector>(entity).is_some(),
        CompKind::AdvancedPbr3D => world.get::<me_render::AdvancedPbr3D>(entity).is_some(),
        CompKind::ReflectionProbe3D => world.get::<me_render::ReflectionProbe3D>(entity).is_some(),
        CompKind::PostProcessVolume3D => world.get::<me_render::PostProcessVolume3D>(entity).is_some(),
        CompKind::VirtualCamera2D => world.get::<me_render::VirtualCamera2D>(entity).is_some(),
        CompKind::AnimationPlayer2D => world.get::<me_scene::AnimationPlayer2D>(entity).is_some(),
        CompKind::TimelineDirector => world.get::<me_scene::TimelineDirector>(entity).is_some(),
        CompKind::HumanoidAvatar3D => world.get::<me_scene::HumanoidAvatar3D>(entity).is_some(),
        CompKind::Tilemap => world.get::<me_ecs::tilemap::Tilemap>(entity).is_some(),
        CompKind::SpriteSkin2D => world.get::<me_render::SpriteSkin2D>(entity).is_some(),
        CompKind::WaterSurface3D => world.get::<me_render::WaterSurface3D>(entity).is_some(),
        CompKind::FoliageSway3D => world.get::<me_render::FoliageSway3D>(entity).is_some(),
        CompKind::InstancedFoliage3D => world.get::<me_render::InstancedFoliage3D>(entity).is_some(),
        CompKind::Terrain3D => world.get::<me_render::Terrain3D>(entity).is_some(),
        CompKind::BakedLightmap3D => world.get::<me_render::BakedLightmap3D>(entity).is_some(),
        CompKind::BehaviorTreeAgent3D => world.get::<me_scene::BehaviorTreeAgent3D>(entity).is_some(),
        CompKind::AiPerception3D => world.get::<me_scene::AiPerception3D>(entity).is_some(),
        CompKind::AiStimulusSource3D => world.get::<me_scene::AiStimulusSource3D>(entity).is_some(),
        CompKind::Vehicle3D => world.get::<me_physics::Vehicle3D>(entity).is_some(),
        CompKind::Cloth3D => world.get::<me_physics::Cloth3D>(entity).is_some(),
        CompKind::SoftBody3D => world.get::<me_physics::SoftBody3D>(entity).is_some(),
        CompKind::NetworkObject3D => world.get::<me_scene::NetworkObject3D>(entity).is_some(),
        CompKind::NetworkTransform3D => world.get::<me_scene::NetworkTransform3D>(entity).is_some(),
        CompKind::TilemapCollider2D => world.get::<me_physics::TilemapCollider2D>(entity).is_some(),
        _ => false,
    }
}

pub(crate) fn path_slug(kind: CompKind) -> &'static str {
    match kind {
        CompKind::Transform => "transform",
        CompKind::MeshFilter => "mesh_filter",
        CompKind::MeshRenderer => "mesh_renderer",
        CompKind::Material => "material",
        CompKind::DirectionalLight => "directional_light",
        CompKind::PointLight => "point_light",
        CompKind::SpotLight => "spot_light",
        CompKind::Light2D => "light_2d",
        CompKind::ShadowCaster2D => "shadow_caster_2d",
        CompKind::Camera => "camera",
        CompKind::RigidBody => "rigid_body_3d",
        CompKind::Collider => "collider_3d",
        CompKind::CharacterController3D => "character_controller_3d",
        CompKind::RigidBody2D => "rigid_body_2d",
        CompKind::Collider2D => "collider_2d",
        CompKind::AudioSource => "audio_source",
        CompKind::AudioListener => "audio_listener",
        CompKind::Timeline => "timeline",
        CompKind::Animator => "animator",
        CompKind::Sprite => "sprite",
        CompKind::UiImage => "ui_image",
        CompKind::UiRawImage => "ui_raw_image",
        CompKind::UiText => "ui_text",
        CompKind::UiButton => "ui_button",
        CompKind::UiCanvas => "ui_canvas",
        CompKind::CanvasScaler => "canvas_scaler",
        CompKind::CanvasGroup => "canvas_group",
        CompKind::UiMask => "ui_mask",
        CompKind::LayoutElement => "layout_element",
        CompKind::LayoutGroup => "layout_group",
        CompKind::ContentSizeFitter => "content_size_fitter",
        CompKind::AspectRatioFitter => "aspect_ratio_fitter",
        CompKind::NavSurface3D => "nav_surface_3d",
        CompKind::NavAgent3D => "nav_agent_3d",
        CompKind::NavLink3D => "nav_link_3d",
        CompKind::NavObstacle3D => "nav_obstacle_3d",
        CompKind::Decal => "decal_projector",
        CompKind::AdvancedPbr3D => "advanced_pbr_3d",
        CompKind::ReflectionProbe3D => "reflection_probe_3d",
        CompKind::PostProcessVolume3D => "post_process_volume_3d",
        CompKind::VirtualCamera2D => "virtual_camera_2d",
        CompKind::AnimationPlayer2D => "animation_player_2d",
        CompKind::TimelineDirector => "timeline_director",
        CompKind::HumanoidAvatar3D => "humanoid_avatar_3d",
        CompKind::Tilemap => "tilemap",
        CompKind::SpriteSkin2D => "sprite_skin_2d",
        CompKind::WaterSurface3D => "water_surface_3d",
        CompKind::FoliageSway3D => "foliage_sway_3d",
        CompKind::InstancedFoliage3D => "instanced_foliage_3d",
        CompKind::Terrain3D => "terrain_3d",
        CompKind::BakedLightmap3D => "baked_lightmap_3d",
        CompKind::BehaviorTreeAgent3D => "behavior_tree_agent_3d",
        CompKind::AiPerception3D => "ai_perception_3d",
        CompKind::AiStimulusSource3D => "ai_stimulus_source_3d",
        CompKind::Vehicle3D => "vehicle_3d",
        CompKind::Cloth3D => "cloth_3d",
        CompKind::SoftBody3D => "soft_body_3d",
        CompKind::NetworkObject3D => "network_object_3d",
        CompKind::NetworkTransform3D => "network_transform_3d",
        CompKind::TilemapCollider2D => "tilemap_collider_2d",
        CompKind::GraphicEffect(_) => "graphic_effect",
        CompKind::Standard(_) => "ui_control",
        CompKind::CanvasControl(_) => "canvas_control",
        CompKind::ScriptSlot(_) => "script_slot",
    }
}

/// Handle `CompCtx_Reset` and `CompCtx_Remove` for the 24 extended components.
pub(crate) fn context_action(
    action: &str,
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    kind: CompKind,
) -> bool {
    if !is_extended(kind) || !matches!(action, "CompCtx_Reset" | "CompCtx_Remove") {
        return false;
    }
    let reason = components::blocked(state, app, entity);
    if !reason.is_empty() {
        state.status_message = reason.into();
        return true;
    }
    let remove = action == "CompCtx_Remove";
    let bits = entity.to_bits();
    let label = format!("{} {}", if remove { "Remove" } else { "Reset" }, kind.label());
    match kind {
        CompKind::Decal => {
            let op = SceneOp::SetDecalProjector { entity_bits: bits, decal: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::AdvancedPbr3D => {
            crate::inspector_advanced_pbr::set_advanced_pbr(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::ReflectionProbe3D => {
            let op = SceneOp::SetReflectionProbe { entity_bits: bits, probe: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::PostProcessVolume3D => {
            let op = SceneOp::SetPostProcessVolume3D { entity_bits: bits, volume: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::VirtualCamera2D => {
            if !remove && app.world.get::<me_render::VirtualCamera2D>(entity).is_none() {
                return true;
            }
            let rig = app.world.get::<me_render::VirtualCameraRig2D>(entity).cloned();
            let op = SceneOp::SetVirtualCamera2D { entity_bits: bits, camera: (!remove).then(Default::default), rig };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::AnimationPlayer2D => {
            let edit = CanvasComponentEdit::AnimationPlayer2D((!remove).then(Default::default));
            crate::canvas_ops::edit_components(state, app, entity, &label, [edit]);
        }
        CompKind::TimelineDirector => {
            crate::inspector_timeline_director::set_timeline_director(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::HumanoidAvatar3D => {
            crate::inspector_humanoid::set_humanoid_avatar(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::Tilemap => {
            if remove {
                state.status_message = "Delete the Tilemap entity from Hierarchy to remove Tilemap data.".into();
            } else {
                let op = SceneOp::SetTilemapStyle { entity_bits: bits, style: Default::default() };
                state.commit_tx(app, TransactionBatch { label: "Reset Tilemap Style".into(), ops: vec![op] });
            }
        }
        CompKind::SpriteSkin2D => {
            let op = SceneOp::SetSpriteSkin2D { entity_bits: bits, value: (!remove).then(Default::default) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::WaterSurface3D => {
            crate::inspector_environment_3d::set_water(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::FoliageSway3D => {
            crate::inspector_environment_3d::set_foliage_sway(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::InstancedFoliage3D => {
            crate::inspector_environment_3d::set_instanced_foliage(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::Terrain3D => {
            crate::inspector_terrain_3d::set_terrain(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::BakedLightmap3D => {
            crate::inspector_terrain_3d::set_lightmap(state, app, entity, (!remove).then(Default::default), &label);
        }
        CompKind::BehaviorTreeAgent3D => {
            let op = SceneOp::SetBehaviorTreeAgent3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::AiPerception3D => {
            let op = SceneOp::SetAiPerception3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::AiStimulusSource3D => {
            let op = SceneOp::SetAiStimulusSource3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::Vehicle3D => {
            let op = SceneOp::SetVehicle3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::Cloth3D => {
            let op = SceneOp::SetCloth3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            if state.commit_tx(app, TransactionBatch { label, ops: vec![op] }).is_some() {
                me_scene::sync_cloth_softbody_preview(&mut app.world);
            }
        }
        CompKind::SoftBody3D => {
            let op = SceneOp::SetSoftBody3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            if state.commit_tx(app, TransactionBatch { label, ops: vec![op] }).is_some() {
                me_scene::sync_cloth_softbody_preview(&mut app.world);
            }
        }
        CompKind::NetworkObject3D => {
            let op = SceneOp::SetNetworkObject3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::NetworkTransform3D => {
            let op = SceneOp::SetNetworkTransform3D { entity_bits: bits, value: (!remove).then(|| Box::default()) };
            state.commit_tx(app, TransactionBatch { label, ops: vec![op] });
        }
        CompKind::TilemapCollider2D => {
            let edit = CanvasComponentEdit::TilemapCollider2D((!remove).then(Default::default));
            crate::canvas_ops::edit_components(state, app, entity, &label, [edit]);
        }
        _ => return false,
    }
    state.inspector_pro.bump_cache();
    true
}
