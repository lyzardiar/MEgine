use super::{CameraStackColor2D, CameraStackDepth2D, CameraStackMode2D, CameraStackPlan2D, CameraStackTarget2D, ScreenCameraCandidate2D};
use crate::frame_2d::{CanvasPaint, camera_clear_color};
use crate::pbr_pipeline::frame_debug_3d::FrameDebug3d;
use crate::render_cpu_profile::{self, Phase};
use crate::{CameraStackDebugPhase2D, CameraStackDebugScope2D, CanvasDraw, ExtractedScene, Frame2dStats, FrameTarget, Lighting2DPreview, SceneRenderer};
use me_base::Mat4;
use me_ecs::Entity;
use me_gpu::{CanvasEffectStats, GlyphAtlas, OrderedPrimitive, OrderedQuadStats, needs_srgb_encoding, wgpu};
use std::{collections::HashMap, fmt};

#[derive(Clone, Copy, Default)]
pub struct CameraStackMemberCanvas2D<'a> {
    /// Caller-projected WorldSpace roots filtered by the corresponding member's scene-layer mask.
    pub world: &'a [OrderedPrimitive],
    pub camera: &'a [OrderedPrimitive],
}

#[derive(Clone, Copy, Default)]
pub struct CameraStackCanvas2D<'a> {
    /// In plan order. An empty slice means no per-camera Canvas.
    pub members: &'a [CameraStackMemberCanvas2D<'a>],
    pub overlay: &'a [OrderedPrimitive],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
}

#[derive(Clone, Copy)]
pub struct CameraStackDrawInput2D<'a> {
    pub scene: &'a ExtractedScene,
    pub plan: &'a CameraStackPlan2D,
    /// Layer by owner entity for visible geometry, lights and shadow casters. Omitted owners use scene layer zero.
    pub entity_layers: &'a HashMap<Entity, u8>,
    pub canvas: CameraStackCanvas2D<'a>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CameraStackCanvasStats2D { pub draws: OrderedQuadStats, pub effects: CanvasEffectStats }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CameraStackMemberStats2D {
    pub world: Frame2dStats,
    pub world_canvas: CameraStackCanvasStats2D,
    pub camera_canvas: CameraStackCanvasStats2D,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CameraStackFrameStats2D {
    pub members: Vec<CameraStackMemberStats2D>,
    pub overlay: CameraStackCanvasStats2D,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CameraStackRenderError2D { TargetChanged, CanvasCount { expected: usize, actual: usize } }

impl fmt::Display for CameraStackRenderError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetChanged => f.write_str("camera stack target size or depth attachment changed after planning"),
            Self::CanvasCount { expected, actual } => write!(f, "camera stack has {expected} members and {actual} Canvas packets"),
        }
    }
}

impl std::error::Error for CameraStackRenderError2D {}

impl CameraStackDrawInput2D<'_> {
    pub(crate) fn validate_canvas(self) -> Result<(), CameraStackRenderError2D> {
        let actual = self.canvas.members.len();
        let expected = self.plan.members().len();
        if self.plan.mode() == CameraStackMode2D::Suspended || actual == 0 || actual == expected { Ok(()) }
        else { Err(CameraStackRenderError2D::CanvasCount { expected, actual }) }
    }
}

