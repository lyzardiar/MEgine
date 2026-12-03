//! Offscreen Sprite Mask evidence using the Editor Game compositor.

mod shared;

use super::{Editor, Result};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{FrozenFrameSession, SceneRenderer, frame_debugger::PreviewOptions};
use me_ui::UiRect;
use shared::{Case, EVIDENCE, Host, display};
use std::{ffi::OsString, path::{Path, PathBuf}, sync::Arc};

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    if !args.iter().any(|arg| arg == shared::FLAG) { return None; }
    let args: Vec<_> = args.iter().map(OsString::from).collect();
    let options = shared::options(&args)?;
    Some((|| {
        let (output, no_timestamps, case) = options?;
        let output = crate::headless_physics_3d::evidence::output_directory_under(&output, EVIDENCE)?;
        run(std::env::current_dir()?, output, no_timestamps, case)
    })())
}

fn run(root: PathBuf, output: PathBuf, no_timestamps: bool, case: Option<Case>) -> Result {
    std::thread::Builder::new().name("sprite-mask-editor-evidence".into()).stack_size(8 * 1024 * 1024).spawn(move || {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, ..Default::default() }).map_err(display)?;
        let adapter = crate::gpu_label(&gpu);
        shared::run(&mut EditorHost { gpu, editor: None, size: [0; 2] }, "editor", &adapter, &root, &output, case)
    })?.join().map_err(|_| "Editor Sprite Mask evidence thread panicked")??;
    Ok(())
}

#[test]
fn sprite_mask_evidence_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = root.join(EVIDENCE).join("task_5d7116b4").join("editor-test");
    std::fs::create_dir_all(&output).unwrap();
    run(root, output, true, None).unwrap();
}

#[test]
fn sprite_mask_mixed_evidence_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = root.join(EVIDENCE).join("task_d54b1490").join("editor-test");
    std::fs::create_dir_all(&output).unwrap();
    run(root, output, true, Some(Case::Mixed)).unwrap();
}

struct EditorHost {
    gpu: Arc<GpuDevice>,
    editor: Option<Editor>,
    size: [u32; 2],
}

impl EditorHost {
    fn editor(&mut self) -> &mut Editor { self.editor.as_mut().expect("loaded Editor fixture") }

    fn slot(&self) -> UiRect {
        UiRect { x: 0.0, y: 0.0, width: self.size[0] as f32, height: self.size[1] as f32 }
    }
}

impl Host for EditorHost {
    fn load(&mut self, project: &Path, scene: &Path, size: [u32; 2]) -> shared::Result {
        let mut editor = Editor::new(self.gpu.clone(), project.to_owned());
        editor.load(scene.to_str().ok_or("invalid fixture scene path")?).map_err(display)?;
        editor.state.game_maximize_on_play = false;
        editor.state.enter_play_mode(&mut editor.app);
        if !editor.state.is_playing { return Err("Editor could not enter Play for Sprite Mask evidence".into()); }
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        self.editor = Some(editor);
        self.size = size;
        self.refresh();
        Ok(())
    }

    fn frame_resources(&mut self) -> (&mut App, &mut SceneRenderer) {
        let editor = self.editor();
        (&mut editor.app, &mut editor.compositor.scene_renderer)
    }

    fn refresh(&mut self) {
        let slot = self.slot();
        let editor = self.editor();
        editor.app.tick_edit_only();
        editor.state.sync_game_slot(&mut editor.app, slot);
    }

    fn tick_fixed(&mut self) -> shared::Result {
        let slot = self.slot();
        let editor = self.editor();
        editor.app.tick_fixed_once();
        editor.state.sync_game_slot(&mut editor.app, slot);
        Ok(())
    }

    fn capture(&mut self) -> shared::Result<Vec<u8>> {
        let slot = self.slot();
        let [width, height] = self.size;
        let editor = self.editor();
        let frame = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot).map_err(display)?;
        if frame.dimensions() != (width, height) { return Err("unexpected Editor Game capture size".into()); }
        Ok(frame.into_raw())
    }

    fn freeze(&mut self) -> shared::Result<FrozenFrameSession> {
        let slot = self.slot();
        let editor = self.editor();
        editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)
    }

    fn replay_last(&mut self, frame: &mut FrozenFrameSession) -> shared::Result<Vec<u8>> {
        let editor = self.editor();
        frame.replay(&editor.gpu, &mut editor.compositor.scene_renderer, None, frame.last_step() as usize, PreviewOptions::default())?;
        frame.preview().read_rgba8(&editor.gpu).map_err(display)
    }
}
