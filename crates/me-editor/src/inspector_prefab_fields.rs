//! Bind authored Prefab keys to the Inspector's existing controls.

use super::{base_record, button, label, linked, origin_label, registered_source, resolved, source_record, strip};
use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{EntityRecord, PrefabInstanceNode, prefab_diff::{PrefabFieldId, read_prefab_field}, prefab_instance::RegisteredPrefabVariant, prefab_variant::PrefabVariantOp};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree};
use me_ui::icons::lucide as ic;

use crate::inspector_image_fill::gradient::text as text_gradient;

#[path = "inspector_prefab_fields/authoring_2d.rs"]
pub(super) mod authoring_2d;
#[path = "inspector_prefab_fields/canvas_assets.rs"]
mod canvas_assets;
#[path = "inspector_prefab_fields/sprite_bindings.rs"]
mod sprite_bindings;
#[path = "inspector_prefab_fields/extended_joints.rs"]
mod extended_joints;

pub(super) const COMPONENTS: &[(&str, &str)] = &[
    ("transform", "Transform"), ("rect_transform", "Rect"), ("sprite", "Sprite"), ("ui_canvas", "Canvas"),
    ("ui_shadow", "UiShadow"), ("ui_outline", "UiOutline"), ("ui_raw_image", "UiRawImage"), ("ui_mask", "UiMask"),
    ("canvas_renderer", "CanvasRenderer"),
    ("canvas_scaler", "CanvasScaler"), ("ui_image", "UiImage"), ("ui_text", "UiText"), ("ui_button", "UiButton"),
    ("mesh", "Mesh"), ("advanced_pbr_3d", "AdvancedPbr3D"), ("morph_targets_3d", "MorphTargets3D"), ("humanoid_avatar_3d", "HumanoidAvatar3D"), ("timeline_director", "TimelineDirector"), ("dir_light", "DirLight"), ("point_light", "PointLight"),
    ("spot_light", "SpotLight"), ("camera", "Camera"),
    ("audio_source", "Audio"), ("audio_listener", "AudioLst"),
    ("timeline", "Timeline"), ("animator", "Animator"), ("rig_3d", "Rig3D"),
    ("light_2d", "Light2D"), ("shadow_caster_2d", "ShadowCaster2D"), ("tilemap", "Tilemap"),
    ("grid_2d", "Grid2D"), ("sprite_shape_2d", "SpriteShape2D"),
    ("sprite_ik_2d", "SpriteIk2D"), ("sprite_skin_2d", "SpriteSkin2D"), ("shared_sprite_skeleton_2d", "SkinSwapRoot"),
    ("tilemap_collider_2d", "TilemapCollider2D"), ("layout_group", "LayoutGroup"), ("layout_element", "LayoutElement"),
    ("content_size_fitter", "ContentSizeFitter"), ("ui_toggle_group", "UiToggleGroup"), ("animation_player_2d", "Animation2D"), ("particle_system_2d", "Particle2D"),
    ("ui_navigation", "UiNavigation"), ("ui_canvas_group", "CanvasGroup"), ("ui_slider", "UiSlider"), ("ui_scrollbar", "UiScrollbar"),
    ("aspect_ratio_fitter", "AspectRatioFitter"),
    ("ui_toggle", "UiToggle"), ("ui_dropdown", "UiDropdown"), ("ui_input_field", "UiInputField"), ("ui_scroll_rect", "ScrollRect"), ("ui_rect_mask_2d", "RectMask2D"),
    ("navmesh_surface_3d", "NavSurface3D"), ("navmesh_link_3d", "NavLink3D"), ("navmesh_obstacle_3d", "NavObstacle3D"), ("nav_agent_3d", "NavAgent3D"),
    ("rigid_body_3d", "RigidBody"), ("collider_3d", "Collider"), ("character_controller_3d", "CharacterController3D"),
    ("fixed_joint_3d", "FixedJoint3D"), ("hinge_joint_3d", "HingeJoint3D"),
    ("distance_joint_3d", "DistanceJoint3D"), ("spring_joint_3d", "SpringJoint3D"), ("prismatic_joint_3d", "PrismaticJoint3D"),
    ("configurable_joint_3d", "ConfigurableJoint3D"),
];

const PHYSICS_FIELDS: &[(&str, &[&str])] = &[
    ("rigid_body_3d.enabled", &["Chk_Rb3dEnabled"]), ("rigid_body_3d.kind", &["RbKindPickBtn"]),
    ("rigid_body_3d.gravity_scale", &["Input_Rb3dGravityScale"]), ("rigid_body_3d.linear_damping", &["Input_Rb3dLinDamp"]),
    ("rigid_body_3d.angular_damping", &["Input_Rb3dAngDamp"]), ("rigid_body_3d.linear_velocity", &["Input_Rb3dLinVelX", "Input_Rb3dLinVelY", "Input_Rb3dLinVelZ"]),
    ("rigid_body_3d.angular_velocity", &["Input_Rb3dAngVelX", "Input_Rb3dAngVelY", "Input_Rb3dAngVelZ"]),
    ("rigid_body_3d.lock_rotation", &["Chk_Rb3dLockRotX", "Chk_Rb3dLockRotY", "Chk_Rb3dLockRotZ"]),
    ("rigid_body_3d.ccd_enabled", &["Chk_Rb3dCcd"]), ("rigid_body_3d.can_sleep", &["Chk_Rb3dAllowSleep"]),
    ("collider_3d.enabled", &["Chk_Col3dEnabled"]), ("collider_3d.shape", &["ColShapePickBtn", "Input_Col3dHalfX", "Input_Col3dHalfY", "Input_Col3dHalfZ", "Input_Col3dRadius", "Input_Col3dHalfHeight", "Seg_Col3dCapsuleAxis_X", "Seg_Col3dCapsuleAxis_Y", "Seg_Col3dCapsuleAxis_Z"]),
    ("collider_3d.offset", &["Input_Col3dOffsetX", "Input_Col3dOffsetY", "Input_Col3dOffsetZ"]),
    ("collider_3d.friction", &["Input_Col3dFriction"]), ("collider_3d.restitution", &["Input_Col3dBounce"]),
    ("collider_3d.density", &["Input_Col3dDensity"]), ("collider_3d.is_sensor", &["ColTriggerToggle"]),
    ("collider_3d.collision_mask", &["Col3dMaskBtn"]), ("collider_material_3d.path", &["Btn_Col3dMaterialPick"]),
    ("physics_combine_3d.friction", &["Btn_Col3dCombineFriction"]), ("physics_combine_3d.restitution", &["Btn_Col3dCombineRestitution"]),
    ("fixed_joint_2d.enabled", &["P2FixedEnabled"]), ("fixed_joint_2d.connected_body", &["P2FixedBodyPick"]),
    ("fixed_joint_2d.collide_connected", &["P2FixedCollide"]), ("fixed_joint_2d.auto_configure_connected_anchor", &["P2FixedAutoAnchor"]),
    ("fixed_joint_2d.local_anchor_a", &["CanvasEdit_P2_FixedAnchorA_0", "CanvasEdit_P2_FixedAnchorA_1"]),
    ("fixed_joint_2d.local_anchor_b", &["CanvasEdit_P2_FixedAnchorB_0", "CanvasEdit_P2_FixedAnchorB_1"]),
    ("fixed_joint_2d.reference_angle_deg", &["CanvasEdit_P2_FixedRefAngle_0"]),
    ("hinge_joint_2d.enabled", &["P2HingeEnabled"]), ("hinge_joint_2d.connected_body", &["P2HingeBodyPick"]),
    ("hinge_joint_2d.collide_connected", &["P2HingeCollide"]), ("hinge_joint_2d.auto_configure_connected_anchor", &["P2HingeAutoAnchor"]),
    ("hinge_joint_2d.local_anchor_a", &["CanvasEdit_P2_HingeAnchorA_0", "CanvasEdit_P2_HingeAnchorA_1"]),
    ("hinge_joint_2d.local_anchor_b", &["CanvasEdit_P2_HingeAnchorB_0", "CanvasEdit_P2_HingeAnchorB_1"]),
    ("hinge_joint_2d.reference_angle_deg", &["CanvasEdit_P2_HingeRefAngle_0"]), ("hinge_joint_2d.use_limits", &["P2HingeUseLimits"]),
    ("hinge_joint_2d.limits", &["CanvasEdit_P2_HingeLimitMin_0", "CanvasEdit_P2_HingeLimitMax_0"]), ("hinge_joint_2d.use_motor", &["P2HingeUseMotor"]),
    ("hinge_joint_2d.motor", &["CanvasEdit_P2_HingeMotorSpeed_0", "CanvasEdit_P2_HingeMotorTorque_0"]),
    ("fixed_joint_3d.enabled", &["Chk_Fj3dEnabled"]), ("fixed_joint_3d.connected_body", &["Btn_Fj3dBodyPick"]),
    ("fixed_joint_3d.collide_connected", &["Chk_Fj3dCollide"]), ("fixed_joint_3d.auto_configure_connected_anchor", &["Chk_Fj3dAutoConfig"]),
    ("fixed_joint_3d.local_anchor_a", &["Input_Fj3dAnchorA_X", "Input_Fj3dAnchorA_Y", "Input_Fj3dAnchorA_Z"]),
    ("fixed_joint_3d.local_anchor_b", &["Input_Fj3dAnchorB_X", "Input_Fj3dAnchorB_Y", "Input_Fj3dAnchorB_Z"]),
    ("fixed_joint_3d.reference_rotation", &["Input_Fj3dRefEuler_X", "Input_Fj3dRefEuler_Y", "Input_Fj3dRefEuler_Z", "Input_Fj3dRefQuat_X", "Input_Fj3dRefQuat_Y", "Input_Fj3dRefQuat_Z", "Input_Fj3dRefQuat_W"]),
    ("hinge_joint_3d.enabled", &["Chk_Hj3dEnabled"]), ("hinge_joint_3d.connected_body", &["Btn_Hj3dBodyPick"]),
    ("hinge_joint_3d.collide_connected", &["Chk_Hj3dCollide"]), ("hinge_joint_3d.auto_configure_connected_anchor", &["Chk_Hj3dAutoConfig"]),
    ("hinge_joint_3d.local_anchor_a", &["Input_Hj3dAnchorA_X", "Input_Hj3dAnchorA_Y", "Input_Hj3dAnchorA_Z"]),
    ("hinge_joint_3d.local_anchor_b", &["Input_Hj3dAnchorB_X", "Input_Hj3dAnchorB_Y", "Input_Hj3dAnchorB_Z"]),
    ("hinge_joint_3d.local_axis_a", &["Input_Hj3dAxisA_X", "Input_Hj3dAxisA_Y", "Input_Hj3dAxisA_Z"]),
    ("hinge_joint_3d.local_axis_b", &["Input_Hj3dAxisB_X", "Input_Hj3dAxisB_Y", "Input_Hj3dAxisB_Z"]),
    ("hinge_joint_3d.reference_angle_deg", &["Input_Hj3dRefAngle"]), ("hinge_joint_3d.use_limits", &["Chk_Hj3dUseLimits"]),
    ("hinge_joint_3d.limits", &["Input_Hj3dLimitMin", "Input_Hj3dLimitMax"]), ("hinge_joint_3d.use_motor", &["Chk_Hj3dUseMotor"]),
    ("hinge_joint_3d.motor", &["Input_Hj3dMotorSpeed", "Input_Hj3dMotorTorque"]),
];

