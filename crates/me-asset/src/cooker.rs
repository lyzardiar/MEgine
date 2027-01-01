//! Content-addressed asset cooking and verified desktop/Web payload decoding.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
pub use me_base::{CookedMesh, CookedTexture, CookedTextureFormat, CookedVertex, MipSlice};

pub mod audio;
mod cache;
pub(crate) mod envelope;
mod mesh;
mod mesh_compress;
mod sprite;
mod texture;
#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod web_tests;

pub use cache::CookCache;
pub(crate) use cache::{read_mcook_parts, write_mcook};
#[cfg(feature = "gltf-import")]
pub use mesh::{cook_glb_mesh, cook_glb_mesh_with_albedo, cook_glb_static_model, cook_gltf_mesh, cook_gltf_mesh_bytes_at, cook_gltf_mesh_path_with_compression, cook_gltf_mesh_uncached, cook_gltf_mesh_with_compression};
pub use mesh::{decode_cooked_mesh_bytes, encode_cooked_mesh_bytes, encode_cooked_mesh_bytes_with_compression, load_cooked_mesh, mesh_cook_key};
#[cfg(feature = "gltf-import")]
pub(crate) use mesh::{compute_mesh_bounds, compute_smooth_normals, compute_uv_tangents_vertices, cook_gltf_geometry, is_fbx_path, is_obj_path};
#[cfg(feature = "ron-format")]
pub use sprite::import_sprite;
pub use sprite::{cook_sprite, cook_sprite_with_key, cook_sprite_with_key_at, decode_sprite_texture, decode_sprite_texture_at, import_sprite_readonly};
pub(crate) use sprite::write_atlas_page;
pub use texture::{cook_texture_rgba8, decode_cooked_texture_bytes, load_cooked_texture};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) use texture::is_cached_texture;
#[cfg(feature = "ktx2")]
pub use texture::{KTX2_IDENTIFIER, Ktx2Target, transcode_ktx2};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use texture::{cook_texture_bc5_normal, cook_texture_bc7};

const COOKER_VERSION: u32 = 2;

/// Dependency-aware content hash key for `.mengine/cache/`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CookKey(pub [u8; 32]);

impl CookKey {
    pub fn compute(primary_bytes: &[u8], dep_hashes: &[[u8; 32]], settings_tag: &[u8]) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&COOKER_VERSION.to_le_bytes());
        hasher.update(settings_tag);
        hasher.update(primary_bytes);
        let mut sorted_deps = dep_hashes.to_vec();
        sorted_deps.sort();
        for dep in &sorted_deps {
            hasher.update(dep);
        }
        Self(*hasher.finalize().as_bytes())
    }

    pub fn hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for b in self.0 {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedTextureHeader {
    width: u32,
    height: u32,
    format: CookedTextureFormat,
    mips: Vec<MipSlice>,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedMeshHeader {
    vertex_count: u32,
    index_count: u32,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    sphere_center: [f32; 3],
    sphere_radius: f32,
}
