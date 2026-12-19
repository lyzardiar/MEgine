//! A repeatable native import selection. The user selects both the source
//! project and the new output root separately. A recipe cannot redirect either.
use super::{error, ports};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Recipe {
    schema_version: u32,
    pub documents: Vec<String>,
    pub font: Option<String>,
    #[serde(default)]
    pub ports: Vec<PathBuf>,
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
        assert!(import(&args).is_err());
        args.extend(["--import-document".into(), "assets/X.scene".into()]);
        assert!(parse(&args).is_err());
    }
}
