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
    let scene = super::common::from_bytes_checked!(payload, PolygonScene, 35);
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
    let scene = super::common::from_bytes_checked!(payload, InlineStackScene, 38);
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
            EntityRecord {
            stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, layer: row.layer,
            is_static: row.is_static, parent_id: row.parent_id, sibling_index: row.sibling_index,
            translation: row.translation, rotation: row.rotation, scale: row.scale, mesh: row.mesh, camera: row.camera,
            dir_light: row.dir_light.map(Into::into), point_light: row.point_light, sprite: row.sprite.map(Into::into),
            rect_transform: row.rect_transform, ui_canvas: row.ui_canvas, canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image.map(Into::into), ui_text: row.ui_text.map(Into::into),
            ui_shadow: row.ui_shadow.map(Into::into), ui_outline: row.ui_outline,
            ui_button: row.ui_button.map(Into::into), rigid_body_2d: row.rigid_body_2d.map(Into::into),
            collider_2d: row.collider_2d.map(Into::into), tilemap_collider_2d: row.tilemap_collider_2d,
            animation_player_2d: row.animation_player_2d, layout_group: row.layout_group,
            layout_element: row.layout_element, grid_2d: row.grid_2d.map(Into::into), tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d, ui_scroll_rect: row.ui_scroll_rect,
            ui_input_field: row.ui_input_field.map(Into::into), ui_navigation: row.ui_navigation,
            scripts: row.scripts.into_iter().map(Into::into).collect(), scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d.map(Into::into), shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d.map(&particle), content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider, ui_toggle: row.ui_toggle.map(Into::into), ui_toggle_group: row.ui_toggle_group,
            ui_dropdown: row.ui_dropdown.map(Into::into), ui_canvas_group: row.ui_canvas_group,
            fixed_joint_2d: row.fixed_joint_2d, hinge_joint_2d: row.hinge_joint_2d,
            skinned_mesh_3d: row.skinned_mesh_3d, sprite_skin_2d: row.sprite_skin_2d.map(Into::into),
            camera_follow_2d: row.camera_follow_2d.map(Into::into), rigid_body_3d: row.rigid_body_3d,
            collider_3d: row.collider_3d, fixed_joint_3d: row.fixed_joint_3d, hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source.map(Into::into), audio_listener: row.audio_listener.map(Into::into),
            snapshot_record_id: row.snapshot_record_id, prefab_link: row.prefab_link, ui_mask: row.ui_mask,
            ui_text_links, sprite_mask_2d, camera_stack_2d, ..EntityRecord::default()
        }}).collect(),
    }
}

#[cfg(test)]
#[path = "v33_tests.rs"]
mod tests;
