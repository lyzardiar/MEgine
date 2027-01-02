//! Self-contained glTF payload for Web runtimes without the importer.
use super::{CookedGltfModel, ModelAlbedo, ModelMaterial, valid_mesh};
use crate::AssetError;
use me_base::MEBIN_MAGIC;
use rkyv::{Archive, Deserialize, Serialize};

const MODEL_V2: &[u8; 8] = b"GLTFMAT2";

#[derive(Archive, Serialize, Deserialize)]
pub struct PrecompiledGltfModel {
    model: CookedGltfModel,
    materials: Vec<PrecompiledMaterial>,
}

#[derive(Archive, Serialize, Deserialize)]
struct PrecompiledMaterial {
    material: ModelMaterial,
    albedo_bytes: Option<Vec<u8>>,
}

impl PrecompiledMaterial {
    fn pack(mut material: ModelMaterial) -> Result<Self, AssetError> {
        let albedo_bytes = if let Some(albedo) = material.albedo.take() {
            albedo.decode().map_err(corrupt)?;
            Some(albedo.encoded_bytes().to_vec())
        } else { None };
        Ok(Self { material, albedo_bytes })
    }

    fn unpack(self) -> ModelMaterial {
        let Self { mut material, albedo_bytes } = self;
        if let Some(encoded) = albedo_bytes {
            match ModelAlbedo::from_encoded(encoded) {
                Ok(albedo) => material.albedo = Some(albedo),
                Err(error) => material.notes.push(format!("Base map unavailable: {error}. Using the base-color factor.")),
            }
        }
        material
    }
}

impl PrecompiledGltfModel {
    pub fn encode_bin(mut model: CookedGltfModel) -> Result<Vec<u8>, AssetError> {
        if !model.valid_material_sections() { return Err(corrupt("invalid glTF material sections")); }
        let materials = if model.sections.is_empty() { vec![std::mem::take(&mut model.material)] }
            else { std::mem::take(&mut model.materials) };
        let materials = materials.into_iter().map(PrecompiledMaterial::pack).collect::<Result<Vec<_>, _>>()?;
        let albedo_count = u32::try_from(materials.iter().filter(|material| material.albedo_bytes.is_some()).count()).map_err(corrupt)?;
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&Self { model, materials }).map_err(corrupt)?;
        let mut out = Vec::with_capacity(MEBIN_MAGIC.len() + MODEL_V2.len() + size_of::<u32>() + payload.len());
        out.extend_from_slice(MEBIN_MAGIC);
        out.extend_from_slice(MODEL_V2);
        out.extend_from_slice(&albedo_count.to_le_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Read the number of source maps for Web texture-bank sizing.
    pub fn albedo_count(bytes: &[u8]) -> Option<u32> {
        let payload = bytes.strip_prefix(MEBIN_MAGIC)?.strip_prefix(MODEL_V2)?;
        Some(u32::from_le_bytes(payload.get(..size_of::<u32>())?.try_into().ok()?))
    }

    pub fn decode_bin(bytes: &[u8]) -> Result<CookedGltfModel, AssetError> {
        let payload = bytes.strip_prefix(MEBIN_MAGIC).ok_or_else(|| corrupt("missing MEBIN01 header for precompiled model"))?;
        let payload = payload.strip_prefix(MODEL_V2).ok_or_else(|| corrupt("expected GLTFMAT2 precompiled model payload"))?;
        let payload = payload.get(size_of::<u32>()..).ok_or_else(|| corrupt("missing precompiled material count"))?;
        let mut aligned = rkyv::util::AlignedVec::<16>::new();
        aligned.extend_from_slice(payload);
        let Self { mut model, materials } = rkyv::from_bytes::<Self, rkyv::rancor::Error>(&aligned).map_err(corrupt)?;
        if Self::albedo_count(bytes).map(|count| count as usize) != Some(materials.iter().filter(|material| material.albedo_bytes.is_some()).count()) {
            return Err(corrupt("precompiled material count does not match the payload"));
        }
        let mut materials = materials.into_iter().map(PrecompiledMaterial::unpack);
        model.material = materials.next().ok_or_else(|| corrupt("precompiled model has no material"))?;
        if !model.sections.is_empty() { model.materials.push(model.material.clone()); }
        model.materials.extend(materials);
        if !valid_mesh(&model.mesh) || !model.valid_material_sections() {
            return Err(corrupt("invalid precompiled model geometry, bounds or material sections"));
        }
        Ok(model)
    }
}

fn corrupt(error: impl ToString) -> AssetError { AssetError::CorruptCooked(error.to_string()) }
