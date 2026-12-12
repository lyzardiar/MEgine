use bevy_ecs::world::EntityWorldMut;
use me_render::MeshRenderer;

use crate::MeshTextureRefs;

pub(super) fn nonempty(textures: Option<&MeshTextureRefs>) -> Option<&MeshTextureRefs> {
    textures.filter(|textures| !textures.is_empty())
}

pub(super) fn write(entity: &mut EntityWorldMut<'_>, textures: Option<&MeshTextureRefs>) {
    let textures = nonempty(textures);
    if entity.get::<MeshTextureRefs>() == textures { return; }
    if let Some(textures) = textures {
        entity.insert(textures.clone());
    } else {
        entity.remove::<MeshTextureRefs>();
    }
}

pub(super) fn keep_unchanged_bindings(
    next: &mut MeshRenderer,
    previous: &MeshRenderer,
    textures: Option<&MeshTextureRefs>,
    previous_textures: Option<&MeshTextureRefs>,
) {
    let (Some(textures), Some(previous_textures)) = (textures, previous_textures) else { return };
    // Resolved texture layers belong to the live renderer. A material edit with
    // the same source must not replay the layer from an earlier graphics session.
    if textures.base.is_some() && textures.base == previous_textures.base {
        next.albedo_tex = previous.albedo_tex;
    }
    if textures.normal.is_some() && textures.normal == previous_textures.normal {
        next.normal_tex = previous.normal_tex;
    }
}

pub(super) fn material_on(current: MeshRenderer, material: MeshRenderer) -> MeshRenderer {
    MeshRenderer {
        mesh_id: current.mesh_id,
        enabled: current.enabled,
        cast_shadows: current.cast_shadows,
        receive_shadows: current.receive_shadows,
        dynamic_occlusion: current.dynamic_occlusion,
        ..material
    }
}
