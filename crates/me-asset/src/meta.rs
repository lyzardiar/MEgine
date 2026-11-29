//! `.meta` sidecar identity persistence (`AssetGuid`) and path <-> GUID database.

use crate::AssetError;
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum ImporterKind {
    #[default]
    Raw,
    TextureColor,
    TextureNormal,
    GltfMesh,
    Material,
    Scene,
    Shader,
    Audio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TextureImportSettings {
    pub srgb: bool,
    pub normal_map: bool,
    pub generate_mips: bool,
    pub max_size: u32,
}

impl Default for TextureImportSettings {
    fn default() -> Self {
        Self {
            srgb: true,
            normal_map: false,
            generate_mips: true,
            max_size: 4096,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetMeta {
    pub schema_version: u32,
    pub guid: AssetGuid,
    pub importer: ImporterKind,
    #[serde(default)]
    pub texture: TextureImportSettings,
}

impl AssetMeta {
    pub fn for_path(rel_path: &str, importer: ImporterKind) -> Self {
        let mut texture = TextureImportSettings::default();
        if importer == ImporterKind::TextureNormal {
            texture.srgb = false;
            texture.normal_map = true;
        }
        Self {
            schema_version: 2,
            guid: AssetGuid::from_hash(rel_path.as_bytes()),
            importer,
            texture,
        }
    }

    pub fn sidecar_path(asset_path: &Path) -> PathBuf {
        let mut os = asset_path.as_os_str().to_os_string();
        os.push(".meta");
        PathBuf::from(os)
    }

    pub fn load_or_create(asset_path: &Path, rel_path: &str, importer: ImporterKind) -> Result<Self, AssetError> {
        let sidecar = Self::sidecar_path(asset_path);
        if sidecar.is_file() {
            let text = std::fs::read_to_string(&sidecar)?;
            if let Ok(meta) = ron::from_str::<AssetMeta>(&text) {
                return Ok(meta);
            }
            // Also tolerate legacy v1 simple key/value or JSON-ish guid line without regenerating GUID.
            if let Some(guid) = extract_legacy_guid(&text) {
                return Ok(Self {
                    schema_version: 2,
                    guid,
                    importer,
                    texture: TextureImportSettings::default(),
                });
            }
        }
        let created = Self::for_path(rel_path, importer);
        let serialized = ron::ser::to_string_pretty(&created, ron::ser::PrettyConfig::default())?;
        if let Some(parent) = sidecar.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&sidecar, serialized)?;
        Ok(created)
    }
}

fn extract_legacy_guid(text: &str) -> Option<AssetGuid> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("guid:")
            && let Ok(g) = rest.trim().trim_matches('"').parse::<AssetGuid>()
        {
            return Some(g);
        }
        if trimmed.contains("\"guid\"")
            && let Some((_, rhs)) = trimmed.split_once(':')
        {
            let candidate = rhs.trim().trim_matches(|c| c == ',' || c == '"' || c == ' ');
            if let Ok(g) = candidate.parse::<AssetGuid>() {
                return Some(g);
            }
        }
    }
    None
}

/// Bidirectional registry of `AssetGuid <-> virtual path` + import settings.
#[derive(Default)]
pub struct AssetDatabase {
    guid_to_path: HashMap<AssetGuid, String>,
    path_to_meta: HashMap<String, AssetMeta>,
}

impl AssetDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, rel_path: impl Into<String>, meta: AssetMeta) {
        let rel = rel_path.into().replace('\\', "/");
        self.guid_to_path.insert(meta.guid, rel.clone());
        self.path_to_meta.insert(rel, meta);
    }

    pub fn path_of(&self, guid: AssetGuid) -> Option<&str> {
        self.guid_to_path.get(&guid).map(String::as_str)
    }

    pub fn meta_of(&self, rel_path: &str) -> Option<&AssetMeta> {
        self.path_to_meta.get(rel_path)
    }

    pub fn guid_of(&self, rel_path: &str) -> Option<AssetGuid> {
        self.path_to_meta.get(rel_path).map(|m| m.guid)
    }

    pub fn len(&self) -> usize {
        self.path_to_meta.len()
    }

    pub fn is_empty(&self) -> bool {
        self.path_to_meta.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_legacy_v1_guid_without_rebuilding() {
        let sample = "schema: 1\nguid: 550e8400-e29b-41d4-a716-446655440000\nimporter: texture\n";
        let g = extract_legacy_guid(sample).expect("parsed guid");
        assert_eq!(g.to_string(), "550e8400-e29b-41d4-a716-446655440000");
    }
}