const OBSTACLE_FIELDS: &[(&str, &[&str])] = &[
    ("navmesh_obstacle_3d.enabled", &["NavObstacleEnabledToggle"]),
    ("navmesh_obstacle_3d.carve", &["NavObstacleCarveToggle"]),
    ("navmesh_obstacle_3d.shape", &["NavObstacleShapeBtn"]),
    ("navmesh_obstacle_3d.center", &["NavObstacleCenter_X", "NavObstacleCenter_Y", "NavObstacleCenter_Z"]),
    ("navmesh_obstacle_3d.size", &["NavObstacleSize_X", "NavObstacleSize_Y", "NavObstacleSize_Z"]),
];

const AGENT_FIELDS: &[(&str, &str)] = &[
    ("nav_agent_3d.enabled", "NavAgentEnabledToggle"), ("nav_agent_3d.speed", "NavAgent_Speed"),
    ("nav_agent_3d.acceleration", "NavAgent_Accel"), ("nav_agent_3d.angular_speed_deg", "NavAgent_AngularSpeed"),
    ("nav_agent_3d.stopping_distance", "NavAgent_StoppingDist"), ("nav_agent_3d.base_offset", "NavAgent_BaseOffset"),
    ("nav_agent_3d.auto_braking", "NavAgentAutoBrakingToggle"),
];

// The first control in each binding is the keyboard focus destination.
// Audio rows stack or share a parent depending on the available width. Decorate
// the controls directly so adjacent fields never share a context action.
const AUDIO_FIELDS: &[(&str, &[&str])] = &[
    ("audio_source.clip", &["AudioClipPickBtn"]),
    ("audio_source.routing", &["AudioOutputGroupPickBtn"]),
    ("audio_source.play_on_awake", &["AudioPlayOnAwakeToggle"]),
    ("audio_source.looping", &["AudioLoopToggle"]),
    ("audio_source.loop_region", &["AudioLoopRegionCustomToggle", "AudioEdit_LoopStart", "AudioEdit_LoopEnd"]),
    ("audio_source.priority", &["AudioEdit_Priority", "Slider_AudioPriority"]),
    ("audio_source.volume", &["AudioEdit_Volume", "Slider_AudioVol"]),
    ("audio_source.pitch", &["AudioEdit_Pitch", "Slider_AudioPitch"]),
    ("audio_source.spatial", &["AudioSpatialToggle"]),
    ("audio_source.min_distance", &["AudioEdit_MinDist"]),
    ("audio_source.max_distance", &["AudioEdit_MaxDist"]),
    ("audio_listener.enabled", &["AudioLstEnabledToggle"]),
];

