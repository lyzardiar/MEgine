//! Frozen text through MSCENE33 and branch-specific layouts through MSCENE36.

use super::common::AudioSourceV51;
use super::v9::GridV9;
use super::particle_v44::ParticleV44;
use super::v22::ImageV22;
use super::v14::particle_v23::{ParticleCollisionV31, ParticleV23};
use super::v25::SpriteV25;
use super::sprite_renderer::LegacySpriteRenderer;
use super::v6::{ColliderV6, RigidBodyV6};
use crate::{UiTextAlignH, UiTextAlignV};
use me_base::FontAssetRef;
use crate::format::*;
use super::v11::SlotV11;
use rkyv::{Archive, Deserialize, Serialize, rancor::Error};

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
enum ColliderShapeV35 {
    Cuboid { half_extents: [f32; 2] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    Polygon { vertices: Vec<[f32; 2]> },
}

// The complete five-shape layout used through MSCENE63.
#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct ColliderV35 {
    enabled: bool,
    shape: ColliderShapeV35,
    offset: [f32; 2],
    friction: f32,
    restitution: f32,
    density: f32,
    is_sensor: bool,
    collision_mask: u32,
}

#[cfg(test)]
impl From<Collider2D> for ColliderV35 {
    fn from(collider: Collider2D) -> Self {
        use me_physics::ColliderShape2D;
        let shape = match collider.shape {
            ColliderShape2D::Cuboid { half_extents } => ColliderShapeV35::Cuboid { half_extents },
            ColliderShape2D::Ball { radius } => ColliderShapeV35::Ball { radius },
            ColliderShape2D::CapsuleY { half_height, radius } => ColliderShapeV35::CapsuleY { half_height, radius },
            ColliderShape2D::CapsuleX { half_height, radius } => ColliderShapeV35::CapsuleX { half_height, radius },
            ColliderShape2D::Polygon { vertices } => ColliderShapeV35::Polygon { vertices },
            ColliderShape2D::MultiPolygon { .. } => panic!("MultiPolygon requires MSCEN109"),
            ColliderShape2D::Edge { .. } => panic!("Edge requires MSCENE64"),
        };
        Self { enabled: collider.enabled, shape, offset: collider.offset, friction: collider.friction, restitution: collider.restitution,
            density: collider.density, is_sensor: collider.is_sensor, collision_mask: collider.collision_mask }
    }
}

