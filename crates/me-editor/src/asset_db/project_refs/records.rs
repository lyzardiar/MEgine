//! Direct authored references from a saved scene or prefab. Runtime mesh/texture
//! indices and entity, mixer-group or animation-slot IDs have no project file identity.
use me_anim::{anim2d::ClipRef, controller::AnimatorStateNode};
use me_base::AssetGuid;
use me_scene::{AnimationDriver2D, format::EntityRecord};

mod canvas;
#[cfg(test)]
mod tests;

pub(super) fn visit(records: &[EntityRecord], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    for record in records {
        let mut field = |label: &str, guid: Option<AssetGuid>, path: &str, slice: u32| {
            let guid = guid.filter(|guid| !guid.is_zero());
            if guid.is_some() || !path.is_empty() {
                emit(&format!("{:.64} #{} / {label}", record.name, record.stable_id), guid, path, slice);
            }
        };
        if let Some(link) = &record.prefab_link {
            field("Prefab source", link.source.guid, &link.source.path, 0);
        }
        if let Some(source) = &record.audio_source
            && let me_audio::AudioClipRef::Asset { guid, path } = &source.clip
        {
            field("Audio clip", Some(*guid), path, 0);
        }
        for slot in &record.scripts {
            field(&format!("Script #{}", slot.slot_id), slot.script_guid, &slot.script_path, 0);
            for entry in &slot.fields {
                for (index, (guid, path)) in entry.value.asset_refs().enumerate() {
                    let label = if entry.value.list_len().is_some() { format!("Script #{}.{:.64}[{index}]", slot.slot_id, entry.name) } else { format!("Script #{}.{:.64}", slot.slot_id, entry.name) };
                    field(&label, guid, path, 0);
                }
            }
        }
        visit_geometry(record, &mut field);
        visit_sprites(record, &mut field);
        canvas::visit(record, &mut field);
        if let Some(player) = &record.animation_player_2d {
            match &player.driver {
                AnimationDriver2D::Timeline(clip) => field("2D animation clip", Some(clip.guid), &clip.path, 0),
                AnimationDriver2D::Animator(graph) => field("Animator controller", Some(graph.guid), &graph.path, 0),
                AnimationDriver2D::Unassigned => {}
            }
        }
        if let Some(graph) = &record.animator_controller {
            visit_controller_states("Animator", &graph.states, &mut field);
            if let Some(layer) = &graph.override_layer_2d {
                visit_controller_states("Animator override", &layer.states, &mut field);
            }
        }
    }
}

fn visit_geometry(record: &EntityRecord, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    if let Some(mesh) = &record.static_mesh_3d {
        emit("Static mesh", mesh.model_guid, &mesh.model_path, 0);
    }
    if let Some(mesh) = &record.skinned_mesh_3d {
        emit("Skinned mesh", mesh.model_guid, &mesh.model_path, 0);
    }
    if let Some(modules) = record.particle_system_3d.as_ref().and(record.particle_modules_3d.as_ref()) {
        emit("3D particle mesh", modules.mesh_guid, &modules.mesh_path, 0);
    }
    if let Some(maps) = &record.mesh_textures {
        visit_mesh_textures(maps, emit);
    }
    if let Some(shader) = &record.mesh_surface_shader {
        emit("Surface Shader", shader.guid, &shader.path, 0);
    }
    if let Some(surface) = &record.navmesh_surface_3d {
        emit("NavMesh", surface.asset_guid, &surface.asset_path, 0);
    }
    if let Some(collider) = &record.collider_2d {
        emit("Collider 2D material", collider.material, &record.collider_2d_material_path, 0);
    }
    if let Some(collider) = &record.tilemap_collider_2d {
        emit("Tilemap Collider 2D material", collider.material, &record.tilemap_collider_2d_material_path, 0);
    }
    if let Some(material) = &record.collider_material_3d {
        emit("Collider 3D material", None, &material.path, 0);
    }
    if let Some(camera) = &record.camera_target_texture {
        emit("Camera target", camera.target_guid, &camera.target_path, 0);
    }
    if let Some(decal) = &record.decal_projector {
        emit("Decal albedo", None, &decal.albedo_path, 0);
        emit("Decal normal", None, &decal.normal_path, 0);
        emit("Decal ORM", None, &decal.orm_path, 0);
    }
}