pub(super) const FIELDS: &[(&str, &[&str])] = &[
    ("lod_group.local_center", &["LodGroup_Center_0", "LodGroup_Center_1", "LodGroup_Center_2"]),
    ("lod_group.local_diameter", &["LodGroup_Diameter"]),
    ("lod_group.levels", &["LodGroup_Threshold_0", "LodGroup_AddLevel"]),
    ("active", &["InspActiveToggle"]), ("name", &["InspEntityName"]), ("is_static", &["InspStaticToggle"]),
    ("tag", &["InspTagPick"]), ("layer", &["InspLayerPick"]),
    ("transform.translation", &["Scrub_Pos_X"]), ("transform.rotation", &["Scrub_Rot_X"]), ("transform.scale", &["Scrub_Scale_X", "CanvasEdit_RectScaleX", "CanvasEdit_RectScaleY"]),
    ("sprite.enabled", &["SpriteEnableToggle"]), ("sprite.sprite", &["SpriteAssetPickBtn"]),
    ("sprite.color", &["OpenColor_Sprite"]), ("sprite.flip_x", &["SpriteFlipXToggle"]), ("sprite.flip_y", &["SpriteFlipYToggle"]),
    ("sprite.sorting_layer", &["SortingLayerPickBtn"]), ("sprite.order_in_layer", &["CanvasEdit_OrderInLayer"]),
    ("rect_transform.anchored_position", &["CanvasEdit_RectPosX", "CanvasEdit_RectPosY"]),
    ("rect_transform.anchor_min", &["CanvasEdit_AnchorMinX"]), ("rect_transform.anchor_max", &["CanvasEdit_AnchorMaxX"]),
    ("rect_transform.pivot", &["CanvasEdit_PivotX"]), ("rect_transform.size_delta", &["CanvasEdit_RectWidth", "CanvasEdit_RectHeight"]),
    ("rect_transform.rotation_degrees", &["CanvasEdit_RectRotZ"]),
    ("ui_canvas.render_mode", &["CanvasRenderModePickBtn"]), ("ui_canvas.sorting_order", &["CanvasEdit_CanvasSortOrder"]),
    ("ui_canvas.pixel_perfect", &["CanvasPixelPerfectToggle"]), ("ui_canvas.camera_binding", &["CanvasCameraPickBtn"]),
    ("ui_canvas.first_selected", &["CanvasFirstSelectedPickBtn"]), ("ui_canvas.world_pixels_per_unit", &["CanvasEdit_WorldPpu"]),
    ("canvas_renderer.cull_transparent_mesh", &[crate::inspector_2d::canvas_renderer::CULL_ROW]),
    ("canvas_renderer.maskable", &[crate::inspector_2d::canvas_renderer::MASK_ROW]),
    ("ui_canvas.plane_distance", &["CanvasEdit_PlaneDistance"]), ("ui_canvas.send_navigation_events", &["CanvasSendNavToggle"]),
    ("ui_canvas.scale_mode", &["CanvasScaleModePickBtn"]), ("ui_canvas.reference_resolution", &["CanvasEdit_RefResX", "CanvasEdit_RefResY"]),
    ("ui_canvas.match_width_or_height", &["CanvasEdit_CanvasMatch"]), ("ui_canvas.scale_factor", &["CanvasEdit_CanvasFactor"]),
    ("canvas_scaler.scale_mode", &["CanvasScaleModePickBtn", "CanvasScreenMatchPickBtn"]), ("canvas_scaler.reference_resolution", &["CanvasEdit_RefResX", "CanvasEdit_RefResY"]),
    ("canvas_scaler.match_width_or_height", &["CanvasEdit_CanvasMatch"]), ("canvas_scaler.scale_factor", &["CanvasEdit_CanvasFactor"]),
    ("ui_text.text", &["CanvasEdit_UiText"]), ("ui_text.font_size", &["CanvasEdit_UiFontSize"]), ("ui_text.line_height_scale", &["CanvasEdit_UiLineHeight"]),
    (text_gradient::KEY, &[text_gradient::ENABLE]), (text_gradient::TAGS_KEY, &[text_gradient::TAGS]),
    ("ui_text.color", &["OpenColor_UiText"]), ("ui_text.h_align", &["UiAlignHPickBtn"]), ("ui_text.v_align", &["UiAlignVPickBtn"]),
    ("ui_input_field.on_value_changed", &["List_InputOnValueChanged", "Input_InputEventChanged_Target", "Input_InputEventChanged_Prefix", "Input_InputEventChanged_Function"]),
    ("ui_input_field.on_submit", &["List_InputOnSubmit", "Input_InputEventSubmit_Target", "Input_InputEventSubmit_Prefix", "Input_InputEventSubmit_Function"]),
    ("ui_input_field.on_end_edit", &["List_InputOnEndEdit", "Input_InputEventEndEdit_Target", "Input_InputEventEndEdit_Prefix", "Input_InputEventEndEdit_Function"]),
    ("ui_text.auto_size", &["UiTextAutoSizeToggle", "CanvasEdit_UiAutoSizeMin", "CanvasEdit_UiAutoSizeMax"]),
    ("ui_text.wrap", &["UiTextWrapToggle"]), ("ui_text.raycast_target", &["UiTextRaycastToggle"]),
    ("ui_button.interactable", &["UiBtnInteractableToggle"]), ("ui_button.on_click", &["UiBtnActionPickBtn"]),
    ("mesh.base_color", &["OpenColor_Base"]), ("mesh.emissive", &["OpenColor_Emissive"]),
    ("mesh.transparent", &["MatTransparentToggle", "MaterialTransparent"]), ("mesh.double_sided", &["MatDoubleSidedToggle"]),
    ("mesh.alpha_cutoff", &["Slider_AlphaCutoff_Val", "Slider_AlphaCutoff"]),
    ("mesh.uv_tiling", &["Scrub_UvTile_X", "Scrub_UvTile_Y"]), ("mesh.uv_offset", &["Scrub_UvOff_X", "Scrub_UvOff_Y"]),
    ("mesh.enabled", &["MrEnabledToggle"]), ("mesh.receive_shadows", &["MrRecvShadowsToggle"]), ("mesh.dynamic_occlusion", &["MrDynOccToggle"]),
    ("mesh.mesh_id", &["InspMeshField"]), ("mesh.metallic", &["Slider_Metallic_Val", "Slider_Metallic"]), ("mesh.roughness", &["Slider_Roughness_Val", "Slider_Roughness"]),
    ("mesh.normal_scale", &["Slider_NormalScale_Val", "Slider_NormalScale"]), ("mesh.albedo_tex", &["AlbedoTexPickBtn"]), ("mesh.normal_tex", &["NormalTexPickBtn"]),
    ("mesh.orm_tex", &["OrmTexPickBtn"]), ("mesh.emissive_tex", &["EmissionTexPickBtn"]),
    ("mesh.shading_model", &["CycleShaderBtn"]), ("mesh.cast_shadows", &["ShadowModePickBtn"]),
    ("advanced_pbr_3d.clearcoat", &["Slider_AdvPbr_Clearcoat_Val", "Slider_AdvPbr_Clearcoat"]),
    ("advanced_pbr_3d.clearcoat_roughness", &["Slider_AdvPbr_ClearcoatRoughness_Val", "Slider_AdvPbr_ClearcoatRoughness"]),
    ("advanced_pbr_3d.anisotropy", &["Slider_AdvPbr_Anisotropy_Val", "Slider_AdvPbr_Anisotropy"]),
    ("advanced_pbr_3d.anisotropy_rotation", &["Slider_AdvPbr_AnisotropyRotation_Val", "Slider_AdvPbr_AnisotropyRotation"]),
    ("advanced_pbr_3d.subsurface_strength", &["Slider_AdvPbr_SssStrength_Val", "Slider_AdvPbr_SssStrength"]),
    ("advanced_pbr_3d.subsurface_wrap", &["Slider_AdvPbr_SssWrap_Val", "Slider_AdvPbr_SssWrap"]),
    ("advanced_pbr_3d.subsurface_thickness", &["Slider_AdvPbr_SssThickness_Val", "Slider_AdvPbr_SssThickness"]),
    ("advanced_pbr_3d.subsurface_color", &["Slider_AdvPbr_SssColorR_Val", "Slider_AdvPbr_SssColorR", "Slider_AdvPbr_SssColorG", "Slider_AdvPbr_SssColorB"]),
    ("morph_targets_3d.weights", &["Btn_MorphTargets_Reset"]),
    ("humanoid_avatar_3d.bone_names", &["Btn_Humanoid_AutoMap", "Btn_Humanoid_Remove"]),
    ("timeline_director.asset_path", &["Btn_TimelineLoadAsset", "Btn_TimelineSaveAsset"]),
    ("timeline_director.play_on_awake", &["Toggle_TimelinePlayOnAwake"]),
    ("timeline_director.speed", &["Slider_TimelineSpeed_Val", "Slider_TimelineSpeed"]),
    ("timeline_director.wrap_mode_override", &["Btn_TimelineWrapMode"]),
    ("dir_light.cast_shadows", &["DirLightShadowsToggle"]), ("dir_light.intensity", &["Slider_DirLightIntensity_Val", "Slider_DirLightIntensity"]),
    ("dir_light.color", &["OpenColor_DirLight", "OpenColor_Directional"]),
    ("dir_light.shadow_strength", &["Slider_DirShadowStrength_Val", "ClearDirShadowStrength"]),
    ("dir_light.shadow_distance", &["Slider_DirShadowDistance_Val", "ClearDirShadowDistance"]),
    ("dir_light.shadow_bias", &["Slider_DirShadowBias_Val", "ClearDirShadowBias"]),
    ("dir_light.shadow_normal_bias", &["Slider_DirShadowNormalBias_Val", "ClearDirShadowNormalBias"]),
    ("point_light.color", &["OpenColor_PointLight", "OpenColor_Light"]),
    ("point_light.intensity", &["Slider_PointLightIntensity", "Slider_LightIntensity_Val", "Slider_LightIntensity"]),
    ("point_light.range", &["Slider_LightRange_Val", "Slider_LightRange"]),
    ("spot_light.enabled", &["SpotEnabledToggle"]), ("spot_light.cast_shadows", &["SpotShadowsToggle"]),
    ("spot_light.intensity", &["Slider_SpotIntensity_Val", "Slider_SpotIntensity"]), ("spot_light.range", &["Slider_SpotRange_Val", "Slider_SpotRange"]),
    ("spot_light.inner_angle_deg", &["Slider_SpotInnerAngle_Val", "Slider_SpotInnerAngle"]), ("spot_light.outer_angle_deg", &["Slider_SpotOuterAngle_Val", "Slider_SpotOuterAngle"]),
    ("spot_light.color", &["OpenColor_Spot", "Slider_SpotRed", "Slider_SpotGreen", "Slider_SpotBlue"]),
    ("spot_light.shadow_bias", &["Slider_SpotShadowBias_Val", "Slider_SpotShadowBias"]), ("spot_light.shadow_near", &["Slider_SpotShadowNear_Val", "Slider_SpotShadowNear"]),
    ("timeline.time", &["Slider_TlTime_Val", "Slider_TlTime"]), ("timeline.duration", &["Slider_TlDur_Val", "Slider_TlDur"]),
    ("timeline.playing", &["TlPlayToggle"]), ("timeline.looping", &["TlLoopToggle"]),
    ("camera_target_texture.target", &[crate::render_texture_actions::CAMERA]),
    ("camera.clear_color", &["OpenColor_Camera"]), ("camera.clear_flags", &["CamClearFlagsPickBtn"]),
    ("camera.projection", &["CamProjPickBtn"]), ("camera.orthographic_size", &["CanvasEdit_CamOrthoSize"]),
    ("camera.pixel_perfect_2d", &["CamPixelPerfectToggle", "CanvasEdit_CamPixelRefX", "CanvasEdit_CamPixelRefY", "CanvasEdit_CamPixelPpu"]),
    ("camera.active", &["CamActiveToggle"]), ("camera.fov_y_degrees", &["Slider_CamFov_Val", "Slider_CamFov"]), ("camera.near", &["Slider_CamNear_Val", "Slider_CamNear"]), ("camera.far", &["Slider_CamFar_Val", "Slider_CamFar"]),
    ("ui_button.normal_color", &["OpenColor_BtnNormal"]), ("ui_button.hovered_color", &["OpenColor_BtnHover"]),
    ("ui_button.focused_color", &["OpenColor_BtnFocus"]), ("ui_button.pressed_color", &["OpenColor_BtnPress"]),
    ("ui_button.disabled_color", &["OpenColor_BtnDisabled"]), ("ui_image.color", &["OpenColor_UiImage"]),
    ("ui_shadow.enabled", &["UiShadowEnabled"]), ("ui_shadow.color", &["OpenColor_UiShadow"]),
    ("ui_shadow.offset", &["CgeOffsetX", "CgeOffsetY"]),
    ("ui_outline.enabled", &["UiOutlineEnabled"]), ("ui_outline.color", &["OpenColor_UiOutline"]), ("ui_outline.width", &["CgeWidth"]),
    ("ui_image.fill.method", &[crate::inspector_image_fill_actions::METHOD]),
    ("ui_image.fill.origin", &[crate::inspector_image_fill_actions::ORIGIN]),
    ("ui_image.fill.amount", &[crate::inspector_image_fill_actions::NUMBER, crate::inspector_image_fill_actions::SLIDER]),
    ("ui_image.fill.clockwise", &[crate::inspector_image_fill_actions::CLOCKWISE]),
    (crate::inspector_image_fill_actions::slicing::CENTER_KEY, &[crate::inspector_image_fill_actions::slicing::CENTER]),
    (crate::inspector_image_fill_actions::slicing::MULTIPLIER_KEY, &[crate::inspector_image_fill_actions::slicing::NUMBER]),
    (crate::inspector_image_fill_actions::alpha::OVERRIDE, &[crate::inspector_image_fill_actions::alpha::PICK, crate::inspector_image_fill_actions::alpha::NUMBER]),
    (crate::inspector_image_fill::gradient::KEY, &[crate::inspector_image_fill::gradient::ENABLE]),
    ("ui_raw_image.texture", &["RawImageTexturePick"]), ("ui_raw_image.uv_rect", &["RawImageResetUv", "CanvasEdit_RawUvX", "CanvasEdit_RawUvY", "CanvasEdit_RawUvW", "CanvasEdit_RawUvH"]),
    ("ui_raw_image.tint", &["OpenColor_UiRawImage"]), ("ui_raw_image.raycast_target", &["RawImageRaycast"]),
    ("ui_image.raycast_padding", &["Fold_ImageRaycastPadding", "CanvasEdit_ImageRayLeft", "CanvasEdit_ImageRayBottom", "CanvasEdit_ImageRayRight", "CanvasEdit_ImageRayTop"]),
    ("ui_text.raycast_padding", &["Fold_TextRaycastPadding", "CanvasEdit_TextRayLeft", "CanvasEdit_TextRayBottom", "CanvasEdit_TextRayRight", "CanvasEdit_TextRayTop"]),
    ("ui_image.sprite", &["UiImgSpritePickBtn"]), ("ui_image.render_texture", &[crate::render_texture_actions::IMAGE]),
    ("ui_image.draw_mode", &[crate::inspector_image_fill_actions::DRAW_MODE]), ("ui_image.corner_radius", &["CanvasEdit_UiImageRadius"]),
    ("ui_image.preserve_aspect", &[crate::inspector_image_fill::ASPECT, "UiImgPreserveAspectToggle"]), ("ui_image.raycast_target", &["UiImgRaycastToggle", "UiImageRaycastToggle"]),
    ("ui_image.clip_children", &["UiImgClipToggle"]),
    ("ui_navigation.select_on_up", &["UiNavUpPickBtn", "UiNavSelectUpBtn"]), ("ui_navigation.select_on_down", &["UiNavDownPickBtn", "UiNavSelectDownBtn"]),
    ("ui_navigation.select_on_left", &["UiNavLeftPickBtn", "UiNavSelectLeftBtn"]), ("ui_navigation.select_on_right", &["UiNavRightPickBtn", "UiNavSelectRightBtn"]),
    ("collider_2d.material", &["P2ColliderMatPick"]),
    ("tilemap_collider_2d.material", &["P2TilemapMatPick"]),
    ("tilemap_collider_2d.enabled", &["P2TileEnabled"]),
    ("tilemap_collider_2d.geometry_mode", &["P2TileRects", "P2TileOutlines"]),
    ("tilemap_collider_2d.is_sensor", &["P2TileTrigger"]),
    ("tilemap_collider_2d.collision_mask", &["P2TileMask"]),
    ("tilemap_collider_2d.offset", &["CanvasEdit_P2_TileOffset_0", "CanvasEdit_P2_TileOffset_1"]),
    ("tilemap_collider_2d.friction", &["CanvasEdit_P2_TileFriction_0"]),
    ("tilemap_collider_2d.restitution", &["CanvasEdit_P2_TileRestitution_0"]),
    ("ui_mask.enabled", &["Chk_UiMaskEnabled"]),
    ("ui_mask.show_mask_graphic", &["Chk_UiMaskShowGraphic"]),
    ("ui_mask.alpha_cutoff", &["CanvasEdit_UiMaskAlphaCutoff", "UiMaskCutoffSlider"]),
    ("ui_canvas_group.alpha", &["CanvasEdit_CanvasGroupAlpha", "CanvasGroupAlphaSlider"]),
    ("ui_canvas_group.interactable", &["CanvasGroupInteractableToggle"]),
    ("ui_canvas_group.blocks_raycasts", &["CanvasGroupBlocksRaycastsToggle"]),
    ("ui_canvas_group.ignore_parent_groups", &["CanvasGroupIgnoreParentToggle"]),
    ("layout_group.enabled", &["LayoutGroupEnableToggle"]),
    ("layout_group.padding", &["CanvasEdit_LayoutPadLeft", "CanvasEdit_LayoutPadRight", "CanvasEdit_LayoutPadTop", "CanvasEdit_LayoutPadBottom"]),
    ("layout_group.child_alignment", &["LayoutAlign_0", "LayoutAlign_1", "LayoutAlign_2", "LayoutAlign_3", "LayoutAlign_4", "LayoutAlign_5", "LayoutAlign_6", "LayoutAlign_7", "LayoutAlign_8"]),
    ("layout_group.kind", &["LayoutKindPickBtn", "CanvasEdit_LayoutSpacing", "LayoutReverseToggle", "LayoutCtrlWidthToggle", "LayoutCtrlHeightToggle", "LayoutExpandWidthToggle", "LayoutExpandHeightToggle", "CanvasEdit_LayoutCellX", "CanvasEdit_LayoutCellY", "CanvasEdit_LayoutGridSpaceX", "CanvasEdit_LayoutGridSpaceY", "LayoutStartCornerPickBtn", "LayoutStartAxisPickBtn", "LayoutConstraintPickBtn", "CanvasEdit_LayoutConstraintCount"]),
    ("layout_element.ignore_layout", &["LayoutElemIgnoreToggle"]),
    ("layout_element.min_width", &["LayoutElemMinWToggle", "CanvasEdit_LayoutMinW"]),
    ("layout_element.min_height", &["LayoutElemMinHToggle", "CanvasEdit_LayoutMinH"]),
    ("layout_element.preferred_width", &["LayoutElemPrefWToggle", "CanvasEdit_LayoutPrefW"]),
    ("layout_element.preferred_height", &["LayoutElemPrefHToggle", "CanvasEdit_LayoutPrefH"]),
    ("layout_element.flexible_width", &["LayoutElemFlexWToggle", "CanvasEdit_LayoutFlexW"]),
    ("layout_element.flexible_height", &["LayoutElemFlexHToggle", "CanvasEdit_LayoutFlexH"]),
    ("content_size_fitter.enabled", &["FitterEnableToggle"]),
    ("content_size_fitter.horizontal_fit", &["FitterHorizPickBtn"]),
    ("content_size_fitter.vertical_fit", &["FitterVertPickBtn"]),
    ("aspect_ratio_fitter.mode", &["CanvasPick_AspectMode"]),
    ("aspect_ratio_fitter.aspect_ratio", &["CanvasEdit_AspectRatio"]),
    ("ui_rect_mask_2d.enabled", &["Chk_RectMaskEnabled"]),
    ("ui_rect_mask_2d.padding", &["Input_MaskPadLeft", "Input_MaskPadBottom", "Input_MaskPadRight", "Input_MaskPadTop"]),
    ("ui_rect_mask_2d.softness", &["Input_MaskSoftnessX", "Input_MaskSoftnessY"]),
    ("ui_scroll_rect.enabled", &["Chk_ScrollEnabled"]),
    ("ui_scroll_rect.viewport", &["Slot_ScrollViewport"]),
    ("ui_scroll_rect.content", &["Slot_ScrollContent"]),
    ("ui_scroll_rect.horizontal", &["Chk_ScrollHorizontal"]),
    ("ui_scroll_rect.vertical", &["Chk_ScrollVertical"]),
    ("ui_scroll_rect.movement_type", &["Drop_ScrollMovementType"]),
    ("ui_scroll_rect.scroll_sensitivity", &["Input_ScrollSensitivity"]),
    ("ui_scroll_rect.drag_threshold_px", &["Input_ScrollDragThreshold"]),
    ("ui_scroll_rect.normalized_position", &["Input_ScrollNormX", "Input_ScrollNormY", "Slider_CanvasScrollNorm0", "Slider_CanvasScrollNorm1"]),
    ("ui_input_field.interactable", &["Chk_InputHeaderInteractable", "Chk_InputInteractable"]),
    ("ui_input_field.read_only", &["Chk_InputReadOnly"]),
    ("ui_input_field.text", &["Input_FieldInitialText"]),
    ("ui_input_field.character_limit", &["Input_FieldCharLimit"]),
    ("ui_input_field.line_type", &["Drop_FieldLineType"]),
    ("ui_input_field.content_type", &["Drop_FieldContentType"]),
    ("ui_input_field.text_entity", &["Slot_InputTextEntity"]),
    ("ui_input_field.placeholder_entity", &["Slot_InputPlaceholderEntity"]),
    ("ui_input_field.normal_color", &["Color_InputNormal"]),
    ("ui_input_field.focused_color", &["Color_InputFocused"]),
    ("ui_input_field.disabled_color", &["Color_InputDisabled"]),
    ("ui_slider.interactable", &["Chk_SliderHeaderInteractable"]),
    ("ui_slider.direction", &["Drop_SliderDirection"]),
    ("ui_slider.min_value", &["Input_SliderMin"]),
    ("ui_slider.max_value", &["Input_SliderMax"]),
    ("ui_slider.whole_numbers", &["Chk_SliderWholeNumbers"]),
    ("ui_slider.value", &["Input_SliderValue", "Slider_SliderValue"]),
    ("ui_slider.step_size", &["Input_SliderStep"]),
    ("ui_slider.fill_rect", &["Slot_SliderFill"]),
    ("ui_slider.handle_rect", &["Slot_SliderHandle"]),
    ("ui_slider.target_graphic", &["Slot_SliderTargetGraphic"]),
    ("ui_slider.on_value_changed", &["Drop_SliderOnChanged", "Input_SliderTarget", "Input_SliderPrefix", "Input_SliderDecimals", "Input_SliderScript"]),
    ("ui_slider.normal_color", &["Color_SliderNormal"]),
    ("ui_slider.hovered_color", &["Color_SliderHovered"]),
    ("ui_slider.pressed_color", &["Color_SliderPressed"]),
    ("ui_slider.focused_color", &["Color_SliderFocused"]),
    ("ui_slider.disabled_color", &["Color_SliderDisabled"]),
    ("ui_scrollbar.interactable", &["Chk_ScrollbarHeaderInteractable"]),
    ("ui_scrollbar.axis", &["Drop_ScrollbarAxis"]),
    ("ui_scrollbar.handle_rect", &["Slot_ScrollbarHandle"]),
    ("ui_scrollbar.scroll_rect", &["Slot_ScrollbarScrollRect"]),
    ("ui_scrollbar.value", &["Input_ScrollbarValue"]),
    ("ui_scrollbar.size", &["Input_ScrollbarSize"]),
    ("ui_toggle.interactable", &["Chk_ToggleHeaderInteractable"]),
    ("ui_toggle.is_on", &["Chk_ToggleIsOn"]),
    ("ui_toggle.group", &["Slot_ToggleGroup"]),
    ("ui_toggle.graphic", &["Slot_ToggleGraphic"]),
    ("ui_toggle.target_graphic", &["Slot_ToggleTargetGraphic"]),
    ("ui_toggle.on_value_changed", &["Drop_ToggleOnChanged", "Input_ToggleTarget", "Input_ToggleOnText", "Input_ToggleOffText", "Chk_ToggleInvert", "Input_ToggleScript"]),
    ("ui_toggle.normal_color", &["Color_ToggleNormal"]),
    ("ui_toggle.hovered_color", &["Color_ToggleHovered"]),
    ("ui_toggle.pressed_color", &["Color_TogglePressed"]),
    ("ui_toggle.focused_color", &["Color_ToggleFocused"]),
    ("ui_toggle.disabled_color", &["Color_ToggleDisabled"]),
    ("ui_toggle_group.enabled", &["Chk_ToggleGroupEnabled"]),
    ("ui_toggle_group.allow_switch_off", &["Chk_ToggleGroupAllowOff"]),
    ("ui_dropdown.interactable", &["Chk_DropdownHeaderInteractable"]),
    ("ui_dropdown.options", &["Btn_DropdownAddOpt"]),
    ("ui_dropdown.value", &["Drop_DropdownValue"]),
    ("ui_dropdown.placeholder_text", &["Input_DropdownPlaceholder"]),
    ("ui_dropdown.max_visible_items", &["Input_DropdownMaxVisible"]),
    ("ui_dropdown.item_height", &["Input_DropdownItemHeight"]),
    ("ui_dropdown.caption_text", &["Slot_DropdownCaptionText"]),
    ("ui_dropdown.caption_image", &["Slot_DropdownCaptionImage"]),
    ("ui_dropdown.target_graphic", &["Slot_DropdownTargetGraphic"]),
    ("ui_dropdown.on_value_changed", &["Drop_DropdownOnChanged", "Input_DropdownTarget", "Input_DropdownPrefix", "Chk_DropdownSyncUseText", "Input_DropdownScript"]),
    ("ui_dropdown.normal_color", &["Color_DropdownNormal"]),
    ("ui_dropdown.hovered_color", &["Color_DropdownHovered"]),
    ("ui_dropdown.pressed_color", &["Color_DropdownPressed"]),
    ("ui_dropdown.focused_color", &["Color_DropdownFocused"]),
    ("ui_dropdown.disabled_color", &["Color_DropdownDisabled"]),
    ("rigid_body_2d.enabled", &["P2BodyEnabled"]), ("collider_2d.enabled", &["P2ColliderEnabled"]),
    ("buoyancy_effector_2d.enabled", &[crate::physics_2d::buoyancy_effector::ENABLE]),
    ("buoyancy_effector_2d.surface_offset", &["CanvasEdit_P2_BuoyancyOffset_0"]),
    ("buoyancy_effector_2d.density", &["CanvasEdit_P2_BuoyancyDensity_0"]),
    ("buoyancy_effector_2d.linear_drag", &["CanvasEdit_P2_BuoyancyLinearDrag_0"]),
    ("buoyancy_effector_2d.angular_drag", &["CanvasEdit_P2_BuoyancyAngularDrag_0"]),
    ("buoyancy_effector_2d.affected_layers", &[crate::physics_2d::buoyancy_effector::MASK]),
    ("sprite_shape_2d.enabled", &["Chk_SpriteShapeEnabled"]),
    ("sprite_shape_2d.control_points", &["Btn_SpriteShapeEditSpline"]),
    ("sprite_shape_2d.is_closed", &["Chk_ShapeClosed"]),
    ("sprite_shape_2d.end_cap_mode", &["Pick_ShapeEndCap"]),
    ("sprite_shape_2d.end_cap_length", &["Input_ShapeCapLength"]),
    ("sprite_shape_2d.spline_detail_tolerance", &["Input_ShapeDetailTol"]),
    ("sprite_shape_2d.fill_enabled", &["Chk_ShapeFillEnabled"]),
    ("sprite_shape_2d.fill_sprite", &["ShapeFillSpritePickBtn"]),
    ("sprite_shape_2d.fill_color", &["OpenColor_ShapeFill"]),
    ("sprite_shape_2d.fill_pixels_per_unit_scale", &["Input_ShapeFillPpuScale"]),
    ("sprite_shape_2d.fill_uv_offset", &["Input_ShapeFillUvOffX", "Input_ShapeFillUvOffY"]),
    ("sprite_shape_2d.edge_enabled", &["Chk_ShapeEdgeEnabled"]),
    ("sprite_shape_2d.edge_sprite", &["ShapeEdgeSpritePickBtn"]),
    ("sprite_shape_2d.edge_color", &["OpenColor_ShapeEdge"]),
    ("sprite_shape_2d.edge_width", &["Input_ShapeEdgeWidth"]),
    ("sprite_shape_2d.edge_offset", &["Input_ShapeEdgeOffset"]),
    ("sprite_shape_2d.edge_uv_mode", &["Pick_ShapeEdgeUvMode"]),
    ("sprite_shape_2d.miter_limit", &["Input_ShapeMiterLimit"]),
    ("sprite_shape_2d.collider_sync", &["Pick_ShapeColliderSync"]),
    ("sprite_shape_2d.collider_simplify_tolerance", &["Input_ShapeSimplifyTol"]),
    ("sprite_shape_2d.sorting_layer", &["ShapeSortingLayerPickBtn"]),
    ("sprite_shape_2d.order_in_layer", &["Input_ShapeOrderInLayer"]),
    ("sprite_shape_2d.light_mode", &["Pick_ShapeLightMode"]),
    ("tilemap.enabled", &["TilemapEnabledToggle"]), ("tilemap.cells", &["TilemapCellsOverrideRow"]),
];

