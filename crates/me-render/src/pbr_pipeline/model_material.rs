//! A model base map follows the mesh on disk. GPU layers live for one texture bank.
use super::SceneRenderer;
use crate::MeshRenderer;
use me_asset::gltf_skin::{ModelAlbedo, ModelMaterial};
use std::collections::HashMap;

/// Exact in the f32 draw stream and beyond the maximum WebGPU texture array size.
/// This authored value is translated before either shader uniforms or capture packets see it.
pub const MODEL_SOURCE_ALBEDO: u32 = (1 << 24) - 1;

impl MeshRenderer {
    pub fn from_gltf_material(mesh_id: u32, material: &ModelMaterial) -> Self {
        Self {
            mesh_id, base_color: material.base_color, metallic: material.metallic, roughness: material.roughness,
            emissive: material.emissive, alpha_cutoff: material.alpha_cutoff, transparent: material.blend,
            double_sided: material.double_sided,
            albedo_tex: if material.albedo.is_some() { MODEL_SOURCE_ALBEDO } else { 0 },
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct ModelTextures {
    meshes: HashMap<u32, [u8; 32]>,
    layers: HashMap<[u8; 32], Result<u32, String>>,
}

impl ModelTextures {
    pub(super) fn resolve(&self, mesh: u32, authored: f32) -> f32 {
        if authored != MODEL_SOURCE_ALBEDO as f32 { return authored; }
        self.meshes.get(&mesh).and_then(|digest| self.layers.get(digest)).and_then(|result| result.as_ref().ok()).copied().unwrap_or(0) as f32
    }
}

impl SceneRenderer {
    pub fn bind_model_albedo(&mut self, mesh: u32, image: Option<&ModelAlbedo>) -> Result<(), &str> {
        let Some(image) = image else {
            self.model_materials.meshes.remove(&mesh);
            return Ok(());
        };
        if mesh as usize >= self.meshes.len() { return Err("Model mesh is unavailable."); }
        if self.model_materials.meshes.get(&mesh).is_some_and(|previous| *previous != image.digest) {
            return Err("The resident mesh still uses its previous base map. Reimport the model to update it.");
        }
        if !self.model_materials.layers.contains_key(&image.digest) {
            let uploaded = if self.textures.has_albedo_capacity() {
                image.decode().and_then(|rgba| {
                    let layer = self.upload_albedo_rgba(rgba.width(), rgba.height(), rgba.as_raw());
                    (layer > 0).then_some(layer).ok_or_else(|| "Texture upload failed".to_owned())
                })
            } else { Err("Base-color texture array is full".into()) };
            self.model_materials.layers.insert(image.digest, uploaded.map_err(|reason| format!("{reason}. Using the base-color factor.")));
        }
        self.model_materials.meshes.insert(mesh, image.digest);
        self.model_materials.layers[&image.digest].as_ref().map(|_| ()).map_err(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_source_maps_resolve_through_the_mesh_and_reset_with_the_bank() {
        let mut bank = ModelTextures::default();
        let key = [7; 32];
        bank.meshes.insert(9, key);
        bank.layers.insert(key, Ok(3));
        let marked = MODEL_SOURCE_ALBEDO as f32;
        assert_eq!(marked as u32, MODEL_SOURCE_ALBEDO);
        assert_eq!(bank.resolve(9, marked), 3.0);
        assert_eq!(bank.resolve(8, marked), 0.0);
        assert_eq!(bank.resolve(9, 0.0), 0.0);
        assert_eq!(bank.resolve(9, 4.0), 4.0);
        bank.layers.insert(key, Err("full".into()));
        assert_eq!(bank.resolve(9, marked), 0.0);
        assert_eq!(ModelTextures::default().resolve(9, marked), 0.0);
    }
}
