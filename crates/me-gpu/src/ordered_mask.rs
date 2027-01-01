//! Shared mask geometry, Stencil8 attachment, and ordered stencil state.

use super::{OrderedPrimitive, OrderedQuadRenderer, ProjectedQuad, QuadBlend, QuadMaterial};
use super::stream::create_ordered_pipeline_with_stencil;
use crate::{GpuDevice, OrderedDrawInfo, OrderedDrawObserver, OrderedQuadKind, wgpu};
use std::sync::{Arc, OnceLock};

const MAX_DEPTH: u8 = 8;

impl super::OrderedQuad {
    /// Apply the mask sprite's source-alpha test to a color-only draw, independent of stencil state.
    pub fn with_canvas_mask_cutoff(mut self, cutoff: f32) -> Self {
        let material = &mut self.instance.material;
        if material.kind() == OrderedQuadKind::Sprite {
            const MASK_COLOR: u32 = 1 << 13; // ordered_quad.wgsl
            material.kind_texture_filter[2] |= MASK_COLOR;
            material.normal_params[3] = cutoff.to_bits();
        }
        self
    }
}

/// Projected Sprite pieces and a single source-alpha cutoff shared by Push and Pop.
#[derive(Clone, Debug)]
pub struct CanvasMask {
    pieces: Arc<[ProjectedQuad]>,
    alpha_cutoff: f32,
}

impl CanvasMask {
    pub fn new(pieces: Vec<ProjectedQuad>, alpha_cutoff: f32) -> Option<Self> {
        if pieces.is_empty() || pieces.iter().any(|piece| piece.material.kind() != OrderedQuadKind::Sprite) { return None; }
        let alpha_cutoff = if alpha_cutoff.is_finite() { alpha_cutoff.clamp(0.0, 1.0) + 0.0 } else { 0.05 };
        Some(Self { pieces: pieces.into(), alpha_cutoff })
    }

    /// Emit Push before descendants and Pop after descendants. Depth eight has no child mask.
    pub fn pair(self, parent_depth: u8, show_graphic: bool) -> Option<(OrderedPrimitive, OrderedPrimitive)> {
        (parent_depth < MAX_DEPTH).then(|| (
            OrderedPrimitive::MaskPush { mask: self.clone(), parent_depth, show_graphic },
            OrderedPrimitive::MaskPop { mask: self, depth: parent_depth + 1 },
        ))
    }

    pub(super) fn pieces(&self) -> &[ProjectedQuad] { &self.pieces }

    pub(super) fn set_cutoff(&self, material: &mut QuadMaterial) {
        // The mask fragment entry uses the normal scale slot for the cutoff.
        if material.kind_texture_filter[2] & QuadMaterial::CANVAS_GRADIENT == 0 { material.normal_params = [0; 4]; }
        material.normal_params[3] = self.alpha_cutoff.to_bits();
    }
}

/// The attachment is local to the Canvas pass, including when Canvas follows a 3D pass.
pub struct CanvasMaskStencil {
    view: wgpu::TextureView,
    ops: wgpu::Operations<u32>,
}

const MAX_STENCIL_POOL_ENTRIES: usize = 4;

struct StencilPoolEntry {
    key: (u32, u32, bool),
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    last_use: u64,
}

#[derive(Default)]
pub(super) struct StencilPool {
    entries: Vec<StencilPoolEntry>,
    clock: u64,
    reuses: u64,
}

impl StencilPool {
    fn acquire(&mut self, gpu: &GpuDevice, size: wgpu::Extent3d, inspect: bool) -> wgpu::TextureView {
        let key = (size.width, size.height, inspect);
        self.clock = self.clock.wrapping_add(1);
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.key == key) {
            entry.last_use = self.clock;
            self.reuses += 1;
            return entry.view.clone();
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | if inspect { wgpu::TextureUsages::TEXTURE_BINDING } else { wgpu::TextureUsages::empty() };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(CanvasMaskStencil::NAME),
            size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CanvasMaskStencil::FORMAT,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        if self.entries.len() >= MAX_STENCIL_POOL_ENTRIES
            && let Some((evict_idx, _)) = self.entries.iter().enumerate().min_by_key(|(_, entry)| entry.last_use)
        {
            self.entries.swap_remove(evict_idx);
        }
        self.entries.push(StencilPoolEntry { key, _texture: texture, view: view.clone(), last_use: self.clock });
        view
    }

