//! Explicit Creator resources.load SpriteFrames selected by a trusted import recipe.
use super::super::assets::canonical_uuid;
use super::{Catalog, Converter, error, write_json};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::{fs, path::Path};

const MAX_SPRITES: usize = 256;
const SUFFIX: &str = "/spriteFrame";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScriptSprite {
    path: String,
    uuid: String,
}

pub(super) fn validate(entries: &[ScriptSprite]) -> Result<(), String> {
    if entries.len() > MAX_SPRITES {
        return Err(format!(
            "scriptSprites exceeds the {MAX_SPRITES} entry limit"
        ));
    }
    let mut paths = HashSet::new();
    let mut uuids = HashSet::new();
    for entry in entries {
        let path = &entry.path;
        if path.len() > 512
            || !path.ends_with(SUFFIX)
            || path.contains('\\')
            || path.chars().any(char::is_control)
            || path.split('/').any(|part| part == ".")
            || me_project::relative_path(Path::new(path)).is_err()
        {
            return Err(format!("Invalid scriptSprites resource path: {path}"));
        }
        let uuid = (entry.uuid.len() <= 100)
            .then(|| canonical_uuid(&entry.uuid))
            .flatten()
            .filter(|uuid| uuid.contains('@'))
            .ok_or_else(|| format!("Invalid SpriteFrame UUID for {path}"))?;
        if !paths.insert(path.to_lowercase()) || !uuids.insert(uuid) {
            return Err(format!("Duplicate scriptSprites path or UUID: {path}"));
        }
    }
    Ok(())
}

// Creator addresses an image child by extensionless image path and child name.
// Check both sides of the binding: two different UUIDs can have the same load key.
fn check_bindings(catalog: &Catalog, entries: &[ScriptSprite]) -> Result<(), String> {
    let requested: HashMap<_, _> = entries
        .iter()
        .map(|entry| (entry.path.strip_suffix(SUFFIX).unwrap(), entry))
        .collect();
    let mut found = HashSet::new();
    for asset in catalog
        .assets
        .entries()
        .iter()
        .filter(|a| !a.directory && a.kind == "image")
    {
        let Some(relative) = asset.path.strip_prefix("assets/resources/") else {
            continue;
        };
        let Some((stem, _)) = relative.rsplit_once('.') else {
            continue;
        };
        let Some(entry) = requested.get(stem) else {
            continue;
        };
        let meta_path = format!("{}.meta", asset.path);
        let bytes = catalog
            .source
            .file(&meta_path)
            .map_err(|_| format!("Cannot read {meta_path}"))?;
        let Some(bytes) = bytes else { continue };
        let metadata: Value = serde_json::from_slice(&bytes).map_err(error)?;
        for (id, frame) in metadata["subMetas"].as_object().into_iter().flatten() {
            if frame["importer"] != "sprite-frame" || frame["name"] != "spriteFrame" {
                continue;
            }
            let resolved = catalog.assets.resolve(&entry.uuid).ok_or_else(|| {
                format!("Missing or ambiguous SpriteFrame UUID for {}", entry.path)
            })?;
            if resolved.path != asset.path
                || resolved.metadata_field != format!("subMetas.{id}.uuid")
                || frame["uuid"].as_str().and_then(canonical_uuid).as_ref() != Some(&resolved.id)
                || resolved.id.split_once('@')
                    != asset.uuid.as_deref().map(|parent| (parent, id.as_str()))
                || !found.insert(stem)
            {
                return Err(format!(
                    "Ambiguous or mismatched SpriteFrame binding for {}",
                    entry.path
                ));
            }
        }
    }
    if let Some(stem) = requested.keys().find(|stem| !found.contains(**stem)) {
        return Err(format!("Missing SpriteFrame at {stem}{SUFFIX}"));
    }
    Ok(())
}

