//! Strict RON material import. Identity resolution operates on a snapshot of the mounted assets.
use crate::file::is_link;
use me_base::{PhysicsMaterial2DData, PhysicsMaterialCombine2D};
use me_base::physics_material_2d::DEFAULT_MATERIAL_FRICTION_2D;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};

pub mod cook;
mod index;
pub use index::MaterialIndex;
#[cfg(test)]
mod tests;

pub const PHYSICS_MATERIAL_2D_SCHEMA_VERSION: u32 = 1;
pub const PHYSICS_MATERIAL_2D_EXTENSION: &str = ".pmat2d.ron";
pub const MAX_PHYSICS_MATERIAL_2D_BYTES: usize = 65_536;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicsMaterial2DAsset {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default)]
    pub friction_combine: PhysicsMaterialCombine2D,
    #[serde(default)]
    pub restitution_combine: PhysicsMaterialCombine2D,
}

fn default_friction() -> f32 { DEFAULT_MATERIAL_FRICTION_2D }

impl Default for PhysicsMaterial2DAsset {
    fn default() -> Self {
        let data = PhysicsMaterial2DData::default();
        Self {
            schema_version: PHYSICS_MATERIAL_2D_SCHEMA_VERSION,
            name: String::new(),
            friction: data.friction,
            restitution: data.restitution,
            friction_combine: data.friction_combine,
            restitution_combine: data.restitution_combine,
        }
    }
}

impl PhysicsMaterial2DAsset {
    pub fn data(&self) -> PhysicsMaterial2DData {
        PhysicsMaterial2DData {
            friction: self.friction,
            restitution: self.restitution,
            friction_combine: self.friction_combine,
            restitution_combine: self.restitution_combine,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        check_version(self.schema_version)?;
        if self.name.chars().any(char::is_control) {
            return Err("InvalidAsset: material name contains a control character".into());
        }
        self.data().validate().map_err(|error| format!("InvalidAsset: {error}"))
    }

    fn normalize_zeros(&mut self) {
        if self.friction == 0.0 { self.friction = 0.0; }
        if self.restitution == 0.0 { self.restitution = 0.0; }
    }
}

fn check_version(version: u32) -> Result<(), String> {
    if version != PHYSICS_MATERIAL_2D_SCHEMA_VERSION {
        return Err(format!("UnsupportedVersion: PhysicsMaterial2D schema {version}, expected 1"));
    }
    Ok(())
}

pub fn is_material_path(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
        name.get(name.len().saturating_sub(PHYSICS_MATERIAL_2D_EXTENSION.len())..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(PHYSICS_MATERIAL_2D_EXTENSION))
    })
}

#[cfg(feature = "ron-format")]
pub fn from_bytes(bytes: &[u8]) -> Result<PhysicsMaterial2DAsset, String> {
    #[derive(Deserialize)]
    struct SchemaProbe { schema_version: u32 }

    check_size(bytes)?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let invalid = |error| format!("InvalidAsset: {error}");
    let probe: SchemaProbe = ron::de::from_bytes(bytes).map_err(invalid)?;
    check_version(probe.schema_version)?;
    let mut asset: PhysicsMaterial2DAsset = ron::de::from_bytes(bytes).map_err(invalid)?;
    asset.validate()?;
    asset.normalize_zeros();
    Ok(asset)
}

#[cfg(feature = "ron-format")]
pub fn encode(asset: &PhysicsMaterial2DAsset) -> Result<Vec<u8>, String> {
    asset.validate()?;
    let mut canonical = asset.clone();
    canonical.normalize_zeros();
    let mut bytes = ron::ser::to_string_pretty(&canonical, Default::default())
        .map_err(|error| error.to_string())?.into_bytes();
    bytes.push(b'\n');
    check_size(&bytes)?;
    Ok(bytes)
}

fn check_size(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_PHYSICS_MATERIAL_2D_BYTES {
        return Err("InvalidAsset: PhysicsMaterial2D source or sidecar exceeds 64 KiB".into());
    }
    Ok(())
}

fn bounded_read(path: &Path) -> Result<Vec<u8>, String> {
    #[cfg(any(unix, windows))]
    let file = me_project::open_plain_file(path, false, false);
    #[cfg(not(any(unix, windows)))]
    let file = fs::File::open(path);
    let file = file.map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_PHYSICS_MATERIAL_2D_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    check_size(&bytes)?;
    Ok(bytes)
}

fn check_directory(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if is_link(&meta) || !meta.is_dir() {
        return Err(format!("expected a regular directory: {}", path.display()));
    }
    Ok(())
}

#[cfg(feature = "ron-format")]
pub fn load(path: &Path) -> Result<PhysicsMaterial2DAsset, String> {
    if !is_material_path(path) { return Err(format!("expected a .pmat2d.ron file: {}", path.display())); }
    let absolute = std::path::absolute(path).map_err(|error| error.to_string())?;
    for ancestor in absolute.ancestors().skip(1) { check_directory(ancestor)?; }
    from_bytes(&bounded_read(&absolute)?)
}