impl SceneRenderer {
    pub fn plan_camera_stack_2d(&self, scene: &ExtractedScene, candidates: &[ScreenCameraCandidate2D<'_>], size: [u32; 2], has_depth: bool) -> CameraStackPlan2D {
        CameraStackPlan2D::build(scene, candidates, CameraStackTarget2D { size, has_depth, max_texture_side: self.gpu.device.limits().max_texture_dimension_2d })
    }

    /// Present an immutable main-screen plan after any auxiliary targets have been published.
    pub fn render_camera_stack_2d(&mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>) -> Result<CameraStackFrameStats2D, CameraStackRenderError2D> {
        self.render_camera_stack_2d_inner(input, target, None, None)
    }

    /// Single-camera Game presentation can use the plan prepared with that camera.
    pub fn render_camera_stack_2d_with_lod_plan(&mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>, lod: &crate::LodViewPlan) -> Result<CameraStackFrameStats2D, CameraStackRenderError2D> {
        self.render_camera_stack_2d_inner(input, target, None, Some(lod))
    }

    pub fn render_camera_stack_2d_profiled(&mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>, timing: &mut crate::gpu_profiler::LiveGpuTimingSink<'_>, lod: Option<&crate::LodViewPlan>) -> Result<CameraStackFrameStats2D, CameraStackRenderError2D> {
        self.render_camera_stack_2d_inner(input, target, Some(timing), lod)
    }

    pub(crate) fn render_camera_stack_2d_inner(&mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>, mut debug: Option<&mut dyn FrameDebug3d>, lod: Option<&crate::LodViewPlan>) -> Result<CameraStackFrameStats2D, CameraStackRenderError2D> {
        let _composition = Phase::Composition.enter();
        let CameraStackDrawInput2D { plan, scene, entity_layers, canvas } = input;
        if plan.target().size != target.size || plan.target().has_depth != target.depth.is_some() { return Err(CameraStackRenderError2D::TargetChanged); }
        input.validate_canvas()?;
        match plan.mode() {
            CameraStackMode2D::Suspended => return Ok(CameraStackFrameStats2D::default()),
            CameraStackMode2D::Single => {
                let member = &plan.members()[0];
                let override_scene;
                let scene = if scene.active_camera == member.entity() && scene.camera == member.camera { scene }
                    else { override_scene = ExtractedScene { camera: member.camera, active_camera: member.entity(), ..scene.clone() }; &override_scene };
                let member_canvas = canvas.members.first().copied().filter(|_| member.identity.is_some() && member.frame.is_some()).unwrap_or_default();
                let joined;
                let primitives = if member_canvas.world.is_empty() && member_canvas.camera.is_empty() { canvas.overlay }
                    else { joined = [member_canvas.world, member_canvas.camera, canvas.overlay].concat(); &joined };
                let canvas = CanvasPaint::Ordered(CanvasDraw { primitives, glyph_atlas: canvas.glyph_atlas });
                if member.identity.is_some() {
                    set_scope(&mut debug, CameraStackDebugScope2D::member(0, member).phase(CameraStackDebugPhase2D::Single), member.camera.proj);
                }
                let world = self.render_composed_frame_with_world(scene, target, canvas, &[], Lighting2DPreview::Enabled, None, debug, None, lod);
                return Ok(CameraStackFrameStats2D { members: vec![CameraStackMemberStats2D { world, ..Default::default() }], ..Default::default() });
            }
            CameraStackMode2D::Stacked => {}
        }

        #[cfg(feature = "assets")]
        self.frame_2d.tilemaps.sync_scene(&scene.tilemaps);
        // Keep both the world and Canvas in one linear-light accumulation path when the final view is UNORM.
        let srgb = needs_srgb_encoding(target.format).then(|| self.frame_2d.pixel_perfect.srgb_world_target(&self.gpu, target.size, target.format));
        // Mask resolves read the color left by earlier stack members. Swapchain images need not support COPY_SRC.
        #[cfg(feature = "assets")]
        let mask_color = (srgb.is_none() && !scene.sprite_mask_receivers.is_empty())
            .then(|| self.frame_2d.world_masks.world_target(&self.gpu, target.size, target.format));
        #[cfg(not(feature = "assets"))]
        let mask_color: Option<wgpu::TextureView> = None;
        let (color, format) = srgb.as_ref().map_or((mask_color.as_ref().unwrap_or(target.color), target.format), |(color, _)| (color, target.format.add_srgb_suffix()));
        let accumulation = FrameTarget { color, format, ..target };
        let mut stats = CameraStackFrameStats2D::default();
        for (index, member) in plan.members().iter().enumerate() {
            if stopped(&debug) { break; }
            let include = |entity| member.includes_layer(entity_layers.get(&entity).copied().unwrap_or_default());
            let mut filtered = ExtractedScene { camera: member.camera, active_camera: member.entity(),
                #[cfg(feature = "assets")]
                tilemaps: scene.tilemaps.clone(),
                sprites: scene.sprites.iter().filter(|sprite| include(sprite.entity)).cloned().collect(),
                #[cfg(feature = "assets")]
                sprite_masks: scene.sprite_masks.iter().filter(|mask| include(mask.entity)).cloned().collect(),
                sprite_mask_receivers: scene.sprite_mask_receivers.iter().filter(|(entity, _)| include(**entity)).map(|(&entity, &mode)| (entity, mode)).collect(),
                sorting_groups_2d: scene.sorting_groups_2d.clone(),
                #[cfg(feature = "assets")]
                sprite_shapes_2d: scene.sprite_shapes_2d.iter().filter(|shape| include(shape.entity())).cloned().collect(),
                trails_2d: scene.trails_2d.iter().filter(|trail| include(trail.entity())).cloned().collect(),
                lines_2d: scene.lines_2d.iter().filter(|line| include(line.entity())).cloned().collect(),
                lighting_2d: scene.lighting_2d.clone(), ..Default::default() };
            #[cfg(feature = "assets")]
            filtered.tilemaps.layers.retain(|layer| include(layer.entity));
            filtered.lighting_2d.lights.retain(|light| include(light.entity));
            filtered.lighting_2d.casters.retain(|caster| include(caster.entity));
            #[cfg(feature = "vfx")]
            let particles: Vec<_> = scene.particle_draws_2d.draws().filter(|draw| include(Entity::from_bits(draw.order.entity_bits()))).collect();
            #[cfg(not(feature = "vfx"))]
            let particles: Vec<crate::World2dDraw<'_>> = Vec::new();
            let color_load = match member.color {
                CameraStackColor2D::Clear(color) => wgpu::LoadOp::Clear(camera_clear_color(color, format)),
                CameraStackColor2D::Load => wgpu::LoadOp::Load,
                CameraStackColor2D::Legacy => unreachable!("stacked members have explicit color operations"),
            };
            debug_assert_eq!(matches!(member.depth, CameraStackDepth2D::Clear(_)), target.depth.is_some());
            let scope = CameraStackDebugScope2D::member(index, member);
            set_scope(&mut debug, scope, member.camera.proj);
            let world = self.render_composed_frame_with_world(&filtered, FrameTarget { ..accumulation }, CanvasPaint::Ordered(CanvasDraw::default()), &particles,
                Lighting2DPreview::Enabled, None, debug.as_mut().map(|trace| &mut **trace as &mut dyn FrameDebug3d), Some(color_load), None);
            let draws = canvas.members.get(index).copied().unwrap_or_default();
            let world_canvas = self.stack_canvas(&accumulation, CanvasDraw { primitives: draws.world, glyph_atlas: canvas.glyph_atlas }, scope.phase(CameraStackDebugPhase2D::WorldCanvas), &mut debug);
            let camera_canvas = self.stack_canvas(&accumulation, CanvasDraw { primitives: draws.camera, glyph_atlas: canvas.glyph_atlas }, scope.phase(CameraStackDebugPhase2D::CameraCanvas), &mut debug);
            stats.members.push(CameraStackMemberStats2D { world, world_canvas, camera_canvas });
        }
        stats.overlay = self.stack_canvas(&accumulation, CanvasDraw { primitives: canvas.overlay, glyph_atlas: canvas.glyph_atlas }, CameraStackDebugScope2D::global(CameraStackDebugPhase2D::GlobalCanvas), &mut debug);
        if (srgb.is_some() || mask_color.is_some()) && !stopped(&debug) {
            set_scope(&mut debug, CameraStackDebugScope2D::global(CameraStackDebugPhase2D::Resolve), Mat4::IDENTITY);
            let gpu = &self.gpu;
            let label = "me-render-camera-stack-resolve";
            let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
            if let Some(trace) = &mut debug { trace.begin_submit(label); }
            if let Some((_, encoded)) = srgb {
                self.frame_2d.pixel_perfect.resolve_srgb_world(gpu, &mut encoder, &encoded, target.color, target.format, wgpu::LoadOp::Load, &mut debug);
            } else if let Some(color) = mask_color {
                #[cfg(feature = "assets")]
                self.frame_2d.world_masks.present(gpu, &mut encoder, &color, target.color, &mut debug);
                #[cfg(not(feature = "assets"))]
                let _ = color;
            }
            if let Some(trace) = &mut debug { trace.end_submit(&mut encoder); }
            render_cpu_profile::submit(&gpu.queue, encoder, render_cpu_profile::Submission::Render2d);
        }
        Ok(stats)
    }

    fn stack_canvas(&mut self, target: &FrameTarget<'_>, canvas: CanvasDraw<'_>, scope: CameraStackDebugScope2D,
        debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> CameraStackCanvasStats2D {
        if canvas.primitives.is_empty() || stopped(debug) { return CameraStackCanvasStats2D::default(); }
        set_scope(debug, scope, Mat4::IDENTITY);
        let gpu = &self.gpu;
        let label = "me-render-camera-stack-canvas";
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        if let Some(trace) = debug { trace.begin_submit(label); }
        let (draws, effects) = self.frame_2d.paint_canvas(gpu, &mut encoder, target, CanvasPaint::Ordered(canvas), debug);
        if let Some(trace) = debug { trace.end_submit(&mut encoder); }
        render_cpu_profile::submit(&gpu.queue, encoder, render_cpu_profile::Submission::Render2d);
        CameraStackCanvasStats2D { draws, effects }
    }
}

fn set_scope(debug: &mut Option<&mut dyn FrameDebug3d>, scope: CameraStackDebugScope2D, projection: Mat4) {
    if let Some(trace) = debug { trace.camera_stack_scope(scope, projection); }
}

fn stopped(debug: &Option<&mut dyn FrameDebug3d>) -> bool { debug.as_ref().is_some_and(|trace| trace.stopped()) }