pub(super) fn import(
    converter: &mut Converter<'_>,
    entries: &[ScriptSprite],
) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    check_bindings(converter.catalog, entries)?;
    let mut by_path = BTreeMap::new();
    for entry in entries {
        let image = converter.sprites.import(
            converter.project,
            &converter.catalog.source,
            &converter.catalog.assets,
            &json!({"_type":0,"_spriteFrame":{"__uuid__":entry.uuid}}),
        )?;
        by_path.insert(&entry.path, json!({
            "spritePath": image.sprite_path,
            "spriteGuid": image.sprite_guid.ok_or("Imported SpriteFrame lost its GUID")?.to_string(),
            "spriteSliceId": image.sprite_slice_id
        }));
    }
    let settings = converter.project.join("ProjectSettings");
    fs::create_dir_all(&settings).map_err(error)?;
    write_json(
        &settings.join("ScriptSprites.json"),
        &json!({
            "schemaVersion":1,"sprites":by_path.values().collect::<Vec<_>>()
        }),
    )?;
    write_json(
        &converter.project.join("Migration/script-resources.json"),
        &by_path,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::StagingDir;
    use std::ffi::OsString;

    const UUID: &str = "00000000-0000-4000-8000-000000000123";
    const KEY: &str = "picture/hero/spriteFrame";

    fn entry(path: &str) -> ScriptSprite {
        ScriptSprite {
            path: path.into(),
            uuid: format!("{UUID}@f9941"),
        }
    }

    #[test]
    fn script_sprites_validate_selection_before_conversion() {
        validate(&[entry(KEY)]).unwrap();
        for path in [
            "./x/spriteFrame",
            "../x/spriteFrame",
            "/spriteFrame",
            "x//spriteFrame",
            "x\\a/spriteFrame",
            "x/a.png",
            "C:/x/spriteFrame",
        ] {
            assert!(validate(&[entry(path)]).is_err(), "{path}");
        }
        assert!(validate(&[entry(KEY), entry("other/spriteFrame")]).is_err());
        let other = ScriptSprite {
            uuid: format!("{UUID}@other"),
            ..entry(KEY)
        };
        assert!(validate(&[entry(KEY), other]).is_err());
        assert!(
            validate(&[ScriptSprite {
                uuid: UUID.into(),
                ..entry(KEY)
            }])
            .is_err()
        );
        assert!(validate(&(0..=MAX_SPRITES).map(|_| entry(KEY)).collect::<Vec<_>>()).is_err());
    }

    #[test]
    fn script_sprites_publish_trimmed_scene_reference_and_reject_ambiguous_keys() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path().join("Source");
        let out = temp.path().join("Native");
        let recipe = temp.path().join("selection.meimport.json");
        super::super::tests::fixture(&root);
        let folder = root.join("assets/resources/picture");
        fs::create_dir_all(&folder).unwrap();
        let uuid = format!("{UUID}@f9941");
        let metadata = json!({"importer":"image","uuid":UUID,"subMetas":{
            "f9941":{"importer":"sprite-frame","name":"spriteFrame","uuid":uuid,
                "userData":{"trimX":1,"width":2,"height":3,"rawWidth":4,"rawHeight":3}}
        }});
        let meta_path = folder.join("hero.png.meta");
        fs::write(&meta_path, metadata.to_string()).unwrap();
        image::RgbaImage::new(4, 3)
            .save(folder.join("hero.png"))
            .unwrap();
        let prefab = root.join("assets/Menu.prefab");
        let mut doc: Value = serde_json::from_slice(&fs::read(&prefab).unwrap()).unwrap();
        doc[1]["_components"]
            .as_array_mut()
            .unwrap()
            .push(json!({"__id__":6}));
        doc.as_array_mut()
            .unwrap()
            .push(json!({"__type__":"cc.Sprite","node":{"__id__":1},
            "_type":0,"_spriteFrame":{"__uuid__":uuid}}));
        fs::write(prefab, doc.to_string()).unwrap();
        let args: Vec<OsString> = vec![
            "--import-cocos".into(),
            root.into_os_string(),
            "--import-to".into(),
            out.clone().into_os_string(),
            "--import-recipe".into(),
            recipe.clone().into_os_string(),
        ];
        let select = |key: &str| {
            fs::write(
                &recipe,
                json!({"schemaVersion":1,
            "documents":["assets/Menu.prefab"],"scriptSprites":[{"path":key,"uuid":uuid}]})
                .to_string(),
            )
            .unwrap()
        };
        select("wrong/spriteFrame");
        assert!(super::super::import(&args).is_err());
        assert!(!out.exists());
        select(KEY);
        let mut ambiguous = metadata.clone();
        ambiguous["subMetas"]["other"] = metadata["subMetas"]["f9941"].clone();
        ambiguous["subMetas"]["other"]["uuid"] = json!(format!("{UUID}@other"));
        fs::write(&meta_path, ambiguous.to_string()).unwrap();
        assert!(super::super::import(&args).is_err());
        assert!(!out.exists());
        fs::write(&meta_path, metadata.to_string()).unwrap();
        super::super::import(&args).unwrap();
        let read_json =
            |file| serde_json::from_slice::<Value>(&fs::read(out.join(file)).unwrap()).unwrap();
        let map = read_json("Migration/script-resources.json");
        let settings = read_json("ProjectSettings/ScriptSprites.json");
        assert_eq!(settings, json!({"schemaVersion":1,"sprites":[map[KEY]]}));
        let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
        let reference = scene
            .entities
            .iter()
            .find_map(|e| e.ui_image.as_ref())
            .unwrap();
        let path = &reference.sprite_path;
        let native = out.join(path);
        let meta = AssetMeta::read(&native, path, ImporterKind::Sprite).unwrap();
        assert_eq!(reference.sprite_guid, Some(meta.guid));
        assert_eq!(
            map,
            json!({(KEY):{"spritePath":path,"spriteGuid":meta.guid.to_string(),"spriteSliceId":0}})
        );
        assert_eq!(image::image_dimensions(native).unwrap(), (2, 3));
    }
}