    pub(super) fn reuses(&self) -> u64 { self.reuses }
}

impl CanvasMaskStencil {
    pub const NAME: &str = "canvas_mask_stencil";
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;

    pub fn for_primitives(gpu: &GpuDevice, target: &wgpu::TextureView, primitives: &[OrderedPrimitive], inspect: bool) -> Option<Self> {
        if !primitives.iter().any(|item| matches!(item, OrderedPrimitive::MaskPush { .. })) { return None; }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | if inspect { wgpu::TextureUsages::TEXTURE_BINDING } else { wgpu::TextureUsages::empty() };
        let view = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(Self::NAME), size: target.texture().size(), mip_level_count: 1,
            sample_count: 1, dimension: wgpu::TextureDimension::D2, format: Self::FORMAT, usage, view_formats: &[],
        }).create_view(&wgpu::TextureViewDescriptor::default());
        let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: if inspect { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard } };
        Some(Self { view, ops })
    }

    pub fn view(&self) -> &wgpu::TextureView { &self.view }
    pub fn ops(&self) -> wgpu::Operations<u32> { self.ops }

    pub(super) fn attachment(&self) -> wgpu::RenderPassDepthStencilAttachment<'_> {
        wgpu::RenderPassDepthStencilAttachment { view: self.view(), depth_ops: None, stencil_ops: Some(self.ops()) }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasStencilState {
    Read(u8),
    Push { parent_depth: u8, show_graphic: bool },
    Pop { depth: u8 },
}

impl CanvasStencilState {
    pub fn reference(self) -> u8 {
        match self { Self::Read(depth) | Self::Pop { depth } => depth, Self::Push { parent_depth, .. } => parent_depth }
    }

    pub fn writes(self) -> bool { !matches!(self, Self::Read(_)) }
    pub fn writes_color(self) -> bool { matches!(self, Self::Read(_) | Self::Push { show_graphic: true, .. }) }

    pub fn pipeline_label(self) -> &'static str {
        match self {
            Self::Read(0) => "me-gpu-canvas-stencil-always",
            Self::Read(_) => "me-gpu-canvas-stencil-read",
            Self::Push { show_graphic: true, .. } => "me-gpu-canvas-mask-push-visible",
            Self::Push { show_graphic: false, .. } => "me-gpu-canvas-mask-push-hidden",
            Self::Pop { .. } => "me-gpu-canvas-mask-pop",
        }
    }

    pub(super) fn depth_stencil(self) -> wgpu::DepthStencilState {
        let face = wgpu::StencilFaceState {
            compare: if self == Self::Read(0) { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::Equal },
            pass_op: match self {
                Self::Read(_) => wgpu::StencilOperation::Keep,
                Self::Push { .. } => wgpu::StencilOperation::IncrementClamp,
                Self::Pop { .. } => wgpu::StencilOperation::DecrementClamp,
            },
            ..Default::default()
        };
        wgpu::DepthStencilState { format: CanvasMaskStencil::FORMAT, depth_write_enabled: None, depth_compare: None,
            stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: if self.writes() { 0xff } else { 0 } },
            bias: Default::default() }
    }
}

#[derive(Default)]
pub(super) struct StencilPipelines {
    read: [[OnceLock<wgpu::RenderPipeline>; 2]; 2],
    push: [OnceLock<wgpu::RenderPipeline>; 2],
    pop: OnceLock<wgpu::RenderPipeline>,
    soft_read: [OnceLock<wgpu::RenderPipeline>; 2],
    soft_push_visible: OnceLock<wgpu::RenderPipeline>,
}

