use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};
use image::RgbaImage;
use me_app::App;
use me_ecs::World;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::{Project, Role};
use me_ui_bridge::{canvas_pixel_snap_replay::{self as replay, Host, Result}, canvas_replay::CanvasEvent};
use std::{ffi::OsString, path::{Path, PathBuf}, sync::Arc};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<std::result::Result<(), String>> {
    replay::dispatch(args, "player", || {
        let mut gpu = None;
        move |root: &Path, scene: &str, size| {
            let device = match &gpu {
                Some(device) => Arc::clone(device),
                None => {
                    let device = GpuDevice::new_headless(GpuDeviceConfig::default())?;
                    gpu = Some(Arc::clone(&device));
                    device
                }
            };
            device.device.poll(wgpu::PollType::wait_indefinitely())?;
            PlayerGame::open(root, scene, size, device)
        }
    })
}

struct PlayerGame {
    app: App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    gpu: Arc<GpuDevice>,
    size: [u32;2],
}

impl PlayerGame {
    fn open(root: &Path, scene: &str, size: [u32;2], gpu: Arc<GpuDevice>) -> Result<Self> {
        let project = Project::open(root)?;
        let relative = PathBuf::from(format!("assets/scenes/{scene}.mscene.bin"));
        let path = project.scene(Some(&relative), Role::Player, true)?.absolute;
        let mut app = crate::load_app(root, Some(&path), true)?;
        let mut pipeline = app.world.resource_mut::<me_render::RenderPipelineAsset>();
        pipeline.render_scale = 1.0;
        pipeline.anti_aliasing = me_render::pipeline_asset::AntiAliasingMode::Disabled;
        pipeline.hdr_enabled = false;
        let [width,height] = size;
        let mut canvas = PlayerCanvas::new(&mut app, width, height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        canvas.redact_input_trace();
        crate::begin_player_session(&mut app, root, Some(project.manifest.script_entry))?;
        let presentation = Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, root, None)?;
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        Ok(Self { app, canvas, presentation, gpu, size })
    }
}

impl Host for PlayerGame {
    fn world(&mut self) -> &mut World { &mut self.app.world }

    fn refresh(&mut self) -> Result {
        self.presentation.sync_canvas_mask_assets(&mut self.app);
        self.canvas.refresh(&mut self.app);
        Ok(())
    }

    fn capture(&mut self) -> Result<RgbaImage> {
        let [w,h] = self.size;
        let (bytes,_) = self.presentation.capture(&mut self.app, &self.gpu, w, h)?;
        Ok(RgbaImage::from_raw(w,h,bytes).ok_or("invalid Player readback size")?)
    }

    fn dispatch(&mut self, event: CanvasEvent) -> Result {
        self.canvas.apply_frame(&mut self.app, vec![event], 0.0, &[], None)?;
        Ok(())
    }
}

impl Drop for PlayerGame {
    fn drop(&mut self) { crate::end_player_session(&mut self.app); }
}
