//! A repeatable native import selection. The user selects both the source
//! project and the new output root separately. A recipe cannot redirect either.
use super::{error, overlays, ports, resources};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Recipe {
    schema_version: u32,
    pub documents: Vec<String>,
    pub font: Option<String>,
    pub builtin_assets: Option<PathBuf>,
    pub creator_scripts: Option<PathBuf>,
    #[serde(default)]
    pub ports: Vec<PathBuf>,
    #[serde(default)]
    pub script_sprites: Vec<resources::ScriptSprite>,
    #[serde(default)]
    pub script_spine_clips: Vec<resources::ScriptSpineClip>,
    #[serde(default)]
    pub overlays: Vec<overlays::Overlay>,
}

pub(super) fn load(path: &Path, source: &Path) -> Result<Recipe, String> {
    let path = std::path::absolute(path).map_err(error)?;
    if !path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".meimport.json"))
    {
        return Err("Expected an explicit trusted *.meimport.json selection".into());
    }
    let bytes = ports::read_bytes(&path, 1024 * 1024)?;
    let resolved = path.canonicalize().map_err(error)?;
    let outside = source.canonicalize().map_err(error)?;
    if resolved.starts_with(&outside) {
        return Err("Keep native recipes and executable ports outside the original project".into());
    }
    let folder = resolved.parent().ok_or("Missing recipe folder")?;
    let mut recipe: Recipe = serde_json::from_slice(&bytes).map_err(error)?;
    if recipe.schema_version != 1
        || recipe.documents.is_empty()
        || recipe.documents.len() > 1024
        || recipe.ports.len() > recipe.documents.len()
    {
        return Err("Unsupported, empty or oversized native import recipe".into());
    }
    resources::validate(&recipe.script_sprites)?;
    resources::validate_spine(&recipe.script_spine_clips, &recipe.script_sprites)?;
    overlays::validate(&recipe.overlays, &recipe.documents)?;
    for (selection, label) in [
        (&mut recipe.builtin_assets, "built-in assets"),
        (&mut recipe.creator_scripts, "Creator scripts"),
    ] {
        let Some(dir) = selection else { continue };
        let name = dir
            .to_str()
            .ok_or_else(|| format!("Invalid {label} folder"))?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(format!(
                "Use a direct child folder of the recipe for {label}"
            ));
        }
        let root = folder.join(name);
        crate::external_projects::source::check_chain(&root)
            .map_err(|_| format!("Expected a local {label} folder without links"))?;
        *dir = root.canonicalize().map_err(error)?;
        if !dir.is_dir()
            || dir.parent() != Some(folder)
            || dir.starts_with(&outside)
            || outside.starts_with(&*dir)
        {
            return Err(format!("Keep {label} separate from the original project"));
        }
    }
    if let Some(dir) = &recipe.builtin_assets {
        let assets = dir.join("assets");
        crate::external_projects::source::check_chain(&assets)
            .map_err(|_| "Expected a local built-in assets folder without links")?;
        if !assets.is_dir() || recipe.creator_scripts.as_ref() == Some(dir) {
            return Err("Expected a separate built-in assets folder".into());
        }
    }
    for input in &mut recipe.ports {
        let name = input.to_str().ok_or("Invalid port path")?;
        if !name.ends_with(".json")
            || name.contains([':', '\\'])
            || name
                .split('/')
                .any(|v| v == "." || v == ".." || v.is_empty())
        {
            return Err("Use a relative port manifest in the recipe folder".into());
        }
        *input = folder.join(me_project::relative_path(input).map_err(error)?);
    }
    Ok(recipe)
}

