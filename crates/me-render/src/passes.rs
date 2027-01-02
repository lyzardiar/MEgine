//! `RenderGraph` pass nodes for Shadow (alpha-cutout), Forward+ PBR (opaque + transparent glass
//! + wireframe), Half-Res Depth SSAO + Bilateral Blur, 5-Mip Dual-Kawase Bloom, and AgX ToneMap.

use crate::pbr_resources::SharedPipelines;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugMeshDraw, DebugPass, DebugPipeline, FrameDebug3d, begin_pass, close_pass, elapsed_us, encode_draw, record_clear};
use me_base::CookedVertex;
use me_gpu::resources::{SkinMeshAllocation, Uv2MeshAllocation};
use me_gpu::{wgpu, GraphResourceId, MegaBuffer, MeshAllocation, RenderNode, RenderPassContext};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) struct DrawPacket {
    pub obj_idx: u32,
    pub entity: me_ecs::Entity,
    pub mesh_id: u32,
    pub surface_pipeline: Option<usize>,
    pub texture_layers: [u32; 4],
    pub mesh: MeshAllocation,
    pub wire: MeshAllocation,
    pub skin_mesh: Option<SkinMeshAllocation>,
    pub uv2_mesh: Option<Uv2MeshAllocation>,
    pub skin_info: [u32; 4],
    pub morphed: bool,
    pub cast_shadows: u8, // 0=Off, 1=On, 2=TwoSided, 3=ShadowsOnly
    pub shadow_mask: u64, // Directional cascades, then the faces of each local shadow slot.
    pub double_sided: bool,
    pub alpha_cutout: bool,
    pub dither_fade: bool,
    pub transparent: bool,
    pub instanceable: bool,
    pub color_visible: bool,
    pub lod_source: Option<crate::LodDrawSource>,
    pub hiz_arg_index: Option<u32>,
    pub sort_depth: f32,
    #[cfg(feature = "editor-gizmos")]
    pub geometry_source: Option<crate::lod_draw_evidence::GeometrySourceEvidence>,
}

type PassContext<'a, 'debug> = RenderPassContext<'a, Option<&'debug mut dyn FrameDebug3d>>;

#[derive(Default)]
pub(crate) struct GeometryCounters {
    pub forward: std::sync::OnceLock<MeshTotals>,
    transparent_draws: std::sync::atomic::AtomicUsize,
    transparent_instances: std::sync::atomic::AtomicUsize,
    transparent_triangles: std::sync::atomic::AtomicU64,
    pub shadow: std::sync::OnceLock<(MeshTotals, usize)>,
}

impl GeometryCounters {
    pub(crate) fn add_transparent(&self, totals: &MeshTotals) {
        use std::sync::atomic::Ordering::Relaxed;
        self.transparent_draws.fetch_add(totals.draws, Relaxed);
        self.transparent_instances.fetch_add(totals.instances, Relaxed);
        self.transparent_triangles.fetch_add(totals.triangles, Relaxed);
    }

    pub(crate) fn transparent_totals(&self) -> (usize, usize, u64) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.transparent_draws.load(Relaxed),
            self.transparent_instances.load(Relaxed),
            self.transparent_triangles.load(Relaxed),
        )
    }
}

#[derive(Default)]
pub(crate) struct MeshTotals {
    pub draws: usize,
    pub instances: usize,
    pub triangles: u64,
    pub mdi_calls: usize,
    pub mdi_draws: usize,
}

impl MeshTotals {
    fn record(&mut self, instances: u32, indices: u32) {
        self.draws += 1;
        self.instances += instances as usize;
        self.triangles += u64::from(indices / 3) * u64::from(instances);
    }
}

fn finish_pass(ctx: &mut PassContext<'_, '_>, info: Option<DebugPass<'_>>) {
    if let (Some(debug), Some(info)) = (ctx.data.as_deref_mut(), info) {
        debug.end_pass(ctx.gpu, ctx.encoder, &info);
        if debug.stopped() {
            ctx.stop();
        }
    }
}

#[derive(Clone)]
pub(crate) struct SceneTextureViews {
    pub albedo: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub orm: wgpu::TextureView,
    pub emissive: wgpu::TextureView,
    pub env_hdr: wgpu::TextureView,
    pub reflection_probe: wgpu::TextureView,
    pub lightmap_array: wgpu::TextureView,
    pub material_sampler: wgpu::Sampler,
}

