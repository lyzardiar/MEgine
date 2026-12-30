//! Read authored asset fields directly. Scene capture allocates document IDs and would
//! change a world just by inspecting it. Never search names, free-form text or labels.
use super::{AssetGuid, EditorState, Entity};
use me_app::App;
use me_ecs::{LocalTransform, tilemap::Tilemap};
use me_scene::{AnimationDriver2D, PrefabInstanceNode, PrefabSourceRegistry};
use me_script::ScriptComponents;
use std::collections::HashSet;

pub(super) fn visible_owner(app: &App, entity: Entity) -> bool {
    let world = &app.world;
    world.get::<me_scene::TransientSceneEntity>(entity).is_none()
        && (world.get::<LocalTransform>(entity).is_some() || world.get::<Tilemap>(entity).is_some())
}

pub(super) fn visit(state: &EditorState, app: &App, entity: Entity, mut emit: impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    let world = &app.world;
    if let Some(link) = world.get::<PrefabInstanceNode>(entity) {
        emit("Prefab", link.source.guid, &link.source.path, 0);
        if let Some(source) = world.get_resource::<PrefabSourceRegistry>().and_then(|r| r.get(&link.source)) {
            if let Some(variant) = &source.variant {
                let base = &variant.document.base;
                emit("Variant base", base.guid, &base.path, 0);
            }
            if let Some(position) = source.nested.as_ref().and_then(|nested| nested.positions.get(&link.source_entity_id)) {
                emit("Nested Prefab", position.child.guid, &position.child.path, 0);
            }
            if entity == link.instance_root && source.dependency_depth() > 1 {
                let positions: HashSet<_> = source.nested.iter().flat_map(|nested| nested.positions.values().map(|position| position.child.path.as_str())).collect();
                for dependency in source.dependencies() {
                    if source.variant.as_ref().is_some_and(|variant| variant.base == *dependency) || positions.contains(dependency.relative.as_str()) { continue; }
                    emit("Prefab dependency", dependency.guid, &dependency.relative, 0);
                }
            }
        }
    }
    if let Some(script) = world.get::<ScriptComponents>(entity) {
        for slot in &script.slots {
            emit(&format!("Script #{}", slot.slot_id), slot.script_guid, &slot.script_path, 0);
            for field in &slot.fields {
                for (index, (guid, path)) in field.value.asset_refs().enumerate() {
                    let label = if field.value.list_len().is_some() { format!("Script #{}.{}[{index}]", slot.slot_id, field.name) } else { format!("Script #{}.{}", slot.slot_id, field.name) };
                    emit(&label, guid, path, 0);
                }
            }
        }
    }
    if let Some(a) = world.get::<me_audio::AudioSource>(entity)
        && let me_audio::AudioClipRef::Asset { guid, path } = &a.clip
    {
        emit("Audio clip", Some(*guid), path, 0);
    }
    if let Some(player) = world.get::<me_scene::AnimationPlayer2D>(entity) {
        match &player.driver {
            AnimationDriver2D::Timeline(clip) => emit("2D clip", Some(clip.guid), &clip.path, 0),
            AnimationDriver2D::Animator(ctrl) => emit("Controller", Some(ctrl.guid), &ctrl.path, 0),
            AnimationDriver2D::Unassigned => {}
        }
    }
    visit_sprites(app, entity, &mut emit);
    if let Some(skin) = world.get::<me_render::SpriteSkin2D>(entity) {
        emit("Sprite rig", skin.rig_guid, &skin.rig_path, 0);
    }
    if let Some(skeleton) = world.get::<me_render::SharedSpriteSkeleton2D>(entity) {
        emit("Parts library", Some(skeleton.library_guid), &skeleton.library_path, 0);
    }
    if let Some(map) = world.get::<Tilemap>(entity) {
        let mut seen = HashSet::new();
        for (_, chunk) in map.chunks() {
            for (_, tile) in chunk.cells() {
                if seen.insert((tile.tile_guid, tile.tile_path.as_str())) {
                    emit("Tilemap", Some(tile.tile_guid), &tile.tile_path, 0);
                }
            }
        }
    }
    if let Some(camera) = world.get::<me_scene::CameraTargetTexture>(entity) {
        emit("Camera target", camera.target_guid, &camera.target_path, 0);
    }
    let hints = world.get::<me_scene::PhysicsMaterial2DPaths>(entity);
    if let Some(collider) = world.get::<me_physics::Collider2D>(entity) {
        emit("Collider 2D material", me_base::normalize_material_guid(collider.material), hints.map_or("", |p| p.collider.as_str()), 0);
    }
    if let Some(collider) = world.get::<me_physics::TilemapCollider2D>(entity) {
        emit("Tilemap Collider 2D material", me_base::normalize_material_guid(collider.material), hints.map_or("", |p| p.tilemap.as_str()), 0);
    }
    if let Some(material) = world.get::<me_physics::ColliderMaterial3D>(entity) {
        emit("Collider 3D material", None, &material.path, 0);
    }
    if let Some(surface) = world.get::<me_scene::NavMeshSurface3D>(entity) {
        emit("NavMesh", surface.asset_guid, &surface.asset_path, 0);
    }
    if let Some(skin) = world.get::<me_render::SkinnedMesh3D>(entity) {
        emit("Skinned mesh", skin.model_guid, &skin.model_path, 0);
    }
    if world.get::<me_vfx::ParticleSystem3D>(entity).is_some() && let Some(modules) = world.get::<me_vfx::SerializedParticleModules3D>(entity) {
        emit("3D particle mesh", modules.mesh_guid.filter(|guid| !guid.is_zero()), &modules.mesh_path, 0);
    }
    if let Some(mesh) = world.get::<me_render::MeshRenderer>(entity) {
        // A skinned mesh's runtime slot can be recycled. Its authored model reference wins.
        if world.get::<me_render::SkinnedMesh3D>(entity).is_none()
            && let Some(source) =
                state.mesh_registry_snapshot.iter().find(|m| !m.is_builtin && m.mesh_id == mesh.mesh_id).and_then(|m| m.source_path.as_deref())
        {
            emit("Mesh", None, source, 0);
        }
        let textures = world.get::<me_scene::MeshTextureRefs>(entity);
        for (label, id, normal) in [("Albedo", mesh.albedo_tex, false), ("Normal map", mesh.normal_tex, true)] {
            if let Some(source) = textures.and_then(|refs| refs.get(normal)) {
                emit(label, source.guid, &source.path, 0);
            } else if id != 0
                && let Some((path, _, _)) = state.custom_textures.iter().find(|(_, layer, n)| *layer == id && *n == normal)
            {
                emit(label, None, path, 0);
            }
        }
    }
    if let Some(image) = world.get::<me_scene::UiImage>(entity) {
        emit("Image target", image.render_texture_guid, &image.render_texture_path, 0);
    }
    if let Some(raw) = world.get::<me_scene::UiRawImage>(entity) {
        emit("Raw image", raw.texture.guid, &raw.texture.path, 0);
    }
    if let Some(text) = world.get::<me_scene::UiText>(entity) {
        if let Some(font) = &text.font {
            emit("Font", font.guid, &font.path, 0);
        }
        for (i, font) in text.fallback_fonts.iter().enumerate() {
            emit(&format!("Fallback [{i}]"), font.guid, &font.path, 0);
        }
    }
    if let Some(table) = world.get::<me_scene::LocalizedTextBinding>(entity).and_then(|b| b.table.as_ref()) {
        emit("String table", table.guid, &table.path, 0);
    }
}

