use super::{Document, EditorState, compile_graph};
use crate::surface_preview::{EDGE, Renderer, UvPipeline, bake, with_gpu_errors};
use me_asset::surface_shader::{Program, graph::CompiledGraph};
use me_gpu::{GpuDevice, OffscreenCaptureTarget, ViewportBlitRenderer, wgpu};
use me_render::{FrameTarget, SceneRenderer};
use std::{sync::Arc, time::{Duration, Instant}};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PreviewMode { #[default] Uv, Lit }

pub(super) struct LastGood {
    pub(super) mode: PreviewMode,
    pub(super) seconds: f32,
    timed_uv: Option<String>,
    source: String,
    program: Arc<Program>,
    resident: bool,
}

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

    fn advance_preview(&mut self, now: Instant) {
        let Some(previous) = self.playing_since else { return };
        if !self.animated() || self.confirm.is_some() { self.playing_since = None; return; }
        let elapsed = now.saturating_duration_since(previous);
        if elapsed >= Duration::from_secs_f32(1.0 / 30.0) {
            self.seconds += elapsed.as_secs_f32().min(0.25);
            self.playing_since = Some(now);
        }
    }

    fn unpublish(&mut self) {
        if let Some(last) = &mut self.last { last.resident = false; }
        self.playing_since = None;
    }

    pub(super) fn set_mode(&mut self, mode: PreviewMode) {
        self.mode = mode;
        // A failed draw is retried only on an explicit choice or a new edit.
        if self.preview_error.take().is_some() { self.pending = true; }
    }

    pub(super) fn refresh(&mut self, rebuild: bool, draw: impl FnOnce(&LastGood, PreviewMode) -> Result<(), String>) {
        if rebuild { self.unpublish(); }
        let requested = self.busy();
        if !requested && !rebuild { return; }
        let candidate = if std::mem::take(&mut self.pending) {
            match compile_graph(&self.graph) {
                Ok(CompiledGraph { source, program }) => {
                    let timed_uv = program.graph().and_then(|graph| graph.timed_uv_preview());
                    Some(LastGood { source, program: Arc::new(program), mode: self.mode, seconds: self.seconds, timed_uv, resident: false })
                }
                Err(error) => { self.fail(error); None }
            }
        } else { None };
        let Some(shader) = candidate.as_ref().or(self.last.as_ref()) else { return };
        match draw(shader, self.mode) {
            Ok(()) => {
                if let Some(next) = candidate { self.last = Some(next); }
                if let Some(last) = &mut self.last { last.mode = self.mode; last.seconds = self.seconds; last.resident = true; }
                if requested { self.preview_error = None; }
            }
            Err(error) => {
                if let Some(last) = &self.last { self.mode = last.mode; }
                self.preview_error = Some(error);
            }
        }
    }
}

// Images are published only after the requested program has been submitted.
// Each mode has a front and a back buffer. A failed draw cannot overwrite the published image.
#[derive(Default)]
pub(in crate::surface_preview) struct Preview {
    key: Option<[u8; 32]>,
    seconds: [f32; 2],
    uv: Option<([u8; 32], UvPipeline)>,
    shown: PreviewMode,
    images: [Option<OffscreenCaptureTarget>; 2],
    spare: [Option<OffscreenCaptureTarget>; 2],
    renderer: Option<Box<SceneRenderer>>,
    pub(in crate::surface_preview) blitter: Option<ViewportBlitRenderer>,
}

impl Preview {
    pub(in crate::surface_preview) fn view(&self) -> Option<&wgpu::TextureView> {
        self.images[self.shown as usize].as_ref().map(|image| &image.view)
    }

    fn draw(&mut self, gpu: &Arc<GpuDevice>, format: wgpu::TextureFormat, shader: &LastGood, mode: PreviewMode, seconds: f32) -> Result<(), String> {
        let key = shader.program.key();
        let seconds = if shader.timed_uv.is_some() { seconds } else { 0.0 };
        let i = mode as usize;
        let replace = self.key != Some(key);
        if replace || self.seconds[i] != seconds || self.images[i].is_none() {
            let image = match mode {
                PreviewMode::Uv => match &shader.timed_uv {
                    Some(text) => self.timed_uv(gpu, key, text, seconds)?,
                    None => bake(gpu, &shader.source)?,
                },
                PreviewMode::Lit => match self.sphere(gpu, &shader.program, seconds) {
                    Ok(image) => image,
                    Err(error) => { self.renderer = None; return Err(error); }
                },
            };
            if replace {
                // The blitter caches strong references to its sources. Share only its pipeline across keys.
                let blitter = with_gpu_errors(gpu, || Ok(match &self.blitter {
                    Some(shared) => shared.clone_shared(gpu),
                    None => ViewportBlitRenderer::new(gpu, format),
                }))?;
                self.blitter = Some(blitter);
                self.images = [None, None];
                if self.uv.as_ref().is_some_and(|entry| entry.0 != key) { self.uv = None; }
            }
            self.spare[i] = self.images[i].replace(image);
            self.key = Some(key);
            self.seconds[i] = seconds;
        }
        self.shown = mode;
        Ok(())
    }

