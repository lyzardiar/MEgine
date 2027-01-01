//! Bind authored Prefab keys to the Inspector's existing controls.

use super::{base_record, button, label, linked, origin_label, registered_source, resolved, source_record, strip};
use crate::inspector_image_fill::gradient::text as text_gradient;
use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{EntityRecord, PrefabInstanceNode, prefab_diff::{PrefabFieldId, read_prefab_field}, prefab_instance::RegisteredPrefabVariant, prefab_variant::PrefabVariantOp};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, icons::lucide as ic};

#[path = "inspector_prefab_fields/authoring_2d.rs"]
pub(super) mod authoring_2d;
#[path = "inspector_prefab_fields/canvas_assets.rs"]
mod canvas_assets;
#[path = "inspector_prefab_fields/sprite_bindings.rs"]
mod sprite_bindings;
#[path = "inspector_prefab_fields/extended_joints.rs"]
mod extended_joints;

macro_rules! sv { ($k:literal, $s:literal) => { ($k, &[concat!($s, "_Val"), $s]) }; }
macro_rules! c1 { ($k:literal, $c:literal) => { ($k, &[$c]) }; }
macro_rules! j3_xyz { ($k:literal, $p:literal) => { ($k, &[concat!($p, "_X"), concat!($p, "_Y"), concat!($p, "_Z")]) }; }
macro_rules! j2_xy { ($k:literal, $p:literal) => { ($k, &[concat!("CanvasEdit_P2_", $p, "_0"), concat!("CanvasEdit_P2_", $p, "_1")]) }; }
macro_rules! ev4 { ($k:literal, $l:literal, $p:literal) => { ($k, &[$l, concat!("Input_InputEvent", $p, "_Target"), concat!("Input_InputEvent", $p, "_Prefix"), concat!("Input_InputEvent", $p, "_Function")]) }; }
macro_rules! dir_sh { ($k:literal, $s:literal) => { ($k, &[concat!("Slider_DirShadow", $s, "_Val"), concat!("ClearDirShadow", $s)]) }; }
macro_rules! pad4 { ($k:literal, $f:literal, $p:literal) => { ($k, &[$f, concat!("CanvasEdit_", $p, "Left"), concat!("CanvasEdit_", $p, "Bottom"), concat!("CanvasEdit_", $p, "Right"), concat!("CanvasEdit_", $p, "Top")]) }; }
macro_rules! le2 { ($k:literal, $p:literal) => { ($k, &[concat!("LayoutElem", $p, "Toggle"), concat!("CanvasEdit_Layout", $p)]) }; }
macro_rules! nav2 { ($k:literal, $d:literal) => { ($k, &[concat!("UiNav", $d, "PickBtn"), concat!("UiNavSelect", $d, "Btn")]) }; }

pub(super) const COMPONENTS: &[(&str, &str)] = &[
    ("transform", "Transform"), ("rect_transform", "Rect"), ("sprite", "Sprite"), ("ui_canvas", "Canvas"),
    ("ui_shadow", "UiShadow"), ("ui_outline", "UiOutline"), ("ui_raw_image", "UiRawImage"), ("ui_mask", "UiMask"),
    ("canvas_renderer", "CanvasRenderer"), ("canvas_scaler", "CanvasScaler"), ("ui_image", "UiImage"), ("ui_text", "UiText"),
    ("ui_button", "UiButton"), ("mesh", "Mesh"), ("advanced_pbr_3d", "AdvancedPbr3D"), ("morph_targets_3d", "MorphTargets3D"),
    ("humanoid_avatar_3d", "HumanoidAvatar3D"), ("timeline_director", "TimelineDirector"), ("dir_light", "DirLight"),
    ("point_light", "PointLight"), ("spot_light", "SpotLight"), ("camera", "Camera"), ("audio_source", "Audio"),
    ("audio_listener", "AudioLst"), ("timeline", "Timeline"), ("animator", "Animator"), ("rig_3d", "Rig3D"),
    ("light_2d", "Light2D"), ("shadow_caster_2d", "ShadowCaster2D"), ("tilemap", "Tilemap"), ("grid_2d", "Grid2D"),
    ("sprite_shape_2d", "SpriteShape2D"), ("sprite_ik_2d", "SpriteIk2D"), ("sprite_skin_2d", "SpriteSkin2D"),
    ("shared_sprite_skeleton_2d", "SkinSwapRoot"), ("tilemap_collider_2d", "TilemapCollider2D"), ("layout_group", "LayoutGroup"),
    ("layout_element", "LayoutElement"), ("content_size_fitter", "ContentSizeFitter"), ("ui_toggle_group", "UiToggleGroup"),
    ("animation_player_2d", "Animation2D"), ("particle_system_2d", "Particle2D"), ("ui_navigation", "UiNavigation"),
    ("ui_canvas_group", "CanvasGroup"), ("ui_slider", "UiSlider"), ("ui_scrollbar", "UiScrollbar"),
    ("aspect_ratio_fitter", "AspectRatioFitter"), ("ui_toggle", "UiToggle"), ("ui_dropdown", "UiDropdown"),
    ("ui_input_field", "UiInputField"), ("ui_scroll_rect", "ScrollRect"), ("ui_rect_mask_2d", "RectMask2D"),
    ("navmesh_surface_3d", "NavSurface3D"), ("navmesh_link_3d", "NavLink3D"), ("navmesh_obstacle_3d", "NavObstacle3D"),
    ("nav_agent_3d", "NavAgent3D"), ("rigid_body_3d", "RigidBody"), ("collider_3d", "Collider"),
    ("character_controller_3d", "CharacterController3D"), ("fixed_joint_3d", "FixedJoint3D"), ("hinge_joint_3d", "HingeJoint3D"),
    ("distance_joint_3d", "DistanceJoint3D"), ("spring_joint_3d", "SpringJoint3D"), ("prismatic_joint_3d", "PrismaticJoint3D"),
    ("configurable_joint_3d", "ConfigurableJoint3D"),
];

const JOINT_2D_UI: &[(&str, &str, &str)] = &[
    ("fixed_joint_2d", "P2FoldFixedJoint", "P2FixedMenu"), ("hinge_joint_2d", "P2FoldHingeJoint", "P2HingeMenu"),
    ("distance_joint_2d", "P2FoldDistanceJoint", "P2DistanceMenu"), ("spring_joint_2d", "P2FoldSpringJoint", "P2SpringMenu"),
    ("prismatic_joint_2d", "P2FoldPrismaticJoint", "P2PrismaticMenu"),
];

const JOINT_3D_MENUS: &[(&str, &str)] = &[
    ("fixed_joint_3d", "Menu_Fj3d"), ("hinge_joint_3d", "Menu_Hj3d"), ("distance_joint_3d", "Menu_Dj3d"),
    ("spring_joint_3d", "Menu_Sj3d"), ("prismatic_joint_3d", "Menu_Pj3d"), ("configurable_joint_3d", "Menu_Cfg3D"),
];