pub(super) fn component_menu_id(key: &str, suffix: &str) -> String {
    if let Some((_, _, menu)) = authoring_2d::COMPONENTS.iter().find(|(component, _, _)| *component == key) { return (*menu).into(); }
    if let Some(slot) = suffix.strip_prefix("Script_") { format!("ScriptMenu_{slot}") }
    else if key == "audio_source" { "CompMenu_AudioSrc".to_owned() }
    else if key == "fixed_joint_2d" { "P2FixedMenu".into() }
    else if key == "hinge_joint_2d" { "P2HingeMenu".into() }
    else if key == "distance_joint_2d" { "P2DistanceMenu".into() }
    else if key == "spring_joint_2d" { "P2SpringMenu".into() }
    else if key == "prismatic_joint_2d" { "P2PrismaticMenu".into() }
    else if key == "fixed_joint_3d" { "Menu_Fj3d".into() }
    else if key == "hinge_joint_3d" { "Menu_Hj3d".into() }
    else if key == "distance_joint_3d" { "Menu_Dj3d".into() }
    else if key == "spring_joint_3d" { "Menu_Sj3d".into() }
    else if key == "prismatic_joint_3d" { "Menu_Pj3d".into() }
    else if key == "configurable_joint_3d" { "Menu_Cfg3D".into() }
    else { format!("CompMenu_{suffix}") }
}

