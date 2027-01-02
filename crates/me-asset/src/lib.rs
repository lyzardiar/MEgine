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

mod animation_index;
mod audio_index;
mod bt_index;
mod timeline_index;
pub use animation_index::AnimationAssetIndex;
pub use audio_index::{AudioAssetIndex, AudioAssetSource, audio_stream_path, invalidate_audio_backing, resolve_audio_backing};
pub use bt_index::{BehaviorTreeAssetIndex, is_behavior_tree_path};
pub use timeline_index::TimelineAssetIndex;

pub mod cooker;
mod file;
pub mod font;
pub mod font_index;
#[cfg(all(test, feature = "ron-format"))]
mod font_fixture_builder;
#[cfg(feature = "gltf-import")]
pub mod fbx_import;
pub mod gltf_skin;
pub use gltf_skin::{CookedMorphTarget, CookedMorphTrack};
#[cfg(feature = "gltf-import")]
pub mod obj_import;
pub mod thumbnail;
pub mod material;
pub mod surface_shader;
#[cfg(all(feature = "gltf-import", feature = "image-png"))]
pub mod terrain;
pub mod mesh_texture;
pub mod meta;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub mod texture_import;
mod model_index;
pub use model_index::{ModelAssetIndex, ModelSource};
#[cfg(all(feature = "ron-format", any(windows, unix), not(any(target_arch = "wasm32", target_os = "android"))))]
pub mod packages;
pub mod physics_material_2d;
mod prefab_index;
pub mod project_data;
pub mod project_scan;
#[cfg(feature = "ron-format")]
pub use prefab_index::create_prefab_asset;
pub use prefab_index::{PrefabAssetIndex, PrefabAssetLocation, PrefabAssetMatch, PrefabIndexError};
mod rule_tile;
mod rule_tile_variant;
mod script_index;
mod sidecar_index;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub mod server;
mod source_image;
pub use source_image::{decode_source_image, source_image_dimensions};
pub mod sprite_atlas;
mod sprite_index;
mod tree_walk;
#[cfg(not(target_arch = "wasm32"))]
pub use tree_walk::ProjectFileSnapshot;
#[cfg(feature = "ron-format")]
pub mod color_texture;
#[cfg(all(feature = "ron-format", feature = "image-png", any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub mod window_icon;
pub mod asset_table;
pub mod sprite_rig;
pub mod sprite_parts;
pub mod string_table;
pub use asset_table::{
    ASSET_TABLE_EXTENSION, ASSET_TABLE_SCHEMA_VERSION, AssetTableAsset, AssetTableEntry,
    AssetTableError, AssetTableIndex, AssetTableSource, is_asset_table_path,
};
pub use string_table::{PluralCategory, cldr_cardinal_category};
pub use sprite_parts::{SpritePart2D, SpritePartCategory2D, SpriteParts2DAsset, SpritePartsAssetIndex, SpriteSkeleton2DAsset};
mod tile;

#[cfg(feature = "gltf-import")]
pub use cooker::{cook_glb_mesh, cook_glb_mesh_with_albedo, cook_glb_static_model, cook_gltf_mesh, cook_gltf_mesh_bytes_at, cook_gltf_mesh_path_with_compression, cook_gltf_mesh_uncached, cook_gltf_mesh_with_compression};
#[cfg(feature = "ron-format")]
pub use cooker::import_sprite;
pub use cooker::{
    cook_sprite, cook_sprite_with_key, cook_sprite_with_key_at, decode_sprite_texture, decode_sprite_texture_at, cook_texture_rgba8, import_sprite_readonly,
    decode_cooked_mesh_bytes, decode_cooked_texture_bytes, encode_cooked_mesh_bytes, encode_cooked_mesh_bytes_with_compression,
    load_cooked_mesh, load_cooked_texture, mesh_cook_key, CookCache, CookKey,
};
pub use me_base::{CookedMesh, CookedTexture, CookedTextureFormat, CookedVertex, MipSlice};
#[cfg(feature = "ktx2")]
pub use cooker::{KTX2_IDENTIFIER, Ktx2Target, transcode_ktx2};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use cooker::{cook_texture_bc5_normal, cook_texture_bc7};
pub use material::{
    AlphaMode, MaterialAsset, MaterialBlendMode, MaterialCullMode, MaterialDepthCompare,
    MaterialPreset, MaterialPropertyValue, PropertyId, ShadingModel,
};
#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
pub use cooker::audio::{cook_audio, cook_audio_portable, import_audio};
#[cfg(feature = "audio-decode")]
pub use cooker::audio::probe_audio_file;
pub use cooker::audio::{AUDIO_SEEK_CHUNK_FRAMES, AudioClipHeader, AudioImportError, AudioPayloadCompression, AudioPayloadEncoding,
    AudioProbe, AudioSeekPoint, AudioSourceFormat, CookedAudioClip, load_cooked_audio_header};