const PHYSICS_FIELDS: &[(&str, &[&str])] = &[
    c1!("rigid_body_3d.enabled", "Chk_Rb3dEnabled"), c1!("rigid_body_3d.kind", "RbKindPickBtn"),
    c1!("rigid_body_3d.gravity_scale", "Input_Rb3dGravityScale"), c1!("rigid_body_3d.linear_damping", "Input_Rb3dLinDamp"),
    c1!("rigid_body_3d.angular_damping", "Input_Rb3dAngDamp"),
    ("rigid_body_3d.linear_velocity", &["Input_Rb3dLinVelX", "Input_Rb3dLinVelY", "Input_Rb3dLinVelZ"]),
    ("rigid_body_3d.angular_velocity", &["Input_Rb3dAngVelX", "Input_Rb3dAngVelY", "Input_Rb3dAngVelZ"]),
    ("rigid_body_3d.lock_rotation", &["Chk_Rb3dLockRotX", "Chk_Rb3dLockRotY", "Chk_Rb3dLockRotZ"]),
    c1!("rigid_body_3d.ccd_enabled", "Chk_Rb3dCcd"), c1!("rigid_body_3d.can_sleep", "Chk_Rb3dAllowSleep"),
    c1!("collider_3d.enabled", "Chk_Col3dEnabled"),
    ("collider_3d.shape", &["ColShapePickBtn", "Input_Col3dHalfX", "Input_Col3dHalfY", "Input_Col3dHalfZ", "Input_Col3dRadius", "Input_Col3dHalfHeight", "Seg_Col3dCapsuleAxis_X", "Seg_Col3dCapsuleAxis_Y", "Seg_Col3dCapsuleAxis_Z"]),
    ("collider_3d.offset", &["Input_Col3dOffsetX", "Input_Col3dOffsetY", "Input_Col3dOffsetZ"]),
    c1!("collider_3d.friction", "Input_Col3dFriction"), c1!("collider_3d.restitution", "Input_Col3dBounce"),
    c1!("collider_3d.density", "Input_Col3dDensity"), c1!("collider_3d.is_sensor", "ColTriggerToggle"),
    c1!("collider_3d.collision_mask", "Col3dMaskBtn"), c1!("collider_material_3d.path", "Btn_Col3dMaterialPick"),
    c1!("physics_combine_3d.friction", "Btn_Col3dCombineFriction"), c1!("physics_combine_3d.restitution", "Btn_Col3dCombineRestitution"),
    c1!("fixed_joint_2d.enabled", "P2FixedEnabled"), c1!("fixed_joint_2d.connected_body", "P2FixedBodyPick"),
    c1!("fixed_joint_2d.collide_connected", "P2FixedCollide"), c1!("fixed_joint_2d.auto_configure_connected_anchor", "P2FixedAutoAnchor"),
    j2_xy!("fixed_joint_2d.local_anchor_a", "FixedAnchorA"), j2_xy!("fixed_joint_2d.local_anchor_b", "FixedAnchorB"),
    c1!("fixed_joint_2d.reference_angle_deg", "CanvasEdit_P2_FixedRefAngle_0"),
    c1!("hinge_joint_2d.enabled", "P2HingeEnabled"), c1!("hinge_joint_2d.connected_body", "P2HingeBodyPick"),
    c1!("hinge_joint_2d.collide_connected", "P2HingeCollide"), c1!("hinge_joint_2d.auto_configure_connected_anchor", "P2HingeAutoAnchor"),
    j2_xy!("hinge_joint_2d.local_anchor_a", "HingeAnchorA"), j2_xy!("hinge_joint_2d.local_anchor_b", "HingeAnchorB"),
    c1!("hinge_joint_2d.reference_angle_deg", "CanvasEdit_P2_HingeRefAngle_0"), c1!("hinge_joint_2d.use_limits", "P2HingeUseLimits"),
    ("hinge_joint_2d.limits", &["CanvasEdit_P2_HingeLimitMin_0", "CanvasEdit_P2_HingeLimitMax_0"]),
    c1!("hinge_joint_2d.use_motor", "P2HingeUseMotor"), ("hinge_joint_2d.motor", &["CanvasEdit_P2_HingeMotorSpeed_0", "CanvasEdit_P2_HingeMotorTorque_0"]),
    c1!("fixed_joint_3d.enabled", "Chk_Fj3dEnabled"), c1!("fixed_joint_3d.connected_body", "Btn_Fj3dBodyPick"),
    c1!("fixed_joint_3d.collide_connected", "Chk_Fj3dCollide"), c1!("fixed_joint_3d.auto_configure_connected_anchor", "Chk_Fj3dAutoConfig"),
    j3_xyz!("fixed_joint_3d.local_anchor_a", "Input_Fj3dAnchorA"), j3_xyz!("fixed_joint_3d.local_anchor_b", "Input_Fj3dAnchorB"),
    ("fixed_joint_3d.reference_rotation", &["Input_Fj3dRefEuler_X", "Input_Fj3dRefEuler_Y", "Input_Fj3dRefEuler_Z", "Input_Fj3dRefQuat_X", "Input_Fj3dRefQuat_Y", "Input_Fj3dRefQuat_Z", "Input_Fj3dRefQuat_W"]),
    c1!("hinge_joint_3d.enabled", "Chk_Hj3dEnabled"), c1!("hinge_joint_3d.connected_body", "Btn_Hj3dBodyPick"),
    c1!("hinge_joint_3d.collide_connected", "Chk_Hj3dCollide"), c1!("hinge_joint_3d.auto_configure_connected_anchor", "Chk_Hj3dAutoConfig"),
    j3_xyz!("hinge_joint_3d.local_anchor_a", "Input_Hj3dAnchorA"), j3_xyz!("hinge_joint_3d.local_anchor_b", "Input_Hj3dAnchorB"),
    j3_xyz!("hinge_joint_3d.local_axis_a", "Input_Hj3dAxisA"), j3_xyz!("hinge_joint_3d.local_axis_b", "Input_Hj3dAxisB"),
    c1!("hinge_joint_3d.reference_angle_deg", "Input_Hj3dRefAngle"), c1!("hinge_joint_3d.use_limits", "Chk_Hj3dUseLimits"),
    ("hinge_joint_3d.limits", &["Input_Hj3dLimitMin", "Input_Hj3dLimitMax"]),
    c1!("hinge_joint_3d.use_motor", "Chk_Hj3dUseMotor"), ("hinge_joint_3d.motor", &["Input_Hj3dMotorSpeed", "Input_Hj3dMotorTorque"]),
];

const OBSTACLE_FIELDS: &[(&str, &[&str])] = &[
    c1!("navmesh_obstacle_3d.enabled", "NavObstacleEnabledToggle"), c1!("navmesh_obstacle_3d.carve", "NavObstacleCarveToggle"),
    c1!("navmesh_obstacle_3d.shape", "NavObstacleShapeBtn"),
    j3_xyz!("navmesh_obstacle_3d.center", "NavObstacleCenter"), j3_xyz!("navmesh_obstacle_3d.size", "NavObstacleSize"),
];

const AGENT_FIELDS: &[(&str, &str)] = &[
    ("nav_agent_3d.enabled", "NavAgentEnabledToggle"), ("nav_agent_3d.speed", "NavAgent_Speed"),
    ("nav_agent_3d.acceleration", "NavAgent_Accel"), ("nav_agent_3d.angular_speed_deg", "NavAgent_AngularSpeed"),
    ("nav_agent_3d.stopping_distance", "NavAgent_StoppingDist"), ("nav_agent_3d.base_offset", "NavAgent_BaseOffset"),
    ("nav_agent_3d.auto_braking", "NavAgentAutoBrakingToggle"),
];

// First control in each binding is the keyboard focus destination.
// Audio controls are decorated directly so stacked/shared rows never share a context action.
const AUDIO_FIELDS: &[(&str, &[&str])] = &[
    c1!("audio_source.clip", "AudioClipPickBtn"), c1!("audio_source.routing", "AudioOutputGroupPickBtn"),
    c1!("audio_source.play_on_awake", "AudioPlayOnAwakeToggle"), c1!("audio_source.looping", "AudioLoopToggle"),
    ("audio_source.loop_region", &["AudioLoopRegionCustomToggle", "AudioEdit_LoopStart", "AudioEdit_LoopEnd"]),
    ("audio_source.priority", &["AudioEdit_Priority", "Slider_AudioPriority"]),
    ("audio_source.volume", &["AudioEdit_Volume", "Slider_AudioVol"]),
    ("audio_source.pitch", &["AudioEdit_Pitch", "Slider_AudioPitch"]),
    c1!("audio_source.spatial", "AudioSpatialToggle"), c1!("audio_source.min_distance", "AudioEdit_MinDist"),
    c1!("audio_source.max_distance", "AudioEdit_MaxDist"), c1!("audio_listener.enabled", "AudioLstEnabledToggle"),
];

