//! Aligned GPU cooked POD types shared between `me-gpu` and `me-asset`.

use bytemuck::{Pod, Zeroable};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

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
    Etc2Rgba8Srgb,
    Etc2Rgba8Unorm,
    Astc4x4RgbaSrgb,
    Astc4x4RgbaUnorm,
}

#[derive(Clone, Copy, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
pub struct MipSlice {
    pub width: u32,
    pub height: u32,
    pub offset: u32,
    pub byte_len: u32,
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
pub struct CookedMesh {
    pub vertices: Vec<CookedVertex>,
    pub indices: Vec<u32>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
}