pub(super) fn fold_component(fold: &str) -> Option<&'static str> {
    if fold == "Fold_Light" { return Some("dir_light"); }
    if let Some((key, _, _)) = authoring_2d::COMPONENTS.iter().find(|(_, id, _)| *id == fold) { return Some(key); }
    let suffix = fold.strip_prefix("Fold_")?;
    COMPONENTS.iter().find(|(_, id)| *id == suffix).map(|(key, _)| *key)
}

pub(super) fn component_fold(key: &str) -> Option<String> {
    if let Some((_, fold, _)) = authoring_2d::COMPONENTS.iter().find(|(component, _, _)| *component == key) { return Some((*fold).into()); }
    if key == "lod_group" { return Some(crate::inspector_lod_group::HEADER.into()); }
    if key == "rigid_body_2d" { return Some("P2FoldBody".into()); }
    if key == "collider_2d" { return Some("P2FoldCollider".into()); }
    if key == "fixed_joint_2d" { return Some("P2FoldFixedJoint".into()); }
    if key == "hinge_joint_2d" { return Some("P2FoldHingeJoint".into()); }
    if key == "distance_joint_2d" { return Some("P2FoldDistanceJoint".into()); }
    if key == "spring_joint_2d" { return Some("P2FoldSpringJoint".into()); }
    if key == "prismatic_joint_2d" { return Some("P2FoldPrismaticJoint".into()); }
    if key == "buoyancy_effector_2d" { return Some(crate::physics_2d::buoyancy_effector::FOLD.into()); }
    if let Some(slot) = key.strip_prefix("scripts.") { return Some(format!("Fold_Script_{slot}")); }
    COMPONENTS.iter().find(|(component, _)| *component == key).map(|(_, fold)| format!("Fold_{fold}"))
}

const MESH_FOLDS: [(&str, super::PrefabMeshSection); 3] = [
    ("Fold_MeshFilter", super::PrefabMeshSection::Filter),
    ("Fold_Mesh", super::PrefabMeshSection::Renderer),
    ("Fold_Material", super::PrefabMeshSection::Material),
];

pub(super) fn destination_fold(key: &str) -> Option<String> {
    if crate::rig_3d::prefab_anchor(key).is_some() { return Some(crate::rig_3d::FOLD.into()); }
    if let Some((fold, _)) = MESH_FOLDS.into_iter().find(|(_, section)| section.fields().contains(&key)) {
        return Some(fold.into());
    }
    if matches!(key, "camera_target_texture" | "camera_target_texture.target") { return Some("Fold_Camera".into()); }
    if collider_surface_field(key) || matches!(key, "collider_geometry_3d" | "collider_geometry_3d.shape") { return component_fold("collider_3d"); }
    if matches!(key, "ui_canvas.scale_mode" | "ui_canvas.reference_resolution" | "ui_canvas.match_width_or_height" | "ui_canvas.scale_factor") { return Some("Fold_CanvasScaler".into()); }
    key.parse::<PrefabFieldId>().ok()?.component_key().and_then(component_fold)
}

// A disabled Add Chain button still anchors the list override when the rig is missing or full.
pub(super) fn panel_target(name: &str) -> bool {
    name == "Btn_IkAddChain" || name.starts_with("Slider_") && FIELDS.iter().chain(AUDIO_FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).any(|(_, controls)| controls.contains(&name))
}

pub(super) fn field_controls(key: &str, entity: Entity) -> Vec<String> {
    if let Some(anchor) = crate::rig_3d::prefab_anchor(key) { return vec![anchor.into()]; }
    if canvas_assets::is_field(key) { return canvas_assets::controls(key); }
    if let Some((_, controls)) = OBSTACLE_FIELDS.iter().find(|(field, _)| *field == key) { return controls.iter().map(|control| format!("{control}@{}", entity.to_bits())).collect(); }
    if let Some((_, control)) = AGENT_FIELDS.iter().find(|(field, _)| *field == key) { return vec![format!("{control}@{}", entity.to_bits())]; }
    if key == "collider_material_3d" { return vec!["Btn_Col3dMaterialPick".into()]; }
    if key == "physics_combine_3d" { return vec!["Btn_Col3dCombineFriction".into()]; }
    if matches!(key, "collider_geometry_3d" | "collider_geometry_3d.shape") { return vec!["Fold_P3Geometry".into(), "ColShapePickBtn".into()]; }
    if let Some(ids) = crate::inspector_components::physics_3d::advanced::prefab_controls(key) { return ids; }
    if let Some((_, controls)) = PHYSICS_FIELDS.iter().chain(extended_joints::FIELDS.iter()).find(|(field, _)| *field == key) {
        let mut result: Vec<String> = controls.iter().map(ToString::to_string).collect();
        if key.starts_with("fixed_joint_2d.") || key.starts_with("hinge_joint_2d.")
            || key.starts_with("distance_joint_2d.") || key.starts_with("spring_joint_2d.") || key.starts_with("prismatic_joint_2d.") {
            result.extend(controls.iter().filter_map(|id| {
                if let Some(number) = id.strip_prefix("CanvasEdit_") { Some(format!("P2Readonly::{number}")) }
                else if id.starts_with("P2") && !id.contains("::") { Some(format!("{id}::readonly")) }
                else { None }
            }));
        }
        return result;
    }
    if let Some((_, controls)) = FIELDS.iter().chain(AUDIO_FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).find(|(field, _)| *field == key) { return controls.iter().map(ToString::to_string).collect(); }
    let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) else { return Vec::new(); };
    match field {
        "@enabled" => vec![format!("ScriptEnable_{slot}")],
        "@script" => vec![format!("ScriptAssetPick_{slot}")],
        _ => vec![
            format!("ScriptField_{slot}_{field}"), format!("ScriptField_{slot}_{field}_X"),
            format!("ScriptField_Entity_{slot}_{field}"), format!("ScriptField_Asset_{slot}_{field}"),
        ],
    }
}

