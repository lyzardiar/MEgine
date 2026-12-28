//! Content-addressed asset cooking and verified desktop/Web payload decoding.

use bytemuck::{Pod, Zeroable};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

pub mod audio;
mod cache;
pub(crate) mod envelope;
mod mesh;
mod sprite;
mod texture;
#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod web_tests;

pub use cache::CookCache;
pub(crate) use cache::{read_mcook_parts, write_mcook};
#[cfg(feature = "gltf-import")]
pub use mesh::{cook_glb_mesh, cook_glb_mesh_with_albedo, cook_gltf_mesh, cook_gltf_mesh_uncached};
pub use mesh::{decode_cooked_mesh_bytes, encode_cooked_mesh_bytes, load_cooked_mesh};
#[cfg(feature = "gltf-import")]
pub(crate) use mesh::cook_gltf_geometry;
#[cfg(feature = "ron-format")]
pub use sprite::import_sprite;
pub use sprite::{cook_sprite, cook_sprite_with_key, cook_sprite_with_key_at, decode_sprite_texture, decode_sprite_texture_at, import_sprite_readonly};
pub(crate) use sprite::write_atlas_page;
pub use texture::{cook_texture_rgba8, decode_cooked_texture_bytes, load_cooked_texture};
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

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum CookedTextureFormat {
    Bc7RgbaSrgb,
    Bc7RgbaUnorm,
    Bc5RgUnorm,
    Rgba8Srgb,
    Rgba8Unorm,
}

#[derive(Clone, Copy, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
pub struct MipSlice {
    pub width: u32,
    pub height: u32,
    pub offset: u32,
    pub byte_len: u32,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedTextureHeader {
    width: u32,
    height: u32,
    format: CookedTextureFormat,
    mips: Vec<MipSlice>,
}

#[derive(Clone, Debug)]
pub struct CookedTexture {
    pub width: u32,
    pub height: u32,
    pub format: CookedTextureFormat,
    pub mips: Vec<MipSlice>,
    pub data: Vec<u8>,
}

/// Packed 48-byte GPU vertex (`pos`, `normal`, `uv`, `tangent`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct CookedVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tangent: [f32; 4],
}

const _: () = assert!(size_of::<CookedVertex>() == 48);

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

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct CookedMesh {
    pub vertices: Vec<CookedVertex>,
    pub indices: Vec<u32>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
}
