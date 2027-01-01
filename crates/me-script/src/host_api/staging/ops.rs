//! Staged script write operations and their world commit dispatch.

use super::{EntitySnapshot, ScriptHostAdapter, World};
use crate::canvas_sibling_order::MoveSibling;
use crate::host_api::{
    CanvasControlCommand, CanvasGroupWrite, ScriptRuntimeCommand, SortingGroupWrite,
};
use crate::runtime_api::{ScriptCanvasInputClaim, ScriptGameInput};
use crate::scene_switch::SceneSessionValues;
use crate::{ScriptCanvasLayoutSource, ScriptImageFillPatch};
use bevy_ecs::prelude::Entity;
use me_ecs::{LocalTransform, SceneActive};

pub(crate) enum StagedOp {
    #[cfg(not(target_arch = "wasm32"))]
    AndroidPermissionRequest(String),
    #[cfg(not(target_arch = "wasm32"))]
    FramePacing(me_project::frame_pacing::ProjectFramePacing),
    #[cfg(not(target_arch = "wasm32"))]
    QualityLevel(usize),
    Mail(crate::mailbox::Command, crate::mailbox::CallbackScope, Option<crate::mailbox::CallbackChange>),
    TimeScale(f32),
    EmitParticles2D(Entity, me_vfx::ParticleScriptEmitTarget2D, u32),
    ParticlePlayback3D(Entity, me_vfx::ParticlePlayback3D),
    ResizeRenderTexture(crate::RenderTextureIdentifier, [u32; 2]),
    Locale(String),
    LocalizationDiagnostic(Box<crate::localization_api::Resolution>),
    LocalizedText(Entity, crate::localization_api::BindingWrite),
    SortingGroup(Entity, SortingGroupWrite),
    CanvasGroup(Entity, CanvasGroupWrite),
    MoveSibling(MoveSibling),
    CanvasDrag(Entity, crate::ScriptCanvasDragWrite),
    ImageFill(Entity, ScriptImageFillPatch),
    Position(Entity, [f32; 3]),
    AnchoredPosition(Entity, [f32; 2]),
    FixedRect(Entity, crate::ScriptFixedRect),
    RectRotation(Entity, f32),
    Transform(Entity, LocalTransform),
    Text(Entity, String),
    SpriteOrder(Entity, i32),
    SpriteColor(Entity, [f32; 4]),
    Active(Entity, bool),
    Canvas(Entity, CanvasControlCommand, bool),
    #[cfg(not(target_arch = "wasm32"))]
    VirtualList(Entity, crate::virtual_list_api::VirtualListCommand),
    ScrollRect(crate::ScriptScrollRectBinding, [f64; 2]),
    Runtime(Entity, ScriptRuntimeCommand),
    Audio(crate::ScriptAudioCommand),
    #[cfg(target_arch = "wasm32")]
    WebOneShot2D(Entity, f32),
    RequestSceneSwitch(crate::SceneSwitchTarget),
    SceneSession(SceneSessionValues),
    #[cfg(not(target_arch = "wasm32"))]
    RuntimeEntity(crate::host_api::runtime_entities::RuntimeEntityCommand),
    SetBlackboardValue {
        entity: Entity,
        key: String,
        value: Option<crate::ScriptBlackboardValue>,
    },
    EmitAiNoise {
        source: Option<Entity>,
        position: [f32; 3],
        radius: f32,
        loudness: f32,
        team_id: u32,
    },
    ClearBehaviorActions {
        entity: Entity,
    },
    SetVehicleInput {
        entity: Entity,
        input: crate::ScriptVehicleInput,
    },
    SetClothWind {
        entity: Entity,
        wind: [f32; 3],
        turbulence: Option<f32>,
    },
    AddSoftBodyImpulse {
        entity: Entity,
        impulse: [f32; 3],
    },
    NetHost {
        port: u16,
    },
    NetConnect {
        addr: String,
    },
    NetDisconnect,
    NetSendRpc {
        entity: Entity,
        method: String,
        payload: String,
        target: String,
    },
    ClearNetRpcs {
        entity: Option<Entity>,
    },
    NetSetProp {
        entity: Entity,
        key: String,
        value: Option<crate::ScriptNetPropValue>,
    },
    NetSubmitInput {
        move_axis: [f32; 3],
        look_yaw: f32,
        buttons: u32,
    },
    DlcMountPak {
        id: String,
        rel_path: String,
        expected_blake3: Option<String>,
        priority: i32,
    },
    DlcUnmount {
        id: String,
    },
}