impl OrderedQuadRenderer {
    /// Acquire a pooled `Stencil8` attachment when any `MaskPush` exists in `primitives`.
    pub fn acquire_mask_stencil(&self, gpu: &GpuDevice, target: &wgpu::TextureView, primitives: &[OrderedPrimitive], inspect: bool) -> Option<CanvasMaskStencil> {
        if !primitives.iter().any(|item| matches!(item, OrderedPrimitive::MaskPush { .. })) { return None; }
        let size = target.texture().size();
        let view = self.stencil_pool.lock().unwrap_or_else(|e| e.into_inner()).acquire(gpu, size, inspect);
        let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: if inspect { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard } };
        Some(CanvasMaskStencil { view, ops })
    }

    /// Number of `CanvasMaskStencil` texture reuses served from this renderer's stencil pool.
    pub fn stencil_pool_reuses_count(&self) -> u64 {
        self.stencil_pool.lock().unwrap_or_else(|e| e.into_inner()).reuses()
    }

    pub(super) fn stencil_pipeline(&self, gpu: &GpuDevice, projected: bool, state: CanvasStencilState) -> &wgpu::RenderPipeline {
        let slot = match state {
            CanvasStencilState::Read(depth) => &self.stencil_pipelines.read[usize::from(projected)][usize::from(depth != 0)],
            CanvasStencilState::Push { show_graphic, .. } => &self.stencil_pipelines.push[usize::from(show_graphic)],
            CanvasStencilState::Pop { .. } => &self.stencil_pipelines.pop,
        };
        slot.get_or_init(|| create_ordered_pipeline_with_stencil(gpu, &self.shader, &self.layout, self.format, projected, QuadBlend::Alpha, Some(state), false))
    }

    pub(super) fn soft_pipeline(&self, gpu: &GpuDevice, stencil: Option<CanvasStencilState>) -> &wgpu::RenderPipeline {
        let slot = match stencil {
            None => &self.soft_projected_pipeline,
            Some(CanvasStencilState::Read(depth)) => &self.stencil_pipelines.soft_read[usize::from(depth != 0)],
            Some(CanvasStencilState::Push { show_graphic: true, .. }) => &self.stencil_pipelines.soft_push_visible,
            _ => unreachable!("soft coverage requires a color draw"),
        };
        slot.get_or_init(|| create_ordered_pipeline_with_stencil(gpu, &self.shader, &self.soft_layout, self.format, true, QuadBlend::Alpha, stencil, true))
    }
}

/// Collect all page/buffer runs for a boundary before allowing the replay cursor to stop.
pub(super) struct StencilTrace<'a> {
    observer: &'a mut dyn OrderedDrawObserver,
    state: CanvasStencilState,
    boundary: Option<OrderedDrawInfo>,
}

impl<'a> StencilTrace<'a> {
    pub(super) fn new(observer: &'a mut dyn OrderedDrawObserver, state: CanvasStencilState) -> Self {
        Self { observer, state, boundary: None }
    }

    pub(super) fn finish(self) -> bool {
        self.boundary.is_some_and(|draw| self.observer.draw(draw))
    }
}

impl OrderedDrawObserver for StencilTrace<'_> {
    fn draw(&mut self, mut draw: OrderedDrawInfo) -> bool {
        draw.stencil = Some(self.state);
        if !self.state.writes() { return self.observer.draw(draw); }
        let start = draw.instances.start;
        let count = draw.instances.end - start;
        let offset = self.boundary.as_ref().map_or(0, |boundary| boundary.instances.end);
        draw.instances = offset..offset + count;
        for source in &mut draw.sources {
            source.instances = source.instances.start - start + offset..source.instances.end - start + offset;
        }
        if let Some(boundary) = &mut self.boundary {
            boundary.instances.end += count;
            boundary.cpu_encode_us += draw.cpu_encode_us;
            for (total, count) in boundary.quads_by_kind.iter_mut().zip(draw.quads_by_kind) { *total += count; }
            boundary.sources.extend(draw.sources);
        } else {
            self.boundary = Some(draw);
        }
        false
    }
}