pub(super) fn enabled(name: &str, app: &App, state: &EditorState, entity: Entity) -> bool {
    let Some(node) = linked(app, entity) else { return false };
    match name {
        "PrefabSelectAssetBtn" => super::prefab_ops::source_path(state, node).is_some(),
        "PrefabSelectBaseBtn" => super::base_path(app, state, node).is_some(),
        "PrefabSelectNestedChildBtn" => super::scene_position(&app.world, entity).is_some_and(|position| super::prefab_ops::nested_child_path(state, &position).is_some()),
        "PrefabRevertNestedPositionBtn" => super::scene_position(&app.world, entity)
            .is_some_and(|position| super::prefab_ops::can_revert_position(state, app, node, &position)),
        "PrefabUnpackBtn" => super::prefab_ops::can_unpack(state, app, node),
        "PrefabRescanSourceBtn" => !state.is_playing,
        "PrefabRevertAllBtn" | "PrefabRevertMenuBtn" => super::prefab_ops::can_revert_instance(state, app, node),
        _ if name.starts_with("Revert") => super::prefab_ops::can_revert_member(state, entity, node)
            && name.strip_prefix("RevertField_").is_none_or(|key| can_revert_row(state, app, entity, key)),
        _ => true,
    }
}

fn can_revert_row(state: &EditorState, app: &App, entity: Entity, key: &str) -> bool {
    use crate::inspector_image_fill_actions::slicing;
    text_gradient::field_editable(key, state, &app.world, entity)
        && (!matches!(key, slicing::CENTER_KEY | slicing::MULTIPLIER_KEY) || slicing::editable(state, app, entity).is_some())
}

fn locate(tree: &UiTree, name: &str) -> Option<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id)
}

pub(super) fn is_whole(key: &str) -> bool {
    key.parse::<PrefabFieldId>().is_ok_and(|field| field.component_key() == Some(key))
}

fn marks_control_directly(key: &str) -> bool {
    crate::rig_3d::prefab_anchor(key).is_some() || key == "collider_geometry_3d.shape" || crate::inspector_components::physics_3d::advanced::prefab_controls(key).is_some()
        || PHYSICS_FIELDS.iter().chain(extended_joints::FIELDS.iter()).chain(sprite_bindings::FIELDS).any(|(field, _)| *field == key) || AGENT_FIELDS.iter().any(|(field, _)| *field == key) || OBSTACLE_FIELDS.iter().any(|(field, _)| *field == key)
}

#[cfg(test)]
pub(super) fn marks_control_directly_for_test(key: &str) -> bool {
    marks_control_directly(key)
}

pub(super) fn supports_list_apply(key: &str) -> bool {
    marks_control_directly(key) || authoring_2d::FIELDS.iter().any(|(field, _)| *field == key)
        || canvas_assets::is_field(key)
}

pub(super) fn collider_surface_field(key: &str) -> bool {
    matches!(key, "collider_material_3d" | "collider_material_3d.path" | "collider_3d.friction" | "collider_3d.restitution" | "collider_3d.density"
        | "physics_combine_3d" | "physics_combine_3d.friction" | "physics_combine_3d.restitution")
}

fn row_toggle(key: &str) -> bool {
    key.ends_with(".@enabled") || matches!(key, "mesh.enabled" | "rigid_body_2d.enabled" | "collider_2d.enabled" | "buoyancy_effector_2d.enabled" | "sprite_shape_2d.enabled"
        | "ui_mask.enabled" | "ui_shadow.enabled" | "ui_outline.enabled" | "layout_group.enabled" | "layout_group.child_alignment" | "ui_rect_mask_2d.enabled" | "ui_scroll_rect.enabled"
        | "ui_scroll_rect.horizontal" | "ui_scroll_rect.vertical" | "ui_input_field.interactable" | "ui_input_field.read_only"
        | "ui_slider.interactable" | "ui_toggle.interactable" | "ui_scrollbar.interactable" | "ui_toggle_group.enabled" | "ui_dropdown.interactable" | "navmesh_obstacle_3d.enabled" | "navmesh_obstacle_3d.carve")
}

fn mark_label(tree: &mut UiTree, row: UiNodeId, narrow: bool) {
    let nodes = tree.get(row).unwrap().children.clone();
    for id in nodes {
        let node = tree.get(id).unwrap();
        if !node.name.ends_with("::lbl") && !node.name.ends_with("::l") && !node.name.ends_with("::Label") { continue; }
        let width = if narrow && node.style.flex_shrink > 0.0 && node.style.width.is_some_and(|w| w >= 68.0) { Some(56.0) } else { node.style.width };
        tree.set_style(id, UiStyle { width, text_color: pk::HI, font: FontKind::SansSemibold, ..node.style });
        break;
    }
}

fn field_row(tree: &UiTree, control: UiNodeId, key: &str, header: bool) -> UiNodeId {
    let mut row = tree.get(control).unwrap().parent.unwrap_or(control);
    if matches!(key, "tilemap.cells" | "canvas_renderer.cull_transparent_mesh" | "canvas_renderer.maskable") { row = control; }
    // property_rows puts a stacked control in a child row and its caption in a sibling heading.
    let stacked = tree.get(row).is_some_and(|controls| {
        controls.name.strip_suffix("::controls").is_some_and(|name| {
            controls.parent.and_then(|id| tree.get(id)).is_some_and(|group| group.name == name)
        }) || controls.name.ends_with("::controls") && controls.parent.and_then(|id| tree.get(id))
            .is_some_and(|group| group.children.iter().any(|&id| tree.get(id).unwrap().name.ends_with("::title")))
    });
    if !header && (stacked || tree.get(row).is_some_and(|row| row.name.ends_with("::axes"))) {
        row = tree.get(row).unwrap().parent.unwrap_or(row);
    }
    row
}

const COMPONENT_HEADER_REVERTS: &[&str] = &["sprite.enabled", "spot_light.enabled", "tilemap.enabled", "tilemap_collider_2d.enabled",
    "one_way_platform_2d.enabled", "line_renderer_2d.enabled", "particle_system_2d.collision", "character_controller_3d.enabled"];

fn header_field(key: &str) -> bool {
    matches!(key, "active" | "name" | "is_static" | "tag" | "layer") || row_toggle(key) || COMPONENT_HEADER_REVERTS.contains(&key)
}

