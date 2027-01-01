//! Static binary scene preview for the current schema and legacy archives from v88 onward.

pub use me_scene::format::binary::preview::{BinaryPreviewNode, read_layout, read_option};
use crate::format::binary::{SCENE_BIN_MAGIC_V97, SCENE_BIN_MAGIC_V98, SCENE_BIN_MAGIC_V99, SCENE_BIN_MAGIC_V100, SCENE_BIN_MAGIC_V101, SCENE_BIN_MAGIC_V102, SCENE_BIN_MAGIC_V103, SCENE_BIN_MAGIC_V104, SCENE_BIN_MAGIC_V105, SCENE_BIN_MAGIC_V106, SCENE_BIN_MAGIC_V107, SCENE_BIN_MAGIC_V108, SCENE_BIN_MAGIC_V109, SCENE_BIN_MAGIC_V110, SCENE_BIN_MAGIC_V111, SCENE_BIN_MAGIC_V112, SCENE_BIN_MAGIC_V113};
use me_scene::format::{SCENE_BIN_MAGIC, SceneFormatError};

const MAX_BYTES: usize = 512 * 1024;
const SCENE_BIN_MAGIC_V96: &[u8; 8] = b"MSCENE96";
const SCENE_BIN_MAGIC_V95: &[u8; 8] = b"MSCENE95";
const SCENE_BIN_MAGIC_V94: &[u8; 8] = b"MSCENE94";
const SCENE_BIN_MAGIC_V93: &[u8; 8] = b"MSCENE93";
const SCENE_BIN_MAGIC_V92: &[u8; 8] = b"MSCENE92";
const SCENE_BIN_MAGIC_V91: &[u8; 8] = b"MSCENE91";
const SCENE_BIN_MAGIC_V90: &[u8; 8] = b"MSCENE90";
const SCENE_BIN_MAGIC_V89: &[u8; 8] = b"MSCENE89";
const SCENE_BIN_MAGIC_V88: &[u8; 8] = b"MSCENE88";

type Reader = fn(&[u8], usize, &dyn Fn() -> bool) -> Result<Vec<BinaryPreviewNode>, SceneFormatError>;

