use super::ordered_mask::StencilTrace;
use super::{CanvasEffect, CanvasMask, CanvasStencilState, OrderedQuad, OrderedQuadRenderer, OrderedQuadStats, ProjectedQuad,
    ProjectedTriangle, QuadMaterial, SharedBindings, WorldProjectedTriangle, draw_instances};
use crate::{BindlessTextureTable, GpuDevice, OrderedDrawObserver, wgpu};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum OrderedPrimitive {
    Quad(OrderedQuad),
    Projected(ProjectedQuad),
    Triangle(ProjectedTriangle),
    WorldProjected(WorldProjectedTriangle),
    CanvasEffect(Arc<CanvasEffect>),
    MaskedEffect { effect: Arc<CanvasEffect>, stencil_ref: u8 },
    MaskPush { mask: CanvasMask, parent_depth: u8, show_graphic: bool },
    MaskPop { mask: CanvasMask, depth: u8 },
}

impl OrderedPrimitive {
    /// A color draw that needs neither a Canvas effect pass nor a stencil attachment.
    pub fn is_unmasked_color(&self) -> bool {
        self.effect().is_none() && self.stencil_state() == CanvasStencilState::Read(0)
    }

    /// Set the read-only depth of a color primitive or effect. Zero always passes.
    pub fn with_stencil_depth(self, depth: u8) -> Self {
        match self {
            Self::Quad(mut quad) => { quad.instance.material.set_stencil_ref(depth); Self::Quad(quad) }
            Self::Projected(mut quad) => { quad.material.set_stencil_ref(depth); Self::Projected(quad) }
            Self::Triangle(mut triangle) => { triangle.instance.material.set_stencil_ref(depth); Self::Triangle(triangle) }
            Self::WorldProjected(mut triangle) => { triangle.0.instance.material.set_stencil_ref(depth); Self::WorldProjected(triangle) }
            Self::CanvasEffect(effect) | Self::MaskedEffect { effect, .. } if depth != 0 => Self::MaskedEffect { effect, stencil_ref: depth },
            Self::CanvasEffect(effect) | Self::MaskedEffect { effect, .. } => Self::CanvasEffect(effect),
            boundary => boundary,
        }
    }

    pub fn uses_glyph_atlas(&self) -> bool {
        match self {
            Self::Quad(quad) => quad.instance.material.is_glyph(),
            Self::Projected(quad) => quad.uses_glyph_atlas(),
            Self::Triangle(triangle) | Self::WorldProjected(WorldProjectedTriangle(triangle)) => triangle.instance.material.is_glyph(),
            Self::CanvasEffect(effect) | Self::MaskedEffect { effect, .. } => effect.source.iter().any(|source| source.quad.instance.material.is_glyph()),
            Self::MaskPush { .. } | Self::MaskPop { .. } => false,
        }
    }

    pub(super) fn effect(&self) -> Option<(&CanvasEffect, u8)> {
        match self {
            Self::CanvasEffect(effect) => Some((effect, 0)),
            Self::MaskedEffect { effect, stencil_ref } => Some((effect, *stencil_ref)),
            _ => None,
        }
    }

    fn stencil_state(&self) -> CanvasStencilState {
        match self {
            Self::Quad(quad) => CanvasStencilState::Read(quad.instance.material.stencil_ref()),
            Self::Projected(quad) => CanvasStencilState::Read(quad.material.stencil_ref()),
            Self::Triangle(triangle) | Self::WorldProjected(WorldProjectedTriangle(triangle)) => CanvasStencilState::Read(triangle.instance.material.stencil_ref()),
            Self::CanvasEffect(_) | Self::MaskedEffect { .. } => CanvasStencilState::Read(0),
            Self::MaskPush { parent_depth, show_graphic, .. } => CanvasStencilState::Push { parent_depth: *parent_depth, show_graphic: *show_graphic },
            Self::MaskPop { depth, .. } => CanvasStencilState::Pop { depth: *depth },
        }
    }
}

