//! Saved documents only. Scene loaders that take filesystem paths can also
//! resolve bindings from disk, losing the original GUID/path pair.
use me_base::AssetGuid;
use me_scene::{
    PrefabSourceRef,
    format::{EntityRecord, PrefabAsset},
    prefab_variant::{PrefabVariantDocument, PrefabVariantOp},
};
use me_scene_importer::format;
use serde::{Deserialize, Deserializer, de::IgnoredAny};

mod legacy;
#[cfg(test)]
mod tests;

enum Document {
    SceneRon,
    SceneBin,
    Legacy,
    Prefab,
}

fn kind(path: &str) -> Option<Document> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".mscene.ron") { Some(Document::SceneRon) }
    else if lower.ends_with(".mscene.bin") { Some(Document::SceneBin) }
    else if lower.ends_with(".mscene") { Some(Document::Legacy) }
    else if lower.ends_with(".prefab.ron") { Some(Document::Prefab) }
    else { None }
}

pub(super) fn supports(path: &str) -> bool { kind(path).is_some() }

// A compact RON record expands to a large struct. Count the list using a
// zero-sized element before asking the scene decoder to allocate all records.
#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    entities: Vec<IgnoredAny>,
    #[serde(default, deserialize_with = "read_base")]
    base: Option<PrefabSourceRef>,
}

fn read_base<'de, D: Deserializer<'de>>(de: D) -> Result<Option<PrefabSourceRef>, D::Error> {
    PrefabSourceRef::deserialize(de).map(Some)
}

pub(super) fn visit(
    path: &str, bytes: &[u8], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32),
) -> Result<(), String> {
    let kind = kind(path).ok_or("Unsupported scene or prefab format")?;
    match kind {
        Document::SceneBin => {
            // Version 2 has no magic. These early layouts pack many more
            // entities per byte than current in-memory records after upgrade.
            // The importer reserves MSCEN for both MSCENE10..99 and MSCEN100 onward.
            if bytes.len() > 4 * 1024 * 1024 && (!bytes.starts_with(b"MSCEN") || bytes.starts_with(b"MSCENE0")) {
                return Err("Legacy binary scene exceeds 4 MiB scan limit".into());
            }
            let scene = format::decode_scene_bin(bytes).map_err(|error| error.to_string())?;
            super::records::visit(&scene.entities, emit);
            return Ok(());
        }
        Document::Legacy => return legacy::visit(path, bytes, emit),
        Document::SceneRon | Document::Prefab => {}
    }
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?.trim_start_matches('\u{feff}');
    let header: Header = ron::from_str(text).map_err(|error| error.to_string())?;
    if header.entities.len() > 16_384 { return Err("RON entity scan limit exceeded".into()); }
    if matches!(kind, Document::Prefab) {
        if let Some(base) = header.base {
            let guid = base.guid.filter(|guid| !guid.is_zero());
            if base.path.trim().is_empty() && guid.is_none() {
                return Err("Prefab variant has no base reference".into());
            }
            emit("Prefab Variant · Base", guid, &base.path, 0);
            return variant(text, emit);
        }
        let prefab: PrefabAsset = ron::from_str(text).map_err(|error| {
            recover_records(text, emit);
            error.to_string()
        })?;
        super::records::visit(&prefab.entities, emit);
        return me_scene::prefab_instance::upgrade_prefab(prefab).map(|_| ()).map_err(|error| error.to_string());
    }
    match format::decode_scene_ron(text) {
        Ok(scene) => {
            super::records::visit(&scene.entities, emit);
            Ok(())
        }
        Err(error) => {
            // Validation or migration may fail despite readable authored fields.
            recover_records(text, emit);
            Err(error.to_string())
        }
    }
}

fn recover_records(text: &str, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    #[derive(Deserialize)]
    struct Entries<'a> {
        #[serde(borrow)]
        entities: Vec<&'a ron::value::RawValue>,
    }
    if let Ok(entries) = ron::from_str::<Entries<'_>>(text) {
        for entry in entries.entities {
            if let Ok(record) = entry.into_rust::<EntityRecord>() {
                super::records::visit(std::slice::from_ref(&record), emit);
            }
        }
    }
}