pub(super) fn decorate_field(tree: &mut UiTree, app: &App, state: &EditorState, node: &PrefabInstanceNode, entity: Entity, width: f32, key: &str) {
    if canvas_assets::decorate(tree, app, state, node, entity, key) { return; }
    if marks_control_directly(key) {
        if node.overridden_fields.contains(key) {
            let mut hits = state.prefab_ui.field_hits.borrow_mut();
            for name in field_controls(key, entity) {
                let Some(control) = locate(tree, &name) else { continue; };
                let height = tree.get(control).unwrap().style.height.unwrap_or(20.0);
                strip(tree, control, &name, -2.0, height);
                hits.push((name, key.into()));
                if key == "collider_geometry_3d.shape" { break; }
            }
            if key == sprite_bindings::SOLVERS {
                hits.extend(tree.iter().filter(|(_, item)| sprite_bindings::solver_control(&item.name)).map(|(_, item)| (item.name.clone(), key.into())));
            }
        }
        return;
    }
    if let Some((_, controls)) = AUDIO_FIELDS.iter().find(|(field, _)| *field == key) {
        if node.overridden_fields.contains(key) {
            for &id in *controls {
                let Some(control) = locate(tree, id) else { continue; };
                let height = tree.get(control).unwrap().style.height.unwrap_or(20.0);
                strip(tree, control, id, -2.0, height);
                state.prefab_ui.field_hits.borrow_mut().push((id.into(), key.into()));
            }
        }
        return;
    }
    // Siblings on the shared B/I/U/S row must not inherit each other's override or context menu.
    if let Some(id) = crate::inspector_2d::text_style::line_control(key, entity) {
        if node.overridden_fields.contains(key) && let Some(button) = locate(tree, &id) {
            strip(tree, button, &id, -2.0, 22.0);
            state.prefab_ui.field_hits.borrow_mut().push((id, key.into()));
        }
        return;
    }
    let controls = field_controls(key, entity);
    let Some(control) = controls.iter().find_map(|name| locate(tree, name)) else { return; };
    let placement = me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key)
        && (entity == node.instance_root || super::prefab_ops::nested_placement_locked(app, entity, key));
    let covered = !placement && node.overridden_fields.contains(key);
    if !covered && !placement { return; }
    let header = header_field(key);
    let row = field_row(tree, control, key, header);
    let name = tree.get(row).unwrap().name.clone();
    let can_revert = super::prefab_ops::can_revert_member(state, entity, node) && can_revert_row(state, app, entity, key);
    // These records span separate rows. Mark the additional rows, but keep one revert action per record.
    if matches!(key, "spot_light.color" | "camera.pixel_perfect_2d") {
        for id in &controls {
            let Some(other) = locate(tree, id) else { continue; };
            let other_row = field_row(tree, other, key, false);
            if other_row == row { continue; }
            let row_name = tree.get(other_row).unwrap().name.clone();
            let title = tree.get(other_row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title")).unwrap_or(other_row);
            let height = tree.get(title).unwrap().style.height.unwrap_or(24.0);
            strip(tree, title, &row_name, -6.0, height);
            mark_label(tree, title, width < 230.0);
            state.prefab_ui.field_hits.borrow_mut().push((row_name, key.into()));
        }
    }
    let mut hits = state.prefab_ui.field_hits.borrow_mut();
    if !header {
        hits.push((name.clone(), key.into()));
        if let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) {
            hits.push((format!("ScriptProperty_{slot}_{field}"), key.into()));
        }
    }
    let control_name = tree.get(control).unwrap().name.clone();
    hits.extend(controls.iter().cloned().map(|id| (id, key.into())));
    let mut children = vec![row];
    while let Some(id) = children.pop() {
        let node = tree.get(id).unwrap();
        if id == row || !header && node.name.contains("::") {
            children.extend(node.children.iter().copied());
        }
        if !header && !node.name.contains("::") && id != row && !controls.contains(&node.name) && !matches!(node.name.as_str(), "ShapeFillLocateBtn" | "ShapeFillClearBtn" | "ShapeEdgeLocateBtn" | "ShapeEdgeClearBtn")
            && !FIELDS.iter().chain(authoring_2d::FIELDS).any(|(_, ids)| ids.contains(&node.name.as_str())) { hits.push((node.name.clone(), key.into())); }
    }
    drop(hits);
    if placement {
        let title = tree.get(row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title")).unwrap_or(row);
        let pin = kit::icon(tree, format!("{name}::placement_pin"), ic::MAP_PIN, 11.0, pk::MUTED);
        let style = tree.get(pin).unwrap().style;
        tree.set_style(pin, UiStyle { absolute_pos: Some([50.0, 2.0]), hit_test_transparent: true, ..style });
        tree.add_child(title, pin);
        return;
    }
    let title = tree.get(row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title"));
    let anchor = if header { control } else { title.unwrap_or(row) };
    let strip_id = if header { &control_name } else { &name };
    let height = tree.get(anchor).unwrap().style.height.unwrap_or(24.0);
    let bar = strip(tree, anchor, strip_id, if header { -3.0 } else { -6.0 }, height);
    if key.starts_with("sprite_shape_2d.") || key.starts_with("ui_image.fill.") { tree.set_style(bar, UiStyle { width: Some(2.0), fill_color: pk::IC_CANVAS, ..tree.get(bar).unwrap().style }); }
    if header {
        mark_label(tree, control, false);
        let label_id = match key { "is_static" => "InspStaticToggle::lbl", "tag" => "InspTag::l", "layer" => "InspLayer::l", _ => "" };
        if let Some(label) = locate(tree, label_id) {
            let style = tree.get(label).unwrap().style;
            tree.set_style(label, UiStyle { text_color: pk::HI, font: FontKind::SansSemibold, ..style });
        }
    } else {
        let caption = tree.get(row).unwrap().parent.filter(|&id| tree.get(id).unwrap().name.ends_with("RowGroup")).or(title).unwrap_or(row);
        let compact_label = width < 230.0 && !key.starts_with("canvas_renderer.") && !matches!(key, crate::inspector_image_fill::gradient::KEY | text_gradient::KEY | text_gradient::TAGS_KEY | "ui_image.fill.amount" | "ui_shadow.offset" | "ui_outline.width");
        mark_label(tree, caption, compact_label);
    }
    if matches!(key, "is_static" | "tag" | "layer" | crate::inspector_image_fill::gradient::KEY) || row_toggle(key) || key == "name" && state.focused_input == FocusedInput::InspectorName { return; }
    let revert = format!("RevertField_{key}");
    let (text, icon, button_width) = if key == "tilemap.cells" { ("Revert Cells", None, 82.0) } else { ("", Some(ic::ROTATE_CCW), if key.starts_with("sprite_shape_2d.") { 20.0 } else { super::FIELD_REVERT_WIDTH }) };
    let target = if COMPONENT_HEADER_REVERTS.contains(&key) { row } else { title.unwrap_or(row) };
    let target_style = tree.get(target).unwrap().style;
    if width < 230.0 && target_style.direction == FlexDir::Row && !header {
        tree.set_style(target, UiStyle { gap: 4.0, ..target_style });
        if key == "sprite.order_in_layer" && title.is_none() {
            for id in ["OrderDecBtn", "OrderIncBtn"].into_iter().filter_map(|id| locate(tree, id)).collect::<Vec<_>>() {
                let style = tree.get(id).unwrap().style;
                tree.set_style(id, UiStyle { width: Some(20.0), flex_shrink: 0.0, ..style });
            }
        }
    }
    // In the entity header keep the name revert alongside its editor, before Static.
    button(tree, state, target, &revert, text, icon, [button_width, 20.0], can_revert, false);
}

pub(super) fn decorate(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let source = registered_source(app, node);
    let variant = source.and_then(|source| source.variant.as_ref());
    let is_variant = variant.is_some() || source.is_some_and(|source| source.variant_issue.is_some());
    use super::PrefabMeshSection;
    for (fold, section) in MESH_FOLDS {
        let Some(header) = locate(tree, fold) else { continue };
        // Presence is shown once on the renderer. The three existing menus handle their own sections.
        let whole = node.overridden_fields.contains("mesh") && section == PrefabMeshSection::Renderer;
        let changed = section.fields().iter().any(|&field| node.overridden_fields.contains(field));
        if whole || changed { strip(tree, header, fold, 0.0, 28.0); }
        if whole && source_record(app, node).is_some_and(|record| record.mesh.is_none()) {
            let badge = kit::text(tree, "Fold_Mesh::added_badge", "+ Added", 10.0, pk::PREFAB_BLUE, FontKind::SansSemibold, Some(43.0));
            tree.add_child(header, badge);
        }
        if is_variant && section == PrefabMeshSection::Renderer {
            attach_origin(tree, state, header, "mesh", origin_label(app, entity, "mesh"), false, width);
        }
    }
    let headers = tree.iter().filter_map(|(id, item)| {
        let (suffix, physics_key) = match item.name.as_str() {
            "Fold_Mesh" => return None,
            crate::inspector_lod_group::HEADER => ("LodGroup", Some("lod_group")),
            "P2FoldBody" => ("", Some("rigid_body_2d")),
            "P2FoldCollider" => ("", Some("collider_2d")),
            "P2FoldFixedJoint" => ("", Some("fixed_joint_2d")),
            "P2FoldHingeJoint" => ("", Some("hinge_joint_2d")),
            "P2FoldDistanceJoint" => ("", Some("distance_joint_2d")),
            "P2FoldSpringJoint" => ("", Some("spring_joint_2d")),
            "P2FoldPrismaticJoint" => ("", Some("prismatic_joint_2d")),
            name if !name.starts_with("Fold_") => ("", Some(fold_component(name)?)),
            name => (name.strip_prefix("Fold_")?, None),
        };
        let key = if let Some(key) = physics_key { key.to_owned() }
            else if let Some(slot) = suffix.strip_prefix("Script_") { format!("scripts.{slot}") }
            else { fold_component(&item.name)?.to_owned() };
        let header = item.parent.filter(|&parent| tree.get(parent).unwrap().name.ends_with("::Header")).unwrap_or(id);
        Some((header, item.name.clone(), suffix.to_owned(), key))
    }).collect::<Vec<_>>();
    for (header, header_id, suffix, key) in headers {
        let added = node.overridden_fields.contains(&key) && source_record(app, node).is_some_and(|source| {
            key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_none()))
        });
        let covered = node.overridden_fields.iter().any(|field| me_scene::prefab_diff::in_component_scope(field, &key));
        if covered {
            let height = tree.get(header).unwrap().style.height.unwrap_or(28.0);
            strip(tree, header, &header_id, 0.0, height);
            if added {
                let badge = kit::text(tree, format!("{header_id}::added_badge"), "+ Added", 10.0, pk::PREFAB_BLUE, FontKind::SansSemibold, Some(43.0));
                tree.add_child(header, badge);
            }
        }
        let menu_id = component_menu_id(&key, &suffix);
        if covered && !suffix.is_empty() && !suffix.starts_with("Script_") && locate(tree, &menu_id).is_none() && locate(tree, &format!("Menu_{suffix}")).is_none() {
            state.prefab_ui.menu_hits.borrow_mut().push((menu_id.clone(), key.clone()));
            button(tree, state, header, &menu_id, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        }
        if key == "tilemap" && let Some(body) = locate(tree, "Fold_TilemapBody").or_else(|| locate(tree, "TilemapBody")) {
            let row = kit::row(tree, "TilemapCellsOverrideRow", 24.0, 4.0, [0.0; 2]);
            label(tree, row, "TilemapCellsOverrideRow::lbl", if node.overridden_fields.contains("tilemap.cells") { "Painted Cells: Overridden" } else { "Painted Cells: Matches Prefab" }, pk::MUTED);
            tree.add_child(body, row);
        }
        if is_variant { attach_origin(tree, state, header, &key, origin_label(app, entity, &key), false, width); }
    }
    for key in ["is_static", "tag", "layer", "transform.translation", "rect_transform.anchored_position"] {
        decorate_field(tree, app, state, node, entity, width, key);
    }
    for key in &node.overridden_fields {
        if matches!(key.as_str(), "active" | "name" | "is_static" | "tag" | "layer" | "transform.translation" | "rect_transform.anchored_position") || is_whole(key) { continue; }
        decorate_field(tree, app, state, node, entity, width, key);
    }
    for (component, anchor, present) in [
        ("collider_material_3d", "Btn_Col3dMaterialPick::row", app.world.get::<me_physics::ColliderMaterial3D>(entity).is_some()),
        ("physics_combine_3d", "Btn_Col3dCombineFriction::row", app.world.get::<me_physics::Collider3D>(entity).is_some()),
    ] {
        if marked_component(app, node, component).is_some() && present && let Some(row) = locate(tree, anchor) {
            let id = super::apply::ghost_menu(component);
            state.prefab_ui.menu_hits.borrow_mut().push((id.clone(), component.into()));
            button(tree, state, row, &id, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        }
    }
    append_removed(tree, app, state, content, entity, node, is_variant);
    if is_variant {
        decorate_origins(tree, app, state, entity, node, width);
    }
    if let Some(variant) = variant { append_variant_keys(tree, app, state, content, entity, node, variant); }
}

fn decorate_origins(tree: &mut UiTree, app: &App, state: &EditorState, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let live_scripts = app.world.get::<me_script::model::ScriptComponents>(entity);
    let script_keys = live_scripts.into_iter().flat_map(|scripts| scripts.slots.iter()).flat_map(|slot| {
        let id = slot.slot_id;
        [format!("scripts.{id}.@script"), format!("scripts.{id}.@enabled")]
            .into_iter().chain(slot.fields.iter().map(move |field| format!("scripts.{id}.{}", field.name)))
    }).collect::<Vec<_>>();
    let controls = tree.iter().map(|(id, node)| (node.name.clone(), id)).collect::<std::collections::HashMap<_, _>>();
    let keys = FIELDS.iter().chain(PHYSICS_FIELDS).chain(extended_joints::FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).chain(OBSTACLE_FIELDS).map(|(key, _)| *key)
        .chain(AGENT_FIELDS.iter().map(|(key, _)| *key)).chain(script_keys.iter().map(String::as_str))
        .chain(me_scene::physics_3d_inspector::COMPONENTS.iter().flat_map(|component| component.fields.iter().map(|field| field.key)));
    let mut occupied = std::collections::HashSet::new();
    let has_canvas = app.world.get::<me_scene::UiCanvas>(entity).is_some();
    let has_geometry = app.world.get::<me_physics::ColliderGeometry3D>(entity).is_some();
    for key in keys {
        if key == "collider_geometry_3d.shape" && !has_geometry { continue; }
        if key.starts_with("canvas_scaler.") && has_canvas || key.starts_with("ui_canvas.") && !has_canvas { continue; }
        if entity == node.instance_root && me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key) { continue; }
        let Some(control) = field_controls(key, entity).iter().find_map(|name| controls.get(name).copied()) else { continue; };
        if !occupied.insert(control) { continue; }
        let header = header_field(key);
        let row = field_row(tree, control, key, header);
        attach_origin(tree, state, row, key, origin_label(app, entity, key), header, width);
    }
}