#[cfg(test)]
mod tests {
    use super::super::{import, parse};
    use me_project::StagingDir;
    use serde_json::json;
    use std::{ffi::OsString, fs};
    #[test]
    fn portable_builtins_are_opt_in_and_checked_before_publication() {
        use super::super::Catalog;
        let area = StagingDir::new(&std::env::temp_dir()).unwrap();
        let workspace = area.path();
        let root = workspace.join("Game");
        super::super::tests::fixture(&root);
        let assets = workspace.join("Builtin_1/assets");
        fs::create_dir_all(&assets).unwrap();
        let uuid = "00000000-0000-4000-8000-000000000123";
        let png = assets.join("Default.png");
        image::RgbaImage::new(4, 4).save(&png).unwrap();
        let metadata = json!({"uuid":uuid,"importer":"image"}).to_string();
        fs::write(assets.join("Default.png.meta"), &metadata).unwrap();
        let recipe = workspace.join("menu.meimport.json");
        fs::write(
            &recipe,
            json!({"schemaVersion":1,"documents":["assets/Menu.prefab"],
            "builtinAssets":"Builtin_1"})
            .to_string(),
        )
        .unwrap();
        let args: Vec<OsString> = vec![
            "--import-cocos".into(),
            root.clone().into_os_string(),
            "--import-to".into(),
            assets.join("Nested").into_os_string(),
            "--import-recipe".into(),
            recipe.into_os_string(),
            "--nographics".into(),
        ];
        let options = parse(&args).unwrap();
        assert!(import(&args).unwrap_err().contains("outside the built-in"));
        assert!(!assets.join("Nested").exists());
        let plain = Catalog::open(&root, None).unwrap();
        let mounted = Catalog::open(&root, options.builtin_assets.as_deref()).unwrap();
        assert!(plain.assets.resolve(uuid).is_none());
        assert_eq!(plain.assets.entries().len(), mounted.assets.entries().len());
        assert_ne!(plain.source.fingerprint(), mounted.source.fingerprint());
        let asset = mounted.assets.resolve(uuid).unwrap();
        assert_eq!(asset.path, "builtin/assets/Default.png");
        assert_eq!(
            mounted.source.file(&asset.path).unwrap().unwrap(),
            fs::read(&png).unwrap()
        );
        mounted.validate().unwrap();
        image::RgbaImage::new(5, 5).save(&png).unwrap();
        assert!(mounted.validate().is_err());
        fs::copy(&png, root.join("assets/Other.png")).unwrap();
        fs::write(root.join("assets/Other.png.meta"), metadata).unwrap();
        let collision = Catalog::open(&root, options.builtin_assets.as_deref()).unwrap();
        assert!(collision.assets.resolve(uuid).is_none());
    }

    #[test]
    fn native_recipe_reuses_document_guards_and_cannot_redirect_an_existing_project() {
        let area = StagingDir::new(&std::env::temp_dir()).unwrap();
        let workspace = area.path();
        let root = workspace.join("Game");
        let out = workspace.join("Native");
        super::super::tests::fixture(&root);
        let recipe = workspace.join("pages.meimport.json");
        let mut args: Vec<OsString> = vec![
            "--import-cocos".into(),
            root.clone().into_os_string(),
            "--import-to".into(),
            out.clone().into_os_string(),
            "--import-recipe".into(),
            recipe.clone().into_os_string(),
            "--nographics".into(),
        ];
        let valid = json!({"schemaVersion":1,"documents":["assets/Menu.prefab"]});
        for (field, value) in [
            ("ports", json!(["../port.json"])),
            ("builtinAssets", json!("../Game")),
            ("builtinAssets", json!("Game")),
            ("builtinAssets", json!("")),
            ("builtinAssets", json!(".")),
            ("builtinAssets", json!("C:/Other")),
            ("builtinAssets", json!("Builtins/assets")),
            ("builtinAssets", json!("Missing")),
            ("documents", json!(["assets/../a.scene"])),
            (
                "documents",
                json!(["assets/Menu.prefab", "assets/Menu.prefab"]),
            ),
            ("destination", json!("../Game")),
            ("schemaVersion", json!(100)),
            ("documents", json!([])),
        ] {
            let mut bad = valid.clone();
            bad[field] = value;
            fs::write(&recipe, bad.to_string()).unwrap();
            assert!(parse(&args).is_err(), "{field}");
        }
        fs::write(&recipe, valid.to_string()).unwrap();
        fs::write(root.join("ports.meimport.json"), valid.to_string()).unwrap();
        assert!(super::load(&root.join("ports.meimport.json"), &root).is_err());
        import(&args).unwrap();
        assert!(out.join("assets/prefabs/Menu.prefab.ron").exists());
        assert!(!out.join("ProjectSettings/ScriptSprites.json").exists());
        assert!(!out.join(me_project::creator_scripts::RESOURCE_MAP_PATH).exists());
        assert!(!out.join(me_project::creator_scripts::LEGACY_RESOURCE_MAP_PATH).exists());
        assert!(import(&args).is_err());
        args.extend(["--import-document".into(), "assets/X.scene".into()]);
        assert!(parse(&args).is_err());
    }
}