pub(super) fn visit_mesh_textures(maps: &me_scene::MeshTextureRefs, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    for (label, map) in [("Albedo", &maps.base), ("Normal map", &maps.normal), ("ORM map", &maps.orm), ("Emission map", &maps.emission)] {
        if let Some(texture) = map { emit(label, texture.guid, &texture.path, 0); }
    }
}

fn visit_sprites(record: &EntityRecord, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    if let Some(sprite) = &record.sprite {
        emit("Sprite", sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id);
    }
    if let Some(mask) = &record.sprite_mask_2d {
        emit("Sprite mask", mask.sprite_guid, &mask.sprite_path, mask.sprite_slice_id);
    }
    if let Some(shape) = &record.sprite_shape_2d {
        emit("Shape fill", shape.fill_sprite_guid, &shape.fill_sprite_path, shape.fill_sprite_slice_id);
        emit("Shape edge", shape.edge_sprite_guid, &shape.edge_sprite_path, shape.edge_sprite_slice_id);
    }
    if let Some(skin) = &record.sprite_skin_2d {
        emit("Sprite rig", skin.rig_guid, &skin.rig_path, 0);
    }
    if let Some(skeleton) = &record.shared_sprite_skeleton_2d {
        emit("Parts library", Some(skeleton.library_guid), &skeleton.library_path, 0);
    }
    if let Some(map) = &record.tilemap {
        // The saved palette already groups cell bindings. Indices in chunks select palette rows.
        for tile in &map.tiles {
            emit("Tilemap", Some(tile.tile_guid), &tile.tile_path, 0);
        }
    }
    if let Some(particles) = &record.particle_system_2d {
        emit("2D particle", particles.sprite_guid, &particles.sprite_path, particles.sprite_slice_id);
        for (index, frame) in particles.flipbook.frames.iter().enumerate() {
            emit(&format!("Flipbook [{index}]"), frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id);
        }
    }
    if let Some(particles) = &record.particle_system_3d {
        emit("3D particle", particles.sprite_guid, &particles.sprite_path, particles.sprite_slice_id);
        if let Some(modules) = &record.particle_modules_3d {
            for (index, frame) in modules.flipbook.frames.iter().enumerate() {
                emit(&format!("3D Flipbook [{index}]"), frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id);
            }
        }
    }
}

/// Both standalone controller assets and saved graph components store these state nodes.
pub(super) fn visit_controller_states(layer: &str, states: &[AnimatorStateNode], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    for (index, state) in states.iter().enumerate() {
        let mut clip = |label: &str, clip: &ClipRef| {
            let guid = Some(clip.guid).filter(|guid| !guid.is_zero());
            if guid.is_some() || !clip.path.is_empty() {
                emit(&format!("{layer} [{index}] {:.64} / {label}", state.name), guid, &clip.path, 0);
            }
        };
        if let Some(motion) = &state.motion_2d {
            clip("Motion", motion);
        }
        if let Some(tree) = &state.blend_tree_1d {
            for (row, child) in tree.children.iter().enumerate() {
                clip(&format!("1D child [{row}]"), &child.clip);
            }
        }
        if let Some(tree) = &state.blend_tree_2d_directional {
            for (field, motion) in tree.references() {
                clip(&format!("2D {field}"), motion);
            }
        }
        if let Some(tree) = &state.blend_tree_2d_cartesian {
            for (field, motion) in tree.references() {
                clip(&format!("2D Cartesian {field}"), motion);
            }
        }
    }
}