impl From<ColliderV35> for Collider2D {
    fn from(collider: ColliderV35) -> Self {
        use me_physics::ColliderShape2D;
        let shape = match collider.shape {
            ColliderShapeV35::Cuboid { half_extents } => ColliderShape2D::Cuboid { half_extents },
            ColliderShapeV35::Ball { radius } => ColliderShape2D::Ball { radius },
            ColliderShapeV35::CapsuleY { half_height, radius } => ColliderShape2D::CapsuleY { half_height, radius },
            ColliderShapeV35::CapsuleX { half_height, radius } => ColliderShape2D::CapsuleX { half_height, radius },
            ColliderShapeV35::Polygon { vertices } => ColliderShape2D::Polygon { vertices },
        };
        Self { enabled: collider.enabled, shape, offset: collider.offset, friction: collider.friction, restitution: collider.restitution,
            density: collider.density, is_sensor: collider.is_sensor, collision_mask: collider.collision_mask, material: None }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct TextV33 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
}

impl From<TextV33> for UiText {
    fn from(old: TextV33) -> Self {
        Self {
            text: old.text,
            font: old.font,
            fallback_fonts: old.fallback_fonts,
            font_size: old.font_size,
            line_height_scale: old.line_height_scale,
            color: old.color,
            h_align: old.h_align,
            v_align: old.v_align,
            wrap: old.wrap,
            raycast_target: old.raycast_target,
            ..Default::default()
        }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct TextV36 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
    rich_text: bool,
}

impl From<TextV36> for UiText {
    fn from(old: TextV36) -> Self {
        Self {
            text: old.text,
            font: old.font,
            fallback_fonts: old.fallback_fonts,
            font_size: old.font_size,
            line_height_scale: old.line_height_scale,
            color: old.color,
            h_align: old.h_align,
            v_align: old.v_align,
            wrap: old.wrap,
            raycast_target: old.raycast_target,
            rich_text: old.rich_text,
            ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<UiText> for TextV36 {
    fn from(text: UiText) -> Self {
        let UiText { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text, .. } = text;
        Self { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text }
    }
}

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct InlineTextV37 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
    rich_text: bool,
    inline_sprites_enabled: bool,
    inline_sprite_bindings: Vec<crate::InlineSpriteBinding>,
}

impl From<InlineTextV37> for UiText {
    fn from(old: InlineTextV37) -> Self {
        let InlineTextV37 { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text, inline_sprites_enabled, inline_sprite_bindings } = old;
        Self { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text, inline_sprites_enabled, inline_sprite_bindings, raycast_padding: [0.0; 4], auto_size: Default::default(), underline: false, strikethrough: false, linear_gradient: None, override_color_tags: false, ..Default::default() }
    }
}

#[cfg(test)]
impl From<UiText> for InlineTextV37 {
    fn from(text: UiText) -> Self {
        let UiText { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text, inline_sprites_enabled, inline_sprite_bindings, .. } = text;
        Self { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, rich_text, inline_sprites_enabled, inline_sprite_bindings }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct TextV83 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
    raycast_padding: [f32; 4],
    rich_text: bool,
    inline_sprites_enabled: bool,
    inline_sprite_bindings: Vec<crate::InlineSpriteBinding>,
}

impl From<TextV83> for UiText {
    fn from(old: TextV83) -> Self {
        let TextV83 { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings } = old;
        Self { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings, auto_size: Default::default(), underline: false, strikethrough: false, linear_gradient: None, override_color_tags: false, ..Default::default() }
    }
}

#[cfg(test)]
impl From<UiText> for TextV83 {
    fn from(text: UiText) -> Self {
        let UiText { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings, .. } = text;
        Self { text, font, fallback_fonts, font_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct TextV85 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    auto_size: crate::UiTextAutoSize,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
    raycast_padding: [f32; 4],
    rich_text: bool,
    inline_sprites_enabled: bool,
    inline_sprite_bindings: Vec<crate::InlineSpriteBinding>,
}

impl From<TextV85> for UiText {
    fn from(old: TextV85) -> Self {
        let TextV85 { text, font, fallback_fonts, font_size, auto_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings } = old;
        Self { text, font, fallback_fonts, font_size, auto_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings, underline: false, strikethrough: false, linear_gradient: None, override_color_tags: false, ..Default::default() }
    }
}

#[cfg(test)]
impl From<UiText> for TextV85 {
    fn from(text: UiText) -> Self {
        let UiText { text, font, fallback_fonts, font_size, auto_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings, .. } = text;
        Self { text, font, fallback_fonts, font_size, auto_size, line_height_scale, color, h_align, v_align, wrap, raycast_target, raycast_padding, rich_text, inline_sprites_enabled, inline_sprite_bindings }
    }
}

#[derive(Archive, Deserialize, Serialize)]
struct EntityV34<T, P, L, C, S, M> {
    stable_id: u64,
    name: String,
    tag: String,
    active: bool,
    layer: u8,
    is_static: bool,
    parent_id: Option<u64>,
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<SerializedMeshRenderer>,
    camera: Option<SerializedCamera3D>,
    dir_light: Option<super::common::DirLightRecord>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<S>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<ImageV22>,
    ui_text: Option<T>,
    ui_shadow: Option<super::v107_types::UiShadowV107>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<super::canvas_sprite_swap::ButtonV52>,
    rigid_body_2d: Option<RigidBodyV6>,
    collider_2d: Option<C>,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<GridV9>,
    tilemap: Option<SerializedTilemap>,
    ui_rect_mask_2d: Option<SerializedRectMask2D>,
    ui_scroll_rect: Option<SerializedScrollRect>,
    ui_input_field: Option<crate::format::legacy::input_field_v84::InputFieldV84>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<SlotV11>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<super::v107_types::Light2DV107>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<P>,
    content_size_fitter: Option<ContentSizeFitter>,
    ui_slider: Option<SerializedUiSlider>,
    ui_toggle: Option<super::canvas_sprite_swap::ToggleV52>,
    ui_toggle_group: Option<UiToggleGroup>,
    ui_dropdown: Option<super::DropdownBeforeLocalization>,
    ui_canvas_group: Option<SerializedCanvasGroup>,
    fixed_joint_2d: Option<SerializedFixedJoint2D>,
    hinge_joint_2d: Option<SerializedHingeJoint2D>,
    skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    sprite_skin_2d: Option<super::SpriteSkinV49>,
    camera_follow_2d: Option<crate::format::legacy::CameraFollowV72>,
    rigid_body_3d: Option<RigidBody3D>,
    collider_3d: Option<Collider3D>,
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<AudioSourceV51>,
    audio_listener: Option<super::common::AudioListenerUnit>,
    /// Authored ID for an in-memory snapshot keyed by ECS handles.
    #[doc(hidden)]
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    ui_mask: Option<SerializedUiMask>,
    ui_text_links: L,
    sprite_mask_2d: M,
}

#[derive(Archive, Deserialize, Serialize)]
struct SceneV34<T, P, L, C, S = SpriteV25, M = ()> {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV34<T, P, L, C, S, M>>,
}

pub(in crate::format) fn decode_bin_v35(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type PolygonScene = SceneV34<TextV33, ParticleV44, (), ColliderV35>;
    let scene = rkyv::from_bytes::<PolygonScene, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 35 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(into_current(scene, Into::into, |(), ()| (None, None, None)))
}

pub(in crate::format) fn decode_bin_v34(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type ParticleScene = SceneV34<TextV33, ParticleV44, (), ColliderV6>;
    type LinkScene = SceneV34<TextV36, ParticleV23<ParticleCollisionV31>, Option<crate::UiTextLinks>, ColliderV6>;
    // Both feature lines wrote MSCENE34. Byte-exact re-encoding guards
    // against interpreting one layout's padding as fields of the other.
    let particles = rkyv::from_bytes::<ParticleScene, Error>(payload).ok().filter(|scene| scene.schema_version == 34
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |(), ()| (None, None, None)));
    let links = rkyv::from_bytes::<LinkScene, Error>(payload).ok().filter(|scene| scene.schema_version == 34
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |links, ()| (links, None, None)));
    match (particles, links) {
        (Some(particles), Some(links)) if particles != links => Err(SceneFormatError::Binary("ambiguous MSCENE34 scene layout".into())),
        (Some(scene), _) | (_, Some(scene)) => Ok(scene),
        _ => Err(SceneFormatError::Binary("invalid MSCENE34 scene layout".into())),
    }
}

pub(in crate::format) fn decode_bin_v36(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type LinkScene = SceneV34<TextV36, ParticleV44, Option<UiTextLinks>, ColliderV35>;
    type SpriteMaskScene = SceneV34<TextV33, ParticleV44, (), ColliderV35, LegacySpriteRenderer, Option<SerializedSpriteMask2D>>;
    let links = rkyv::from_bytes::<LinkScene, Error>(payload).ok().filter(|scene| scene.schema_version == 36
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |links, ()| (links, None, None)));
    let masks = rkyv::from_bytes::<SpriteMaskScene, Error>(payload).ok().filter(|scene| scene.schema_version == 36
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |(), mask| (None, mask, None)));
    match (links, masks) {
        (Some(links), Some(masks)) if links != masks => Err(SceneFormatError::Binary("ambiguous MSCENE36 scene layout".into())),
        (Some(scene), _) | (_, Some(scene)) => Ok(scene),
        _ => Err(SceneFormatError::Binary("invalid MSCENE36 scene layout".into())),
    }
}

pub(in crate::format) fn decode_bin_v37(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type CameraScene = SceneV34<TextV36, ParticleV44, Option<UiTextLinks>, ColliderV35, SpriteV25, Option<SerializedCameraStack2D>>;
    type InlineScene = SceneV34<InlineTextV37, ParticleV44, Option<UiTextLinks>, ColliderV35>;
    // The Sprite Mask candidate appended text links after its mask field.
    type MaskScene = SceneV34<TextV36, ParticleV44, Option<SerializedSpriteMask2D>, ColliderV35, LegacySpriteRenderer, Option<UiTextLinks>>;
    let camera = rkyv::from_bytes::<CameraScene, Error>(payload).ok().filter(|scene| scene.schema_version == 37
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |links, stack| (links, None, stack)));
    let masks = rkyv::from_bytes::<MaskScene, Error>(payload).ok().filter(|scene| scene.schema_version == 37
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |mask, links| (links, mask, None)));
    let inline = rkyv::from_bytes::<InlineScene, Error>(payload).ok().filter(|scene| scene.schema_version == 37
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |links, ()| (links, None, None)));
    let mut matching = [camera, masks, inline].into_iter().flatten();
    let scene = matching.next().ok_or_else(|| SceneFormatError::Binary("invalid MSCENE37 scene layout".into()))?;
    if matching.any(|other| other != scene) { return Err(SceneFormatError::Binary("ambiguous MSCENE37 scene layout".into())); }
    Ok(scene)
}

