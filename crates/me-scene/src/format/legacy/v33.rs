//! Frozen text layout through MSCENE33 and both MSCENE34 layouts.

use super::v14::particle_v23::{ParticleCollisionV31, ParticleV23};
use crate::{UiTextAlignH, UiTextAlignV};
use me_base::FontAssetRef;
use crate::format::*;
use rkyv::{Archive, Deserialize, Serialize, rancor::Error};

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
            rich_text: false,
        }
    }
}

#[derive(Archive, Deserialize, Serialize)]
struct EntityV34<T, P, L> {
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
    dir_light: Option<SerializedDirLight>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<SerializedSpriteRenderer>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<SerializedUiImage>,
    ui_text: Option<T>,
    ui_shadow: Option<UiShadow>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<SerializedUiButton>,
    rigid_body_2d: Option<RigidBody2D>,
    collider_2d: Option<Collider2D>,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<SerializedGrid2D>,
    tilemap: Option<SerializedTilemap>,
    ui_rect_mask_2d: Option<SerializedRectMask2D>,
    ui_scroll_rect: Option<SerializedScrollRect>,
    ui_input_field: Option<SerializedUiInputField>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<ScriptSlot>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<SerializedLight2D>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<P>,
    content_size_fitter: Option<ContentSizeFitter>,
    ui_slider: Option<SerializedUiSlider>,
    ui_toggle: Option<SerializedUiToggle>,
    ui_toggle_group: Option<UiToggleGroup>,
    ui_dropdown: Option<SerializedUiDropdown>,
    ui_canvas_group: Option<SerializedCanvasGroup>,
    fixed_joint_2d: Option<SerializedFixedJoint2D>,
    hinge_joint_2d: Option<SerializedHingeJoint2D>,
    skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    sprite_skin_2d: Option<SerializedSpriteSkin2D>,
    camera_follow_2d: Option<SerializedCameraFollow2D>,
    rigid_body_3d: Option<RigidBody3D>,
    collider_3d: Option<Collider3D>,
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<SerializedAudioSource>,
    audio_listener: Option<SerializedAudioListener>,
    /// Authored ID for an in-memory snapshot keyed by ECS handles.
    #[doc(hidden)]
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    ui_mask: Option<SerializedUiMask>,
    ui_text_links: L,
}

#[derive(Archive, Deserialize, Serialize)]
struct SceneV34<T, P, L> {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV34<T, P, L>>,
}

pub(in crate::format) fn decode_bin_v34(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    type ParticleScene = SceneV34<TextV33, SerializedParticleSystem2D, ()>;
    type LinkScene = SceneV34<SerializedUiText, ParticleV23<ParticleCollisionV31>, Option<crate::UiTextLinks>>;
    // Both feature lines wrote MSCENE34. Byte-exact re-encoding guards
    // against interpreting one layout's padding as fields of the other.
    let particles = rkyv::from_bytes::<ParticleScene, Error>(payload).ok().filter(|scene| scene.schema_version == 34
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, |particle| particle, |()| None));
    let links = rkyv::from_bytes::<LinkScene, Error>(payload).ok().filter(|scene| scene.schema_version == 34
        && rkyv::to_bytes::<Error>(scene).is_ok_and(|bytes| bytes.as_slice() == payload))
        .map(|scene| into_current(scene, Into::into, |links| links));
    match (particles, links) {
        (Some(particles), Some(links)) if particles != links => Err(SceneFormatError::Binary("ambiguous MSCENE34 scene layout".into())),
        (Some(scene), _) | (_, Some(scene)) => Ok(scene),
        _ => Err(SceneFormatError::Binary("invalid MSCENE34 scene layout".into())),
    }
}