pub(super) const FIELDS: &[(&str, &[&str])] = &[
    ("lod_group.local_center", &["LodGroup_Center_0", "LodGroup_Center_1", "LodGroup_Center_2"]),
    c1!("lod_group.local_diameter", "LodGroup_Diameter"), ("lod_group.levels", &["LodGroup_Threshold_0", "LodGroup_AddLevel"]),
    c1!("active", "InspActiveToggle"), c1!("name", "InspEntityName"), c1!("is_static", "InspStaticToggle"),
    c1!("tag", "InspTagPick"), c1!("layer", "InspLayerPick"),
    c1!("transform.translation", "Scrub_Pos_X"), c1!("transform.rotation", "Scrub_Rot_X"),
    ("transform.scale", &["Scrub_Scale_X", "CanvasEdit_RectScaleX", "CanvasEdit_RectScaleY"]),
    c1!("sprite.enabled", "SpriteEnableToggle"), c1!("sprite.sprite", "SpriteAssetPickBtn"),
    c1!("sprite.color", "OpenColor_Sprite"), c1!("sprite.flip_x", "SpriteFlipXToggle"), c1!("sprite.flip_y", "SpriteFlipYToggle"),
    c1!("sprite.sorting_layer", "SortingLayerPickBtn"), c1!("sprite.order_in_layer", "CanvasEdit_OrderInLayer"),
    ("rect_transform.anchored_position", &["CanvasEdit_RectPosX", "CanvasEdit_RectPosY"]),
    c1!("rect_transform.anchor_min", "CanvasEdit_AnchorMinX"), c1!("rect_transform.anchor_max", "CanvasEdit_AnchorMaxX"),
    c1!("rect_transform.pivot", "CanvasEdit_PivotX"), ("rect_transform.size_delta", &["CanvasEdit_RectWidth", "CanvasEdit_RectHeight"]),
    c1!("rect_transform.rotation_degrees", "CanvasEdit_RectRotZ"),
    c1!("ui_canvas.render_mode", "CanvasRenderModePickBtn"), c1!("ui_canvas.sorting_order", "CanvasEdit_CanvasSortOrder"),
    c1!("ui_canvas.pixel_perfect", "CanvasPixelPerfectToggle"), c1!("ui_canvas.camera_binding", "CanvasCameraPickBtn"),
    c1!("ui_canvas.first_selected", "CanvasFirstSelectedPickBtn"), c1!("ui_canvas.world_pixels_per_unit", "CanvasEdit_WorldPpu"),
    ("canvas_renderer.cull_transparent_mesh", &[crate::inspector_2d::canvas_renderer::CULL_ROW]),
    ("canvas_renderer.maskable", &[crate::inspector_2d::canvas_renderer::MASK_ROW]),
    c1!("ui_canvas.plane_distance", "CanvasEdit_PlaneDistance"), c1!("ui_canvas.send_navigation_events", "CanvasSendNavToggle"),
    c1!("ui_canvas.scale_mode", "CanvasScaleModePickBtn"), ("ui_canvas.reference_resolution", &["CanvasEdit_RefResX", "CanvasEdit_RefResY"]),
    c1!("ui_canvas.match_width_or_height", "CanvasEdit_CanvasMatch"), c1!("ui_canvas.scale_factor", "CanvasEdit_CanvasFactor"),
    ("canvas_scaler.scale_mode", &["CanvasScaleModePickBtn", "CanvasScreenMatchPickBtn"]),
    ("canvas_scaler.reference_resolution", &["CanvasEdit_RefResX", "CanvasEdit_RefResY"]),
    c1!("canvas_scaler.match_width_or_height", "CanvasEdit_CanvasMatch"), c1!("canvas_scaler.scale_factor", "CanvasEdit_CanvasFactor"),
    c1!("ui_text.text", "CanvasEdit_UiText"), c1!("ui_text.font_size", "CanvasEdit_UiFontSize"),
    c1!("ui_text.line_height_scale", "CanvasEdit_UiLineHeight"), (text_gradient::KEY, &[text_gradient::ENABLE]),
    (text_gradient::TAGS_KEY, &[text_gradient::TAGS]), c1!("ui_text.color", "OpenColor_UiText"),
    c1!("ui_text.h_align", "UiAlignHPickBtn"), c1!("ui_text.v_align", "UiAlignVPickBtn"),
    ev4!("ui_input_field.on_value_changed", "List_InputOnValueChanged", "Changed"),
    ev4!("ui_input_field.on_submit", "List_InputOnSubmit", "Submit"),
    ev4!("ui_input_field.on_end_edit", "List_InputOnEndEdit", "EndEdit"),
    ("ui_text.auto_size", &["UiTextAutoSizeToggle", "CanvasEdit_UiAutoSizeMin", "CanvasEdit_UiAutoSizeMax"]),
    c1!("ui_text.wrap", "UiTextWrapToggle"), c1!("ui_text.raycast_target", "UiTextRaycastToggle"),
    c1!("ui_button.interactable", "UiBtnInteractableToggle"), c1!("ui_button.on_click", "UiBtnActionPickBtn"),
    c1!("mesh.base_color", "OpenColor_Base"), c1!("mesh.emissive", "OpenColor_Emissive"),
    ("mesh.transparent", &["MatTransparentToggle", "MaterialTransparent"]), c1!("mesh.double_sided", "MatDoubleSidedToggle"),
    sv!("mesh.alpha_cutoff", "Slider_AlphaCutoff"), ("mesh.uv_tiling", &["Scrub_UvTile_X", "Scrub_UvTile_Y"]),
    ("mesh.uv_offset", &["Scrub_UvOff_X", "Scrub_UvOff_Y"]), c1!("mesh.enabled", "MrEnabledToggle"),
    c1!("mesh.receive_shadows", "MrRecvShadowsToggle"), c1!("mesh.dynamic_occlusion", "MrDynOccToggle"),
    c1!("mesh.mesh_id", "InspMeshField"), sv!("mesh.metallic", "Slider_Metallic"), sv!("mesh.roughness", "Slider_Roughness"),
    sv!("mesh.normal_scale", "Slider_NormalScale"), c1!("mesh.albedo_tex", "AlbedoTexPickBtn"), c1!("mesh.normal_tex", "NormalTexPickBtn"),
    c1!("mesh.orm_tex", "OrmTexPickBtn"), c1!("mesh.emissive_tex", "EmissionTexPickBtn"),
    c1!("mesh.shading_model", "CycleShaderBtn"), c1!("mesh.cast_shadows", "ShadowModePickBtn"),
    sv!("advanced_pbr_3d.clearcoat", "Slider_AdvPbr_Clearcoat"), sv!("advanced_pbr_3d.clearcoat_roughness", "Slider_AdvPbr_ClearcoatRoughness"),
    sv!("advanced_pbr_3d.anisotropy", "Slider_AdvPbr_Anisotropy"), sv!("advanced_pbr_3d.anisotropy_rotation", "Slider_AdvPbr_AnisotropyRotation"),
    sv!("advanced_pbr_3d.subsurface_strength", "Slider_AdvPbr_SssStrength"), sv!("advanced_pbr_3d.subsurface_wrap", "Slider_AdvPbr_SssWrap"),
    sv!("advanced_pbr_3d.subsurface_thickness", "Slider_AdvPbr_SssThickness"),
    ("advanced_pbr_3d.subsurface_color", &["Slider_AdvPbr_SssColorR_Val", "Slider_AdvPbr_SssColorR", "Slider_AdvPbr_SssColorG", "Slider_AdvPbr_SssColorB"]),
    c1!("morph_targets_3d.weights", "Btn_MorphTargets_Reset"), ("humanoid_avatar_3d.bone_names", &["Btn_Humanoid_AutoMap", "Btn_Humanoid_Remove"]),
    ("timeline_director.asset_path", &["Btn_TimelineLoadAsset", "Btn_TimelineSaveAsset"]),
    c1!("timeline_director.play_on_awake", "Toggle_TimelinePlayOnAwake"),
    sv!("timeline_director.speed", "Slider_TimelineSpeed"), c1!("timeline_director.wrap_mode_override", "Btn_TimelineWrapMode"),
    c1!("dir_light.cast_shadows", "DirLightShadowsToggle"), sv!("dir_light.intensity", "Slider_DirLightIntensity"),
    ("dir_light.color", &["OpenColor_DirLight", "OpenColor_Directional"]),
    dir_sh!("dir_light.shadow_strength", "Strength"), dir_sh!("dir_light.shadow_distance", "Distance"),
    dir_sh!("dir_light.shadow_bias", "Bias"), dir_sh!("dir_light.shadow_normal_bias", "NormalBias"),
    ("point_light.color", &["OpenColor_PointLight", "OpenColor_Light"]),
    ("point_light.intensity", &["Slider_PointLightIntensity", "Slider_LightIntensity_Val", "Slider_LightIntensity"]),
    sv!("point_light.range", "Slider_LightRange"), c1!("spot_light.enabled", "SpotEnabledToggle"),
    c1!("spot_light.cast_shadows", "SpotShadowsToggle"), sv!("spot_light.intensity", "Slider_SpotIntensity"),
    sv!("spot_light.range", "Slider_SpotRange"), sv!("spot_light.inner_angle_deg", "Slider_SpotInnerAngle"),
    sv!("spot_light.outer_angle_deg", "Slider_SpotOuterAngle"),
    ("spot_light.color", &["OpenColor_Spot", "Slider_SpotRed", "Slider_SpotGreen", "Slider_SpotBlue"]),
    sv!("spot_light.shadow_bias", "Slider_SpotShadowBias"), sv!("spot_light.shadow_near", "Slider_SpotShadowNear"),
    sv!("timeline.time", "Slider_TlTime"), sv!("timeline.duration", "Slider_TlDur"),
    c1!("timeline.playing", "TlPlayToggle"), c1!("timeline.looping", "TlLoopToggle"),
    ("camera_target_texture.target", &[crate::render_texture_actions::CAMERA]),
    c1!("camera.clear_color", "OpenColor_Camera"), c1!("camera.clear_flags", "CamClearFlagsPickBtn"),
    c1!("camera.projection", "CamProjPickBtn"), c1!("camera.orthographic_size", "CanvasEdit_CamOrthoSize"),
    ("camera.pixel_perfect_2d", &["CamPixelPerfectToggle", "CanvasEdit_CamPixelRefX", "CanvasEdit_CamPixelRefY", "CanvasEdit_CamPixelPpu"]),
    c1!("camera.active", "CamActiveToggle"), sv!("camera.fov_y_degrees", "Slider_CamFov"),
    sv!("camera.near", "Slider_CamNear"), sv!("camera.far", "Slider_CamFar"),
    c1!("ui_button.normal_color", "OpenColor_BtnNormal"), c1!("ui_button.hovered_color", "OpenColor_BtnHover"),
    c1!("ui_button.focused_color", "OpenColor_BtnFocus"), c1!("ui_button.pressed_color", "OpenColor_BtnPress"),
    c1!("ui_button.disabled_color", "OpenColor_BtnDisabled"), c1!("ui_image.color", "OpenColor_UiImage"),
    c1!("ui_shadow.enabled", "UiShadowEnabled"), c1!("ui_shadow.color", "OpenColor_UiShadow"),
    ("ui_shadow.offset", &["CgeOffsetX", "CgeOffsetY"]),
    c1!("ui_outline.enabled", "UiOutlineEnabled"), c1!("ui_outline.color", "OpenColor_UiOutline"), c1!("ui_outline.width", "CgeWidth"),
    ("ui_image.fill.method", &[crate::inspector_image_fill_actions::METHOD]),
    ("ui_image.fill.origin", &[crate::inspector_image_fill_actions::ORIGIN]),
    ("ui_image.fill.amount", &[crate::inspector_image_fill_actions::NUMBER, crate::inspector_image_fill_actions::SLIDER]),
    ("ui_image.fill.clockwise", &[crate::inspector_image_fill_actions::CLOCKWISE]),
    (crate::inspector_image_fill_actions::slicing::CENTER_KEY, &[crate::inspector_image_fill_actions::slicing::CENTER]),
    (crate::inspector_image_fill_actions::slicing::MULTIPLIER_KEY, &[crate::inspector_image_fill_actions::slicing::NUMBER]),
    (crate::inspector_image_fill_actions::alpha::OVERRIDE, &[crate::inspector_image_fill_actions::alpha::PICK, crate::inspector_image_fill_actions::alpha::NUMBER]),
    (crate::inspector_image_fill::gradient::KEY, &[crate::inspector_image_fill::gradient::ENABLE]),
    c1!("ui_raw_image.texture", "RawImageTexturePick"),
    ("ui_raw_image.uv_rect", &["RawImageResetUv", "CanvasEdit_RawUvX", "CanvasEdit_RawUvY", "CanvasEdit_RawUvW", "CanvasEdit_RawUvH"]),
    c1!("ui_raw_image.tint", "OpenColor_UiRawImage"), c1!("ui_raw_image.raycast_target", "RawImageRaycast"),
    pad4!("ui_image.raycast_padding", "Fold_ImageRaycastPadding", "ImageRay"),
    pad4!("ui_text.raycast_padding", "Fold_TextRaycastPadding", "TextRay"),
    c1!("ui_image.sprite", "UiImgSpritePickBtn"), ("ui_image.render_texture", &[crate::render_texture_actions::IMAGE]),
    ("ui_image.draw_mode", &[crate::inspector_image_fill_actions::DRAW_MODE]), c1!("ui_image.corner_radius", "CanvasEdit_UiImageRadius"),
    ("ui_image.preserve_aspect", &[crate::inspector_image_fill::ASPECT, "UiImgPreserveAspectToggle"]),
    ("ui_image.raycast_target", &["UiImgRaycastToggle", "UiImageRaycastToggle"]), c1!("ui_image.clip_children", "UiImgClipToggle"),
    nav2!("ui_navigation.select_on_up", "Up"), nav2!("ui_navigation.select_on_down", "Down"),
    nav2!("ui_navigation.select_on_left", "Left"), nav2!("ui_navigation.select_on_right", "Right"),
    c1!("collider_2d.material", "P2ColliderMatPick"), c1!("tilemap_collider_2d.material", "P2TilemapMatPick"),
    c1!("tilemap_collider_2d.enabled", "P2TileEnabled"), ("tilemap_collider_2d.geometry_mode", &["P2TileRects", "P2TileOutlines"]),
    c1!("tilemap_collider_2d.is_sensor", "P2TileTrigger"), c1!("tilemap_collider_2d.collision_mask", "P2TileMask"),
    ("tilemap_collider_2d.offset", &["CanvasEdit_P2_TileOffset_0", "CanvasEdit_P2_TileOffset_1"]),
    c1!("tilemap_collider_2d.friction", "CanvasEdit_P2_TileFriction_0"), c1!("tilemap_collider_2d.restitution", "CanvasEdit_P2_TileRestitution_0"),
    c1!("ui_mask.enabled", "Chk_UiMaskEnabled"), c1!("ui_mask.show_mask_graphic", "Chk_UiMaskShowGraphic"),
    ("ui_mask.alpha_cutoff", &["CanvasEdit_UiMaskAlphaCutoff", "UiMaskCutoffSlider"]),
    ("ui_canvas_group.alpha", &["CanvasEdit_CanvasGroupAlpha", "CanvasGroupAlphaSlider"]),
    c1!("ui_canvas_group.interactable", "CanvasGroupInteractableToggle"),
    c1!("ui_canvas_group.blocks_raycasts", "CanvasGroupBlocksRaycastsToggle"), c1!("ui_canvas_group.ignore_parent_groups", "CanvasGroupIgnoreParentToggle"),
    c1!("layout_group.enabled", "LayoutGroupEnableToggle"),
    ("layout_group.padding", &["CanvasEdit_LayoutPadLeft", "CanvasEdit_LayoutPadRight", "CanvasEdit_LayoutPadTop", "CanvasEdit_LayoutPadBottom"]),
    ("layout_group.child_alignment", &["LayoutAlign_0", "LayoutAlign_1", "LayoutAlign_2", "LayoutAlign_3", "LayoutAlign_4", "LayoutAlign_5", "LayoutAlign_6", "LayoutAlign_7", "LayoutAlign_8"]),
    ("layout_group.kind", &["LayoutKindPickBtn", "CanvasEdit_LayoutSpacing", "LayoutReverseToggle", "LayoutCtrlWidthToggle", "LayoutCtrlHeightToggle", "LayoutExpandWidthToggle", "LayoutExpandHeightToggle", "CanvasEdit_LayoutCellX", "CanvasEdit_LayoutCellY", "CanvasEdit_LayoutGridSpaceX", "CanvasEdit_LayoutGridSpaceY", "LayoutStartCornerPickBtn", "LayoutStartAxisPickBtn", "LayoutConstraintPickBtn", "CanvasEdit_LayoutConstraintCount"]),
    c1!("layout_element.ignore_layout", "LayoutElemIgnoreToggle"),
    le2!("layout_element.min_width", "MinW"), le2!("layout_element.min_height", "MinH"),
    le2!("layout_element.preferred_width", "PrefW"), le2!("layout_element.preferred_height", "PrefH"),
    le2!("layout_element.flexible_width", "FlexW"), le2!("layout_element.flexible_height", "FlexH"),
    c1!("content_size_fitter.enabled", "FitterEnableToggle"),
    c1!("content_size_fitter.horizontal_fit", "FitterHorizPickBtn"), c1!("content_size_fitter.vertical_fit", "FitterVertPickBtn"),
    c1!("aspect_ratio_fitter.mode", "CanvasPick_AspectMode"), c1!("aspect_ratio_fitter.aspect_ratio", "CanvasEdit_AspectRatio"),
    c1!("ui_rect_mask_2d.enabled", "Chk_RectMaskEnabled"),
    ("ui_rect_mask_2d.padding", &["Input_MaskPadLeft", "Input_MaskPadBottom", "Input_MaskPadRight", "Input_MaskPadTop"]),
    ("ui_rect_mask_2d.softness", &["Input_MaskSoftnessX", "Input_MaskSoftnessY"]),
    c1!("ui_scroll_rect.enabled", "Chk_ScrollEnabled"), c1!("ui_scroll_rect.viewport", "Slot_ScrollViewport"),
    c1!("ui_scroll_rect.content", "Slot_ScrollContent"), c1!("ui_scroll_rect.horizontal", "Chk_ScrollHorizontal"),
    c1!("ui_scroll_rect.vertical", "Chk_ScrollVertical"), c1!("ui_scroll_rect.movement_type", "Drop_ScrollMovementType"),
    c1!("ui_scroll_rect.scroll_sensitivity", "Input_ScrollSensitivity"), c1!("ui_scroll_rect.drag_threshold_px", "Input_ScrollDragThreshold"),
    ("ui_scroll_rect.normalized_position", &["Input_ScrollNormX", "Input_ScrollNormY", "Slider_CanvasScrollNorm0", "Slider_CanvasScrollNorm1"]),
    ("ui_input_field.interactable", &["Chk_InputHeaderInteractable", "Chk_InputInteractable"]),
    c1!("ui_input_field.read_only", "Chk_InputReadOnly"), c1!("ui_input_field.text", "Input_FieldInitialText"),
    c1!("ui_input_field.character_limit", "Input_FieldCharLimit"), c1!("ui_input_field.line_type", "Drop_FieldLineType"),
    c1!("ui_input_field.content_type", "Drop_FieldContentType"), c1!("ui_input_field.text_entity", "Slot_InputTextEntity"),
    c1!("ui_input_field.placeholder_entity", "Slot_InputPlaceholderEntity"), c1!("ui_input_field.normal_color", "Color_InputNormal"),
    c1!("ui_input_field.focused_color", "Color_InputFocused"), c1!("ui_input_field.disabled_color", "Color_InputDisabled"),
    c1!("ui_slider.interactable", "Chk_SliderHeaderInteractable"), c1!("ui_slider.direction", "Drop_SliderDirection"),
    c1!("ui_slider.min_value", "Input_SliderMin"), c1!("ui_slider.max_value", "Input_SliderMax"),
    c1!("ui_slider.whole_numbers", "Chk_SliderWholeNumbers"), ("ui_slider.value", &["Input_SliderValue", "Slider_SliderValue"]),
    c1!("ui_slider.step_size", "Input_SliderStep"), c1!("ui_slider.fill_rect", "Slot_SliderFill"),
    c1!("ui_slider.handle_rect", "Slot_SliderHandle"), c1!("ui_slider.target_graphic", "Slot_SliderTargetGraphic"),
    ("ui_slider.on_value_changed", &["Drop_SliderOnChanged", "Input_SliderTarget", "Input_SliderPrefix", "Input_SliderDecimals", "Input_SliderScript"]),
    c1!("ui_slider.normal_color", "Color_SliderNormal"), c1!("ui_slider.hovered_color", "Color_SliderHovered"),
    c1!("ui_slider.pressed_color", "Color_SliderPressed"), c1!("ui_slider.focused_color", "Color_SliderFocused"),
    c1!("ui_slider.disabled_color", "Color_SliderDisabled"),
    c1!("ui_scrollbar.interactable", "Chk_ScrollbarHeaderInteractable"), c1!("ui_scrollbar.axis", "Drop_ScrollbarAxis"),
    c1!("ui_scrollbar.handle_rect", "Slot_ScrollbarHandle"), c1!("ui_scrollbar.scroll_rect", "Slot_ScrollbarScrollRect"),
    c1!("ui_scrollbar.value", "Input_ScrollbarValue"), c1!("ui_scrollbar.size", "Input_ScrollbarSize"),
    c1!("ui_toggle.interactable", "Chk_ToggleHeaderInteractable"), c1!("ui_toggle.is_on", "Chk_ToggleIsOn"),
    c1!("ui_toggle.group", "Slot_ToggleGroup"), c1!("ui_toggle.graphic", "Slot_ToggleGraphic"),
    c1!("ui_toggle.target_graphic", "Slot_ToggleTargetGraphic"),
    ("ui_toggle.on_value_changed", &["Drop_ToggleOnChanged", "Input_ToggleTarget", "Input_ToggleOnText", "Input_ToggleOffText", "Chk_ToggleInvert", "Input_ToggleScript"]),
    c1!("ui_toggle.normal_color", "Color_ToggleNormal"), c1!("ui_toggle.hovered_color", "Color_ToggleHovered"),
    c1!("ui_toggle.pressed_color", "Color_TogglePressed"), c1!("ui_toggle.focused_color", "Color_ToggleFocused"),
    c1!("ui_toggle.disabled_color", "Color_ToggleDisabled"),
    c1!("ui_toggle_group.enabled", "Chk_ToggleGroupEnabled"), c1!("ui_toggle_group.allow_switch_off", "Chk_ToggleGroupAllowOff"),
    c1!("ui_dropdown.interactable", "Chk_DropdownHeaderInteractable"), c1!("ui_dropdown.options", "Btn_DropdownAddOpt"),
    c1!("ui_dropdown.value", "Drop_DropdownValue"), c1!("ui_dropdown.placeholder_text", "Input_DropdownPlaceholder"),
    c1!("ui_dropdown.max_visible_items", "Input_DropdownMaxVisible"), c1!("ui_dropdown.item_height", "Input_DropdownItemHeight"),
    c1!("ui_dropdown.caption_text", "Slot_DropdownCaptionText"), c1!("ui_dropdown.caption_image", "Slot_DropdownCaptionImage"),
    c1!("ui_dropdown.target_graphic", "Slot_DropdownTargetGraphic"),
    ("ui_dropdown.on_value_changed", &["Drop_DropdownOnChanged", "Input_DropdownTarget", "Input_DropdownPrefix", "Chk_DropdownSyncUseText", "Input_DropdownScript"]),
    c1!("ui_dropdown.normal_color", "Color_DropdownNormal"), c1!("ui_dropdown.hovered_color", "Color_DropdownHovered"),
    c1!("ui_dropdown.pressed_color", "Color_DropdownPressed"), c1!("ui_dropdown.focused_color", "Color_DropdownFocused"),
    c1!("ui_dropdown.disabled_color", "Color_DropdownDisabled"),
    c1!("rigid_body_2d.enabled", "P2BodyEnabled"), c1!("collider_2d.enabled", "P2ColliderEnabled"),
    ("buoyancy_effector_2d.enabled", &[crate::physics_2d::buoyancy_effector::ENABLE]),
    c1!("buoyancy_effector_2d.surface_offset", "CanvasEdit_P2_BuoyancyOffset_0"),
    c1!("buoyancy_effector_2d.density", "CanvasEdit_P2_BuoyancyDensity_0"),
    c1!("buoyancy_effector_2d.linear_drag", "CanvasEdit_P2_BuoyancyLinearDrag_0"),
    c1!("buoyancy_effector_2d.angular_drag", "CanvasEdit_P2_BuoyancyAngularDrag_0"),
    ("buoyancy_effector_2d.affected_layers", &[crate::physics_2d::buoyancy_effector::MASK]),
    c1!("sprite_shape_2d.enabled", "Chk_SpriteShapeEnabled"), c1!("sprite_shape_2d.control_points", "Btn_SpriteShapeEditSpline"),
    c1!("sprite_shape_2d.is_closed", "Chk_ShapeClosed"), c1!("sprite_shape_2d.end_cap_mode", "Pick_ShapeEndCap"),
    c1!("sprite_shape_2d.end_cap_length", "Input_ShapeCapLength"), c1!("sprite_shape_2d.spline_detail_tolerance", "Input_ShapeDetailTol"),
    c1!("sprite_shape_2d.fill_enabled", "Chk_ShapeFillEnabled"), c1!("sprite_shape_2d.fill_sprite", "ShapeFillSpritePickBtn"),
    c1!("sprite_shape_2d.fill_color", "OpenColor_ShapeFill"), c1!("sprite_shape_2d.fill_pixels_per_unit_scale", "Input_ShapeFillPpuScale"),
    ("sprite_shape_2d.fill_uv_offset", &["Input_ShapeFillUvOffX", "Input_ShapeFillUvOffY"]),
    c1!("sprite_shape_2d.edge_enabled", "Chk_ShapeEdgeEnabled"), c1!("sprite_shape_2d.edge_sprite", "ShapeEdgeSpritePickBtn"),
    c1!("sprite_shape_2d.edge_color", "OpenColor_ShapeEdge"), c1!("sprite_shape_2d.edge_width", "Input_ShapeEdgeWidth"),
    c1!("sprite_shape_2d.edge_offset", "Input_ShapeEdgeOffset"), c1!("sprite_shape_2d.edge_uv_mode", "Pick_ShapeEdgeUvMode"),
    c1!("sprite_shape_2d.miter_limit", "Input_ShapeMiterLimit"), c1!("sprite_shape_2d.collider_sync", "Pick_ShapeColliderSync"),
    c1!("sprite_shape_2d.collider_simplify_tolerance", "Input_ShapeSimplifyTol"), c1!("sprite_shape_2d.sorting_layer", "ShapeSortingLayerPickBtn"),
    c1!("sprite_shape_2d.order_in_layer", "Input_ShapeOrderInLayer"), c1!("sprite_shape_2d.light_mode", "Pick_ShapeLightMode"),
    c1!("tilemap.enabled", "TilemapEnabledToggle"), c1!("tilemap.cells", "TilemapCellsOverrideRow"),
];