fn variant(text: &str, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    use me_scene::AnimationDriver2D;
    let document = PrefabVariantDocument::from_ron(text).map_err(|error| error.to_string())?;
    let mut incomplete = false;
    for patch in document.patches {
        for field in patch.fields {
            let PrefabVariantOp::Set(raw) = field.op else { continue };
            let label = format!("Variant #{} · {}", patch.source_entity_id, field.key);
            let mut report = |guid: Option<AssetGuid>, hint: &str, slice| {
                let guid = guid.filter(|guid| !guid.is_zero());
                if guid.is_some() || !hint.is_empty() { emit(&label, guid, hint, slice); }
            };
            match field.key.as_str() {
                "name" | "tag" => incomplete |= raw.into_rust::<String>().is_err(),
                "active" | "is_static" => incomplete |= raw.into_rust::<bool>().is_err(),
                "layer" => incomplete |= raw.into_rust::<u8>().is_err(),
                "mesh" => {
                    use me_scene::{MeshTextureRefs, format::SerializedMeshRenderer, skinning_3d::StaticMesh3D};
                    if let Ok((_, model, maps)) = raw.into_rust::<(SerializedMeshRenderer, Option<StaticMesh3D>, MeshTextureRefs)>() {
                        if let Some(model) = model { report(model.model_guid, &model.model_path, 0); }
                        super::records::visit_mesh_textures(&maps, &mut |_, guid, path, slice| report(guid, path, slice));
                    } else if let Ok((_, model)) = raw.into_rust::<(SerializedMeshRenderer, StaticMesh3D)>() {
                        report(model.model_guid, &model.model_path, 0);
                    } else {
                        incomplete |= raw.into_rust::<SerializedMeshRenderer>().is_err();
                    }
                }
                "mesh.albedo_tex" | "mesh.normal_tex" | "mesh.orm_tex" | "mesh.emissive_tex" => {
                    if let Ok(texture) = raw.into_rust::<me_scene::MeshTextureRef>() {
                        report(texture.guid, &texture.path, 0);
                    } else {
                        incomplete |= raw.into_rust::<u32>().is_err();
                    }
                }
                "decal_projector.albedo_path"
                | "decal_projector.normal_path"
                | "decal_projector.orm_path" => match raw.into_rust::<String>() {
                    Ok(path) => report(None, &path, 0),
                    Err(_) => incomplete = true,
                },
                "sprite.sprite" | "ui_image.sprite" | "particle_system_2d.sprite" | "particle_system_3d.sprite"
                | "sprite_shape_2d.fill_sprite" | "sprite_shape_2d.edge_sprite" => {
                    match raw.into_rust::<(Option<AssetGuid>, String, u32)>() {
                        Ok((guid, hint, slice)) => report(guid, &hint, slice),
                        Err(_) => incomplete = true,
                    }
                }
                "audio_source.clip" => match raw.into_rust::<me_audio::AudioClipRef>() {
                    Ok(me_audio::AudioClipRef::Asset { guid, path }) => report(Some(guid), &path, 0),
                    Ok(_) => {}
                    Err(_) => incomplete = true,
                },
                "camera_target_texture.target" | "ui_image.render_texture" => match raw.into_rust::<me_asset::RenderTextureRef>() {
                    Ok(target) => report(target.guid, &target.path, 0),
                    Err(_) => incomplete = true,
                },
                "animation_player_2d.driver" => match raw.into_rust::<AnimationDriver2D>() {
                    Ok(AnimationDriver2D::Timeline(clip)) => report(Some(clip.guid), &clip.path, 0),
                    Ok(AnimationDriver2D::Animator(graph)) => report(Some(graph.guid), &graph.path, 0),
                    Ok(AnimationDriver2D::Unassigned) => {}
                    Err(_) => incomplete = true,
                },
                // Whole-component and other sparse operations can require
                // materializing the base. Never follow it during a scan.
                _ => incomplete = true,
            }
        }
    }
    if incomplete { Err("Some prefab variant overrides were not inspected".into()) } else { Ok(()) }
}