fn into_current<T: Into<UiText>, P, L>(scene: SceneV34<T, P, L>, particle: impl Fn(P) -> SerializedParticleSystem2D,
    links: impl Fn(L) -> Option<crate::UiTextLinks>,
) -> SceneAsset {
    SceneAsset {
        schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        entities: scene.entities.into_iter().map(|row| EntityRecord {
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
            dir_light: row.dir_light,
            point_light: row.point_light,
            sprite: row.sprite,
            rect_transform: row.rect_transform,
            ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image,
            ui_text: row.ui_text.map(Into::into),
            ui_shadow: row.ui_shadow,
            ui_outline: row.ui_outline,
            ui_button: row.ui_button,
            rigid_body_2d: row.rigid_body_2d,
            collider_2d: row.collider_2d,
            tilemap_collider_2d: row.tilemap_collider_2d,
            animation_player_2d: row.animation_player_2d,
            layout_group: row.layout_group,
            layout_element: row.layout_element,
            grid_2d: row.grid_2d,
            tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d,
            ui_scroll_rect: row.ui_scroll_rect,
            ui_input_field: row.ui_input_field,
            ui_navigation: row.ui_navigation,
            scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d,
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d.map(&particle),
            content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider,
            ui_toggle: row.ui_toggle,
            ui_toggle_group: row.ui_toggle_group,
            ui_dropdown: row.ui_dropdown,
            ui_canvas_group: row.ui_canvas_group,
            fixed_joint_2d: row.fixed_joint_2d,
            hinge_joint_2d: row.hinge_joint_2d,
            skinned_mesh_3d: row.skinned_mesh_3d,
            sprite_skin_2d: row.sprite_skin_2d,
            camera_follow_2d: row.camera_follow_2d,
            rigid_body_3d: row.rigid_body_3d,
            collider_3d: row.collider_3d,
            fixed_joint_3d: row.fixed_joint_3d,
            hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source,
            audio_listener: row.audio_listener,
            snapshot_record_id: row.snapshot_record_id,
            prefab_link: row.prefab_link,
            ui_mask: row.ui_mask,
            ui_text_links: links(row.ui_text_links),
        }).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene<T, P, L>(text: T, particle: Option<P>, links: L) -> SceneV34<T, P, L> {
        SceneV34 {
            schema_version: 34, name: "Historical v34".into(), physics_2d: Default::default(), physics_3d: Default::default(),
            entities: vec![EntityV34 {
                stable_id: 1, name: "Fixture".into(), tag: String::new(), active: true, layer: 0, is_static: false,
                parent_id: None, sibling_index: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                mesh: None, camera: None, dir_light: None, point_light: None, sprite: None, rect_transform: None,
                ui_canvas: None, canvas_scaler: None, ui_image: None, ui_text: Some(text), ui_shadow: None, ui_outline: None, ui_button: None,
                rigid_body_2d: None, collider_2d: None, tilemap_collider_2d: None, animation_player_2d: None, layout_group: None, layout_element: None,
                grid_2d: None, tilemap: None, ui_rect_mask_2d: None, ui_scroll_rect: None, ui_input_field: None, ui_navigation: None,
                scripts: Vec::new(), scripts_next_slot_id: None, light_2d: None, shadow_caster_2d: None, particle_system_2d: particle,
                content_size_fitter: None, ui_slider: None, ui_toggle: None, ui_toggle_group: None, ui_dropdown: None, ui_canvas_group: None,
                fixed_joint_2d: None, hinge_joint_2d: None, skinned_mesh_3d: None, sprite_skin_2d: None, camera_follow_2d: None,
                rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, audio_source: None, audio_listener: None,
                snapshot_record_id: None, prefab_link: None, ui_mask: None, ui_text_links: links,
            }],
        }
    }

    fn read(payload: &[u8]) -> SceneAsset {
        let mut bytes = b"MSCENE34".to_vec();
        bytes.extend_from_slice(payload);
        super::super::super::binary::decode_scene_bin(&bytes).unwrap()
    }

    #[test]
    fn canvas_text_links_and_particle_archives_preserve_both_v34_layouts() {
        let text = TextV33 { text: "old literal".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
            color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
        let particles = Some(SerializedParticleSystem2D { trigger_only: true, ..Default::default() });
        let particle_scene = read(&rkyv::to_bytes::<Error>(&scene(text, particles, ())).unwrap());
        let row = &particle_scene.entities[0];
        assert_eq!(particle_scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(row.particle_system_2d.as_ref().unwrap().trigger_only);
        assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());

        let text = UiText { text: "<link=old>old</link>".into(), rich_text: true, ..Default::default() };
        let links = crate::UiTextLinks { interactable: false, ..Default::default() };
        let link_scene = read(&rkyv::to_bytes::<Error>(&scene(text, None::<ParticleV23<ParticleCollisionV31>>, Some(links))).unwrap());
        let row = &link_scene.entities[0];
        assert_eq!(link_scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(row.ui_text.as_ref().unwrap().rich_text);
        assert!(!row.ui_text_links.as_ref().unwrap().interactable);
        assert!(row.particle_system_2d.is_none());
    }
}
