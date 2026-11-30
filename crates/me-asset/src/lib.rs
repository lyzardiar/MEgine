//! MEngine v2 Layer-2 Asset Pipeline & Streaming AssetServer (physically zero ECS dependency).
//!
//! Architecture:
//! - Persistent asset identity uses `.meta` sidecar 128-bit `AssetGuid`.
//! - Disk cache key uses dependency-aware `BLAKE3` (`CookKey`) stored under `.mengine/cache/`
//!   with LRU garbage collection.
//! - `.mcook` files pair a zero-copy `mmap` + `rkyv` archived header (validated via `bytecheck`
//!   in dev and BLAKE3 checksum in release) with Zstd-compressed mesh/BC7 mip payloads.
//! - `AssetServer` decodes/cooks asynchronously on `me_jobs::io_pool()` and swaps handles
//!   atomically without stalling the main frame loop.

pub mod cooker;
mod file;
pub mod gltf_skin;
pub mod material;
pub mod meta;
pub mod server;
pub mod sprite_atlas;
mod sprite_index;

pub use cooker::{
    cook_gltf_mesh_with_skin, cook_gltf_mesh_with_skin_uncached, gltf_mesh_cook_key, invalidate_gltf_mesh, reimport_gltf_mesh_with_skin,
    cook_gltf_mesh, cook_gltf_mesh_uncached, cook_sprite, cook_texture_bc7, cook_texture_bc5_normal, import_sprite,
    load_cooked_mesh, load_cooked_texture, CookCache, CookKey, CookedMesh, CookedTexture,
    CookedTextureFormat, CookedVertex, MipSlice,
};
pub use gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedGltfMesh, CookedJoint, CookedJointPose, CookedJointTrack, CookedSkeleton, CookedSkin, CurveInterpMode, GltfSkinDiagnostic, GltfSkinDiagnosticCode, MAX_SKIN_JOINTS, SkinVertexData};
pub use material::{AlphaMode, MaterialAsset, ShadingModel};
pub use meta::{AssetDatabase, AssetMeta, ImporterKind, SpriteFilterMode, SpriteImportSettings, SpriteMode, SpriteRegion, SpriteSlice, TextureImportSettings};
pub use server::{AssetEvent, AssetServer, AssetState, LoadedAsset};
pub use sprite_atlas::{SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, SpriteAtlasPage, SpriteAtlasRegion, bake_sprite_atlases};
pub use sprite_index::{SpriteAssetIndex, SpriteAssetSource, SpriteKey};

#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("vfs error: {0}")]
    Vfs(#[from] me_platform::VfsError),
    #[error("ron parse error: {0}")]
    Ron(#[from] ron::error::SpannedError),
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("image decode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("invalid Sprite: {0}")]
    InvalidSprite(String),
    #[error("invalid Sprite Atlas: {0}")]
    InvalidSpriteAtlas(String),
    #[error("gltf error: {0}")]
    Gltf(String),
    #[error("corrupt cooked artifact: {0}")]
    CorruptCooked(String),
    #[error("asset not found: {0}")]
    NotFound(String),
}