pub(in crate::format) fn decode_bin_v38(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type InlineStackScene = SceneV34<InlineTextV37, ParticleV44, Option<UiTextLinks>, ColliderV35, SpriteV25, Option<SerializedCameraStack2D>>;
    let scene = rkyv::from_bytes::<InlineStackScene, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 38 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(into_current(scene, Into::into, |links, stack| (links, None, stack)))
}

type SceneTail = (Option<UiTextLinks>, Option<SerializedSpriteMask2D>, Option<SerializedCameraStack2D>);

fn into_current<T: Into<UiText>, P, L, C: Into<Collider2D>, S: Into<SerializedSpriteRenderer>, M>(scene: SceneV34<T, P, L, C, S, M>,
    particle: impl Fn(P) -> SerializedParticleSystem2D, tail: impl Fn(L, M) -> SceneTail,
) -> SceneAsset {
    SceneAsset {
        schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d, audio_startup_snapshot: None,
        entities: scene.entities.into_iter().map(|row| {
            let (ui_text_links, sprite_mask_2d, camera_stack_2d) = tail(row.ui_text_links, row.sprite_mask_2d);
            EntityRecord { line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None, sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
            stable_id: row.stable_id,
            name: row.name,
            tag: row.tag,
            active: row.active,
            layer: row.layer,
            is_static: row.is_static,
            parent_id: row.parent_id,
            sibling_index: row.sibling_index,
            translation: row.translation,
            rotation: row.rotation,
            scale: row.scale,
            mesh: row.mesh,
            camera: row.camera,
            dir_light: row.dir_light.map(Into::into),
            spot_light: None, point_light: row.point_light,
            sprite: row.sprite.map(Into::into),
            rect_transform: row.rect_transform,
            ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image.map(Into::into),
            ui_text: row.ui_text.map(Into::into),
            ui_shadow: row.ui_shadow.map(Into::into),
            ui_outline: row.ui_outline,
            ui_button: row.ui_button.map(Into::into),
            rigid_body_2d: row.rigid_body_2d.map(Into::into),
            collider_2d: row.collider_2d.map(Into::into),
            tilemap_collider_2d: row.tilemap_collider_2d,
            animation_player_2d: row.animation_player_2d,
            layout_group: row.layout_group,
            layout_element: row.layout_element,
            grid_2d: row.grid_2d.map(Into::into),
            tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d,
            ui_scroll_rect: row.ui_scroll_rect,
            ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None,
            ui_input_field: row.ui_input_field.map(Into::into),
            ui_navigation: row.ui_navigation,
            scripts: row.scripts.into_iter().map(Into::into).collect(),
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d.map(Into::into),
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d.map(&particle),
            content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider,
            ui_toggle: row.ui_toggle.map(Into::into),
            ui_toggle_group: row.ui_toggle_group,
            ui_dropdown: row.ui_dropdown.map(Into::into),
            ui_canvas_group: row.ui_canvas_group,
            fixed_joint_2d: row.fixed_joint_2d,
            hinge_joint_2d: row.hinge_joint_2d,
            skinned_mesh_3d: row.skinned_mesh_3d,
            sprite_skin_2d: row.sprite_skin_2d.map(Into::into),
            camera_follow_2d: row.camera_follow_2d.map(Into::into),
            rigid_body_3d: row.rigid_body_3d,
            collider_3d: row.collider_3d,
            fixed_joint_3d: row.fixed_joint_3d,
            hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source.map(Into::into),
            audio_listener: row.audio_listener.map(Into::into),
            snapshot_record_id: row.snapshot_record_id,
            prefab_link: row.prefab_link,
            ui_mask: row.ui_mask,
            ui_text_links, sprite_mask_2d, camera_stack_2d, localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
            sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
            timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
            collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
            canvas_renderer: None,
        }}).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene<T, P, L, C>(text: T, particle: Option<P>, links: L, collider: Option<C>) -> SceneV34<T, P, L, C> {
        scene_with_mask(text, particle, links, collider, None, ())
    }

    fn scene_with_mask<T, P, L, C, S, M>(text: T, particle: Option<P>, links: L, collider: Option<C>, sprite: Option<S>, mask: M) -> SceneV34<T, P, L, C, S, M> {
        SceneV34 {
            schema_version: 34, name: "Historical v34".into(), physics_2d: Default::default(), physics_3d: Default::default(),
            entities: vec![EntityV34 {
                stable_id: 1, name: "Fixture".into(), tag: String::new(), active: true, layer: 0, is_static: false,
                parent_id: None, sibling_index: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                mesh: None, camera: None, dir_light: None, point_light: None, sprite, rect_transform: None,
                ui_canvas: None, canvas_scaler: None, ui_image: None, ui_text: Some(text), ui_shadow: None, ui_outline: None, ui_button: None,
                rigid_body_2d: None, collider_2d: collider, tilemap_collider_2d: None, animation_player_2d: None, layout_group: None, layout_element: None,
                grid_2d: None, tilemap: None, ui_rect_mask_2d: None, ui_scroll_rect: None, ui_input_field: None, ui_navigation: None,
                scripts: Vec::new(), scripts_next_slot_id: None, light_2d: None, shadow_caster_2d: None, particle_system_2d: particle,
                content_size_fitter: None, ui_slider: None, ui_toggle: None, ui_toggle_group: None, ui_dropdown: None, ui_canvas_group: None,
                fixed_joint_2d: None, hinge_joint_2d: None, skinned_mesh_3d: None, sprite_skin_2d: None, camera_follow_2d: None,
                rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, audio_source: None, audio_listener: None,
                snapshot_record_id: None, prefab_link: None, ui_mask: None, ui_text_links: links, sprite_mask_2d: mask,
            }],
        }
    }

    fn read(magic: &[u8; 8], payload: &[u8]) -> SceneAsset {
        let mut bytes = magic.to_vec();
        bytes.extend_from_slice(payload);
        super::super::super::binary::decode_scene_bin(&bytes).unwrap()
    }

    #[test]
    fn canvas_text_links_and_particle_archives_preserve_both_v34_layouts() {
        let text = TextV33 { text: "old literal".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
            color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
        let particles = Some(ParticleV44 { trigger_only: true, ..Default::default() });
        let particle_scene = read(b"MSCENE34", &rkyv::to_bytes::<Error>(&scene(text, particles, (), None::<ColliderV6>)).unwrap());
        let row = &particle_scene.entities[0];
        assert_eq!(particle_scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(row.particle_system_2d.as_ref().unwrap().trigger_only);
        assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());

        let text = UiText { text: "<link=old>old</link>".into(), rich_text: true, ..Default::default() };
        let links = crate::UiTextLinks { interactable: false, ..Default::default() };
        let link_scene = read(b"MSCENE34", &rkyv::to_bytes::<Error>(&scene(TextV36::from(text), None::<ParticleV23<ParticleCollisionV31>>, Some(links), None::<ColliderV6>)).unwrap());
        let row = &link_scene.entities[0];
        assert_eq!(link_scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(row.ui_text.as_ref().unwrap().rich_text);
        assert!(!row.ui_text_links.as_ref().unwrap().interactable);
        assert!(row.particle_system_2d.is_none());
    }

    #[test]
    fn canvas_text_links_reads_mainline_v35_polygon_archive() {
        let text = TextV33 { text: "<link=legacy>旧版字面量</link>".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
            color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
        let collider = Collider2D { shape: me_physics::ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.5, 0.75], [0.0, 2.0]] },
            offset: [0.25, -0.5], friction: 0.75, is_sensor: true, collision_mask: 11, ..Default::default() };
        let particles = ParticleV44 { trigger_only: true, ..Default::default() };
        let mut mainline = scene(text, Some(particles.clone()), (), Some(ColliderV35::from(collider.clone())));
        mainline.schema_version = 35;
        let upgraded = read(b"MSCENE35", &rkyv::to_bytes::<Error>(&mainline).unwrap());
        let row = &upgraded.entities[0];
        assert_eq!(row.collider_2d.as_ref(), Some(&collider));
        assert_eq!(row.particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particles)));
        assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());
        assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(super::super::super::binary::decode_scene_bin(&encode_scene_bin(&upgraded).unwrap()).unwrap(), upgraded);
    }

    #[test]
    fn sprite_mask_and_canvas_links_read_both_v36_archives() {
        use me_physics::ColliderShape2D;
        use me_vfx::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};
        let mut particle = ParticleV44::default();
        particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(20), count: 2 });
        let polygon = Collider2D { shape: ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]] },
            offset: [0.5, -0.25], ..Default::default() };
        let mut link_scene = scene(
            TextV36::from(UiText { text: "<link=old>链接</link>".into(), rich_text: true, ..Default::default() }),
            Some(particle.clone()),
            Some(UiTextLinks { interactable: false, ..Default::default() }),
            Some(ColliderV35::from(polygon.clone())),
        );
        let mut target = scene(TextV36::from(UiText::default()), Some(ParticleV44 { trigger_only: true, ..Default::default() }), None, None::<ColliderV35>);
        target.entities[0].stable_id = 20;
        link_scene.entities.append(&mut target.entities);
        link_scene.schema_version = 36;
        let legacy_links = read(b"MSCENE36", &rkyv::to_bytes::<Error>(&link_scene).unwrap());
        let row = &legacy_links.entities[0];
        assert!(row.ui_text.as_ref().unwrap().rich_text);
        assert!(!row.ui_text_links.as_ref().unwrap().interactable);
        assert_eq!(row.particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particle)));
        assert_eq!(row.collider_2d.as_ref(), Some(&polygon));
        assert!(row.sprite_mask_2d.is_none() && row.camera_stack_2d.is_none());
        assert!(legacy_links.entities[1].particle_system_2d.as_ref().unwrap().trigger_only);

        let text = TextV33 { text: "<link=literal>原文</link>".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
            color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
        let sprite = SerializedSpriteRenderer { mask_interaction: me_render::SpriteMaskInteraction::VisibleOutside, ..Default::default() };
        let mask = SerializedSpriteMask2D { sprite_path: "assets/coverage.png".into(), sprite_slice_id: 7, flip_x: true, ..Default::default() };
        let mut mask_scene = scene_with_mask(text, None::<ParticleV44>, (), None::<ColliderV35>, Some(LegacySpriteRenderer::from(sprite.clone())), Some(mask.clone()));
        mask_scene.schema_version = 36;
        let mut merged = read(b"MSCENE36", &rkyv::to_bytes::<Error>(&mask_scene).unwrap());
        let row = &mut merged.entities[0];
        assert_eq!(row.sprite.as_ref(), Some(&sprite));
        assert_eq!(row.sprite_mask_2d.as_ref(), Some(&mask));
        assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());
        row.ui_text.clone_from(&legacy_links.entities[0].ui_text);
        row.ui_text_links.clone_from(&legacy_links.entities[0].ui_text_links);
        let bytes = encode_scene_bin(&merged).unwrap();
        assert_eq!(&bytes[..8], super::super::super::binary::SCENE_BIN_MAGIC);
        assert_eq!(super::super::super::binary::decode_scene_bin(&bytes).unwrap(), merged);
    }

    #[test]
    fn sprite_mask_reads_three_v37_layouts_and_mainline_v38() {
        let text = || TextV36::from(UiText { text: "<link=old>old</link>".into(), rich_text: true, ..Default::default() });
        let links = UiTextLinks { interactable: false, ..Default::default() };
        let stack = SerializedCameraStack2D { base_layer_mask: 7, overlays: vec![SerializedCameraStackOverlay2D {
            camera: me_render::SceneEntityBinding::Missing(71), layer_mask: 9,
        }], ..Default::default() };
        let mut cameras = scene_with_mask(text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>, None::<SpriteV25>, Some(stack.clone()));
        cameras.schema_version = 37;
        let camera_scene = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&cameras).unwrap());
        assert_eq!(camera_scene.entities[0].camera_stack_2d.as_ref(), Some(&stack));
        assert!(camera_scene.entities[0].sprite_mask_2d.is_none());
        assert_eq!(camera_scene.entities[0].ui_text_links.as_ref(), Some(&links));
        assert!(!camera_scene.entities[0].ui_text.as_ref().unwrap().inline_sprites_enabled);

        let binding = crate::InlineSpriteBinding { key: "coin".into(), alt: "Coin".into(),
            sprite: crate::InlineSpriteRef { path: "assets/coin.png".into(), slice_id: 4, ..Default::default() }, ..Default::default() };
        let inline_text = || InlineTextV37 { text: "<link=old><sprite=coin></link>".into(), font: None, fallback_fonts: Vec::new(),
            font_size: 20.0, line_height_scale: 1.5, color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true,
            raycast_target: false, rich_text: true, inline_sprites_enabled: true, inline_sprite_bindings: vec![binding.clone()] };
        let mut inline = scene(inline_text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>);
        inline.schema_version = 37;
        let inline_scene = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&inline).unwrap());
        assert!(inline_scene.entities[0].camera_stack_2d.is_none());
        assert_eq!(inline_scene.entities[0].ui_text.as_ref().unwrap().inline_sprite_bindings, [binding.clone()]);
        let mut mainline = scene_with_mask(inline_text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>, None::<SpriteV25>, Some(stack.clone()));
        mainline.schema_version = 38;
        let current_mainline = read(b"MSCENE38", &rkyv::to_bytes::<Error>(&mainline).unwrap());
        assert_eq!(current_mainline.entities[0].camera_stack_2d.as_ref(), Some(&stack));
        assert_eq!(current_mainline.entities[0].ui_text.as_ref().unwrap().inline_sprite_bindings, [binding]);

        let sprite = SerializedSpriteRenderer { mask_interaction: me_render::SpriteMaskInteraction::VisibleInside, ..Default::default() };
        let mask = SerializedSpriteMask2D { sprite_slice_id: 23, sprite_path: "assets/coverage.png".into(), ..Default::default() };
        let mut masks = scene_with_mask(text(), None::<ParticleV44>, Some(mask.clone()), None::<ColliderV35>, Some(LegacySpriteRenderer::from(sprite.clone())), Some(links.clone()));
        masks.schema_version = 37;
        let mut combined = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&masks).unwrap());
        let row = &mut combined.entities[0];
        assert_eq!(row.sprite.as_ref(), Some(&sprite));
        assert_eq!(row.sprite_mask_2d.as_ref(), Some(&mask));
        assert_eq!(row.ui_text_links.as_ref(), Some(&links));
        assert!(row.camera_stack_2d.is_none());
        row.camera_stack_2d = Some(stack);
        row.ui_text.clone_from(&current_mainline.entities[0].ui_text);
        let bytes = encode_scene_bin(&combined).unwrap();
        assert_eq!(&bytes[..8], super::super::super::binary::SCENE_BIN_MAGIC);
        assert_eq!(decode_scene_bin(&bytes).unwrap(), combined);
    }
}