const MESH_FOLDS: [(&str, super::PrefabMeshSection); 3] = [
    ("Fold_MeshFilter", super::PrefabMeshSection::Filter),
    ("Fold_Mesh", super::PrefabMeshSection::Renderer),
    ("Fold_Material", super::PrefabMeshSection::Material),
];
const COMPONENT_HEADER_REVERTS: &[&str] = &[
    "sprite.enabled", "spot_light.enabled", "tilemap.enabled", "tilemap_collider_2d.enabled",
    "one_way_platform_2d.enabled", "line_renderer_2d.enabled", "particle_system_2d.collision", "character_controller_3d.enabled",
];

pub(super) fn component_menu_id(key: &str, suffix: &str) -> String {
    if let Some((_, _, menu)) = authoring_2d::COMPONENTS.iter().find(|(c, _, _)| *c == key) { return (*menu).into(); }
    if let Some(slot) = suffix.strip_prefix("Script_") { return format!("ScriptMenu_{slot}"); }
    if key == "audio_source" { return "CompMenu_AudioSrc".to_owned(); }
    if let Some((_, _, menu)) = JOINT_2D_UI.iter().find(|(c, ..)| *c == key) { return (*menu).into(); }
    if let Some((_, menu)) = JOINT_3D_MENUS.iter().find(|(c, _)| *c == key) { return (*menu).into(); }
    format!("CompMenu_{suffix}")
}

