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
    // Keep failures only on the bound mesh so editing a bad image repeatedly
    // cannot grow the digest cache past the texture bank's capacity.
    meshes: HashMap<u32, ([u8; 32], Result<u32, String>)>,
    layers: HashMap<[u8; 32], u32>,
    pub(super) sections: HashMap<u32, super::model_sections::ResidentModelSections>,
}

impl ModelTextures {
    #[cfg(feature = "anim")]
    pub(super) fn unbind(&mut self, mesh: u32) {
        self.meshes.remove(&mesh);
        self.sections.remove(&mesh);
    }

    pub(super) fn resolve(&self, mesh: u32, authored: f32) -> f32 {
        if authored != MODEL_SOURCE_ALBEDO as f32 { return authored; }
        self.meshes.get(&mesh).and_then(|(_, result)| result.as_ref().ok()).copied().unwrap_or(0) as f32
    }
}

impl SceneRenderer {
    /// Resolve a transient preview layer without rebinding a live scene mesh.
    /// Like other layer IDs it is valid only for this texture bank generation.
    pub fn model_albedo_layer(&mut self, image: &ModelAlbedo) -> Result<u32, String> {
        if let Some(&layer) = self.model_materials.layers.get(&image.digest) { return Ok(layer); }
        let uploaded = if self.textures.has_albedo_capacity() {
            image.decode().and_then(|rgba| {
                let layer = self.upload_albedo_rgba(rgba.width(), rgba.height(), rgba.as_raw());
                (layer > 0).then_some(layer).ok_or_else(|| "Texture upload failed".to_owned())
            })
        } else { Err("Base-color texture array is full".into()) };
        let layer = uploaded.map_err(|reason| format!("{reason}. Using the base-color factor."))?;
        self.model_materials.layers.insert(image.digest, layer);
        Ok(layer)
    }

    pub fn bind_model_albedo(&mut self, mesh: u32, image: Option<&ModelAlbedo>) -> Result<(), &str> {
        let Some(image) = image else {
            self.model_materials.meshes.remove(&mesh);
            return Ok(());
        };
        if mesh as usize >= self.meshes.len() { return Err("Model mesh is unavailable."); }
        if let Some((previous, _)) = self.model_materials.meshes.get(&mesh) {
            if *previous != image.digest {
                return Err("The resident mesh still uses its previous base map. Reimport the model to update it.");
            }
        } else {
            let result = self.model_albedo_layer(image);
            self.model_materials.meshes.insert(mesh, (image.digest, result));
        }
        self.model_materials.meshes[&mesh].1.as_ref().map(|_| ()).map_err(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_source_maps_resolve_through_the_mesh_and_reset_with_the_bank() {
        let mut bank = ModelTextures::default();
        let key = [7; 32];
        bank.meshes.insert(9, (key, Ok(3)));
        let marked = MODEL_SOURCE_ALBEDO as f32;
        assert_eq!(marked as u32, MODEL_SOURCE_ALBEDO);
        assert_eq!(bank.resolve(9, marked), 3.0);
        assert_eq!(bank.resolve(8, marked), 0.0);
        assert_eq!(bank.resolve(9, 0.0), 0.0);
        assert_eq!(bank.resolve(9, 4.0), 4.0);
        bank.meshes.insert(9, (key, Err("full".into())));
        assert_eq!(bank.resolve(9, marked), 0.0);
        assert_eq!(ModelTextures::default().resolve(9, marked), 0.0);
    }
}
