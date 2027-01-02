//! MEngine v2 Layer-2 GPU Kernel (physically zero ECS dependency).
//!
//! Owns the single process-wide `Arc<GpuDevice>`, executable DAG `RenderGraph` with
//! dead-pass culling and transient RenderTarget memory aliasing, Mega-Buffer / StagingRing /
//! Bindless resource managers, 48B Bindless `QuadBatchRenderer`, analytical `SdfUiRenderer`,
//! and `etagere` incremental `GlyphAtlas`.

pub mod device;
mod capture;
mod draw_truncate;
pub mod glyph_atlas;
pub mod graph;
mod lightmap_2d;
pub mod lru;
mod ordered_quad;
pub mod particle_compute;
pub mod particle_compute_3d;
mod projected_quad;
mod timestamp;
pub mod quad_batch;
pub mod resources;
pub mod sampler_cache;
pub mod sdf_ui;
mod surface;
pub mod ui_text;
pub mod viewport_blit;

pub use device::{GpuCapabilities, GpuDevice, GpuDeviceConfig, submit_render_commands};
#[cfg(not(target_arch = "wasm32"))]
pub use capture::NativeWindowCapture;
pub use draw_truncate::{DrawTruncateCursor, OrderedDrawInfo, OrderedDrawObserver, OrderedDrawSource, OrderedParticleDrawInfo, OrderedParticleQuad2D, OrderedQuadKind, OrderedQuadSource};
pub use glyph_atlas::{GlyphAtlas, GlyphRegion};
pub use lightmap_2d::{LIGHTMAP_2D_FORMAT, LIGHTMAP_2D_PASS, LightMap2D, LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice, LightMap2DEvent, LightMap2DEventKind, LightMap2DFrame, LightMap2DFrameExt, LightMap2DFreeform, LightMap2DFreeformVertex, LightMap2DObserver, LightMap2DPassInfo, LightMap2DPoint, LightMap2DRenderer, LightMap2DShadow, LightMap2DSlice, LightMap2DSliceExt, LightMap2DSoftVertex};
pub use graph::{
    CompiledGraph, CompiledGraphCache, GraphCompileScratch, GraphCullReason, GraphDependencyEdge,
    GraphEdgeKind, GraphError, GraphInspection, GraphNodeId, GraphNodeRecord, GraphNodeStatus,
    GraphResourceDescRecord, GraphResourceId, GraphResourceKind, GraphResourceRecord, PassAccess,
    RenderGraph, RenderNode, RenderPassContext, ResourceDesc, SlotOccupantSpan,
    TransientSlotRecord, TransientTexturePool, UnusedResourceReason,
};
pub use lru::LruCache;
pub use particle_compute::OrderedParticleIndirect;
pub use ordered_quad::{needs_srgb_encoding, OrderedPassTrace, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass, QuadBlend, QuadFilter, QuadNormal, SdfGlyphParams};
pub use ordered_quad::{CanvasEffect, CanvasEffectSource, CanvasEffectStats, MAX_CANVAS_EFFECT_BYTES, MAX_CANVAS_EFFECT_SAMPLES};
pub use ordered_quad::{CanvasMask, CanvasMaskStencil, CanvasStencilState};
pub use projected_quad::{CanvasSoftClip, OrientedClip, ProjectedQuad, ProjectedTriangle, WorldProjectedTriangle};
pub use quad_batch::{QuadBatchRenderer, QuadInstance};
pub use resources::{
    BindlessTextureTable, MegaBuffer, MeshAllocation, OffscreenCaptureTarget, StagingRing,
};
pub use sampler_cache::{SamplerAddressMode, SamplerCache, SamplerFilterMode, SamplerKey};
pub use sdf_ui::{SdfRectInstance, SdfUiRenderer};
pub use surface::SrgbSurfaceConfig;
pub use timestamp::{GpuTimestampRing, GpuTimestampRingCounters, RawGpuTimestamps, LIVE_RING_SLOTS};
pub use timestamp::{GpuTimestampCollector, GpuTimestampFrame, GpuTimestampReadback, MAX_TIMESTAMP_PASSES};
pub use ui_text::{TextQuadInstance, UiTextRenderer};
pub use viewport_blit::{BlitParams, ViewportBlitRenderer};
pub use wgpu;

#[cfg(not(target_arch = "wasm32"))]
pub use std::time;
#[cfg(target_arch = "wasm32")]
pub use web_time as time;

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no suitable GPU adapter found")]
    NoAdapter,
    #[error("failed to request GPU device: {0}")]
    RequestDevice(String),
    #[error("surface creation failed: {0}")]
    Surface(String),
    #[error("render graph error: {0}")]
    Graph(#[from] GraphError),
    #[error("buffer readback failed: {0}")]
    Readback(String),
}
