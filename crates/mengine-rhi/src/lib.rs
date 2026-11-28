//! wgpu-based RHI with a minimal linear render-graph.

mod ibl;
mod gpu_profiler;
mod mesh;
mod picking;
pub use picking::{MeshPickFrame, MeshPickGeometry, MeshPickHit, MeshPickObject};
mod post_process;
mod particle_render;
pub use particle_render::{ParticleGeometry, ParticleVertex, ParticleRenderData, PARTICLE_PARAMETER_COUNT};
mod readback;
mod render_graph;
mod renderer;
mod shadows;
mod shader_targets;
mod sky;
mod spatial;
mod ui;

pub use mesh::{MeshGpu, MeshUploadProfile, Vertex};
// Author: MiYu. Safe owned window targets for native editor panels and host windows.
pub use wgpu::SurfaceTarget;
pub use renderer::GpuAllocatorReport;
pub use gpu_profiler::{GpuFrameProfile, GpuProfileStage};
pub use readback::{recycle_readback_rgba, OffscreenReadbackTicket};
pub use render_graph::{
    CompiledGraph, PassDesc, RenderGraph, RenderGraphError, ResourceDecl, ResourceId,
    ResourceLifetime, TransientTextureDesc,
};
pub use renderer::{
    look_at, orthographic, perspective, project_world_to_viewport, validate_surface_shader_hook,
    ClearColor, DirectionalLightData, EnvironmentLightData, FrameCamera, FrameLighting, FrameSubmissionProfile,
    MaterialBlendFactor, MaterialBlendMode, MaterialFilter, MaterialPipelinePrewarmReport, MaterialPipelineStats,
    MaterialTextureStats, MaterialWrap, OffscreenReadbackProfile, OffscreenRenderTarget, PointLightData,
    PreparedMaterialTexture, RenderFrame, prepare_material_texture_rgba8,
    RenderMaterial, RenderObject, ShadingModel, SharedRenderMaterial, RenderTarget, Renderer, SceneTextureFrame,
    SpotLightData, SurfaceShaderParameterBinding, SurfaceShaderPipelineDiagnostic, SpatialCullingStats, ToneMapper,
};
pub use shader_targets::{compile_shader_backends, ShaderBackendArtifact, ShaderCompilationReport};
pub use ui::{
    validate_ui_shader_hook, UiBatch, UiBatchKey, UiBatchPlan, UiBatchOrderCache, UiBlendMode, UiClipRect,
    UiFrameStats, UiPrepareProfile, UiPrimitive, UiRenderMaterial, UiShaderChannelData, UiShaderChannels, UiSoftClip,
    UiStencilMode, UiTextureError,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum RhiError {
    #[error("surface error: {0}")]
    Surface(#[from] wgpu::SurfaceError),
    #[error("request device failed: {0}")]
    RequestDevice(String),
    #[error("no adapter")]
    NoAdapter,
    #[error("offscreen readback busy: all three slots have outstanding tickets")]
    ReadbackBusy,
    #[error("invalid render target: {0}")]
    InvalidTarget(String),
}

impl RhiError {
    pub fn is_surface_lost_or_outdated(&self) -> bool {
        matches!(
            self,
            Self::Surface(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated)
        )
    }

    pub fn is_surface_timeout(&self) -> bool {
        matches!(self, Self::Surface(wgpu::SurfaceError::Timeout))
    }

    pub fn is_surface_out_of_memory(&self) -> bool {
        matches!(self, Self::Surface(wgpu::SurfaceError::OutOfMemory))
    }
}
