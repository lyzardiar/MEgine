//! Explicit Creator resources.load SpriteFrames selected by a trusted import recipe.
mod spine;
pub(super) use spine::{ScriptSpineClip, validate_spine};

use super::super::assets::canonical_uuid;
use super::{Catalog, Converter, error, write_json};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::{fs, path::Path};

const MAX_SPRITES: usize = 256;
const MAX_ATLAS_FRAMES: usize = 512;
const MAX_ATLAS_OUTPUT_BYTES: u64 = 128 * 1024 * 1024;
const SUFFIX: &str = "/spriteFrame";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ScriptSprite {
    path: String,
    uuid: String,
    /// Optional exact image in a custom bundle. Never derived from an alias.
    source: Option<String>,
    #[serde(default)]
    atlas: bool,
    #[serde(default)]
    preserve_original: bool,
}

pub(super) fn validate(entries: &[ScriptSprite]) -> Result<(), String> {
    let packed = entries.iter().filter(|entry| entry.atlas).count();
    if packed > MAX_ATLAS_FRAMES || entries.len() - packed > MAX_SPRITES {
        return Err(format!(
            "scriptSprites permits up to {MAX_SPRITES} image frames and {MAX_ATLAS_FRAMES} atlas frames"
        ));
    }
    let mut paths = HashSet::new();
    let mut uuids = HashSet::new();
    let mut sources = HashSet::new();
    for entry in entries {
        let path = &entry.path;
        if path.len() > 512
            || !path.contains('/')
            || (!entry.atlas && (!path.ends_with(SUFFIX) || entry.preserve_original))
            || path.contains('\\')
            || path.chars().any(char::is_control)
            || path.split('/').any(|part| part == ".")
            || me_project::relative_path(Path::new(path)).is_err()
        {
            return Err(format!("Invalid scriptSprites resource path: {path}"));
        }
        if let Some(source) = entry.source.as_deref() {
            if entry.atlas || !source.starts_with("assets/") || source.len() > 1024
                || source.contains(['\\', ':']) || source.chars().any(char::is_control)
                || source.split('/').any(|part| matches!(part, "." | ".." | ""))
                || me_project::relative_path(Path::new(source)).is_err()
                || !sources.insert(source.to_lowercase())
            {
                return Err(format!("Invalid or duplicate scriptSprites image source: {source}"));
            }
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

// The decode cache bounds source pages. Separately cap expansion of tiny
// subframes into large transparent canvases before writing any script sprites.
fn atlas_bytes(data: &Value, original: bool) -> Result<u64, String> {
    let dims = if original {
        ["rawWidth", "rawHeight"]
    } else {
        ["width", "height"]
    };
    dims.into_iter().try_fold(4_u64, |size, key| {
        data[key]
            .as_f64()
            .filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX) && n.fract() == 0.0)
            .and_then(|n| size.checked_mul(n as u64))
            .ok_or_else(|| "Invalid scriptSprites atlas dimensions".to_owned())
    })
}

// A plist frame name may itself include '/'. Resolve the atlas boundary
// from the asset index and verify the full key, including case and UUID.
fn check_bindings(catalog: &Catalog, entries: &[ScriptSprite]) -> Result<HashMap<String, String>, String> {
    let requested = entries.iter().filter(|entry| entry.source.is_none())
        .map(|entry| (entry.path.to_lowercase(), entry))
        .collect::<BTreeMap<_, _>>();
    let mut nested = HashMap::new();
    if entries.is_empty() { return Ok(nested); }
    let explicit: HashMap<_, _> = entries.iter().filter_map(|entry| {
        entry.source.as_deref().map(|path| (path, entry))
    }).collect();
    let mut found = HashSet::new();
    let mut remaining = MAX_ATLAS_OUTPUT_BYTES;
    for asset in catalog
        .assets
        .entries()
        .iter()
        .filter(|a| !a.directory && matches!(a.kind.as_str(), "image" | "sprite-atlas"))
    {
        let supplied = explicit.get(asset.path.as_str()).copied();
        let relative = match (asset.path.strip_prefix("assets/resources/"), supplied) {
            (Some(path), _) => path,
            (None, Some(_)) if asset.kind == "image" => asset.path.as_str(),
            _ => continue,
        };
        let Some((stem, extension)) = relative.rsplit_once('.') else {
            continue;
        };
        let atlas = asset.kind == "sprite-atlas";
        if atlas && !extension.eq_ignore_ascii_case("plist") {
            continue;
        }
        let prefix = format!("{}/", stem.to_lowercase());
        if atlas {
            if !requested.range(prefix.clone()..).next().is_some_and(|(key, _)| key.starts_with(&prefix)) {
                continue;
            }
        } else if supplied.is_none() && !requested.contains_key(&format!("{prefix}spriteframe")) {
            continue;
        }
        let meta_path = format!("{}.meta", asset.path);
        let bytes = catalog
            .source
            .file(&meta_path)
            .map_err(|_| format!("Cannot read {meta_path}"))?;
        let Some(bytes) = bytes else { continue };
        let metadata: Value = serde_json::from_slice(&bytes).map_err(error)?;
        for (id, frame) in metadata["subMetas"].as_object().into_iter().flatten() {
            if frame["importer"] != "sprite-frame" || (!atlas && frame["name"] != "spriteFrame") {
                continue;
            }
            let names = [
                frame["name"].as_str(),
                if atlas {
                    frame["displayName"].as_str()
                } else {
                    None
                },
            ];
            let mut matched = None;
            for name in names.into_iter().flatten().filter(|name| !name.is_empty()) {
                let Some(entry) = supplied.or_else(|| {
                    requested.get(&format!("{prefix}{}", name.to_lowercase())).copied()
                }) else { continue };
                // Both labels can refer to the same subframe.
                if matched == Some(entry.path.as_str()) {
                    continue;
                }
                matched = Some(entry.path.as_str());
                let resolved = catalog.assets.resolve(&entry.uuid).ok_or_else(|| {
                    format!("Missing or ambiguous SpriteFrame UUID for {}", entry.path)
                })?;
                if entry.atlas != atlas
                    || (supplied.is_none() && !names.into_iter().flatten()
                        .any(|n| entry.path == format!("{stem}/{n}")))
                    || (supplied.is_some() && !catalog.assets.unpaired_meta(&resolved.id).is_empty())
                    || resolved.path != asset.path
                    || resolved.metadata_field != format!("subMetas.{id}.uuid")
                    || frame["uuid"].as_str().and_then(canonical_uuid).as_ref()
                        != Some(&resolved.id)
                    || resolved.id.split_once('@')
                        != asset.uuid.as_deref().map(|parent| (parent, id.as_str()))
                    || !found.insert(entry.path.as_str())
                {
                    return Err(format!(
                        "Ambiguous or mismatched SpriteFrame binding for {}",
                        entry.path
                    ));
                }
                if atlas {
                    if entry.path[stem.len() + 1..].contains('/') {
                        nested.insert(entry.path.clone(), stem.to_owned());
                    }
                    remaining = remaining
                        .checked_sub(atlas_bytes(&frame["userData"], entry.preserve_original)?)
                        .ok_or("scriptSprites atlas output exceeds 128 MiB")?;
                }
            }
        }
    }
    if let Some(entry) = entries
        .iter()
        .find(|entry| !found.contains(entry.path.as_str()))
    {
        return Err(format!("Missing SpriteFrame at {}", entry.path));
    }
    Ok(nested)
}

pub(super) fn import(
    converter: &mut Converter<'_>,
    entries: &[ScriptSprite],
    clips: &[ScriptSpineClip],
) -> Result<(), String> {
    if entries.is_empty() && clips.is_empty() {
        return Ok(());
    }
    let nested = check_bindings(converter.catalog, entries)?;
    let mut by_path = BTreeMap::new();
    let mut atlas_keys = Vec::new();
    for entry in entries {
        let image = converter.sprites.import(
            converter.project,
            &converter.catalog.source,
            &converter.catalog.assets,
            &json!({"_type":0,"_isTrimmedMode":!entry.preserve_original,
                "_spriteFrame":{"__uuid__":entry.uuid}}),
        )?;
        if entry.atlas {
            atlas_keys.push(entry.path.clone());
        }
        by_path.insert(entry.path.clone(), json!({
            "spritePath": image.sprite_path,
            "spriteGuid": image.sprite_guid.ok_or("Imported SpriteFrame lost its GUID")?.to_string(),
            "spriteSliceId": image.sprite_slice_id
        }));
    }
    let timing = spine::import(converter, clips, &mut by_path, &mut atlas_keys)?;
    let settings = converter.project.join("ProjectSettings");
    fs::create_dir_all(&settings).map_err(error)?;
    write_json(
        &settings.join("ScriptSprites.json"),
        &json!({
            "schemaVersion":1,"sprites":by_path.values().collect::<Vec<_>>()
        }),
    )?;
    for (name, value) in &by_path {
        let sprite = me_script::ScriptImageSprite::deserialize(value).map_err(error)?;
        converter.script_images.insert(name.clone(), sprite);
    }
    // Only the compatibility compiler needs atlas and sampling metadata. Native packaging
    // consumes plain ScriptImageSprite values, with no Creator-only fields.
    for key in atlas_keys {
        let reference = by_path
            .get_mut(&key)
            .ok_or("Missing generated atlas frame")?;
        reference["atlas"] = json!(true);
        if let Some(root) = nested.get(&key) {
            reference["atlasRoot"] = json!(root);
        } else if let Some((clip, _)) = key.rsplit_once('/')
            && let Some(info) = timing.get(clip)
        {
            reference["spine"] = info.clone();
        }
    }
    write_json(
        &converter.project.join(me_project::creator_scripts::RESOURCE_MAP_PATH),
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
            source: None,
            uuid: format!("{UUID}@f9941"),
            atlas: false,
            preserve_original: false,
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
    fn custom_bundle_images_require_exact_paths_and_unique_sprite_frame_uuids() {
        let source = "assets/ui/frame.png";
        let entry_for = |path: &str| ScriptSprite {
            source: Some(path.into()),
            ..entry(KEY)
        };
        for bad in ["../ui/a.png", "assets//a.png", "assets/../a.png", "assets/c:/a.png", "/a.png"] {
            assert!(validate(&[entry_for(bad)]).is_err(), "{bad}");
        }
        assert!(validate(&[ScriptSprite { atlas: true, ..entry_for(source) }]).is_err());
        assert!(validate(&[entry_for(source), ScriptSprite {
            path: "second/spriteFrame".into(),
            uuid: format!("{UUID}@other"),
            ..entry_for("assets/UI/frame.png")
        }]).is_err());

        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path().join("Source");
        let out = temp.path().join("Native");
        let recipe = temp.path().join("selection.meimport.json");
        super::super::tests::fixture(&root);
        fs::create_dir_all(root.join("assets/ui")).unwrap();
        let uuid = format!("{UUID}@f9941");
        let meta = json!({"importer":"image","uuid":UUID,"subMetas":{
            "f9941":{"importer":"sprite-frame","name":"spriteFrame","uuid":uuid,
                "userData":{"width":3,"height":2,"rawWidth":3,"rawHeight":2}}
        }});
        fs::write(root.join(format!("{source}.meta")), meta.to_string()).unwrap();
        image::RgbaImage::new(3, 2).save(root.join(source)).unwrap();
        let args: Vec<OsString> = vec![
            "--import-cocos".into(), root.into_os_string(),
            "--import-to".into(), out.clone().into_os_string(),
            "--import-recipe".into(), recipe.clone().into_os_string(),
        ];
        let load = |path: Option<&str>, guid: &str| {
            fs::write(&recipe, json!({
                "schemaVersion":1, "documents":["assets/Menu.prefab"],
                "scriptSprites":[{"path":KEY,"uuid":guid,"source":path}]
            }).to_string()).unwrap();
            super::super::import(&args)
        };
        assert!(load(None, &uuid).is_err());
        assert!(load(Some("assets/ui/other.png"), &uuid).is_err());
        assert!(load(Some(source), &format!("{UUID}@other")).is_err());
        assert!(!out.exists());
        load(Some(source), &uuid).unwrap();
        let bytes = fs::read(out.join(me_project::creator_scripts::RESOURCE_MAP_PATH)).unwrap();
        let map: Value = serde_json::from_slice(&bytes).unwrap();
        let image = out.join(map[KEY]["spritePath"].as_str().unwrap());
        assert_eq!(image::image_dimensions(image).unwrap(), (3, 2));
    }

    #[test]
    fn script_sprites_bound_atlas_selection_separately_and_reject_collisions() {
        let atlas = |i| ScriptSprite {
            path: format!("picture/hero/run{i}"),
            source: None,
            uuid: format!("{UUID}@a{i}"),
            atlas: true,
            preserve_original: true,
        };
        let mut items: Vec<_> = (0..MAX_SPRITES)
            .map(|i| ScriptSprite {
                uuid: format!("{UUID}@i{i}"),
                ..entry(&format!("image{i}/spriteFrame"))
            })
            .chain((0..MAX_ATLAS_FRAMES).map(atlas))
            .collect();
        validate(&items).unwrap();
        items.push(atlas(MAX_ATLAS_FRAMES));
        assert!(validate(&items).is_err());
        items.pop();
        items.push(entry(KEY));
        assert!(validate(&items).is_err());
        for path in ["hero", "../hero/name", "hero/.", "hero/", "hero//name"] {
            assert!(
                validate(&[ScriptSprite {
                    path: path.into(),
                    ..atlas(1)
                }])
                .is_err()
            );
        }
        assert!(
            validate(&[
                entry(KEY),
                ScriptSprite {
                    path: KEY.to_uppercase(),
                    ..atlas(2)
                }
            ])
            .is_err()
        );
        assert!(
            validate(&[ScriptSprite {
                preserve_original: true,
                ..entry(KEY)
            }])
            .is_err()
        );
    }

    #[test]
    fn script_sprites_import_plist_by_name_and_display_name_with_image_sibling() {
        const SHEET: &str = "00000000-0000-4000-8000-000000000456";
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/E572/script-atlas");
        fs::create_dir_all(&artifacts).unwrap();
        let temp = StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
        let root = temp.path().join("Source");
        let out = temp.path().join("Native");
        let recipe = temp.path().join("selection.meimport.json");
        super::super::tests::fixture(&root);
        let dir = root.join("assets/resources/picture");
        fs::create_dir_all(&dir).unwrap();
        let page = image::RgbaImage::from_fn(2, 1, |x, _| image::Rgba([x as u8 + 3, 4, 5, 255]));
        page.save(dir.join("hero.png")).unwrap();
        let texture = format!("{UUID}@tex");
        let image = json!({"importer":"image","uuid":UUID,"subMetas":{
            "tex":{"importer":"texture","uuid":texture,
                "userData":{"isUuid":true,"imageUuidOrDatabaseUri":UUID}},
            "f9941":{"importer":"sprite-frame","name":"spriteFrame","uuid":format!("{UUID}@f9941"),
                "userData":{"isUuid":true,"imageUuidOrDatabaseUri":texture}}
        }});
        fs::write(dir.join("hero.png.meta"), image.to_string()).unwrap();
        fs::write(dir.join("hero.plist"), "<plist/>").unwrap();
        let frame = |id: &str, name: &str, display: &str, x: u32| {
            json!({
                "importer":"sprite-frame","name":name,"displayName":display,"uuid":format!("{SHEET}@{id}"),
                "userData":{"isUuid":true,"imageUuidOrDatabaseUri":texture,"atlasUuid":SHEET,
                    "trimX":x,"trimY":0,"width":1,"height":1,"rawWidth":3,"rawHeight":3,
                    "rotated":false,"offsetX":0,"offsetY":0}
            })
        };
        let sheet = json!({"importer":"sprite-atlas","uuid":SHEET,
            "userData":{"format":3,"textureUuid":texture,"atlasTextureName":"hero.png"},
            "subMetas":{"a":frame("a","Run","Run",0),"b":frame("b","Stop","group/Idle",1)}
        });
        let save = |meta: &Value| fs::write(dir.join("hero.plist.meta"), meta.to_string()).unwrap();
        let args: Vec<OsString> = vec![
            "--import-cocos".into(),
            root.into_os_string(),
            "--import-to".into(),
            out.clone().into_os_string(),
            "--import-recipe".into(),
            recipe.clone().into_os_string(),
        ];
        let select = |name: &str| {
            fs::write(&recipe, json!({
            "schemaVersion":1,"documents":["assets/Menu.prefab"],"scriptSprites":[
                {"path":KEY,"uuid":format!("{UUID}@f9941")},
                {"path":name,"uuid":format!("{SHEET}@a"),"atlas":true,"preserveOriginal":true},
                {"path":"picture/hero/group/Idle","uuid":format!("{SHEET}@b"),"atlas":true}
            ]
        }).to_string()).unwrap()
        };
        save(&sheet);
        for wrong in ["picture/hero/Stop", "picture/other/Run", "picture/hero/run"] {
            select(wrong);
            assert!(super::super::import(&args).is_err());
            assert!(!out.exists());
        }
        select("picture/hero/Run");
        let mut bad = sheet.clone();
        bad["subMetas"]["b"]["name"] = json!("RUN");
        save(&bad);
        assert!(super::super::import(&args).is_err());
        assert!(!out.exists());
        bad["subMetas"]["b"]["name"] = json!("spriteFrame");
        save(&bad);
        assert!(super::super::import(&args).is_err());
        assert!(!out.exists());
        bad = sheet.clone();
        bad["subMetas"]["a"]["userData"]["rawWidth"] = json!(8192);
        bad["subMetas"]["a"]["userData"]["rawHeight"] = json!(8192);
        save(&bad);
        assert!(super::super::import(&args).unwrap_err().contains("128 MiB"));
        assert!(!out.exists());
        save(&sheet);
        super::super::import(&args).unwrap();
        let read = |file: &str| {
            serde_json::from_slice::<Value>(&fs::read(out.join(file)).unwrap()).unwrap()
        };
        let map = read(me_project::creator_scripts::RESOURCE_MAP_PATH);
        let settings = read("ProjectSettings/ScriptSprites.json");
        let refs = settings["sprites"].as_array().unwrap();
        assert_eq!(refs.len(), 3);
        assert!(refs.iter().all(|r| r.get("atlas").is_none()));
        assert!(refs.contains(&map[KEY]));
        let load = |key: &str| {
            let row = &map[key];
            assert_eq!(row["atlas"], true);
            assert!(refs.iter().any(|r| r["spriteGuid"] == row["spriteGuid"]));
            image::open(out.join(row["spritePath"].as_str().unwrap()))
                .unwrap()
                .into_rgba8()
        };
        let run = load("picture/hero/Run");
        let idle = load("picture/hero/group/Idle");
        assert_eq!(map["picture/hero/group/Idle"]["atlasRoot"], "picture/hero");
        assert!(refs.iter().all(|r| r.get("atlasRoot").is_none()));
        assert_eq!(run.dimensions(), (3, 3));
        assert_eq!(run.get_pixel(1, 1), page.get_pixel(0, 0));
        assert_eq!(idle.dimensions(), (1, 1));
        assert_eq!(idle.get_pixel(0, 0), page.get_pixel(1, 0));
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
        let map = read_json(me_project::creator_scripts::RESOURCE_MAP_PATH);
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
