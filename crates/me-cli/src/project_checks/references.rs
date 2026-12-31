use super::{assets::Inventory, project_file, record};
use crate::{font_pack::FontPack, mesh_texture_pkg::MeshTexturePack, navmesh_pack::NavMeshPack,
    physics_material_pack::PhysicsMaterialPack, render_texture_pkg::{self, RenderTexturePack}, sprite_normals::{AuthoredSprites, Collection}};
use me_asset::{AudioAssetIndex, ModelAssetIndex, SpriteAssetIndex, TileAssetIndex, color_texture::ColorTextureIndex};
use me_audio::AudioClipRef;
use me_project::Project;
use me_scene::SceneAsset;
use std::{collections::HashMap, path::{Path, PathBuf}};

pub(super) fn check(project: &Project, files: &Inventory, scenes: &mut [(PathBuf, SceneAsset)], issues: &mut Vec<String>) {
    let root = &project.root;
    let mut navigation = NavMeshPack::default();
    let mut materials = PhysicsMaterialPack::default();
    let mut nav_index = None;
    let mut material_index = None;
    for (path, scene) in scenes.iter_mut() {
        record(navigation.bind_scene(root, path, scene, &mut nav_index), issues);
        record(materials.bind_scene(root, path, scene, &mut material_index), issues);
    }
    let entries = || scenes.iter().map(|(path, scene)| (path.as_path(), scene));
    record(FontPack::collect(root, false, entries()), issues);
    record(MeshTexturePack::collect(root, entries()), issues);
    record(crate::surface_shader_pack::SurfaceShaderPack::collect(root, entries()), issues);
    record(render_texture_pkg::validate_metadata(root), issues);
    record(RenderTexturePack::collect(root, entries()), issues);
    if let Some(sprites) = record(SpriteAssetIndex::scan(root), issues)
        && let Some(authored) = record(AuthoredSprites::collect(root, &sprites, Path::new(""), entries(), Collection::Web).map_err(String::from), issues)
        && let Some(tiles) = record(TileAssetIndex::scan(root), issues) {
        for ((guid, hint), origin) in authored.tiles {
            record(tiles.resolve_tile(guid, &hint).map_err(|error| format!("{origin}: {error}")), issues);
        }
        if let Some(report) = record(tiles.check_sprite_dependencies(&sprites), issues) {
            for warning in report.frame_warnings { eprintln!("warning: {warning}"); }
        }
        record(tiles.validate_rule_tile_sprite_dependencies(&sprites), issues);
    }
    let mut audio = None;
    let mut models = None;
    let mut textures = None;
    let mut texture_decodes = HashMap::new();
    for (path, scene) in entries() {
        for entity in &scene.entities {
            let context = |field, error| format!("{}: entity {} ({}) {field}: {error}", path.display(), entity.stable_id, entity.name);
            if let Some(AudioClipRef::Asset { guid, path }) = entity.audio_source.as_ref().map(|source| &source.clip) {
                let index = audio.get_or_insert_with(|| AudioAssetIndex::scan(root)).as_ref().map_err(ToString::to_string);
                record(index.and_then(|index| index.resolve(*guid, path).map_err(|error| error.to_string()))
                    .map_err(|error| context("AudioSource", error)), issues);
            }
            let static_mesh = entity.static_mesh_3d.iter().map(|mesh| ("Model", mesh.model_guid, &mesh.model_path));
            let skinned_mesh = entity.skinned_mesh_3d.iter().map(|mesh| ("Model", mesh.model_guid, &mesh.model_path));
            let particle_mesh = entity.particle_system_3d.as_ref().and(entity.particle_modules_3d.as_ref())
                .map(|modules| ("3D particle mesh", modules.mesh_guid.filter(|guid| !guid.is_zero()), &modules.mesh_path));
            for (field, guid, path) in static_mesh.chain(skinned_mesh).chain(particle_mesh).filter(|(_, guid, path)| guid.is_some() || !path.is_empty()) {
                let index = models.get_or_insert_with(|| ModelAssetIndex::scan(root)).as_ref().map_err(ToString::to_string);
                record(index.and_then(|index| index.resolve(guid, path)).map_err(|error| context(field, error)), issues);
            }
            if let Some(image) = entity.ui_raw_image.as_ref().filter(|image| !image.texture.is_empty()) {
                let index = textures.get_or_insert_with(|| ColorTextureIndex::scan(root)).as_ref().map_err(ToString::to_string);
                let result = index.and_then(|index| index.resolve(image.texture.guid, &image.texture.path))
                    .and_then(|source| texture_decodes.entry(source.relative.clone()).or_insert_with(|| source.validate_decode()).clone());
                record(result.map_err(|error| context("Raw Image", error)), issues);
            }
            for slot in &entity.scripts {
                for field in &slot.fields {
                    for (index, (guid, hint)) in field.value.asset_refs().enumerate() {
                        let result = if let Some(guid) = guid.filter(|guid| !guid.is_zero()) {
                            files.guids.contains_key(&guid).then_some(()).ok_or_else(|| format!("missing asset GUID {guid} ({hint:?})"))
                        } else if !hint.is_empty() {
                            project_file(root, Path::new(hint)).map(drop)
                        } else {
                            Ok(())
                        };
                        if let Err(error) = result {
                            let location = if field.value.list_len().is_some() {
                                format!("{} script slot {} field {}[{index}]", path.display(), slot.slot_id, field.name)
                            } else {
                                format!("{hint} script slot {} field {}", slot.slot_id, field.name)
                            };
                            issues.push(format!("{location}: {error}"));
                        }
                    }
                }
            }
        }
    }
}
