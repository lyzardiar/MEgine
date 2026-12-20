//! Desktop-only Sprite dependencies of scripts that assign frames at runtime.
use super::{AuthoredSprites, SpriteAssetIndex};
use crate::font_pack::regular_source;
use me_script::ScriptImageSprite;
use std::{fs::File, io::Read, path::Path};

const SETTINGS: &str = "ProjectSettings/ScriptSprites.json";
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SPRITES: usize = 65_536;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Settings {
    schema_version: u32,
    sprites: Vec<ScriptImageSprite>,
}

pub(super) fn collect(project: &Path, index: &SpriteAssetIndex, authored: &mut AuthoredSprites) -> Result<(), String> {
    let Some(path) = regular_source(project, Path::new(SETTINGS)).map_err(|error| format!("{SETTINGS}: {error}"))? else { return Ok(()); };
    let mut bytes = Vec::new();
    File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("{SETTINGS}: {error}"))?;
    if bytes.len() as u64 > MAX_BYTES { return Err(format!("{SETTINGS}: exceeds {MAX_BYTES} bytes")); }
    let settings: Settings = serde_json::from_slice(&bytes).map_err(|error| format!("{SETTINGS}: {error}"))?;
    if settings.schema_version != 1 { return Err(format!("{SETTINGS}: unsupported schemaVersion {}", settings.schema_version)); }
    if settings.sprites.len() > MAX_SPRITES { return Err(format!("{SETTINGS}: exceeds {MAX_SPRITES} entries")); }
    for (i, reference) in settings.sprites.into_iter().enumerate() {
        let context = |error| format!("{SETTINGS}: sprites[{i}]: {error}");
        let key = reference.key().map_err(|error| context(error.to_owned()))?;
        // Only use the regular files in the Sprite index. A registry entry must match
        // its sidecar exactly, including the path, even if the GUID resolves elsewhere.
        let source = index.resolve_unambiguous(Some(key.guid), &reference.sprite_path)
            .map_err(|error| context(error.to_string()))?;
        if source.relative != reference.sprite_path {
            return Err(context(format!("{} does not match Sprite {} at {}", reference.sprite_path, key.guid, source.relative)));
        }
        if !authored.keys.contains(&key) { authored.add(index, source, key.slice_id).map_err(context)?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
