use super::{assets::Inventory, project_file, record};
use crate::{font_pack::FontPack, mesh_texture_pkg::MeshTexturePack, navmesh_pack::NavMeshPack,
    physics_material_pack::PhysicsMaterialPack, render_texture_pkg::{self, RenderTexturePack}, sprite_normals::{AuthoredSprites, Collection}};
use me_asset::{AudioAssetIndex, BehaviorTreeAssetIndex, ModelAssetIndex, ProjectFileSnapshot, SpriteAssetIndex, TileAssetIndex, color_texture::ColorTextureIndex, is_behavior_tree_path};
use me_audio::AudioClipRef;
use me_project::Project;
use me_scene::SceneAsset;
use std::{collections::HashMap, io::Read, path::{Path, PathBuf}};

const MAX_BT_ASSET_BYTES: u64 = 1024 * 1024;

fn read_capped_plain_bt(path: &Path) -> Result<Vec<u8>, String> {
    let file = me_project::open_plain_file(path, false, false).map_err(|error| error.to_string())?;
    let len = file.metadata().map_err(|error| error.to_string())?.len();
    if len > MAX_BT_ASSET_BYTES {
        return Err(format!("behavior tree exceeds {MAX_BT_ASSET_BYTES} byte limit ({len} bytes)"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BT_ASSET_BYTES + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BT_ASSET_BYTES {
        return Err(format!("behavior tree exceeds {MAX_BT_ASSET_BYTES} byte limit"));
    }
    Ok(bytes)
}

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
    let snapshot = ProjectFileSnapshot::scan(root).map_err(|error| error.to_string());
    if let Some(snap) = record(snapshot.as_ref(), issues)
        && let Some(sprites) = record(SpriteAssetIndex::from_snapshot(snap), issues)
        && let Some(authored) = record(AuthoredSprites::collect(root, &sprites, Path::new(""), entries(), Collection::Web).map_err(String::from), issues)
    {
        let tiles = TileAssetIndex::from_snapshot(snap);
        for ((guid, hint), origin) in authored.tiles {
            record(tiles.resolve_tile(guid, &hint).map_err(|error| format!("{origin}: {error}")), issues);
        }
        if let Some(report) = record(tiles.check_sprite_dependencies(&sprites), issues) {
            for warning in report.frame_warnings { eprintln!("warning: {warning}"); }
        }
        record(tiles.validate_rule_tile_sprite_dependencies(&sprites), issues);
    }
    let mut audio = None;
    let mut behavior_trees = None;
    let mut bt_validated = HashMap::<PathBuf, Result<(), String>>::new();
    let mut models = None;
    let mut textures = None;
    let mut texture_decodes = HashMap::new();
    for (path, scene) in entries() {
        for entity in &scene.entities {
            let context = |field, error| format!("{}: entity {} ({}) {field}: {error}", path.display(), entity.stable_id, entity.name);
            if let Some(AudioClipRef::Asset { guid, path }) = entity.audio_source.as_ref().map(|source| &source.clip) {
                let index = audio
                    .get_or_insert_with(|| snapshot.as_ref().map_err(Clone::clone).and_then(|snap| AudioAssetIndex::from_snapshot(snap).map_err(|e| e.to_string())))
                    .as_ref()
                    .map_err(Clone::clone);
                record(index.and_then(|index| index.resolve(*guid, path).map_err(|error| error.to_string()))
                    .map_err(|error| context("AudioSource", error)), issues);
            }
            if let Some(bt) = entity.behavior_tree_3d.as_ref() {
                if let Some(inline) = bt.inline_tree.as_ref() {
                    record(inline.validate().map_err(|error| context("BehaviorTreeAgent3D", error.to_string())), issues);
                }
                let guid = bt.asset_guid.filter(|guid| !guid.is_zero());
                let hint = bt.asset_path.trim();
                let hint_check = if !hint.is_empty() {
                    if !is_behavior_tree_path(hint) {
                        Err(format!("expected a .mbt.ron behavior tree asset path, got {hint:?}"))
                    } else {
                        me_project::relative_path(Path::new(hint)).map(drop).map_err(|error| error.to_string())
                    }
                } else {
                    Ok(())
                };
                if let Err(error) = hint_check {
                    record::<(), _>(Err(context("BehaviorTreeAgent3D", error)), issues);
                } else if guid.is_some() || !hint.is_empty() {
                    let resolved = if let Some(guid) = guid {
                        let index = behavior_trees
                            .get_or_insert_with(|| snapshot.as_ref().map(BehaviorTreeAssetIndex::from_snapshot).map_err(Clone::clone))
                            .as_ref()
                            .map_err(Clone::clone);
                        index.and_then(|index| index.resolve(guid).map(Path::to_path_buf))
                    } else {
                        project_file(root, Path::new(hint))
                    };
                    let result = resolved.and_then(|bt_path| {
                        bt_validated.entry(bt_path.clone()).or_insert_with(|| {
                            let bytes = read_capped_plain_bt(&bt_path)?;
                            me_ai::BehaviorTreeAsset::from_ron_bytes(&bytes).map(drop).map_err(|error| error.to_string())
                        }).clone()
                    });
                    record(result.map_err(|error| context("BehaviorTreeAgent3D", error)), issues);
                }
            }
            let static_mesh = entity.static_mesh_3d.iter().map(|mesh| ("Model", mesh.model_guid, &mesh.model_path));
            let skinned_mesh = entity.skinned_mesh_3d.iter().map(|mesh| ("Model", mesh.model_guid, &mesh.model_path));
            let particle_mesh = entity.particle_system_3d.as_ref().and(entity.particle_modules_3d.as_ref())
                .map(|modules| ("3D particle mesh", modules.mesh_guid.filter(|guid| !guid.is_zero()), &modules.mesh_path));
            for (field, guid, path) in static_mesh.chain(skinned_mesh).chain(particle_mesh).filter(|(_, guid, path)| guid.is_some() || !path.is_empty()) {
                let index = models
                    .get_or_insert_with(|| snapshot.as_ref().map_err(Clone::clone).and_then(|snap| ModelAssetIndex::from_snapshot(snap).map_err(|e| e.to_string())))
                    .as_ref()
                    .map_err(Clone::clone);
                record(index.and_then(|index| index.resolve(guid, path)).map_err(|error| context(field, error)), issues);
            }
            if let Some(image) = entity.ui_raw_image.as_ref().filter(|image| !image.texture.is_empty()) {
                let index = textures
                    .get_or_insert_with(|| snapshot.as_ref().map_err(Clone::clone).and_then(ColorTextureIndex::from_snapshot))
                    .as_ref()
                    .map_err(Clone::clone);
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