pub(super) fn fold_component(fold: &str) -> Option<&'static str> {
    if fold == "Fold_Light" { return Some("dir_light"); }
    if let Some((key, _, _)) = authoring_2d::COMPONENTS.iter().find(|(_, id, _)| *id == fold) { return Some(key); }
    let suffix = fold.strip_prefix("Fold_")?;
    COMPONENTS.iter().find(|(_, id)| *id == suffix).map(|(key, _)| *key)
}

pub(super) fn component_fold(key: &str) -> Option<String> {
    if let Some((_, fold, _)) = authoring_2d::COMPONENTS.iter().find(|(c, _, _)| *c == key) { return Some((*fold).into()); }
    match key {
        "lod_group" => return Some(crate::inspector_lod_group::HEADER.into()),
        "rigid_body_2d" => return Some("P2FoldBody".into()),
        "collider_2d" => return Some("P2FoldCollider".into()),
        "buoyancy_effector_2d" => return Some(crate::physics_2d::buoyancy_effector::FOLD.into()),
        _ => {}
    }
    if let Some((_, fold, _)) = JOINT_2D_UI.iter().find(|(c, ..)| *c == key) { return Some((*fold).into()); }
    if let Some(slot) = key.strip_prefix("scripts.") { return Some(format!("Fold_Script_{slot}")); }
    COMPONENTS.iter().find(|(c, _)| *c == key).map(|(_, fold)| format!("Fold_{fold}"))
}

