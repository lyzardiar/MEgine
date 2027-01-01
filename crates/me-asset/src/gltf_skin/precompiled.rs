//! Self-contained glTF payload for Web runtimes without the importer.
use super::{CookedGltfModel, CookedMesh, CookedSkin, ModelAlbedo, ModelMaterial, SkinDiagnostic, valid_mesh};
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

#[derive(Archive, Serialize, Deserialize)]
struct LegacyBundle {
    model: LegacyModel,
    albedo_bytes: Option<Vec<u8>>,
}

#[derive(Archive, Serialize, Deserialize)]
struct LegacyModel {
    #[rkyv(with = rkyv::with::Skip)]
    _material: ModelMaterial,
    mesh: CookedMesh,
    skin: Option<Result<CookedSkin, SkinDiagnostic>>,
    warnings: Vec<SkinDiagnostic>,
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
        let mut aligned = rkyv::util::AlignedVec::<16>::new();
        let model = if let Some(payload) = payload.strip_prefix(MODEL_V2) {
            aligned.extend_from_slice(payload.get(size_of::<u32>()..).ok_or_else(|| corrupt("missing precompiled material count"))?);
            let Self { mut model, materials } = rkyv::from_bytes::<Self, rkyv::rancor::Error>(&aligned).map_err(corrupt)?;
            if Self::albedo_count(bytes).map(|count| count as usize) != Some(materials.iter().filter(|material| material.albedo_bytes.is_some()).count()) {
                return Err(corrupt("precompiled material count does not match the payload"));
            }
            let mut materials = materials.into_iter().map(PrecompiledMaterial::unpack);
            model.material = materials.next().ok_or_else(|| corrupt("precompiled model has no material"))?;
            if !model.sections.is_empty() { model.materials.push(model.material.clone()); }
            model.materials.extend(materials);
            model
        } else {
            aligned.extend_from_slice(payload);
            let LegacyBundle { model, albedo_bytes } = rkyv::from_bytes::<LegacyBundle, rkyv::rancor::Error>(&aligned).map_err(corrupt)?;
            let material = PrecompiledMaterial { material: ModelMaterial::default(), albedo_bytes }.unpack();
            CookedGltfModel {
                material,
                materials: Vec::new(),
                sections: Vec::new(),
                mesh: model.mesh,
                skin: model.skin,
                warnings: model.warnings,
                morph_targets: Vec::new(),
                morph_default_weights: Vec::new(),
            }
        };
        if !valid_mesh(&model.mesh) || !model.valid_material_sections() {
            return Err(corrupt("invalid precompiled model geometry, bounds or material sections"));
        }
        Ok(model)
    }
}

fn corrupt(error: impl ToString) -> AssetError { AssetError::CorruptCooked(error.to_string()) }

#[cfg(all(test, feature = "image-png"))]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_models_without_material_sections() {
        let mesh = CookedMesh {
            vertices: vec![me_base::CookedVertex {
                position: [0.0; 3], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], tangent: [1.0, 0.0, 0.0, 1.0],
            }; 3],
            indices: vec![0, 1, 2], aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.0,
        };
        let mut albedo_bytes = Vec::new();
        image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut albedo_bytes),
            &[170, 34, 51, 255], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
        let legacy = LegacyBundle {
            model: LegacyModel { _material: ModelMaterial::default(), mesh, skin: None, warnings: Vec::new() },
            albedo_bytes: Some(albedo_bytes),
        };
        let archive = rkyv::to_bytes::<rkyv::rancor::Error>(&legacy).unwrap();
        let mut bytes = MEBIN_MAGIC.to_vec();
        bytes.extend_from_slice(&archive);
        let model = PrecompiledGltfModel::decode_bin(&bytes).unwrap();
        assert!(model.sections.is_empty() && model.materials.is_empty());
        assert_eq!(model.mesh.indices, [0, 1, 2]);
        assert_eq!(model.material.albedo.unwrap().decode().unwrap().get_pixel(0, 0).0, [170, 34, 51, 255]);
    }
}