impl QuadMaterial {
    // The shader reads filter/light slice from the lower 24 bits. Keep the CPU stencil reference in the spare byte.
    fn set_stencil_ref(&mut self, depth: u8) {
        let flags = &mut self.kind_texture_filter[2];
        *flags = (*flags & 0x00ff_ffff) | (u32::from(depth) << 24);
    }

    fn stencil_ref(&self) -> u8 { (self.kind_texture_filter[2] >> 24) as u8 }
}

impl OrderedQuadRenderer {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_primitives(&self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
        shared: &SharedBindings<'_>, primitives: &[OrderedPrimitive], light_slice: Option<u8>, stencil: bool, observer: &mut Option<&mut dyn OrderedDrawObserver>,
    ) -> bool {
        for run in primitives.chunk_by(|a, b| {
            std::mem::discriminant(a) == std::mem::discriminant(b)
                && matches!(a.stencil_state(), CanvasStencilState::Read(depth) if b.stencil_state() == CanvasStencilState::Read(depth))
        }) {
            let first = &run[0];
            if first.effect().is_some() { continue; }
            let state = first.stencil_state();
            let projected = !matches!(first, OrderedPrimitive::Quad(_));
            if !stencil && state != CanvasStencilState::Read(0) { continue; }
            let stencil_state = stencil.then_some(state);
            let pipeline = if stencil {
                self.stencil_pipeline(gpu, projected, state)
            } else if projected {
                &self.projected_pipeline
            } else {
                &self.pipeline
            };
            pass.set_pipeline(pipeline);
            if stencil { pass.set_stencil_reference(u32::from(state.reference())); }
            if let Some(observer) = observer.as_deref_mut().filter(|_| stencil) {
                let mut trace = StencilTrace::new(observer, state);
                if self.draw_primitive_run(gpu, textures, pass, stats, shared, run, light_slice, stencil_state, pipeline, &mut Some(&mut trace))
                    || trace.finish() { return true; }
            } else if self.draw_primitive_run(gpu, textures, pass, stats, shared, run, light_slice, stencil_state, pipeline, observer) {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_primitive_run(&self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
        shared: &SharedBindings<'_>, run: &[OrderedPrimitive], light_slice: Option<u8>, stencil: Option<CanvasStencilState>,
        pipeline: &wgpu::RenderPipeline, observer: &mut Option<&mut dyn OrderedDrawObserver>,
    ) -> bool {
        match &run[0] {
            OrderedPrimitive::Quad(_) => {
                let quads = run.iter().map(|item| {
                    let OrderedPrimitive::Quad(quad) = item else { unreachable!() };
                    let mut instance = quad.instance;
                    if let Some(slice) = light_slice { instance.material.set_light_slice(slice); }
                    (instance, true, quad.source)
                });
                draw_instances(gpu, textures, &self.upload_pool, pass, stats, shared.normals, 4, quads, |quad| &mut quad.material, observer)
            }
            OrderedPrimitive::Projected(_) => {
                let quads = run.iter().map(|item| {
                    let OrderedPrimitive::Projected(quad) = item else { unreachable!() };
                    quad
                });
                self.draw_projected(gpu, textures, pass, stats, shared, quads, light_slice, None, stencil, pipeline, observer)
            }
            OrderedPrimitive::Triangle(_) | OrderedPrimitive::WorldProjected(_) => {
                let triangles = run.iter().map(|item| {
                    let (OrderedPrimitive::Triangle(triangle) | OrderedPrimitive::WorldProjected(WorldProjectedTriangle(triangle))) = item else { unreachable!() };
                    let mut instance = triangle.instance;
                    if let Some(slice) = light_slice { instance.material.set_light_slice(slice); }
                    (instance, true, triangle.source)
                });
                draw_instances(gpu, textures, &self.upload_pool, pass, stats, shared.normals, 3, triangles, |tri| &mut tri.material, observer)
            }
            OrderedPrimitive::MaskPush { mask, .. } | OrderedPrimitive::MaskPop { mask, .. } => {
                self.draw_projected(gpu, textures, pass, stats, shared, mask.pieces().iter(), None, Some(mask), stencil, pipeline, observer)
            }
            OrderedPrimitive::CanvasEffect(_) | OrderedPrimitive::MaskedEffect { .. } => unreachable!(),
        }
    }
}