pub(super) fn destination_fold(key: &str) -> Option<String> {
    if crate::rig_3d::prefab_anchor(key).is_some() { return Some(crate::rig_3d::FOLD.into()); }
    if let Some((fold, _)) = MESH_FOLDS.into_iter().find(|(_, s)| s.fields().contains(&key)) { return Some(fold.into()); }
    if matches!(key, "camera_target_texture" | "camera_target_texture.target") { return Some("Fold_Camera".into()); }
    if collider_surface_field(key) || matches!(key, "collider_geometry_3d" | "collider_geometry_3d.shape") { return component_fold("collider_3d"); }
    if matches!(key, "ui_canvas.scale_mode" | "ui_canvas.reference_resolution" | "ui_canvas.match_width_or_height" | "ui_canvas.scale_factor") { return Some("Fold_CanvasScaler".into()); }
    key.parse::<PrefabFieldId>().ok()?.component_key().and_then(component_fold)
}

// A disabled Add Chain button still anchors the list override when the rig is missing or full.
pub(super) fn panel_target(name: &str) -> bool {
    name == "Btn_IkAddChain" || name.starts_with("Slider_")
        && FIELDS.iter().chain(AUDIO_FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).any(|(_, controls)| controls.contains(&name))
}

pub(super) fn field_controls(key: &str, entity: Entity) -> Vec<String> {
    if let Some(anchor) = crate::rig_3d::prefab_anchor(key) { return vec![anchor.into()]; }
    if canvas_assets::is_field(key) { return canvas_assets::controls(key); }
    if let Some((_, controls)) = OBSTACLE_FIELDS.iter().find(|(f, _)| *f == key) { return controls.iter().map(|c| format!("{c}@{}", entity.to_bits())).collect(); }
    if let Some((_, control)) = AGENT_FIELDS.iter().find(|(f, _)| *f == key) { return vec![format!("{control}@{}", entity.to_bits())]; }
    match key {
        "collider_material_3d" => return vec!["Btn_Col3dMaterialPick".into()],
        "physics_combine_3d" => return vec!["Btn_Col3dCombineFriction".into()],
        "collider_geometry_3d" | "collider_geometry_3d.shape" => return vec!["Fold_P3Geometry".into(), "ColShapePickBtn".into()],
        _ => {}
    }
    if let Some(ids) = crate::inspector_components::physics_3d::advanced::prefab_controls(key) { return ids; }
    if let Some((_, controls)) = PHYSICS_FIELDS.iter().chain(extended_joints::FIELDS.iter()).find(|(f, _)| *f == key) {
        let mut result: Vec<String> = controls.iter().map(ToString::to_string).collect();
        if JOINT_2D_UI.iter().any(|(prefix, ..)| key.starts_with(prefix) && key.as_bytes().get(prefix.len()) == Some(&b'.')) {
            result.extend(controls.iter().filter_map(|id| {
                if let Some(number) = id.strip_prefix("CanvasEdit_") { Some(format!("P2Readonly::{number}")) }
                else if id.starts_with("P2") && !id.contains("::") { Some(format!("{id}::readonly")) }
                else { None }
            }));
        }
        return result;
    }
    if let Some((_, controls)) = FIELDS.iter().chain(AUDIO_FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).find(|(f, _)| *f == key) {
        return controls.iter().map(ToString::to_string).collect();
    }
    let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) else { return Vec::new(); };
    match field {
        "@enabled" => vec![format!("ScriptEnable_{slot}")],
        "@script" => vec![format!("ScriptAssetPick_{slot}")],
        _ => vec![format!("ScriptField_{slot}_{field}"), format!("ScriptField_{slot}_{field}_X"), format!("ScriptField_Entity_{slot}_{field}"), format!("ScriptField_Asset_{slot}_{field}")],
    }
}

pub(super) fn enabled(name: &str, app: &App, state: &EditorState, entity: Entity) -> bool {
    let Some(node) = linked(app, entity) else { return false };
    match name {
        "PrefabSelectAssetBtn" => super::prefab_ops::source_path(state, node).is_some(),
        "PrefabSelectBaseBtn" => super::base_path(app, state, node).is_some(),
        "PrefabSelectNestedChildBtn" => super::scene_position(&app.world, entity).is_some_and(|p| super::prefab_ops::nested_child_path(state, &p).is_some()),
        "PrefabRevertNestedPositionBtn" => super::scene_position(&app.world, entity).is_some_and(|p| super::prefab_ops::can_revert_position(state, app, node, &p)),
        "PrefabUnpackBtn" => super::prefab_ops::can_unpack(state, app, node),
        "PrefabRescanSourceBtn" => !state.is_playing,
        "PrefabRevertAllBtn" | "PrefabRevertMenuBtn" => super::prefab_ops::can_revert_instance(state, app, node),
        _ if name.starts_with("Revert") => super::prefab_ops::can_revert_member(state, entity, node) && name.strip_prefix("RevertField_").is_none_or(|k| can_revert_row(state, app, entity, k)),
        _ => true,
    }
}

fn can_revert_row(state: &EditorState, app: &App, entity: Entity, key: &str) -> bool {
    use crate::inspector_image_fill_actions::slicing;
    text_gradient::field_editable(key, state, &app.world, entity) && (!matches!(key, slicing::CENTER_KEY | slicing::MULTIPLIER_KEY) || slicing::editable(state, app, entity).is_some())
}

fn locate(tree: &UiTree, name: &str) -> Option<UiNodeId> { tree.find_by_name(name) }

fn collect_subtree(tree: &UiTree, root: UiNodeId, mut visit: impl FnMut(UiNodeId, &me_ui::UiNode)) {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = tree.get(id) else { continue; };
        visit(id, node);
        stack.extend(node.children.iter().rev().copied());
    }
}
pub(super) fn is_whole(key: &str) -> bool { key.parse::<PrefabFieldId>().is_ok_and(|field| field.component_key() == Some(key)) }

fn marks_control_directly(key: &str) -> bool {
    crate::rig_3d::prefab_anchor(key).is_some() || key == "collider_geometry_3d.shape"
        || crate::inspector_components::physics_3d::advanced::prefab_controls(key).is_some()
        || PHYSICS_FIELDS.iter().chain(extended_joints::FIELDS.iter()).chain(sprite_bindings::FIELDS).chain(OBSTACLE_FIELDS).any(|(f, _)| *f == key)
        || AGENT_FIELDS.iter().any(|(f, _)| *f == key)
}

