//! Import the explicitly selected source font into the independent native project.

use super::catalog::Catalog;
use crate::external_projects::source::check_chain;
use me_asset::{
    AssetMeta, ImporterKind,
    font::{FontImportSettings, FontSummary},
};
use me_base::{AssetGuid, FontAssetRef};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

pub(super) fn import(
    project: &Path,
    catalog: &Catalog,
    relative: &str,
) -> Result<FontAssetRef, String> {
    let source_path = source_path(relative)?;
    let key = relative.to_lowercase();
    let mut matches = catalog
        .assets
        .entries()
        .iter()
        .filter(|asset| asset.path.to_lowercase() == key);
    let asset = matches
        .next()
        .filter(|asset| !asset.directory && asset.path == relative)
        .ok_or_else(|| format!("No indexed source font at {relative}"))?;
    if matches.next().is_some()
        || asset.uuid.as_ref().is_some_and(|uuid| {
            catalog
                .assets
                .entries()
                .iter()
                .any(|other| other.path != relative && other.uuid.as_ref() == Some(uuid))
        })
    {
        return Err(format!("Duplicate source font identity: {relative}"));
    }

    // Source::file reads only the captured source generation and rejects links.
    // Check the original path explicitly as well, including its ancestors.
    check_chain(&catalog.source.root().join(&source_path))
        .map_err(|error| format!("Invalid source font {relative}: {error:?}"))?;
    let bytes = catalog
        .source
        .file(relative)
        .map_err(|error| format!("Could not read source font {relative}: {error:?}"))?
        .ok_or_else(|| format!("Source font is missing or unavailable: {relative}"))?;
    let summary = FontSummary::from_bytes(&source_path, &bytes, FontImportSettings::default())
        .map_err(|error| format!("{}: {relative}: {error}", error.code()))?;
    check_embedding(summary.fs_type, relative)?;

    // The output project is a newly allocated staging directory. A second import
    // cannot overwrite a font, a sidecar or an existing default-font choice.
    let project = project.canonicalize().map_err(|error| error.to_string())?;
    if project.starts_with(catalog.source.root()) || catalog.source.root().starts_with(&project) {
        return Err("Font import requires a separate native project directory".into());
    }
    let settings_path = project.join(PROJECT_FONT_SETTINGS_REL_PATH);
    require_absent(&settings_path)?;
    let directory = checked_directory(&project, &["assets", "fonts"])?;
    let native_relative = native_path(relative, &source_path);
    let path = directory.join(
        Path::new(&native_relative)
            .file_name()
            .ok_or("Missing native font filename")?,
    );
    let sidecar = AssetMeta::sidecar_path(&path);
    require_absent(&sidecar)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let result = output.write_all(&bytes);
    drop(output);
    if let Err(error) = result {
        let _ = fs::remove_file(&path);
        return Err(format!(
            "Could not write native font {}: {error}",
            path.display()
        ));
    }

    let meta = AssetMeta::for_path(&native_relative, ImporterKind::Font);
    if let Err(error) = me_project::atomic_ron(&sidecar, &meta, false) {
        let _ = fs::remove_file(&path);
        return Err(error.to_string());
    }
    let reference = FontAssetRef {
        guid: Some(meta.guid),
        path: native_relative,
    };
    let settings = ProjectFontSettings {
        default_font: Some(reference.clone()),
        allow_system_fallback: false,
        ..Default::default()
    };

    // Use the same font index and project setting format as the Editor and Player.
    let result = (|| {
        let index = me_asset::FontAssetIndex::scan(&project).map_err(|error| error.to_string())?;
        index
            .resolve(&reference)
            .map_err(|error| format!("Imported native font did not resolve: {error}"))?;
        checked_directory(&project, &["ProjectSettings"])?;
        require_absent(&settings_path)?;
        me_project::atomic_ron(&settings_path, &settings, false)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&sidecar);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(reference)
}

fn source_path(relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !relative.starts_with("assets/")
        || relative.contains('\\')
        || relative.split('/').any(|part| part == ".")
        || !matches!(ext.as_str(), "ttf" | "otf")
    {
        return Err(format!(
            "Expected an original project-relative assets/...ttf or .otf font: {relative}"
        ));
    }
    me_project::relative_path(path).map_err(|error| error.to_string())
}

fn check_embedding(fs_type: u16, relative: &str) -> Result<(), String> {
    // Keep the font import aligned with the standalone Player's embedding policy.
    if (fs_type & 0x000f) == 0x0002 || (fs_type & 0x0200) != 0 {
        return Err(format!(
            "FontEmbeddingRestricted: {relative} fsType=0x{fs_type:04x}"
        ));
    }
    Ok(())
}

fn native_path(relative: &str, source: &Path) -> String {
    let stem: String = source
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("font")
        .chars()
        .take(48)
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("ttf")
        .to_ascii_lowercase();
    let guid = AssetGuid::from_hash(relative.as_bytes());
    format!("assets/fonts/font-{stem}-{guid}.{extension}")
}

fn checked_directory(project: &Path, parts: &[&str]) -> Result<PathBuf, String> {
    let mut directory = project.to_owned();
    for part in parts {
        directory.push(part);
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
        check_chain(&directory)
            .map_err(|error| format!("Invalid native font folder: {error:?}"))?;
        if !directory.is_dir()
            || directory
                .canonicalize()
                .map_err(|error| error.to_string())?
                != directory
        {
            return Err(format!(
                "Native font folder resolves outside its staging location: {}",
                directory.display()
            ));
        }
    }
    Ok(directory)
}

fn require_absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
        Ok(_) => Err(format!(
            "Native font import would overwrite {}",
            path.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_font_paths_are_project_relative_and_single_face() {
        for path in ["assets/Missing.ttf", "assets/fonts/字体.OTF"] {
            assert!(source_path(path).is_ok());
        }
        for path in [
            "../assets/font.ttf",
            "builtin/assets/font.ttf",
            "assets/../font.ttf",
            "assets/./font.ttf",
            "assets/fonts/collection.ttc",
            "assets/fonts/font.woff",
            "assets\\fonts\\font.ttf",
            "assets//font.ttf",
        ] {
            assert!(source_path(path).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn font_embedding_checks_match_the_native_build() {
        for flag in [0x0000, 0x0004, 0x0008, 0x0108] {
            assert!(check_embedding(flag, "assets/font.ttf").is_ok());
        }
        for flag in [0x0002, 0x0200, 0x0208] {
            assert!(check_embedding(flag, "assets/font.ttf").is_err());
        }
    }
}