pub(crate) fn visit_sprites(app: &App, entity: Entity, mut emit: impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    let world = &app.world;
    if let Some(sprite) = world.get::<me_render::SpriteRenderer>(entity) {
        emit("Sprite", sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id);
    }
    if let Some(mask) = world.get::<me_render::SpriteMask2D>(entity) {
        emit("Mask", mask.sprite_guid, &mask.sprite_path, mask.sprite_slice_id);
    }
    if let Some(shape) = world.get::<me_render::SpriteShape2D>(entity) {
        emit("Shape fill", shape.fill_sprite_guid, &shape.fill_sprite_path, shape.fill_sprite_slice_id);
        emit("Shape edge", shape.edge_sprite_guid, &shape.edge_sprite_path, shape.edge_sprite_slice_id);
    }
    if let Some(vfx) = world.get::<me_vfx::ParticleSystem2D>(entity) {
        emit("2D particle", vfx.sprite_guid, &vfx.sprite_path, vfx.sprite_slice_id);
        for (i, frame) in vfx.flipbook.frames.iter().enumerate() {
            emit(&format!("Flipbook [{i}]"), frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id);
        }
    }
    if let Some(vfx) = world.get::<me_vfx::ParticleSystem3D>(entity) {
        emit("3D particle", vfx.sprite_guid, &vfx.sprite_path, vfx.sprite_slice_id);
    }
    if let Some(image) = world.get::<me_scene::UiImage>(entity) {
        emit("Image", image.sprite_guid, &image.sprite_path, image.sprite_slice_id);
    }
    if let Some(text) = world.get::<me_scene::UiText>(entity) {
        for binding in &text.inline_sprite_bindings {
            let sprite = &binding.sprite;
            emit(&format!("Inline {}", binding.key), sprite.guid, &sprite.path, sprite.slice_id);
        }
    }
    if let Some(dropdown) = world.get::<me_scene::UiDropdown>(entity) {
        for (i, option) in dropdown.options.iter().enumerate() {
            emit(&format!("Option [{i}]"), option.sprite_guid, &option.sprite_path, option.sprite_slice_id);
        }
    }
    let mut slots = |control: &str, slots: &me_scene::CanvasSpriteSlots| {
        for (state, sprite) in [
            ("normal", &slots.normal),
            ("hover", &slots.hovered),
            ("focus", &slots.focused),
            ("pressed", &slots.pressed),
            ("disabled", &slots.disabled),
        ] {
            if let Some(sprite) = sprite {
                emit(&format!("{control} {state}"), sprite.guid, &sprite.path, sprite.slice_id);
            }
        }
    };
    if let Some(button) = world.get::<me_scene::UiButton>(entity) {
        slots("Button", &button.sprites);
    }
    if let Some(toggle) = world.get::<me_scene::UiToggle>(entity) {
        slots("Toggle", &toggle.sprites);
        slots("Toggle on", &toggle.on_sprites);
    }
}