#[cfg(test)]
pub(super) fn marks_control_directly_for_test(key: &str) -> bool { marks_control_directly(key) }
pub(super) fn supports_list_apply(key: &str) -> bool { marks_control_directly(key) || authoring_2d::FIELDS.iter().any(|(f, _)| *f == key) || canvas_assets::is_field(key) }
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
fn header_field(key: &str) -> bool { matches!(key, "active" | "name" | "is_static" | "tag" | "layer") || row_toggle(key) || COMPONENT_HEADER_REVERTS.contains(&key) }

fn mark_label(tree: &mut UiTree, row: UiNodeId, narrow: bool) {
    for id in tree.get(row).unwrap().children.clone() {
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
    let stacked = tree.get(row).is_some_and(|c| {
        c.name.strip_suffix("::controls").is_some_and(|name| c.parent.and_then(|id| tree.get(id)).is_some_and(|g| g.name == name))
            || c.name.ends_with("::controls") && c.parent.and_then(|id| tree.get(id)).is_some_and(|g| g.children.iter().any(|&id| tree.get(id).unwrap().name.ends_with("::title")))
    });
    if !header && (stacked || tree.get(row).is_some_and(|r| r.name.ends_with("::axes"))) { row = tree.get(row).unwrap().parent.unwrap_or(row); }
    row
}

fn mark_controls(tree: &mut UiTree, state: &EditorState, key: &str, ids: impl IntoIterator<Item = String>, stop_after_first: bool, fixed_height: Option<f32>) {
    let mut hits = state.prefab_ui.field_hits.borrow_mut();
    for name in ids {
        let Some(control) = locate(tree, &name) else { continue; };
        let height = fixed_height.unwrap_or_else(|| tree.get(control).unwrap().style.height.unwrap_or(20.0));
        strip(tree, control, &name, -2.0, height);
        hits.push((name, key.into()));
        if stop_after_first { break; }
    }
    if key == sprite_bindings::SOLVERS && let Some(content) = locate(tree, "InspectorContent") {
        collect_subtree(tree, content, |_, item| {
            if sprite_bindings::solver_control(&item.name) {
                hits.push((item.name.clone(), key.into()));
            }
        });
    }
}

pub(super) fn decorate_field(tree: &mut UiTree, app: &App, state: &EditorState, node: &PrefabInstanceNode, entity: Entity, width: f32, key: &str) {
    if canvas_assets::decorate(tree, app, state, node, entity, key) { return; }
    if marks_control_directly(key) {
        if node.overridden_fields.contains(key) { mark_controls(tree, state, key, field_controls(key, entity), key == "collider_geometry_3d.shape", None); }
        return;
    }
    if let Some((_, controls)) = AUDIO_FIELDS.iter().find(|(f, _)| *f == key) {
        if node.overridden_fields.contains(key) { mark_controls(tree, state, key, controls.iter().map(|&id| id.into()), false, None); }
        return;
    }
    // Siblings on the shared B/I/U/S row must not inherit each other's override or context menu.
    if let Some(id) = crate::inspector_2d::text_style::line_control(key, entity) {
        if node.overridden_fields.contains(key) { mark_controls(tree, state, key, [id], true, Some(22.0)); }
        return;
    }
    let controls = field_controls(key, entity);
    let Some(control) = controls.iter().find_map(|name| locate(tree, name)) else { return; };
    let placement = me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key)
        && (entity == node.instance_root || super::prefab_ops::nested_placement_locked(app, entity, key));
    if !placement && !node.overridden_fields.contains(key) { return; }
    let header = header_field(key);
    let row = field_row(tree, control, key, header);
    let name = tree.get(row).unwrap().name.clone();
    let can_revert = super::prefab_ops::can_revert_member(state, entity, node) && can_revert_row(state, app, entity, key);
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
    {
        let mut hits = state.prefab_ui.field_hits.borrow_mut();
        if !header {
            hits.push((name.clone(), key.into()));
            if let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|k| k.split_once('.')) { hits.push((format!("ScriptProperty_{slot}_{field}"), key.into())); }
        }
        hits.extend(controls.iter().cloned().map(|id| (id, key.into())));
        let mut children = vec![row];
        while let Some(id) = children.pop() {
            let n = tree.get(id).unwrap();
            if id == row || !header && n.name.contains("::") { children.extend(n.children.iter().copied()); }
            if !header && !n.name.contains("::") && id != row && !controls.contains(&n.name)
                && !matches!(n.name.as_str(), "ShapeFillLocateBtn" | "ShapeFillClearBtn" | "ShapeEdgeLocateBtn" | "ShapeEdgeClearBtn")
                && !FIELDS.iter().chain(authoring_2d::FIELDS).any(|(_, ids)| ids.contains(&n.name.as_str())) { hits.push((n.name.clone(), key.into())); }
        }
    }
    let title = tree.get(row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title"));
    if placement {
        let pin = kit::icon(tree, format!("{name}::placement_pin"), ic::MAP_PIN, 11.0, pk::MUTED);
        tree.set_style(pin, UiStyle { absolute_pos: Some([50.0, 2.0]), hit_test_transparent: true, ..tree.get(pin).unwrap().style });
        tree.add_child(title.unwrap_or(row), pin);
        return;
    }
    let control_name = tree.get(control).unwrap().name.clone();
    let anchor = if header { control } else { title.unwrap_or(row) };
    let height = tree.get(anchor).unwrap().style.height.unwrap_or(24.0);
    let bar = strip(tree, anchor, if header { &control_name } else { &name }, if header { -3.0 } else { -6.0 }, height);
    if key.starts_with("sprite_shape_2d.") || key.starts_with("ui_image.fill.") { tree.set_style(bar, UiStyle { width: Some(2.0), fill_color: pk::IC_CANVAS, ..tree.get(bar).unwrap().style }); }
    if header {
        mark_label(tree, control, false);
        let label_id = match key { "is_static" => "InspStaticToggle::lbl", "tag" => "InspTag::l", "layer" => "InspLayer::l", _ => "" };
        if let Some(lbl) = locate(tree, label_id) { tree.set_style(lbl, UiStyle { text_color: pk::HI, font: FontKind::SansSemibold, ..tree.get(lbl).unwrap().style }); }
    } else {
        let caption = tree.get(row).unwrap().parent.filter(|&id| tree.get(id).unwrap().name.ends_with("RowGroup")).or(title).unwrap_or(row);
        let compact = width < 230.0 && !key.starts_with("canvas_renderer.") && !matches!(key, crate::inspector_image_fill::gradient::KEY | text_gradient::KEY | text_gradient::TAGS_KEY | "ui_image.fill.amount" | "ui_shadow.offset" | "ui_outline.width");
        mark_label(tree, caption, compact);
    }
    if matches!(key, "is_static" | "tag" | "layer" | crate::inspector_image_fill::gradient::KEY) || row_toggle(key) || key == "name" && state.focused_input == FocusedInput::InspectorName { return; }
    let (text, icon, button_width) = if key == "tilemap.cells" { ("Revert Cells", None, 82.0) }
        else { ("", Some(ic::ROTATE_CCW), if key.starts_with("sprite_shape_2d.") { 20.0 } else { super::FIELD_REVERT_WIDTH }) };
    let target = if COMPONENT_HEADER_REVERTS.contains(&key) { row } else { title.unwrap_or(row) };
    let target_style = tree.get(target).unwrap().style;
    if width < 230.0 && target_style.direction == FlexDir::Row && !header {
        tree.set_style(target, UiStyle { gap: 4.0, ..target_style });
        if key == "sprite.order_in_layer" && title.is_none() {
            for id in ["OrderDecBtn", "OrderIncBtn"].into_iter().filter_map(|id| locate(tree, id)).collect::<Vec<_>>() {
                tree.set_style(id, UiStyle { width: Some(20.0), flex_shrink: 0.0, ..tree.get(id).unwrap().style });
            }
        }
    }
    // In the entity header keep the name revert alongside its editor, before Static.
    button(tree, state, target, &format!("RevertField_{key}"), text, icon, [button_width, 20.0], can_revert, false);
}