impl StagedOp {
    pub(in crate::host_api) fn target(&self) -> Option<Entity> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::AndroidPermissionRequest(_) | Self::FramePacing(_) | Self::QualityLevel(_) => None,
            Self::MoveSibling(command) => Some(command.target),
            #[cfg(not(target_arch = "wasm32"))]
            Self::VirtualList(entity, _) => Some(*entity),
            Self::ScrollRect(binding, _) => Some(binding.owner),
            Self::AnchoredPosition(entity, _) | Self::FixedRect(entity, _) | Self::RectRotation(entity, _) => Some(*entity),
            Self::LocalizedText(entity, _) | Self::SortingGroup(entity, _) | Self::CanvasGroup(entity, _) | Self::CanvasDrag(entity, _) | Self::ImageFill(entity, _) | Self::Position(entity, _) | Self::Transform(entity, _) | Self::Text(entity, _)
            | Self::SpriteOrder(entity, _) | Self::SpriteColor(entity, _) | Self::Active(entity, _) | Self::Canvas(entity, _, _) | Self::Runtime(entity, _)
            | Self::EmitParticles2D(entity, ..) | Self::ParticlePlayback3D(entity, _) => Some(*entity),
            Self::Audio(_) | Self::Mail(..) | Self::TimeScale(_) => None,
            #[cfg(not(target_arch = "wasm32"))]
            Self::RuntimeEntity(_) => None,
            #[cfg(target_arch = "wasm32")]
            Self::WebOneShot2D(..) => None,
            Self::SceneSession(_) | Self::RequestSceneSwitch(_) | Self::Locale(_) | Self::LocalizationDiagnostic(_) | Self::ResizeRenderTexture(..) => None,
            Self::SetBlackboardValue { entity, .. }
            | Self::ClearBehaviorActions { entity }
            | Self::SetVehicleInput { entity, .. }
            | Self::SetClothWind { entity, .. }
            | Self::AddSoftBodyImpulse { entity, .. }
            | Self::NetSendRpc { entity, .. }
            | Self::NetSetProp { entity, .. } => Some(*entity),
            Self::ClearNetRpcs { entity } => *entity,
            Self::EmitAiNoise { .. }
            | Self::NetHost { .. }
            | Self::NetConnect { .. }
            | Self::NetDisconnect
            | Self::NetSubmitInput { .. }
            | Self::DlcMountPak { .. }
            | Self::DlcUnmount { .. } => None,
        }
    }

    pub(in crate::host_api) fn commit(self, world: &mut World, adapter: &dyn ScriptHostAdapter, snapshot: Option<&mut EntitySnapshot>, layout_changed: Option<&mut bool>) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::AndroidPermissionRequest(name) => {
                if let Some(runtime) = world.get_resource::<crate::android_permission_api::AndroidPermissionRuntime>() { runtime.request(&name); }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::FramePacing(_) => unreachable!("frame pacing writes update the callback snapshot"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::QualityLevel(_) => unreachable!("quality level writes update the callback snapshot"),
            Self::Mail(command, scope, change) => {
                use crate::mailbox::{CallbackChange, Mailbox};
                if world.get_resource_mut::<Mailbox>().is_some_and(|mut mailbox| mailbox.commit(command))
                    && let (Some(callbacks), Some(change)) = (scope.upgrade(), change)
                {
                    match change {
                        CallbackChange::Register(id, owner, callback) => { callbacks.borrow_mut().insert(id, (owner, callback)); }
                        CallbackChange::Cancel(id) => { callbacks.borrow_mut().remove(&id); }
                    }
                }
            }
            Self::TimeScale(scale) => {
                if let Some(mut time) = world.get_resource_mut::<me_app::Time>() { time.set_time_scale(scale); }
            }
            Self::EmitParticles2D(entity, target, count) => adapter.commit_particle_emit_2d(world, entity, target, count),
            Self::ParticlePlayback3D(entity, command) => me_vfx::queue_particle_playback_3d(world, entity, command),
            Self::MoveSibling(_) => unreachable!("sibling moves update the host snapshot and Canvas layout together"),
            Self::LocalizationDiagnostic(result) => {
                if let Some(mut runtime) = world.get_resource_mut::<crate::localization_api::LocalizationRuntime>() { runtime.warn(&result); }
            }
            Self::Locale(_) => unreachable!("locale writes update the callback snapshot"),
            Self::SceneSession(_) => unreachable!("scene session writes update the callback snapshot"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::RuntimeEntity(command) => world.resource_mut::<crate::host_api::runtime_entities::RuntimeEntityQueue>().operations.push(command),
            Self::LocalizedText(entity, write) => {
                if adapter.apply_localized_text(world, entity, write) && let Some(changed) = layout_changed { *changed = true; }
            }
            Self::Audio(command) => adapter.apply_audio_command(world, command),
            #[cfg(target_arch = "wasm32")]
            Self::WebOneShot2D(entity, volume_scale) => adapter.apply_web_one_shot_2d(world, entity, volume_scale),
            Self::RequestSceneSwitch(address) => {
                if let Some(mut queue) = world.get_resource_mut::<crate::SceneSwitchQueue>() { queue.request(address); }
            }
            Self::SortingGroup(entity, write) => {
                if adapter.apply_sorting_group(world, entity, write) != Some(false) && let Some(snapshot) = snapshot {
                    snapshot.sorting_group = adapter.get_sorting_group(world, entity);
                }
            }
            Self::CanvasGroup(..) => unreachable!("CanvasGroup writes need the full commit outcome"),
            Self::CanvasDrag(entity, write) => {
                if adapter.apply_canvas_drag(world, entity, write) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot {
                        snapshot.drag_source = adapter.get_drag_source(world, entity);
                        snapshot.drop_zone = adapter.get_drop_zone(world, entity);
                    }
                }
            }
            Self::ImageFill(entity, patch) => {
                if adapter.apply_image_fill(world, entity, patch) == Some(true) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.image_fill = adapter.get_image_fill(world, entity); }
                }
            }
            Self::AnchoredPosition(entity, position) => {
                if adapter.set_anchored_position(world, entity, position) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.anchored_position = Some(position); }
                }
            }
            Self::FixedRect(entity, value) => {
                if adapter.set_fixed_rect(world, entity, value) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.fixed_rect = Some(value); }
                }
            }
            Self::RectRotation(entity, degrees) => {
                if adapter.set_rect_rotation(world, entity, degrees) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.rect_rotation = Some(degrees); }
                }
            }
            Self::Position(entity, position) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    if let Some(changed) = layout_changed { *changed |= transform.translation != position; }
                    transform.translation = position;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(*transform); }
                }
            }
            Self::Transform(entity, value) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    if let Some(changed) = layout_changed { *changed |= *transform != value; }
                    *transform = value;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(value); }
                }
            }
            Self::Text(entity, value) => {
                let before = layout_changed.as_ref().and_then(|_| adapter.get_text(world, entity)).map(str::to_owned);
                let was_localized = layout_changed.is_some() && adapter.localization_enabled(world, entity);
                adapter.set_text(world, entity, value);
                if snapshot.is_some() || layout_changed.is_some() {
                    let text = adapter.get_text(world, entity);
                    if let Some(changed) = layout_changed { *changed |= was_localized || before.as_deref() != text; }
                    if let Some(snapshot) = snapshot { snapshot.text = text.map(str::to_owned); }
                }
            }
            Self::SpriteOrder(entity, value) => {
                adapter.set_sprite_order(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.sprite_order = adapter.get_sprite_order(world, entity); }
            }
            Self::SpriteColor(entity, value) => {
                adapter.set_sprite_color(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.sprite_color = adapter.get_sprite_color(world, entity); }
            }
            Self::Runtime(entity, command) => match command {
                ScriptRuntimeCommand::PointerLock(enabled) => {
                    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.pointer_lock = enabled; }
                }
                ScriptRuntimeCommand::GamepadVibration(command) => {
                    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.queue_gamepad_vibration(command); }
                }
                ScriptRuntimeCommand::GizmoLine(line) => {
                    if let Some(mut gizmos) = world.get_resource_mut::<crate::ScriptSceneGizmos>() { gizmos.push(line); }
                }
                ScriptRuntimeCommand::ConsumeCanvasInput => {
                    if let Some(mut claim) = world.get_resource_mut::<ScriptCanvasInputClaim>() { claim.0 = true; }
                }
                command @ ScriptRuntimeCommand::Joint3D(joint) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        use crate::joints_3d_extended::ScriptJoint3DKind;
                        match joint.kind() {
                            ScriptJoint3DKind::Fixed => snapshot.fixed_joint_3d = adapter.get_fixed_joint_3d(world, entity).map(Box::new),
                            ScriptJoint3DKind::Hinge => snapshot.hinge_joint_3d = adapter.get_hinge_joint_3d(world, entity).map(Box::new),
                            ScriptJoint3DKind::Distance => snapshot.distance_joint_3d = adapter.get_distance_joint_3d(world, entity).map(Box::new),
                            ScriptJoint3DKind::Spring => snapshot.spring_joint_3d = adapter.get_spring_joint_3d(world, entity).map(Box::new),
                            ScriptJoint3DKind::Prismatic => snapshot.prismatic_joint_3d = adapter.get_prismatic_joint_3d(world, entity).map(Box::new),
                            ScriptJoint3DKind::Configurable => snapshot.configurable_joint_3d = adapter.get_configurable_joint_3d(world, entity).map(Box::new),
                        }
                    }
                }
                command @ ScriptRuntimeCommand::Joint2DExtended(joint) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        use crate::joints_2d_extended::ScriptJoint2DExtendedKind;
                        match joint.kind() {
                            ScriptJoint2DExtendedKind::Distance => snapshot.distance_joint_2d = adapter.get_distance_joint_2d(world, entity).map(Box::new),
                            ScriptJoint2DExtendedKind::Spring => snapshot.spring_joint_2d = adapter.get_spring_joint_2d(world, entity).map(Box::new),
                            ScriptJoint2DExtendedKind::Prismatic => snapshot.prismatic_joint_2d = adapter.get_prismatic_joint_2d(world, entity).map(Box::new),
                        }
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                command @ (ScriptRuntimeCommand::JointBody2D { fixed, .. } | ScriptRuntimeCommand::JointCollision2D { fixed, .. }) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if fixed { snapshot.fixed_joint = adapter.get_fixed_joint_2d(world, entity).map(Box::new); }
                        else { snapshot.hinge_joint = adapter.get_hinge_joint_2d(world, entity).map(Box::new); }
                    }
                }
                #[cfg(feature = "navigation")]
                command @ (ScriptRuntimeCommand::SetAgentDestination3D { .. } | ScriptRuntimeCommand::SetAgentAvoidance3D(_) | ScriptRuntimeCommand::StopAgent3D) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot { snapshot.nav_agent = adapter.navigation_agent(world, entity); }
                }
                #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
                command @ (ScriptRuntimeCommand::SetAgentAreaMask3D(_) | ScriptRuntimeCommand::SetAgentAreaCost3D { .. }) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot { snapshot.nav_agent_area_filter = adapter.navigation_agent_area_filter(world, entity).map(Box::new); }
                }
                #[cfg(not(feature = "navigation"))]
                command @ ScriptRuntimeCommand::StopAgent3D => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot { snapshot.nav_agent = adapter.navigation_agent(world, entity); }
                }
                command => {
                    use ScriptRuntimeCommand::*;
                    let refresh_motion = matches!(command, BodyVelocity2D(_) | BodyFrozen2D(_) | AddImpulse2D(_));
                    let refresh_fixed = matches!(command, FixedJointEnabled(_) | FixedJointConnectedBody(_));
                    let refresh_mask = matches!(command, CollisionMask3D(_));
                    let refresh_image_color = matches!(command, ImageColor(_));
                    let refresh_button = matches!(command, ButtonInteractable(_));
                    let refresh_mesh_renderer = matches!(command, MeshRendererEnabled(_));
                    let refresh_material_color = matches!(command, Material(crate::ScriptMaterialCommand::BaseColor(_)));
                    let refresh_ui = matches!(command, Ui(_));
                    let refresh_text_color = matches!(command, TextColor(_));
                    let refresh_animation = matches!(command, ReplayAnimation | ReplayAnimationTracked(_));
                    let refresh_hinge = matches!(command, HingeJointEnabled(_) | HingeJointLimits { .. } | HingeJointMotor { .. });
                    // The adapter has no change query for these commands. Refresh conservatively.
                    if let Some(changed) = layout_changed {
                        *changed |= matches!(command, ButtonInteractable(_) | TextColor(_) | ImageColor(_) | ImageSprite(_) | GridColumns(_) | GridSpacing(_) | CanvasInputEnabled(_) | CanvasModal(_) | CanvasFocus(_) | Ui(_));
                    }
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if refresh_mask { snapshot.collision_mask_3d = adapter.get_collision_mask_3d(world, entity); }
                        if refresh_image_color { snapshot.image_color = adapter.get_image_color(world, entity); }
                        if refresh_button { snapshot.button_interactable = adapter.get_button_interactable(world, entity); }
                        if refresh_mesh_renderer { snapshot.mesh_renderer_enabled = adapter.get_mesh_renderer_enabled(world, entity); }
                        if refresh_material_color { snapshot.material_base_color = adapter.get_material_base_color(world, entity); }
                        if refresh_ui { snapshot.ui = adapter.get_ui_snapshot(world, entity).map(Box::new); }
                        if refresh_text_color { snapshot.text_color = adapter.get_text_color(world, entity); }
                        if refresh_animation { snapshot.animation = adapter.get_animation_run(world, entity); }
                        if refresh_motion { snapshot.body_motion = adapter.get_body_motion_2d(world, entity); }
                        if refresh_fixed { snapshot.fixed_joint = adapter.get_fixed_joint_2d(world, entity).map(Box::new); }
                        if refresh_hinge { snapshot.hinge_joint = adapter.get_hinge_joint_2d(world, entity).map(Box::new); }
                    }
                }
            },
            Self::ScrollRect(binding, value) => {
                let changed = world.get_resource::<ScriptCanvasLayoutSource>().cloned()
                    .is_some_and(|source| source.commit_scroll(world, binding, value));
                if let Some(layout_changed) = layout_changed { *layout_changed |= changed; }
            }
            Self::Canvas(..) => unreachable!("canvas writes need the full snapshot and event queue"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::VirtualList(..) => unreachable!("virtual list writes need the Canvas callback cause"),
            Self::ResizeRenderTexture(target, size) => world.get_resource_or_init::<crate::RenderTextureResizes>().0.push((target, size)),
            Self::Active(entity, value) => {
                if let Ok(mut target) = world.get_entity_mut(entity) {
                    if let Some(mut active) = target.get_mut::<SceneActive>() {
                        if active.0 == value { return false; }
                        active.0 = value;
                    } else if value {
                        return false;
                    } else {
                        target.insert(SceneActive(value));
                    }
                    if !value { adapter.entity_deactivated(world, entity); }
                    return true;
                }
            }
            Self::SetBlackboardValue { entity, key, value } => {
                let _ = adapter.set_blackboard_value(world, entity, &key, value);
            }
            Self::EmitAiNoise { source, position, radius, loudness, team_id } => {
                let _ = adapter.emit_ai_noise(world, source, position, radius, loudness, team_id);
            }
            Self::ClearBehaviorActions { entity } => {
                let _ = adapter.clear_behavior_actions(world, entity);
            }
            Self::SetVehicleInput { entity, input } => {
                let _ = adapter.set_vehicle_input(world, entity, input);
            }
            Self::SetClothWind { entity, wind, turbulence } => {
                let _ = adapter.set_cloth_wind(world, entity, wind, turbulence);
            }
            Self::AddSoftBodyImpulse { entity, impulse } => {
                let _ = adapter.add_soft_body_impulse(world, entity, impulse);
            }
            Self::NetHost { port } => {
                let _ = adapter.net_host(world, port);
            }
            Self::NetConnect { addr } => {
                let _ = adapter.net_connect(world, &addr);
            }
            Self::NetDisconnect => {
                let _ = adapter.net_disconnect(world);
            }
            Self::NetSendRpc { entity, method, payload, target } => {
                let _ = adapter.net_send_rpc(world, entity, &method, &payload, &target);
            }
            Self::ClearNetRpcs { entity } => {
                let _ = adapter.clear_net_rpcs(world, entity);
            }
            Self::NetSetProp { entity, key, value } => {
                let _ = adapter.net_set_prop(world, entity, &key, value);
            }
            Self::NetSubmitInput { move_axis, look_yaw, buttons } => {
                let _ = adapter.net_submit_input(world, move_axis, look_yaw, buttons);
            }
            Self::DlcMountPak { id, rel_path, expected_blake3, priority } => {
                let _ = adapter.dlc_mount_pak(world, &id, &rel_path, expected_blake3.as_deref(), priority);
            }
            Self::DlcUnmount { id } => {
                let _ = adapter.dlc_unmount(world, &id);
            }
        }
        false
    }
}