pub use meta::{AudioImportSettings, AudioLoadType};
#[cfg(feature = "ron-format")]
pub use font::import_font;
pub use font::{FontImportError, FontImportSettings, FontOutlineKind, FontStyle, FontSummary, MAX_FONT_ASSET_BYTES, MAX_FONT_COLLECTION_FACES, is_font_asset};
pub use font_index::{FontAssetIndex, FontAssetIssue, FontAssetSource, load_project_font_settings_from_vfs};
pub use meta::{AssetDatabase, AssetMeta, DesktopTextureFormat, ImporterKind, MeshCompression, MeshImportSettings, MeshPlatformCompression, MeshPlatformTarget, SpriteFilterMode, SpriteImportSettings, SpriteMode, SpriteRegion, SpriteSlice, TextureImportSettings};
pub use rule_tile::{NeighborCondition, QuadTransform2D, RULE_NEIGHBOR_OFFSETS, RuleSymmetry, RuleTileAsset, RuleTileAssetSource, RuleTileMatch, RuleTileNeighbor, RuleTileShadow, RuleTileSpriteDependency, RuleTileSpriteRef, TilingRule};
pub use rule_tile_variant::{RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset, RuleTileVariantAssetSource};
pub use script_index::{ScriptAssetIndex, ScriptExecutionOrder, is_script_asset};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use server::{AssetEvent, AssetLease, AssetServer, AssetServerStats, AssetState, LoadedAsset, ReadyAssetServer, SharedAudioClip};
pub use sprite_atlas::{SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, SpriteAtlasNormalSummary, SpriteAtlasPage, SpriteAtlasRegion, bake_sprite_atlases, bake_sprite_atlases_for_cook};
pub use sprite_index::{ResolvedSpriteNormal, SpriteAssetIndex, SpriteAssetSource, SpriteKey, SpriteNormalIssue, SpriteNormalMissingReason, SpriteNormalScaleIssue, effective_sprite_normal_scale};
pub use sprite_rig::{BoneWeight2D, Joint2DDef, JointPose2D, Skeleton2DAsset, SkinVertex2D, SpriteRig2DAsset, SpriteRigAssetIndex, SpriteRigAssetSource, SpriteRigError, SpriteRigFaultCode, SpriteSkinMesh2D};
pub use tile::{ResolvedRuleTile, ResolvedRuleTileVariant, ResolvedTile, ResolvedTileAsset, ResolvedTileSprite, TileAsset, TileAssetIndex, TileAssetSource, TileCollision, TileSpriteDependency, TileSpriteRule};
pub use tile::{TileAnimation, TileAnimationClock, TileAnimationFrame, TileAnimationFrameWarning, TileAnimationLoopMode, TileAnimationSample, TileAnimationSampler, TilePhaseMode, TileSpriteDependencies, TileSpriteRef, cell_hash_phase};

pub mod render_texture;
pub use render_texture::{RenderTextureAsset, RenderTextureAssetIndex, RenderTextureAssetSource, RenderTextureError, RenderTextureRef};

#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error(transparent)]
    AssetTable(#[from] asset_table::AssetTableError),
    #[error(transparent)]
    Localization(#[from] string_table::LocalizationImportError),
    #[error(transparent)]
    AudioImport(#[from] AudioImportError),
    #[error(transparent)]
    Font(#[from] FontImportError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("vfs error: {0}")]
    Vfs(#[from] me_platform::VfsError),
    #[cfg(feature = "ron-format")]
    #[error("ron parse error: {0}")]
    Ron(#[from] ron::error::SpannedError),
    #[cfg(feature = "ron-format")]
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("invalid metadata: {0}")]
    InvalidMeta(String),
    #[error("invalid project data asset: {0}")]
    InvalidProjectData(String),
    #[error("image decode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("invalid Sprite: {0}")]
    InvalidSprite(String),
    #[error("invalid Sprite Atlas: {0}")]
    InvalidSpriteAtlas(String),
    #[error("invalid Tile: {0}")]
    InvalidTile(String),
    #[error("invalid RuleTile: {0}")]
    InvalidRuleTile(String),
    #[error("unsupported RuleTile version {0} (expected 1)")]
    UnsupportedRuleTileVersion(u32),
    #[error("invalid RuleTileVariant: {0}")]
    InvalidRuleTileVariant(String),
    #[error("unsupported RuleTileVariant version {0} (expected 1)")]
    UnsupportedRuleTileVariantVersion(u32),
    #[error("gltf error: {0}")]
    Gltf(String),
    #[error("corrupt cooked artifact: {0}")]
    CorruptCooked(String),
    #[error("asset not found: {0}")]
    NotFound(String),
}

#[cfg(feature = "navigation")]
pub mod navmesh;