pub(super) fn decorate(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let source = registered_source(app, node);
    let variant = source.and_then(|s| s.variant.as_ref());
    let is_variant = variant.is_some() || source.is_some_and(|s| s.variant_issue.is_some());
    for (fold, section) in MESH_FOLDS {
        let Some(header) = locate(tree, fold) else { continue };
        let whole = node.overridden_fields.contains("mesh") && section == super::PrefabMeshSection::Renderer;
        if whole || section.fields().iter().any(|&f| node.overridden_fields.contains(f)) { strip(tree, header, fold, 0.0, 28.0); }
        if whole && source_record(app, node).is_some_and(|r| r.mesh.is_none()) {
            let badge = kit::text(tree, "Fold_Mesh::added_badge", "+ Added", 10.0, pk::PREFAB_BLUE, FontKind::SansSemibold, Some(43.0));
            tree.add_child(header, badge);
        }
        if is_variant && section == super::PrefabMeshSection::Renderer { attach_origin(tree, state, header, "mesh", origin_label(app, entity, "mesh"), false, width); }
    }
    let mut headers = Vec::new();
    collect_subtree(tree, content, |id, item| {
        let (suffix, physics_key) = match item.name.as_str() {
            "Fold_Mesh" => return,
            crate::inspector_lod_group::HEADER => ("LodGroup", Some("lod_group")),
            "P2FoldBody" => ("", Some("rigid_body_2d")),
            "P2FoldCollider" => ("", Some("collider_2d")),
            name => match JOINT_2D_UI.iter().find(|(_, fold, _)| *fold == name) {
                Some((key, ..)) => ("", Some(*key)),
                None if !name.starts_with("Fold_") => ("", match fold_component(name) { Some(k) => Some(k), None => return }),
                None => (match name.strip_prefix("Fold_") { Some(s) => s, None => return }, None),
            },
        };
        let key = if let Some(key) = physics_key { key.to_owned() }
            else if let Some(slot) = suffix.strip_prefix("Script_") { format!("scripts.{slot}") }
            else { match fold_component(&item.name) { Some(k) => k.to_owned(), None => return } };
        let header = item.parent.filter(|&p| tree.get(p).unwrap().name.ends_with("::Header")).unwrap_or(id);
        headers.push((header, item.name.clone(), suffix.to_owned(), key));
    });
    for (header, header_id, suffix, key) in headers {
        let added = node.overridden_fields.contains(&key) && source_record(app, node).is_some_and(|s| key.parse::<PrefabFieldId>().is_ok_and(|f| read_prefab_field(s, &f).is_ok_and(|v| v.is_none())));
        let covered = node.overridden_fields.iter().any(|f| me_scene::prefab_diff::in_component_scope(f, &key));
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
    for key in ["is_static", "tag", "layer", "transform.translation", "rect_transform.anchored_position"] { decorate_field(tree, app, state, node, entity, width, key); }
    for key in &node.overridden_fields {
        if !matches!(key.as_str(), "active" | "name" | "is_static" | "tag" | "layer" | "transform.translation" | "rect_transform.anchored_position") && !is_whole(key) {
            decorate_field(tree, app, state, node, entity, width, key);
        }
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
    if is_variant { decorate_origins(tree, app, state, entity, node, width); }
    if let Some(variant) = variant { append_variant_keys(tree, app, state, content, entity, node, variant); }
}

fn decorate_origins(tree: &mut UiTree, app: &App, state: &EditorState, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let script_keys = app.world.get::<me_script::model::ScriptComponents>(entity).into_iter().flat_map(|s| s.slots.iter()).flat_map(|slot| {
        let id = slot.slot_id;
        [format!("scripts.{id}.@script"), format!("scripts.{id}.@enabled")].into_iter().chain(slot.fields.iter().map(move |f| format!("scripts.{id}.{}", f.name)))
    }).collect::<Vec<_>>();
    let keys = FIELDS.iter().chain(PHYSICS_FIELDS).chain(extended_joints::FIELDS).chain(authoring_2d::FIELDS).chain(sprite_bindings::FIELDS).chain(OBSTACLE_FIELDS).map(|(k, _)| *k)
        .chain(AGENT_FIELDS.iter().map(|(k, _)| *k)).chain(script_keys.iter().map(String::as_str))
        .chain(me_scene::physics_3d_inspector::COMPONENTS.iter().flat_map(|c| c.fields.iter().map(|f| f.key)));
    let mut occupied = std::collections::HashSet::new();
    let (has_canvas, has_geometry) = (app.world.get::<me_scene::UiCanvas>(entity).is_some(), app.world.get::<me_physics::ColliderGeometry3D>(entity).is_some());
    for key in keys {
        if key == "collider_geometry_3d.shape" && !has_geometry || key.starts_with("canvas_scaler.") && has_canvas || key.starts_with("ui_canvas.") && !has_canvas { continue; }
        if entity == node.instance_root && me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key) { continue; }
        let Some(control) = field_controls(key, entity).iter().find_map(|name| tree.find_by_name(name)) else { continue; };
        if !occupied.insert(control) { continue; }
        let header = header_field(key);
        attach_origin(tree, state, field_row(tree, control, key, header), key, origin_label(app, entity, key), header, width);
    }
}

fn attach_origin(tree: &mut UiTree, state: &EditorState, row: UiNodeId, key: &str, origin: &str, named: bool, width: f32) {
    let caption = if named { format!("{} · {origin}", title(key)) } else { origin.into() };
    let id = format!("PrefabOrigin_{key}");
    let color = if matches!(origin, "Instance" | "Variant") { pk::PREFAB_BLUE } else { pk::MUTED };
    let style = tree.get(row).unwrap().style;
    let badge_width = (kit::measure(&caption, 10.0, FontKind::Sans) + 2.0).min((width - 24.0).min(style.width.unwrap_or(width) - 8.0).max(0.0));
    let badge = kit::text(tree, &id, &caption, 10.0, color, FontKind::Sans, Some(badge_width));
    if let Some(height) = style.height {
        let [left, top, right, bottom] = style.padding_sides();
        tree.set_style(row, UiStyle { height: Some(height + 15.0), pad: Some([left, top, right, bottom + 15.0]), ..style });
        tree.set_style(badge, UiStyle { absolute_pos: Some([left.max(4.0), height]), ..tree.get(badge).unwrap().style });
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
        } else { format!("{} · {origin}", title(key.as_str())) };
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
    let value = record.and_then(|r| read_prefab_field(r, key).ok()).flatten();
    if is_whole(key.as_str()) { return if value.is_some() { "Present" } else { "Absent" }.into(); }
    let Some(value) = value else { return "—".into(); };
    if (key.as_str().ends_with(".color") || key.as_str().ends_with("_color")) && let Ok(rgba) = value.decode::<[f32; 4]>() {
        let [r, g, b, a] = rgba.map(|ch| (ch.clamp(0.0, 1.0) * 255.0).round() as u8);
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
    let (base, direct) = (field_value(base_record(variant, node), &field), field_value(source_record(app, node), &field));
    let pending = variant.dormant_keys.get(&node.source_entity_id).is_some_and(|keys| keys.contains(&field));
    let variant_value = if pending {
        match variant.document.patches.iter().find(|p| p.source_entity_id == node.source_entity_id).and_then(|p| p.fields.iter().find(|f| f.key == key)).map(|f| &f.op) {
            Some(PrefabVariantOp::Set(v)) => format!("Pending ({})", v.get_ron().chars().take(60).collect::<String>()),
            Some(PrefabVariantOp::Remove) => "Pending (Remove)".into(),
            None => "Pending".into(),
        }
    } else { direct };
    Some(format!("{} · {origin} | Base: {base} → Variant: {variant_value}", title(key)))
}

fn append_removed(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, is_variant: bool) {
    let source = source_record(app, node);
    let keys = source.map_or_else(|| node.overridden_fields.iter().cloned().collect::<Vec<_>>(), |s| me_scene::prefab_diff::prefab_field_ids(s).into_iter().map(|f| f.to_string()).collect());
    for key in keys {
        if !node.overridden_fields.contains(&key) || !is_whole(&key) || component_fold(&key).is_some_and(|fold| locate(tree, &fold).is_some()) { continue; }
        if key == "physics_combine_3d" || key == "collider_material_3d" && (app.world.get::<me_physics::ColliderMaterial3D>(entity).is_some() || app.world.get::<me_physics::Collider3D>(entity).is_none()) { continue; }
        if let Some(s) = source && !key.parse::<PrefabFieldId>().is_ok_and(|f| read_prefab_field(s, &f).is_ok_and(|v| v.is_some())) { continue; }
        let id = format!("PrefabRemovedComp_{key}");
        let row = kit::row(tree, &id, 26.0, 4.0, [8.0; 2]);
        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..tree.get(row).unwrap().style });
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
    key.split('.').map(|part| part.split('_').filter(|w| !w.is_empty()).map(|w| {
        let mut chars = w.trim_start_matches('@').chars();
        chars.next().map_or(String::new(), |first| first.to_uppercase().to_string() + chars.as_str())
    }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" · ")
}

pub(super) fn marked_component(app: &App, node: &PrefabInstanceNode, key: &str) -> Option<bool> {
    let whole = node.overridden_fields.contains(key);
    node.overridden_fields.iter().any(|f| me_scene::prefab_diff::in_component_scope(f, key))
        .then(|| whole && source_record(app, node).is_some_and(|s| key.parse::<PrefabFieldId>().is_ok_and(|f| read_prefab_field(s, &f).is_ok_and(|v| v.is_none()))))
}
