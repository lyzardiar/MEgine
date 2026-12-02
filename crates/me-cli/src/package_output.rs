//! Publish a completed desktop or Web package from a sibling staging directory.

use crate::cook::CookSummary;
use crate::font_pack::{is_loose_font, regular_source, reparse};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, StagingDir, relative_path};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::{Path, PathBuf}};

pub(crate) fn stage_package(output: &Path, publish: impl FnOnce(&Path) -> Result<(CookSummary, PathBuf), String>) -> Result<(CookSummary, PathBuf), String> {
    let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let (summary, manifest) = publish(stage.path())?;
    let relative = manifest.strip_prefix(stage.path()).expect("build manifest is in the staging directory");
    let destination = output.join(relative);
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == ErrorKind::NotFound => stage.publish(output).map_err(|error| error.to_string())?,
        Err(error) => return Err(format!("{}: {error}", output.display())),
        Ok(meta) if meta.is_dir() && !reparse(&meta) => {
            let obsolete = obsolete_fonts(output, stage.path(), relative)?;
            merge_files(stage.path(), output, &manifest)?;
            for path in obsolete { fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?; }
            fs::rename(&manifest, &destination).map_err(|error| format!("{}: {error}", destination.display()))?;
        }
        Ok(_) => return Err(format!("{}: expected a regular package output directory", output.display())),
    }
    Ok((summary, destination))
}

#[derive(Deserialize)]
struct PreviousFonts {
    #[serde(default)]
    font_payload: BTreeMap<String, String>,
}

fn obsolete_fonts(output: &Path, stage: &Path, manifest: &Path) -> Result<Vec<PathBuf>, String> {
    let Some(previous) = regular_source(output, manifest)? else { return Ok(Vec::new()); };
    let error = |detail| format!("{}: cannot read previous package font payload: {detail}", previous.display());
    let text = fs::read_to_string(&previous).map_err(|err| error(err.to_string()))?;
    let old: PreviousFonts = if manifest.extension().is_some_and(|ext| ext == "json") {
        serde_json::from_str(&text).map_err(|err| error(err.to_string()))?
    } else {
        ron::from_str(&text).map_err(|err| error(err.to_string()))?
    };
    let mut obsolete = Vec::new();
    for (path, hash) in old.font_payload {
        let relative = relative_path(Path::new(&path)).map_err(|err| error(err.to_string()))?;
        if path != PROJECT_FONT_SETTINGS_REL_PATH && !is_loose_font(&relative) {
            return Err(error(format!("unexpected font payload path {path:?}")));
        }
        if stage.join(&relative).is_file() { continue; }
        let Some(path) = regular_source(output, &relative)? else { continue; };
        let bytes = fs::read(&path).map_err(|err| error(err.to_string()))?;
        if blake3::hash(&bytes).to_hex().as_str() != hash {
            return Err(format!("FontPackageFileChanged: {}", path.display()));
        }
        obsolete.push(path);
    }
    Ok(obsolete)
}

fn merge_files(source: &Path, output: &Path, manifest: &Path) -> Result<(), String> {
    let local_error = |error| format!("{}: {error}", output.display());
    for entry in fs::read_dir(source).map_err(local_error)? {
        let entry = entry.map_err(local_error)?;
        let from = entry.path();
        if from == manifest { continue; }
        let target = output.join(entry.file_name());
        let kind = entry.file_type().map_err(local_error)?;
        if fs::symlink_metadata(&target).is_ok_and(|meta| reparse(&meta)) {
            return Err(format!("{}: package output crosses a reparse point", target.display()));
        }
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(local_error)?;
            merge_files(&from, &target, manifest)?;
        } else {
            fs::rename(&from, &target).map_err(local_error)?;
        }
    }
    Ok(())
}