    fn timed_uv(&mut self, gpu: &GpuDevice, key: [u8; 32], text: &str, seconds: f32) -> Result<OffscreenCaptureTarget, String> {
        if self.uv.as_ref().is_some_and(|entry| entry.0 != key) { self.uv = None; }
        let image = self.target(gpu, PreviewMode::Uv, EDGE)?;
        let result = with_gpu_errors(gpu, || {
            let (_, pipeline) = self.uv.get_or_insert_with(|| (key, UvPipeline::new(gpu, text, image.format, true)));
            pipeline.draw(gpu, &image, seconds);
            Ok(image)
        });
        if result.is_err() { self.uv = None; }
        result
    }

    fn target(&mut self, gpu: &GpuDevice, mode: PreviewMode, edge: u32) -> Result<OffscreenCaptureTarget, String> {
        if let Some(image) = self.spare[mode as usize].take() { return Ok(image); }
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
        // Reload and reopen start without a published program, even for the same path.
        if doc.last.is_none() && self.graph.as_ref().is_some_and(|preview| preview.key.is_some()) { self.graph = None; }
        let rebuild = self.graph.is_none();
        let preview = self.graph.get_or_insert_with(Box::default);
        let editable = super::editable(state);
        let doc = state.surface_preview.graph.as_mut().unwrap();
        if !editable { doc.playing_since = None; }
        doc.advance_preview(Instant::now());
        let seconds = doc.seconds;
        doc.refresh(rebuild, |shader, mode| preview.draw(gpu, format, shader, mode, seconds));
        if !doc.animated() { doc.playing_since = None; }
        // The editor installs a weak window redraw callback. No worker outlives this document.
        if doc.playing_since.is_some() && let Some(redraw) = &state.code.diagnostics_redraw { redraw(); }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_preview::graph::{action, tests::fixture};
    use me_asset::surface_shader::graph::{Kind, Link, Node};

    fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

    fn pulsing_graph(draft: &mut Document) {
        draft.graph.nodes[1].kind = Kind::Pbr;
        draft.graph.nodes.push(Node { id: 3, at: [40.0, 176.0], kind: Kind::Time });
        draft.graph.nodes.push(Node { id: 4, at: [232.0, 176.0], kind: Kind::Scale });
        for (from, to, input) in [(1, 4, 0), (3, 4, 1), (4, 2, 0), (4, 2, 4)] {
            draft.graph.connect(Link { from, to, input }).unwrap();
        }
        draft.queue();
    }

    #[test]
    fn surface_graph_clock_throttles_pauses_and_stops_after_failed_frames() {
        let (_stage, mut state, _) = fixture();
        let draft = doc(&mut state);
        pulsing_graph(draft);
        draft.refresh(false, |_, _| Ok(()));
        assert!(draft.animated());
        let start = Instant::now();
        draft.playing_since = Some(start);
        draft.advance_preview(start + Duration::from_millis(5));
        assert!(!draft.busy());
        draft.advance_preview(start + Duration::from_millis(125));
        assert_eq!(draft.seconds, 0.125);
        assert!(draft.busy() && !draft.pending);
        draft.refresh(false, |_, _| Err("Lost target".into()));
        draft.advance_preview(start + Duration::from_secs(1));
        assert!(draft.playing_since.is_none() && !draft.busy());
        assert_eq!(draft.published().unwrap().seconds, 0.0);
        draft.refresh(false, |_, _| panic!("retry loop"));
    }

    #[test]
    #[ignore = "requires a headless graphics adapter"]
    fn surface_graph_uv_and_lit_scrubbing_reuse_one_program_and_restore_pixels() {
        let (_stage, mut state, _) = fixture();
        let draft = doc(&mut state);
        pulsing_graph(draft);
        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
        let mut preview = Preview::default();
        for mode in [PreviewMode::Uv, PreviewMode::Lit] {
            draft.set_mode(mode);
            let mut frames = Vec::new();
            for seconds in [0.0, 1.0, 0.0] {
                draft.seconds = seconds;
                draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, seconds));
                assert!(draft.preview_error.is_none(), "{:?}", draft.preview_error);
                assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
                let image = preview.images[mode as usize].as_ref().unwrap();
                frames.push(image.readback_rgba8(&gpu).unwrap());
            }
            assert!(frames[0] != frames[1], "{mode:?} ignored time");
            assert!(frames[0] == frames[2], "{mode:?} failed to restore the initial frame");
            assert!(preview.spare[mode as usize].is_some());
        }
    }

    #[test]
    #[ignore = "requires a headless graphics adapter"]
    fn material_graph_math_value_noise_matches_uv_pixels_and_changes_lit_preview() {
        let (_stage, mut state, _) = fixture();
        let draft = doc(&mut state);
        draft.graph.nodes[0].kind = Kind::Rgb;
        draft.graph.nodes.extend([Node { id: 3, at: [0.0; 2], kind: Kind::Uv }, Node { id: 4, at: [0.0; 2], kind: Kind::Float(4.0) },
            Node { id: 5, at: [0.0; 2], kind: Kind::ValueNoise }]);
        for (from, to, input) in [(3, 5, 0), (4, 5, 1), (5, 1, 0), (5, 1, 1), (5, 1, 2)] {
            draft.graph.connect(Link { from, to, input }).unwrap();
        }
        draft.select(Some(4));
        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
        let mut preview = Preview::default();
        let mut lit_frames = Vec::new();
        // sRGB readbacks at 144×144 pixel centers, covering positive and negative lattice cells.
        for (scale, expected) in [(4.0, [129u8, 100, 178, 215]), (-3.0, [66, 121, 170, 208]), (0.0, [0; 4]), (4.0, [129, 100, 178, 215])] {
            draft.set_value(0, scale);
            for mode in [PreviewMode::Uv, PreviewMode::Lit] {
                draft.set_mode(mode);
                draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, 0.0));
                assert!(draft.error.is_none() && draft.preview_error.is_none(), "{:?} {:?}", draft.error, draft.preview_error);
                assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
                let pixels = preview.images[mode as usize].as_ref().unwrap().readback_rgba8(&gpu).unwrap();
                if mode == PreviewMode::Lit { lit_frames.push(pixels); continue; }
                for ((x, y), want) in [(7, 11), (33, 79), (80, 16), (119, 118)].into_iter().zip(expected) {
                    let offset = ((y * EDGE + x) * 4) as usize;
                    let rgba = &pixels[offset..offset + 4];
                    assert!(rgba[..3].iter().all(|value| value.abs_diff(want) <= 2), "scale {scale} at ({x}, {y}) expected {want}, got {rgba:?}");
                    assert_eq!(rgba[3], 255);
                }
            }
        }
        assert!(lit_frames[0] != lit_frames[1] && lit_frames[1] != lit_frames[2]);
        assert!(lit_frames[0] == lit_frames[3]);
    }

    #[test]
    #[ignore = "requires a headless graphics adapter"]
    fn material_graph_fresnel_renders_uv_reference_and_lit_rim() {
        let (_stage, mut state, _) = fixture();
        let draft = doc(&mut state);
        draft.graph.nodes[0].kind = Kind::Rgb;
        draft.graph.nodes.extend([Node { id: 3, at: [0.0; 2], kind: Kind::Fresnel }, Node { id: 4, at: [0.0; 2], kind: Kind::Float(2.0) }]);
        for (from, to, input) in [(4, 3, 0), (3, 1, 0), (3, 1, 1), (3, 1, 2)] {
            draft.graph.connect(Link { from, to, input }).unwrap();
        }
        draft.select(Some(4));
        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
        let mut preview = Preview::default();
        let mut render = |draft: &mut Document, mode| {
            draft.set_mode(mode);
            draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, 0.0));
            assert!(draft.error.is_none() && draft.preview_error.is_none(), "{:?} {:?}", draft.error, draft.preview_error);
            assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
            preview.images[mode as usize].as_ref().unwrap().readback_rgba8(&gpu).unwrap()
        };

        draft.set_value(0, 1.0);
        let uv = render(draft, PreviewMode::Uv);
        let center = (((EDGE / 2) * EDGE + EDGE / 2) * 4) as usize;
        let rim = (((EDGE / 2) * EDGE + EDGE / 8) * 4) as usize;
        assert!(uv[center..center + 3].iter().all(|&value| value <= 8), "{:?}", &uv[center..center + 4]);
        assert!(uv[rim..rim + 3].iter().all(|&value| value > 80), "{:?}", &uv[rim..rim + 4]);
        let lit = render(draft, PreviewMode::Lit);
        draft.set_value(0, 4.0);
        assert_ne!(render(draft, PreviewMode::Lit), lit);
        draft.set_value(0, 1.0);
        assert_eq!(render(draft, PreviewMode::Lit), lit);
    }

    #[test]
    fn failed_draw_keeps_the_published_program_and_retries_only_on_request() {
        let (_stage, mut state, path) = fixture();
        let original = std::fs::read(&path).unwrap();
        doc(&mut state).refresh(false, |_, _| Ok(()));
        let first = preview_state(&state).unwrap();
        assert_eq!(first.0, "uv");
        let draft = doc(&mut state);
        draft.set_value(0, 0.11);
        draft.set_mode(PreviewMode::Lit);
        let key = compile_graph(&draft.graph).unwrap().program.key();
        assert_ne!(first.1, key);
        draft.refresh(false, |shader, mode| {
            assert_eq!((shader.program.key(), mode), (key, PreviewMode::Lit));
            Err("GPU allocation failed".into())
        });
        assert_eq!(draft.mode, PreviewMode::Uv);
        assert_eq!(draft.preview_error.as_deref(), Some("GPU allocation failed"));
        draft.refresh(false, |_, _| panic!("retry loop"));
        draft.refresh(true, |shader, mode| {
            assert_eq!((shader.program.key(), mode), (first.1, PreviewMode::Uv));
            Ok(())
        });
        assert!(draft.preview_error.is_some());
        assert_eq!(preview_state(&state), Some(first));
        doc(&mut state).set_mode(PreviewMode::Lit);
        doc(&mut state).refresh(false, |_, _| Ok(()));
        assert_eq!(preview_state(&state), Some(("lit", key)));
        assert!(doc(&mut state).preview_error.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        action(&mut state, "GraphReload");
        action(&mut state, "GraphDiscard");
        assert!(preview_state(&state).is_none());
        assert_eq!(doc(&mut state).mode, PreviewMode::Uv);
    }

    #[test]
    fn lost_view_cannot_report_a_published_frame_after_rebuild_failure() {
        let (_stage, mut state, _) = fixture();
        doc(&mut state).refresh(false, |_, _| Ok(()));
        let first = preview_state(&state).unwrap();
        doc(&mut state).unpublish();
        assert_eq!(preview_state(&state), None);
        doc(&mut state).refresh(true, |_, _| Err("GPU unavailable".into()));
        assert!(doc(&mut state).published().is_none());
        assert_eq!(preview_state(&state), None);
        doc(&mut state).refresh(false, |_, _| panic!("retry loop"));
        doc(&mut state).set_mode(PreviewMode::Uv);
        doc(&mut state).refresh(false, |_, _| Ok(()));
        assert_eq!(preview_state(&state), Some(first));
    }

    #[test]
    fn disconnected_draft_can_render_an_uncached_mode_from_the_last_good_source() {
        let (_stage, mut state, _) = fixture();
        let draft = doc(&mut state);
        draft.set_value(1, 0.17);
        draft.refresh(false, |_, _| Ok(()));
        let key = draft.last.as_ref().unwrap().program.key();
        draft.graph.links.clear();
        draft.queue();
        draft.refresh(false, |shader, _| { assert_eq!(shader.program.key(), key); Ok(()) });
        assert!(draft.error.as_deref().unwrap().contains("Tint"));
        draft.set_mode(PreviewMode::Lit);
        draft.refresh(false, |shader, mode| {
            assert_eq!(mode, PreviewMode::Lit);
            assert_eq!(Program::compile(&shader.source)?.key(), key);
            Ok(())
        });
        assert!(draft.error.as_deref().unwrap().contains("Tint"));
        assert_eq!(preview_state(&state), Some(("lit", key)));
    }
}
