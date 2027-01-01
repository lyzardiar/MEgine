//! Pure-Rust FBX binary (v7100..=v7700, raw + zlib) and ASCII importer.

use crate::AssetError;
use crate::gltf_skin::{CookedGltfModel, GltfMaterialSummary};
use std::path::Path;

mod ascii;
mod binary;
mod model;
mod skin;

pub(crate) const FBX_BINARY_MAGIC: &[u8; 23] = b"Kaydara FBX Binary  \0\x1a\0";

#[derive(Clone, Debug)]
pub(crate) struct FbxNode {
    pub name: String,
    pub props: Vec<FbxProp>,
    pub children: Vec<FbxNode>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) enum FbxProp {
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    Raw(Vec<u8>),
    I32Array(Vec<i32>),
    I64Array(Vec<i64>),
    F32Array(Vec<f32>),
    F64Array(Vec<f64>),
    BoolArray(Vec<bool>),
}

impl FbxNode {
    pub(crate) fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|c| c.name == name)
    }

    pub(crate) fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FbxNode> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

impl FbxProp {
    pub(crate) fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::I16(v) => Some(i64::from(v)),
            Self::I32(v) => Some(i64::from(v)),
            Self::I64(v) => Some(v),
            Self::Bool(v) => Some(i64::from(v)),
            _ => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::F32(v) => Some(f64::from(v)),
            Self::F64(v) => Some(v),
            Self::I16(v) => Some(f64::from(v)),
            Self::I32(v) => Some(f64::from(v)),
            Self::I64(v) => Some(v as f64),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub(crate) fn to_f64_vec(&self) -> Option<Vec<f64>> {
        match self {
            Self::F64Array(v) => Some(v.clone()),
            Self::F32Array(v) => Some(v.iter().map(|&x| f64::from(x)).collect()),
            Self::I32Array(v) => Some(v.iter().map(|&x| f64::from(x)).collect()),
            Self::I64Array(v) => Some(v.iter().map(|&x| x as f64).collect()),
            _ => None,
        }
    }

    pub(crate) fn to_i32_vec(&self) -> Option<Vec<i32>> {
        match self {
            Self::I32Array(v) => Some(v.clone()),
            Self::I64Array(v) => Some(v.iter().map(|&x| x as i32).collect()),
            _ => None,
        }
    }

    pub(crate) fn to_i64_vec(&self) -> Option<Vec<i64>> {
        match self {
            Self::I64Array(v) => Some(v.clone()),
            Self::I32Array(v) => Some(v.iter().map(|&x| i64::from(x)).collect()),
            _ => None,
        }
    }
}

/// Fast header sniff for binary or ASCII FBX buffers.
pub fn looks_like_fbx(bytes: &[u8]) -> bool {
    if bytes.starts_with(FBX_BINARY_MAGIC) {
        return true;
    }
    let head = &bytes[..bytes.len().min(256)];
    let Ok(text) = std::str::from_utf8(head) else { return false };
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    trimmed.starts_with("; FBX") || trimmed.starts_with("FBXHeaderExtension:")
}

/// Parse an FBX file from disk (auto-detects binary vs ASCII) into `CookedGltfModel`.
pub fn cook_fbx_model(path: &Path) -> Result<CookedGltfModel, AssetError> {
    let bytes = std::fs::read(path)?;
    cook_fbx_bytes(&bytes)
}

/// Parse raw FBX bytes (auto-detects binary vs ASCII) into `CookedGltfModel`.
pub fn cook_fbx_bytes(bytes: &[u8]) -> Result<CookedGltfModel, AssetError> {
    let nodes = parse_nodes(bytes)?;
    model::build_model(&nodes)
}

/// Read authoring material summaries from an FBX file without cooking geometry.
pub fn fbx_material_summaries(path: &Path) -> Result<Vec<GltfMaterialSummary>, AssetError> {
    let bytes = std::fs::read(path)?;
    let nodes = parse_nodes(&bytes)?;
    Ok(model::material_summaries(&nodes))
}

fn parse_nodes(bytes: &[u8]) -> Result<Vec<FbxNode>, AssetError> {
    if bytes.starts_with(FBX_BINARY_MAGIC) {
        binary::parse(bytes)
    } else {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| AssetError::Gltf(format!("FBX is neither binary nor valid UTF-8 ASCII: {e}")))?;
        ascii::parse(text)
    }
}

#[cfg(test)]
mod tests;
