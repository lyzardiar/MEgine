use super::{Document, EditorState, compile_graph};
use crate::surface_preview::{Renderer, bake, with_gpu_errors};
use me_asset::surface_shader::{Program, graph::CompiledGraph};
use me_gpu::{GpuDevice, OffscreenCaptureTarget, ViewportBlitRenderer, wgpu};
use me_render::{FrameTarget, SceneRenderer};
use std::sync::Arc;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PreviewMode { #[default] Uv, Lit }

pub(super) struct LastGood {
    pub(super) mode: PreviewMode,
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

    fn unpublish(&mut self) {
        if let Some(last) = &mut self.last { last.resident = false; }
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
                Ok(CompiledGraph { source, program }) => Some(LastGood { source, program: Arc::new(program), mode: self.mode, resident: false }),
                Err(error) => { self.fail(error); None }
            }
        } else { None };
        let Some(shader) = candidate.as_ref().or(self.last.as_ref()) else { return };
        match draw(shader, self.mode) {
            Ok(()) => {
                if let Some(next) = candidate { self.last = Some(next); }
                if let Some(last) = &mut self.last { last.mode = self.mode; last.resident = true; }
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
// Keep at most the UV and lit results for a single shader key.
#[derive(Default)]
pub(in crate::surface_preview) struct Preview {
    key: Option<[u8; 32]>,
    shown: PreviewMode,
    images: [Option<OffscreenCaptureTarget>; 2],
    renderer: Option<Box<SceneRenderer>>,
    pub(in crate::surface_preview) blitter: Option<ViewportBlitRenderer>,
}

impl Preview {
    pub(in crate::surface_preview) fn view(&self) -> Option<&wgpu::TextureView> {
        self.images[self.shown as usize].as_ref().map(|image| &image.view)
    }

    fn draw(&mut self, gpu: &Arc<GpuDevice>, format: wgpu::TextureFormat, shader: &LastGood, mode: PreviewMode) -> Result<(), String> {
        let key = shader.program.key();
        if self.key != Some(key) || self.images[mode as usize].is_none() {
            let image = match mode {
                PreviewMode::Uv => bake(gpu, &shader.source)?,
                PreviewMode::Lit => match self.sphere(gpu, &shader.program) {
                    Ok(image) => image,
                    Err(error) => { self.renderer = None; return Err(error); }
                },
            };
            if self.key != Some(key) {
                // The blitter caches strong references to its sources. Share only its pipeline across keys.
                let blitter = with_gpu_errors(gpu, || Ok(match &self.blitter {
                    Some(shared) => shared.clone_shared(gpu),
                    None => ViewportBlitRenderer::new(gpu, format),
                }))?;
                self.blitter = Some(blitter);
                self.images = [None, None];
            }
            self.images[mode as usize] = Some(image);
            self.key = Some(key);
        }
        self.shown = mode;
        Ok(())
    }

    fn sphere(&mut self, gpu: &Arc<GpuDevice>, program: &Arc<Program>) -> Result<OffscreenCaptureTarget, String> {
        const EDGE: u32 = 196;
        let image = with_gpu_errors(gpu, || OffscreenCaptureTarget::try_new(gpu, EDGE, EDGE).map_err(|error| error.to_string()))?;
        let renderer = match &mut self.renderer {
            Some(renderer) => renderer,
            None => self.renderer.insert(Box::new(SceneRenderer::for_surface_preview(Arc::clone(gpu), image.format)?)),
        };
        let frame = FrameTarget { color: &image.view, depth: None, size: [EDGE, EDGE], format: image.format };
        if renderer.render_surface_preview(Arc::clone(program), frame)? != program.key() {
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
        let doc = state.surface_preview.graph.as_mut().unwrap();
        doc.refresh(rebuild, |shader, mode| preview.draw(gpu, format, shader, mode));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_preview::graph::{action, tests::fixture};

    fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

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