mod decal;
pub(crate) use decal::DECAL_RECEIVER_FORMAT;
mod dof;
mod fullscreen;
mod geometry;
mod layouts;
mod motion_blur;
mod post;
mod ssr;
mod taa;
mod terrain;
mod volumetric_fog;
mod water;
mod wboit;

pub(crate) use decal::{DecalPassNode, DecalPipelines};
#[cfg(test)]
pub(crate) use decal::DECAL_BOX_WGSL;
pub(crate) use dof::{DofPassNode, DofPipelines};
#[cfg(test)]
pub(crate) use dof::POST_DOF_WGSL;
pub(crate) use geometry::{ForwardPbrPassNode, ForwardTransparentPassNode, IndexedMeshIndirect, ShadowPassNode, prefix_indirect_args};
#[cfg(test)]
pub(crate) use geometry::{mesh_runs, opaque_forward_key};
pub(crate) use motion_blur::{MotionBlurPassNode, MotionBlurPipelines};
#[cfg(test)]
pub(crate) use motion_blur::POST_MOTION_BLUR_WGSL;
pub(crate) use ssr::{SsrPassNode, SsrPipelines};
pub(crate) use taa::{TaaPassNode, TaaPipelines};
pub(crate) use terrain::TerrainPipelines;
#[cfg(test)]
pub(crate) use terrain::terrain_forward_wgsl;
pub(crate) use volumetric_fog::{VolumetricFogPassNode, VolumetricFogPipelines};
pub(crate) use water::{WaterPassNode, WaterPipelines};
#[cfg(test)]
pub(crate) use water::WATER_SURFACE_WGSL;
pub(crate) use wboit::{WboitPassNode, WboitPipelines};
#[cfg(test)]
pub(crate) use wboit::WBOIT_COMPOSITE_WGSL;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use geometry::ForwardPrewarm;
pub(crate) use fullscreen::make_fullscreen_pipe;
pub(crate) use layouts::{create_aux_bind_group_layouts, create_bloom_prefilter_bind_group_layout, create_pbr_bind_group_layout};
pub(crate) use post::{BloomPyramidPassNode, PostResolvePassNode, SsaoBlurPassNode, SsaoPassNode, ToneMapPassNode};

#[cfg(test)]
mod tests {
    use crate::extract::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer};
    use crate::pbr_pipeline::SceneRenderer;
    use crate::RenderPlugin;
    use me_app::{App, CorePlugin};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};

    #[test]
    fn real_gpu_pbr_shadow_and_agx_tonemap_renders_lit_frame() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(renderer.all_meshes().len(), 6);

        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn((
            Camera3D::default(),
            LocalTransform::from_translation(Vec3::new(0.0, 2.5, 5.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            DirectionalLight::default(),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer {
                mesh_id: 1,
                base_color: [0.9, 0.35, 0.2, 1.0],
                metallic: 0.2,
                roughness: 0.3,
                ..Default::default()
            },
            LocalTransform::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer {
                mesh_id: 2,
                base_color: [0.5, 0.52, 0.55, 1.0],
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));

        app.tick(1.0 / 60.0);
        let extracted = app.world.resource::<ExtractedScene>();
        let (rgba, stats) = renderer.render_headless_capture(extracted, 320, 180).expect("capture");
        assert_eq!(rgba.len(), 320 * 180 * 4);
        assert_eq!(stats.draw_count, 2);
        assert!(stats.mean_luma > 0.05, "expected non-black lit PBR frame, got luma={}", stats.mean_luma);

        let mut bright_scene = extracted.clone();
        bright_scene.env.exposure_ev = 2.0;
        bright_scene.env.ambient_intensity = 2.2;
        let (_, bright_stats) = renderer.render_headless_capture(&bright_scene, 320, 180).expect("bright capture");
        assert!(bright_stats.mean_luma > stats.mean_luma + 0.06, "exposure +2 EV must raise GPU luma");

        let mut foggy_scene = extracted.clone();
        foggy_scene.env.fog_enabled = true;
        foggy_scene.env.fog_color = [0.90, 0.94, 1.0];
        foggy_scene.env.fog_density = 0.18;
        let (_, fog_stats) = renderer.render_headless_capture(&foggy_scene, 320, 180).expect("fog capture");
        assert!(fog_stats.mean_luma > stats.mean_luma + 0.05, "dense bright fog must lift distant & sky pixels (base={}, fog={})", stats.mean_luma, fog_stats.mean_luma);
    }
}