/// Decode bounded preview fields from the current schema or a supported legacy archive.
pub fn read_binary_scene_preview(
    bytes: &[u8],
    max_entities: usize,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<BinaryPreviewNode>, SceneFormatError> {
    if bytes.len() > MAX_BYTES || cancelled() {
        return Err(SceneFormatError::Binary(
            "preview archive budget exceeded or cancelled".into(),
        ));
    }
    let (magic, payload) = bytes.split_at_checked(8).ok_or_else(unsupported)?;
    if magic == SCENE_BIN_MAGIC {
        return me_scene::format::binary::preview::read_binary_scene_preview(
            bytes,
            max_entities,
            cancelled,
        );
    }
    let read: Reader = match magic {
        m if m == SCENE_BIN_MAGIC_V113 => crate::format::preview_v113,
        m if m == SCENE_BIN_MAGIC_V112 => crate::format::preview_v112,
        m if m == SCENE_BIN_MAGIC_V111 => crate::format::preview_v111,
        m if m == SCENE_BIN_MAGIC_V110 => crate::format::preview_v110,
        m if m == SCENE_BIN_MAGIC_V109 => crate::format::preview_v109,
        m if m == SCENE_BIN_MAGIC_V108 => crate::format::preview_v108,
        m if m == SCENE_BIN_MAGIC_V107 => crate::format::preview_v107,
        m if m == SCENE_BIN_MAGIC_V106 => crate::format::preview_v106,
        m if m == SCENE_BIN_MAGIC_V105 => crate::format::preview_v105,
        m if m == SCENE_BIN_MAGIC_V104 => crate::format::preview_v104,
        m if m == SCENE_BIN_MAGIC_V103 => crate::format::preview_v103,
        m if m == SCENE_BIN_MAGIC_V102 => crate::format::preview_v102,
        m if m == SCENE_BIN_MAGIC_V101 => crate::format::preview_v101,
        m if m == SCENE_BIN_MAGIC_V100 => crate::format::preview_v100,
        m if m == SCENE_BIN_MAGIC_V99 => crate::format::preview_v99,
        m if m == SCENE_BIN_MAGIC_V98 => crate::format::preview_v98,
        m if m == SCENE_BIN_MAGIC_V97 => crate::format::preview_v97,
        m if m == SCENE_BIN_MAGIC_V96 => crate::format::preview_v96,
        m if m == SCENE_BIN_MAGIC_V95 => crate::format::preview_v95,
        m if m == SCENE_BIN_MAGIC_V94 => crate::format::preview_v94,
        m if m == SCENE_BIN_MAGIC_V93 => crate::format::preview_v93,
        m if m == SCENE_BIN_MAGIC_V92 => crate::format::preview_v92,
        m if m == SCENE_BIN_MAGIC_V91 => crate::format::preview_v91,
        m if m == SCENE_BIN_MAGIC_V90 => crate::format::preview_v90,
        m if m == SCENE_BIN_MAGIC_V89 => crate::format::preview_v89,
        m if m == SCENE_BIN_MAGIC_V88 => crate::format::preview_v88,
        _ => return Err(unsupported()),
    };
    read(payload, max_entities, &cancelled)
}

fn unsupported() -> SceneFormatError {
    SceneFormatError::Binary("unsupported binary scene preview format".into())
}

// Expand at each legacy layout's definition so archived fields remain private.
macro_rules! preview_reader {
    ($name:ident, $archive:ty, $version:expr, $image:ty, $entity:ident => $textures:expr $(, $visible:ident => $extra_mesh:expr)?) => {
        pub(crate) fn $name(
            payload: &[u8], limit: usize, cancelled: &dyn Fn() -> bool,
        ) -> Result<Vec<$crate::format::BinaryPreviewNode>, $crate::format::SceneFormatError> {
            use $crate::format::binary::preview::{read_layout, BinaryPreviewNode};
            read_layout::<$archive, _>(
                payload, $version, limit, cancelled,
                |root| (u32::from(root.schema_version), root.entities.as_slice()),
                |$entity| {
                    use $crate::format::binary::preview::read_option;
                    use $crate::format::SerializedMeshRenderer;
                    let mesh: Option<SerializedMeshRenderer> = read_option(&$entity.mesh)?;
                    let visible_mesh = mesh.as_ref().is_some_and(|mesh| {
                        mesh.enabled && mesh.cast_shadows != me_render::ShadowCastingMode::ShadowsOnly as u8
                    });
                    let unsupported_components = $entity.sprite_skin_2d.is_some()
                        || $entity.sprite_mask_2d.is_some()
                        || $entity.sorting_group.is_some()
                        || $entity.tilemap.is_some()
                        || $entity.sprite_shape_2d.is_some()
                        || $entity.prefab_link.is_some()
                        || $entity.camera_stack_2d.is_some()
                        || $entity.virtual_camera_rig_2d.is_some()
                        || $entity.ui_raw_image.is_some()
                        || $entity.ui_text.is_some()
                        || $entity.ui_mask.is_some()
                        || $entity.ui_rect_mask_2d.is_some()
                        || $entity.ui_scroll_rect.is_some()
                        || $entity.layout_group.is_some()
                        || $entity.content_size_fitter.is_some()
                        || $entity.aspect_ratio_fitter.is_some()
                        || $entity.ui_canvas_group.is_some();
                    let unsupported_mesh_components = $entity.ui_button.is_some()
                        || (($entity.static_mesh_3d.is_some() || $entity.skinned_mesh_3d.is_some())
                            && (mesh.is_none() || visible_mesh))
                        || $entity.lod_group.is_some()
                        || $entity.animation_player_2d.is_some()
                        || $entity.animator_controller.is_some()
                        || $entity.timeline_player.is_some()
                        || $entity.particle_system_2d.is_some()
                        || $entity.particle_system_3d.is_some()
                        || $entity.trail_renderer_2d.is_some()
                        || $entity.line_renderer_2d.is_some()
                        || $entity.sprite_ik_2d.is_some()
                        || $entity.shared_sprite_skeleton_2d.is_some()
                        || !$entity.scripts.is_empty()
                        $(|| { let $visible = visible_mesh; $extra_mesh })?;
                    Ok(BinaryPreviewNode {
                        stable_id: $entity.stable_id.to_native(),
                        active: $entity.active,
                        parent_id: $entity.parent_id.as_ref().map(|id| id.to_native()),
                        sibling_index: $entity.sibling_index.to_native(),
                        translation: $entity.translation.map(|value| value.to_native()),
                        rotation: $entity.rotation.map(|value| value.to_native()),
                        scale: $entity.scale.map(|value| value.to_native()),
                        sprite: read_option(&$entity.sprite)?,
                        camera: read_option(&$entity.camera)?,
                        camera_target_texture: $entity.camera_target_texture.is_some(),
                        virtual_camera_2d: $entity.virtual_camera_2d.is_some(),
                        rect_transform: read_option(&$entity.rect_transform)?,
                        ui_canvas: read_option(&$entity.ui_canvas)?,
                        ui_image: read_option::<$image>(&$entity.ui_image)?.map(Into::into),
                        mesh,
                        mesh_textures: $textures,
                        unsupported_components,
                        unsupported_mesh_components,
                    })
                },
            )
        }
    };
}

pub(crate) use preview_reader;