fn attach_origin(tree: &mut UiTree, state: &EditorState, row: UiNodeId, key: &str, origin: &str, named: bool, width: f32) {
    let caption = if named { format!("{} · {origin}", title(key)) } else { origin.into() };
    let id = format!("PrefabOrigin_{key}");
    let color = if matches!(origin, "Instance" | "Variant") { pk::PREFAB_BLUE } else { pk::MUTED };
    let style = tree.get(row).unwrap().style;
    let max = (width - 24.0).min(style.width.unwrap_or(width) - 8.0).max(0.0);
    let badge_width = (kit::measure(&caption, 10.0, FontKind::Sans) + 2.0).min(max);
    let badge = kit::text(tree, &id, &caption, 10.0, color, FontKind::Sans, Some(badge_width));
    if let Some(height) = style.height {
        let [left, top, right, bottom] = style.padding_sides();
        let badge_style = tree.get(badge).unwrap().style;
        tree.set_style(row, UiStyle { height: Some(height + 15.0), pad: Some([left, top, right, bottom + 15.0]), ..style });
        tree.set_style(badge, UiStyle { absolute_pos: Some([left.max(4.0), height]), ..badge_style });
    }
    tree.add_child(row, badge);
    if !is_whole(key) { state.prefab_ui.field_hits.borrow_mut().push((id, key.into())); }
}

fn append_variant_keys(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, variant: &RegisteredPrefabVariant) {
    let member = &node.source_entity_id;
    for key in variant.effective_keys.get(member).into_iter().flatten() {
        if locate(tree, &format!("PrefabOrigin_{key}")).is_some() || !supports_list_apply(key.as_str()) && !field_controls(key.as_str(), entity).is_empty() { continue; }
        let origin = origin_label(app, entity, key.as_str());
        let caption = if is_whole(key.as_str()) && origin == "Variant" && field_value(source_record(app, node), key) == "Absent" {
            format!("Variant Removed · {}", title(key.as_str()))
        } else {
            format!("{} · {origin}", title(key.as_str()))
        };
        origin_row(tree, state, content, key.as_str(), &caption, false);
    }
    for key in variant.dormant_keys.get(member).into_iter().flatten() {
        origin_row(tree, state, content, key.as_str(), &format!("Variant Pending · {}", title(key.as_str())), true);
    }
}

fn origin_row(tree: &mut UiTree, state: &EditorState, content: UiNodeId, key: &str, text: &str, pending: bool) {
    let id = format!("PrefabOrigin_{}{key}", if pending { "pending_" } else { "" });
    let row = kit::row(tree, format!("{id}::row"), 20.0, 0.0, [8.0; 2]);
    label(tree, row, &id, text, if pending { pk::WARN } else { pk::PREFAB_BLUE });
    tree.add_child(content, row);
    if !pending && !is_whole(key) { state.prefab_ui.field_hits.borrow_mut().push((id, key.into())); }
}

fn field_value(record: Option<&EntityRecord>, key: &PrefabFieldId) -> String {
    let value = record.and_then(|record| read_prefab_field(record, key).ok()).flatten();
    if is_whole(key.as_str()) { return if value.is_some() { "Present" } else { "Absent" }.into(); }
    let Some(value) = value else { return "—".into(); };
    if (key.as_str().ends_with(".color") || key.as_str().ends_with("_color")) && let Ok(rgba) = value.decode::<[f32; 4]>() {
        let [r, g, b, a] = rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
        return if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") };
    }
    value.as_ron().chars().take(60).collect()
}

pub(super) fn origin_status(app: &App, entity: Entity, node: &PrefabInstanceNode, key: &str) -> Option<String> {
    let key = key.strip_prefix("pending_").unwrap_or(key);
    let field = key.parse::<PrefabFieldId>().ok()?;
    let origin = origin_label(app, entity, key);
    if !resolved(node) { return Some(format!("{} · {origin} · Stored scene value", title(key))); }
    let variant = registered_source(app, node)?.variant.as_ref()?;
    let base = field_value(base_record(variant, node), &field);
    let direct = field_value(source_record(app, node), &field);
    let pending = variant.dormant_keys.get(&node.source_entity_id).is_some_and(|keys| keys.contains(&field));
    let variant_value = if pending {
        let op = variant.document.patches.iter().find(|patch| patch.source_entity_id == node.source_entity_id)
            .and_then(|patch| patch.fields.iter().find(|field| field.key == key)).map(|field| &field.op);
        match op {
            Some(PrefabVariantOp::Set(value)) => format!("Pending ({})", value.get_ron().chars().take(60).collect::<String>()),
            Some(PrefabVariantOp::Remove) => "Pending (Remove)".into(),
            None => "Pending".into(),
        }
    } else { direct };
    Some(format!("{} · {origin} | Base: {base} → Variant: {variant_value}", title(key)))
}

fn append_removed(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, is_variant: bool) {
    let source = source_record(app, node);
    let keys = source.map_or_else(|| node.overridden_fields.iter().cloned().collect::<Vec<_>>(), |source| {
        me_scene::prefab_diff::prefab_field_ids(source).into_iter().map(|field| field.to_string()).collect()
    });
    for key in keys {
        if !node.overridden_fields.contains(&key) || !is_whole(&key) || component_fold(&key).is_some_and(|fold| locate(tree, &fold).is_some()) { continue; }
        if key == "physics_combine_3d" || key == "collider_material_3d" && (app.world.get::<me_physics::ColliderMaterial3D>(entity).is_some() || app.world.get::<me_physics::Collider3D>(entity).is_none()) { continue; }
        if let Some(source) = source
            && !key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_some())) { continue; }
        let id = format!("PrefabRemovedComp_{key}");
        let row = kit::row(tree, &id, 26.0, 4.0, [8.0; 2]);
        let style = tree.get(row).unwrap().style;
        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..style });
        strip(tree, row, &id, 2.0, 26.0);
        let icon = kit::icon(tree, format!("{id}::icon"), ic::PACKAGE, 12.0, pk::MUTED);
        tree.add_child(row, icon);
        let text = if is_variant { title(&key) } else { format!("{} (Removed from Prefab)", title(&key)) };
        label(tree, row, &format!("{id}::lbl"), &text, pk::MUTED);
        button(tree, state, row, &format!("RevertRemovedComp_{key}"), "Revert", None, [52.0, 20.0], super::prefab_ops::can_revert_member(state, entity, node), false);
        let menu = super::apply::ghost_menu(&key);
        state.prefab_ui.menu_hits.borrow_mut().push((menu.clone(), key.clone()));
        button(tree, state, row, &menu, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        tree.add_child(content, row);
        if is_variant { origin_row(tree, state, content, &key, "Instance Removed", false); }
    }
}

pub(super) fn title(key: &str) -> String {
    if key == "sprite.order_in_layer" { return "Sprite · Order in Layer".into(); }
    if key == "ui_canvas" { return "Canvas".into(); }
    if let Some(field) = key.strip_prefix("ui_canvas.") {
        let component = if me_scene::prefab_diff::in_component_scope(key, "canvas_scaler") { "Canvas Scaler" } else { "Canvas" };
        return format!("{component} · {}", title(field));
    }
    key.split('.').map(|part| part.split('_').filter(|word| !word.is_empty()).map(|word| {
        let mut chars = word.trim_start_matches('@').chars();
        chars.next().map_or(String::new(), |first| first.to_uppercase().to_string() + chars.as_str())
    }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" · ")
}

pub(super) fn marked_component(app: &App, node: &PrefabInstanceNode, key: &str) -> Option<bool> {
    let whole = node.overridden_fields.contains(key);
    let covered = node.overridden_fields.iter().any(|field| me_scene::prefab_diff::in_component_scope(field, key));
    covered.then(|| whole && source_record(app, node).is_some_and(|source| key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_none()))))
}
