use super::{Document, EditorState};
use crate::surface_preview::{EDGE, Renderer, UvPipeline, bake_compiled, with_gpu_errors};
use me_asset::surface_shader::{Program, graph::{CompiledGraph, GraphOutput}};
use me_gpu::{GpuDevice, OffscreenCaptureTarget, ViewportBlitRenderer, wgpu};
use me_render::{FrameTarget, SceneRenderer};
use std::{sync::Arc, time::{Duration, Instant}};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PreviewMode { #[default] Uv, Lit }

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PreviewChannel {
    #[default]
    Uv,
    Lit,
    Albedo,
    Normal,
    Roughness,
    Metallic,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PreviewShape {
    #[default]
    Sphere,
    Cube,
    Torus,
}

pub(super) struct LastGood {
    pub(super) mode: PreviewMode,
    pub(super) channel: PreviewChannel,
    pub(super) shape: PreviewShape,
    pub(super) orbit: [f32; 2],
    pub(super) seconds: f32,
    timed_uv: Option<String>,
    pub(super) source: String,
    pub(super) program: Arc<Program>,
    resident: bool,
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn preview_state(state: &EditorState) -> Option<(&'static str, [u8; 32])> {
    let doc = state.surface_preview.graph.as_ref().filter(|doc| doc.current(state))?;
    let last = doc.published()?;
    Some((match last.mode { PreviewMode::Uv => "uv", PreviewMode::Lit => "lit" }, last.program.key()))
}

impl Document {
    pub(super) fn published(&self) -> Option<&LastGood> { self.last.as_ref().filter(|last| last.resident) }

    pub(super) fn animated(&self) -> bool {
        self.error.is_none() && self.preview_error.is_none() && self.published().is_some_and(|shader| shader.timed_uv.is_some())
    }

    pub(super) fn advance_preview(&mut self, now: Instant) {
        let Some(previous) = self.playing_since else { return };
        if !self.animated() || self.confirm.is_some() { self.playing_since = None; return; }
        let elapsed = now.saturating_duration_since(previous);
        if elapsed >= Duration::from_secs_f32(1.0 / 30.0) {
            self.seconds += elapsed.as_secs_f32().min(0.25);
            self.playing_since = Some(now);
        }
    }

    pub(super) fn unpublish(&mut self) {
        if let Some(last) = &mut self.last { last.resident = false; }
        self.playing_since = None;
    }

    pub(super) fn set_mode(&mut self, mode: PreviewMode) {
        self.mode = mode;
        self.channel = match mode {
            PreviewMode::Uv => PreviewChannel::Uv,
            PreviewMode::Lit => PreviewChannel::Lit,
        };
        if self.preview_error.take().is_some() { self.pending = true; }
    }

    pub(super) fn set_channel(&mut self, channel: PreviewChannel) {
        self.channel = channel;
        self.mode = if channel == PreviewChannel::Lit { PreviewMode::Lit } else { PreviewMode::Uv };
        if self.preview_error.take().is_some() { self.pending = true; }
    }

    pub(super) fn set_shape(&mut self, shape: PreviewShape) {
        self.shape = shape;
        self.mode = PreviewMode::Lit;
        self.channel = PreviewChannel::Lit;
        if self.preview_error.take().is_some() { self.pending = true; }
    }

    pub(super) fn refresh(&mut self, rebuild: bool, draw: impl FnOnce(&LastGood, PreviewMode) -> Result<(), String>) {
        if rebuild { self.unpublish(); }
        let requested = self.busy();
        if !requested && !rebuild { return; }
        let candidate = if std::mem::take(&mut self.pending) {
            self.compile_count += 1;
            match self.compile_current() {
                Ok(CompiledGraph { source, program, .. }) => {
                    let pipe_key = program.pipeline_key();
                    if self.last_pipeline_key == Some(pipe_key) {
                        self.param_hot_updates += 1;
                    } else {
                        self.pipeline_rebuilds += 1;
                        self.last_pipeline_key = Some(pipe_key);
                    }
                    self.last_stats = program.stats();
                    self.last_wgsl = source.clone();
                    self.error = None;
                    self.diagnostic = None;
                    let timed_uv = program.graph().and_then(|graph| graph.timed_uv_preview());
                    Some(LastGood {
                        source,
                        program: Arc::new(program),
                        mode: self.mode,
                        channel: self.channel,
                        shape: self.shape,
                        orbit: self.orbit,
                        seconds: self.seconds,
                        timed_uv,
                        resident: false,
                    })
                }
                Err(diag) => { self.fail_diagnostic(diag); None }
            }
        } else { None };
        let Some(shader) = candidate.as_ref().or(self.last.as_ref()) else { return };
        match draw(shader, self.mode) {
            Ok(()) => {
                if let Some(next) = candidate { self.last = Some(next); }
                if let Some(last) = &mut self.last {
                    last.mode = self.mode;
                    last.channel = self.channel;
                    last.shape = self.shape;
                    last.orbit = self.orbit;
                    last.seconds = self.seconds;
                    last.resident = true;
                }
                if requested { self.preview_error = None; }
            }
            Err(error) => {
                if let Some(last) = &self.last {
                    self.mode = last.mode;
                    self.channel = last.channel;
                    self.shape = last.shape;
                }
                self.preview_error = Some(error);
            }
        }
    }
}

fn custom_params_wgsl(program: &Program) -> String {
    let params = program.default_custom_params();
    let fmt = |v: f32| {
        let safe = if v.is_finite() { v } else { 0.0 };
        format!("{safe:?}f")
    };
    let vecs: Vec<String> = params
        .iter()
        .map(|[x, y, z, w]| format!("vec4<f32>({}, {}, {}, {})", fmt(*x), fmt(*y), fmt(*z), fmt(*w)))
        .collect();
    format!("array<vec4<f32>, 4>({})", vecs.join(", "))
}

fn channel_fragment_wgsl(program: &Program, channel: PreviewChannel) -> Option<String> {
    let graph = program.graph()?;
    let custom_params = custom_params_wgsl(program);
    let body = graph.body("me_in_uv", "me_preview_params.x", |slot, uv| match slot {
        me_asset::surface_shader::graph::Slot::Albedo => format!("vec3<f32>({uv}, 0.5)"),
        me_asset::surface_shader::graph::Slot::Normal => "vec3<f32>(0.5, 0.5, 1.0)".into(),
        me_asset::surface_shader::graph::Slot::Orm => "vec3<f32>(1.0, 0.5, 0.0)".into(),
        me_asset::surface_shader::graph::Slot::Emissive => "vec3<f32>(0.0)".into(),
    });
    let out_expr = match (graph.output(), channel) {
        (GraphOutput::Pbr { base, .. }, PreviewChannel::Albedo)
        | (GraphOutput::Tint(base), PreviewChannel::Albedo)
        | (GraphOutput::Unlit { color: base, .. }, PreviewChannel::Albedo) => format!("vec4<f32>({base}, 1.0)"),
        (GraphOutput::Pbr { normal: Some(n), .. }, PreviewChannel::Normal) => format!("vec4<f32>({n}, 1.0)"),
        (_, PreviewChannel::Normal) => "vec4<f32>(0.5, 0.5, 1.0, 1.0)".into(),
        (GraphOutput::Pbr { roughness: Some(r), .. }, PreviewChannel::Roughness) => format!("vec4<f32>(vec3<f32>({r}), 1.0)"),
        (_, PreviewChannel::Roughness) => "vec4<f32>(vec3<f32>(0.5), 1.0)".into(),
        (GraphOutput::Pbr { metallic: Some(m), .. }, PreviewChannel::Metallic) => format!("vec4<f32>(vec3<f32>({m}), 1.0)"),
        (_, PreviewChannel::Metallic) => "vec4<f32>(vec3<f32>(0.0), 1.0)".into(),
        _ => return None,
    };
    Some(format!(
        "struct GpuDrawObject {{ custom_params: array<vec4<f32>, 4> }};\n\
         @group(0) @binding(0) var<uniform> me_preview_params: vec4<f32>;\n\
         @fragment fn fs_custom(@location(2) me_in_uv: vec2<f32>) -> @location(0) vec4<f32> {{\n\
         let me_obj = GpuDrawObject({custom_params});\n\
         {body}    return {out_expr};\n}}"
    ))
}

fn shape_lit_wgsl(program: &Program, shape: PreviewShape) -> String {
    let sdf = match shape {
        PreviewShape::Sphere => "length(p) - 0.62",
        PreviewShape::Cube => "length(max(abs(p) - vec3<f32>(0.42), vec3<f32>(0.0))) + min(max(abs(p.x) - 0.42, max(abs(p.y) - 0.42, abs(p.z) - 0.42)), 0.0) - 0.04",
        PreviewShape::Torus => "length(vec2<f32>(length(p.xz) - 0.44, p.y)) - 0.18",
    };
    let custom_params = custom_params_wgsl(program);
    let (sample_expr, shade_body) = if let Some(graph) = program.graph() {
        let gbody = graph.body("surf_uv", "me_preview_params.x", |slot, uv| match slot {
            me_asset::surface_shader::graph::Slot::Albedo => format!("vec3<f32>({uv}, 0.5)"),
            me_asset::surface_shader::graph::Slot::Normal => "vec3<f32>(0.5, 0.5, 1.0)".into(),
            me_asset::surface_shader::graph::Slot::Orm => "vec3<f32>(1.0, 0.5, 0.0)".into(),
            me_asset::surface_shader::graph::Slot::Emissive => "vec3<f32>(0.0)".into(),
        });
        let (base_e, rough_e, metal_e, em_e) = match graph.output() {
            GraphOutput::Pbr { base, roughness, metallic, emission, .. } => (
                base,
                roughness.unwrap_or("0.42"),
                metallic.unwrap_or("0.05"),
                emission.unwrap_or("vec3<f32>(0.0)"),
            ),
            GraphOutput::Tint(c) => (c, "0.42", "0.05", "vec3<f32>(0.0)"),
            GraphOutput::Unlit { color, .. } => (color, "1.0", "0.0", color),
        };
        (
            gbody,
            format!("let base_c = {base_e}; let rough = {rough_e}; let metal = {metal_e}; let emis = {em_e};"),
        )
    } else {
        (String::new(), "let base_c = vec3<f32>(0.65, 0.72, 0.80); let rough = 0.42; let metal = 0.05; let emis = vec3<f32>(0.0);".into())
    };
    format!(
        "struct GpuDrawObject {{ custom_params: array<vec4<f32>, 4> }};\n\
         @group(0) @binding(0) var<uniform> me_preview_params: vec4<f32>;\n\
         fn me_sdf(p: vec3<f32>) -> f32 {{ return {sdf}; }}\n\
         fn me_rot(p: vec3<f32>, yaw: f32, pitch: f32) -> vec3<f32> {{\n\
           let cy = cos(yaw); let sy = sin(yaw);\n\
           let p1 = vec3<f32>(p.x * cy + p.z * sy, p.y, -p.x * sy + p.z * cy);\n\
           let cp = cos(pitch); let sp = sin(pitch);\n\
           return vec3<f32>(p1.x, p1.y * cp - p1.z * sp, p1.y * sp + p1.z * cp);\n\
         }}\n\
         @fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {{\n\
           let me_obj = GpuDrawObject({custom_params});\n\
           let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);\n\
           let yaw = me_preview_params.y; let pitch = me_preview_params.z;\n\
           let ro = me_rot(vec3<f32>(0.0, 0.0, 1.85), yaw, pitch);\n\
           let rd = normalize(me_rot(vec3<f32>(ndc, -1.55), yaw, pitch));\n\
           var t = 0.0;\n\
           var hit = false;\n\
           var p = ro;\n\
           for (var i = 0; i < 40; i = i + 1) {{\n\
             p = ro + rd * t;\n\
             let d = me_sdf(p);\n\
             if (d < 0.002) {{ hit = true; break; }}\n\
             t = t + d;\n\
             if (t > 4.0) {{ break; }}\n\
           }}\n\
           let e = 0.0025;\n\
           let n_raw = vec3<f32>(me_sdf(p+vec3(e,0.,0.))-me_sdf(p-vec3(e,0.,0.)), me_sdf(p+vec3(0.,e,0.))-me_sdf(p-vec3(0.,e,0.)), me_sdf(p+vec3(0.,0.,e))-me_sdf(p-vec3(0.,0.,e)));\n\
           let n = n_raw / max(length(n_raw), 1e-6);\n\
           let surf_uv = vec2<f32>(atan2(n.z, n.x) * 0.1591549 + 0.5, asin(clamp(n.y, -1.0, 1.0)) * 0.3183099 + 0.5);\n\
           {sample_expr}\n\
           {shade_body}\n\
           let bg = mix(vec3<f32>(0.10, 0.11, 0.13), vec3<f32>(0.18, 0.20, 0.24), uv.y);\n\
           let v = normalize(ro - p);\n\
           let l = normalize(vec3<f32>(0.65, 0.72, 0.48));\n\
           let h = normalize(l + v);\n\
           let ndl = max(dot(n, l), 0.0);\n\
           let ndv = max(dot(n, v), 0.0);\n\
           let spec_pow = mix(128.0, 4.0, rough * rough);\n\
           let fres = pow(1.0 - ndv, 5.0);\n\
           let f0 = mix(vec3<f32>(0.04), base_c, metal);\n\
           let spec = (f0 + (vec3<f32>(1.0) - f0) * fres) * pow(max(dot(n, h), 0.0), spec_pow) * (1.2 - rough * 0.8);\n\
           let ibl = mix(vec3<f32>(0.14, 0.16, 0.20), vec3<f32>(0.55, 0.62, 0.72), n.y * 0.5 + 0.5);\n\
           let col = base_c * (1.0 - metal) * (ndl * 0.95 + ibl * 0.55) + spec + ibl * metal * 0.65 + emis;\n\
           let lit_color = col / (col + vec3<f32>(1.0));\n\
           return vec4<f32>(select(bg, lit_color, hit), 1.0);\n\
         }}"
    )
}

#[derive(Default)]
pub(in crate::surface_preview) struct Preview {
    pub(super) key: Option<[u8; 32]>,
    pipeline_key: Option<[u8; 32]>,
    channel: PreviewChannel,
    shape: PreviewShape,
    orbit: [f32; 2],
    seconds: [f32; 2],
    uv: Option<([u8; 32], PreviewChannel, PreviewShape, UvPipeline)>,
    shown: PreviewMode,
    pub(super) images: [Option<OffscreenCaptureTarget>; 2],
    pub(super) spare: [Option<OffscreenCaptureTarget>; 2],
    renderer: Option<Box<SceneRenderer>>,
    pub(in crate::surface_preview) blitter: Option<ViewportBlitRenderer>,
}

impl Preview {
    pub(in crate::surface_preview) fn view(&self) -> Option<&wgpu::TextureView> {
        self.images[self.shown as usize].as_ref().map(|image| &image.view)
    }

    pub(super) fn draw(&mut self, gpu: &Arc<GpuDevice>, format: wgpu::TextureFormat, shader: &LastGood, mode: PreviewMode, seconds: f32) -> Result<(), String> {
        let key = shader.program.key();
        let pipe_key = shader.program.pipeline_key();
        let channel = shader.channel;
        let shape = shader.shape;
        let orbit = shader.orbit;
        let seconds = if shader.timed_uv.is_some() { seconds } else { 0.0 };
        let i = mode as usize;
        let replace_key = self.key != Some(key);
        let replace_pipe = self.pipeline_key != Some(pipe_key);
        let view_changed = self.channel != channel || self.shape != shape || self.orbit != orbit;
        if replace_key || view_changed || self.seconds[i] != seconds || self.images[i].is_none() {
            let image = match mode {
                PreviewMode::Uv => match channel {
                    PreviewChannel::Uv => match &shader.timed_uv {
                        Some(text) => self.param_uv(gpu, key, channel, shape, text, [seconds, orbit[0], orbit[1], 0.0])?,
                        None => bake_compiled(gpu, &shader.source)?,
                    },
                    _ => match channel_fragment_wgsl(&shader.program, channel) {
                        Some(text) => self.param_uv(gpu, key, channel, shape, &text, [seconds, orbit[0], orbit[1], 0.0])?,
                        None => bake_compiled(gpu, &shader.source)?,
                    },
                },
                PreviewMode::Lit => {
                    let default_orbit = (orbit[0] - 0.35).abs() < 1e-3 && (orbit[1] - 0.25).abs() < 1e-3;
                    if shape == PreviewShape::Sphere && default_orbit {
                        match self.sphere(gpu, &shader.program, seconds) {
                            Ok(image) => image,
                            Err(error) => { self.renderer = None; return Err(error); }
                        }
                    } else {
                        let wgsl = shape_lit_wgsl(&shader.program, shape);
                        self.param_uv(gpu, key, PreviewChannel::Lit, shape, &wgsl, [seconds, orbit[0], orbit[1], 0.0])?
                    }
                }
            };
            if replace_pipe || self.blitter.is_none() {
                let blitter = with_gpu_errors(gpu, || Ok(match &self.blitter {
                    Some(shared) => shared.clone_shared(gpu),
                    None => ViewportBlitRenderer::new(gpu, format),
                }))?;
                self.blitter = Some(blitter);
            }
            if replace_key {
                self.images = [None, None];
                if self.uv.as_ref().is_some_and(|entry| entry.0 != key) { self.uv = None; }
            }
            self.spare[i] = self.images[i].replace(image);
            self.key = Some(key);
            self.pipeline_key = Some(pipe_key);
            self.channel = channel;
            self.shape = shape;
            self.orbit = orbit;
            self.seconds[i] = seconds;
        }
        self.shown = mode;
        Ok(())
    }

    fn param_uv(&mut self, gpu: &GpuDevice, key: [u8; 32], ch: PreviewChannel, sh: PreviewShape, text: &str, params: [f32; 4]) -> Result<OffscreenCaptureTarget, String> {
        if self.uv.as_ref().is_some_and(|entry| entry.0 != key || entry.1 != ch || entry.2 != sh) {
            self.uv = None;
        }
        let image = self.target(gpu, PreviewMode::Uv, EDGE)?;
        let result = with_gpu_errors(gpu, || {
            let (_, _, _, pipeline) = self.uv.get_or_insert_with(|| (key, ch, sh, UvPipeline::new(gpu, text, image.format, true)));
            pipeline.draw_params(gpu, &image, params);
            Ok(image)
        });
        if result.is_err() { self.uv = None; }
        result
    }

    fn target(&mut self, gpu: &GpuDevice, mode: PreviewMode, edge: u32) -> Result<OffscreenCaptureTarget, String> {
        if let Some(image) = self.spare[mode as usize].take()
            && image.texture.width() == edge
            && image.texture.height() == edge
        {
            return Ok(image);
        }
        with_gpu_errors(gpu, || OffscreenCaptureTarget::try_new(gpu, edge, edge).map_err(|error| error.to_string()))
    }

    fn sphere(&mut self, gpu: &Arc<GpuDevice>, program: &Arc<Program>, seconds: f32) -> Result<OffscreenCaptureTarget, String> {
        const EDGE: u32 = 196;
        let image = self.target(gpu, PreviewMode::Lit, EDGE)?;
        let renderer = match &mut self.renderer {
            Some(renderer) => renderer,
            None => self.renderer.insert(Box::new(SceneRenderer::for_surface_preview(Arc::clone(gpu), image.format)?)),
        };
        let frame = FrameTarget { color: &image.view, depth: None, size: [EDGE, EDGE], format: image.format };
        if renderer.render_surface_preview_at(Arc::clone(program), frame, seconds)? != program.key() {
            return Err("The preview renderer submitted a different shader.".into());
        }
        Ok(image)
    }
}

#[cfg(test)]
pub(super) fn test_channel_fragment_wgsl(program: &Program, channel: PreviewChannel) -> Option<String> {
    channel_fragment_wgsl(program, channel)
}

#[cfg(test)]
pub(super) fn test_shape_lit_wgsl(program: &Program, shape: PreviewShape) -> String {
    shape_lit_wgsl(program, shape)
}

impl Renderer {
    pub(in crate::surface_preview) fn prepare_graph(&mut self, gpu: &Arc<GpuDevice>, state: &mut EditorState, format: wgpu::TextureFormat) -> bool {
        let Some(doc) = state.surface_preview.graph.as_ref() else {
            self.graph = None;
            return false;
        };
        self.loaded = None;
        self.current = None;
        if !doc.current(state) || self.panel_path.as_ref() != Some(&doc.path) {
            state.surface_preview.graph.as_mut().unwrap().unpublish();
            self.graph = None;
            return true;
        }
        if doc.last.is_none() && self.graph.as_ref().is_some_and(|preview| preview.key.is_some()) { self.graph = None; }
        let rebuild = self.graph.is_none();
        let preview = self.graph.get_or_insert_with(Box::default);
        let editable = super::editable(state);
        let revision = state.asset_index_revision;
        let doc = state.surface_preview.graph.as_mut().unwrap();
        doc.sync_asset_revision(revision);
        if !editable { doc.playing_since = None; }
        doc.advance_preview(Instant::now());
        let seconds = doc.seconds;
        doc.refresh(rebuild, |shader, mode| preview.draw(gpu, format, shader, mode, seconds));
        if !doc.animated() { doc.playing_since = None; }
        if doc.playing_since.is_some() && let Some(redraw) = &state.code.diagnostics_redraw { redraw(); }
        true
    }
}
