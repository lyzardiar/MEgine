use std::{cell::{Cell, RefCell}, rc::Rc, sync::Arc};

use me_platform::Vfs;
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{HtmlCanvasElement, Window};

use crate::bundle::{WebBundle, WebBundleBuilder};

#[cfg(feature = "audio")]
mod audio;
mod capture;
mod evidence;
mod frame;
mod gpu;
mod hooks;
#[cfg(feature = "script")]
mod input_actions;
mod mesh_textures;
mod safe_area;
#[cfg(feature = "script")]
mod script_loader;
mod sprites;

use frame::GameFrame;
use gpu::BrowserSurface;
use me_base::rect_layout::CanvasViewport;
use safe_area::WebCanvasView;

thread_local! {
    static ACTIVE: RefCell<Option<Rc<RefCell<Runner>>>> = const { RefCell::new(None) };
    static BOOTING: Cell<bool> = const { Cell::new(false) };
    static BOOT_CANCELLED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct BootOptions {
    width: Option<u32>,
    height: Option<u32>,
    dpr: Option<f64>,
    frames: Option<u32>,
    scene: Option<String>,
    session_id: Option<String>,
    no_gpu_timestamps: bool,
    strict_gpu: bool,
    physics_read_replay: bool,
}

impl BootOptions {
    fn decode(value: &JsValue) -> Result<Self, BootFailure> {
        if value.is_undefined() || value.is_null() { return Ok(Self::default()); }
        let json = js_sys::JSON::stringify(value).ok().and_then(|value| value.as_string())
            .ok_or_else(|| BootFailure::new("DeviceRequestFailed", "preflight", "Invalid Web boot options"))?;
        let options: Self = serde_json::from_str(&json)
            .map_err(|error| BootFailure::new("DeviceRequestFailed", "preflight", error.to_string()))?;
        if options.width.is_some() != options.height.is_some() || options.width == Some(0) || options.height == Some(0)
            || options.dpr.is_some_and(|dpr| !(0.5..=4.0).contains(&dpr)) {
            return Err(BootFailure::new("DeviceRequestFailed", "preflight", "Expected a positive width/height pair and DPR in [0.5,4]"));
        }
        Ok(options)
    }

    fn size(&self) -> Option<[u32; 2]> { Some([self.width?, self.height?]) }
}

struct BootFailure {
    code: &'static str,
    stage: &'static str,
    message: String,
    detail: Value,
}

impl BootFailure {
    fn new(code: &'static str, stage: &'static str, message: impl Into<String>) -> Self {
        Self { code, stage, message: message.into(), detail: json!({}) }
    }

    fn asset(mut self, path: &str) -> Self {
        self.detail["asset_path"] = json!(path);
        self
    }

    fn gpu(code: &'static str, stage: &'static str, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self { code, stage, message: reason.clone(), detail: json!({ "gpu_reason": reason }) }
    }

    fn into_js(self) -> JsValue {
        js(&json!({
            "code": self.code, "error_code": self.code, "boot_stage": self.stage, "message": self.message,
            "failed_asset": self.detail["asset_path"], "error_detail": self.detail,
        }))
    }
}

struct Runner {
    browser: BrowserSurface,
    frame: GameFrame,
    bundle: WebBundle,
    canvas: HtmlCanvasElement,
    window: Window,
    #[cfg(feature = "ui")]
    safe_area: Option<safe_area::SafeAreaProbe>,
    options: BootOptions,
    report: Value,
    rendered: u64,
    steps: u64,
    #[cfg(feature = "ui")]
    input: Rc<RefCell<crate::pointer_input::PointerQueue>>,
    #[cfg(not(feature = "ui"))]
    input: Rc<RefCell<hooks::PointerQueue>>,
    input_listeners: Option<hooks::InputListeners>,
    #[cfg(feature = "audio")]
    audio: Option<audio::WebAudio>,
    last_ms: Option<f64>,
    busy: bool,
    stopped: bool,
}

fn viewport_views(canvas: &HtmlCanvasElement, browser: &BrowserSurface, options: &BootOptions,
    #[cfg(feature = "ui")] safe_area: Option<&safe_area::SafeAreaProbe>,
) -> (WebCanvasView, WebCanvasView, WebCanvasView) {
    let rect = canvas.get_bounding_client_rect();
    let input_size = if rect.width() > 0.0 && rect.height() > 0.0 { browser.size } else { [0; 2] };
    let script_size = if options.size().is_some() { browser.size } else { input_size };
    #[cfg(feature = "ui")]
    let safe_fractions = safe_area.map_or([0.0; 4], |probe| probe.fractions(&rect));
    let view = |[width, height]: [u32; 2]| WebCanvasView {
        viewport: CanvasViewport::from_target(width, height, browser.dpr as f32),
        #[cfg(feature = "ui")]
        safe_fractions,
    };
    (view(input_size), view(script_size), view(browser.size))
}

impl Runner {
    fn tick(&mut self, mode: Tick) -> Result<(), BootFailure> {
        self.check_device()?;
        self.browser.configure(&self.window, &self.canvas, &self.options);
        let (input_view, script_view, render_view) = viewport_views(&self.canvas, &self.browser, &self.options,
            #[cfg(feature = "ui")] self.safe_area.as_ref());
        let input = &self.input;
        let max_texture_side = self.browser.gpu.device.limits().max_texture_dimension_2d;
        let prepare_input = |frame: &mut GameFrame| {
            hooks::drain_pointer_queue(input, &mut frame.app.world, input_view, max_texture_side);
            frame.prepare_canvas_viewport(script_view);
        };
        #[cfg(feature = "audio")]
        if let Some(audio) = &mut self.audio { audio.prepare(&mut self.frame.app.world); }
        let stage = if self.rendered == 0 { "first_frame" } else { "running" };
        match mode {
            Tick::Fixed(steps) => {
                self.frame.refresh(render_view, steps, prepare_input)
                    .map_err(|error| BootFailure::new("SceneLoadFailed", stage, error))?;
                self.steps += u64::from(steps);
            }
            Tick::Realtime(seconds) => {
                prepare_input(&mut self.frame);
                self.frame.tick(render_view, seconds)
                    .map_err(|error| BootFailure::new("SceneLoadFailed", stage, error))?;
                self.steps += u64::from(self.frame.app.world.resource::<me_app::Time>().fixed_steps_this_frame);
            }
        }
        #[cfg(all(feature = "ui", feature = "script"))]
        hooks::flush_gamepad_vibration(&mut self.frame.app.world);
        if self.browser.present(stage, |target| self.frame.draw(target))? {
            self.rendered += 1;
        }
        #[cfg(feature = "audio")]
        if let Some(audio) = &mut self.audio { audio.play_pending(&mut self.frame.app.world); }
        Ok(())
    }

    fn stop(&mut self) {
        if std::mem::replace(&mut self.stopped, true) { return; }
        drop(self.input_listeners.take());
        #[cfg(feature = "audio")]
        if let Some(audio) = self.audio.take() {
            self.frame.app.world.remove_resource::<me_scene::WebOneShotAudio>();
            self.frame.app.world.remove_resource::<me_scene::WebMixer>();
            drop(audio);
        }
        hooks::stop_input(&self.input, &mut self.frame.app.world, &self.canvas);
        self.frame.stop();
    }

    fn check_device(&self) -> Result<(), BootFailure> {
        let issues = self.browser.issues.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let ready = self.report["status"] == "Ready";
        let stage = if ready { "running" } else { "first_frame" };
        if let Some(reason) = &issues.lost {
            let mut error = BootFailure::gpu("WebGpuDeviceLost", stage, reason.clone());
            error.detail["lost_after_frame"] = json!(self.rendered.saturating_sub(1));
            return Err(error);
        }
        if (!ready || self.options.strict_gpu) && let Some(reason) = issues.errors.first() {
            return Err(BootFailure::gpu("DeviceRequestFailed", stage, reason.clone()));
        }
        Ok(())
    }

    fn sync_animation_report(&mut self) {
        if let Some(events) = evidence::animation(&mut self.frame) { self.report["animation_events"] = events; }
    }

    // Materialize JSON only when publishing a snapshot, never for intermediate frames.
    fn sync_report(&mut self) {
        self.report["canvas_size_css"] = json!(self.browser.css);
        self.report["target_size"] = json!(self.browser.size);
        self.report["dpr"] = json!(self.browser.dpr);
        self.report["rendered_frames"] = json!(self.rendered);
        self.report["fixed_steps"] = json!(self.steps);
        self.report["ui_click_count"] = json!(self.frame.click_count());
        self.report["gpu_errors"] = json!(self.browser.issues.lock().unwrap_or_else(std::sync::PoisonError::into_inner).errors);
    }
}

impl Drop for Runner {
    fn drop(&mut self) { self.stop(); }
}

enum Tick { Fixed(u32), Realtime(f32) }

/// The host validates/fetches entries and prelinks script modules before handing over verified bytes.
#[wasm_bindgen]
pub async fn boot_web_player(builder: WebBundleBuilder, prelinked_scripts: JsValue, canvas: HtmlCanvasElement, boot_options: JsValue) -> Result<JsValue, JsValue> {
    if ACTIVE.with(|active| active.borrow().is_some()) || BOOTING.with(|booting| booting.replace(true)) {
        return Err(BootFailure::new("DeviceRequestFailed", "preflight", "A Web Player is already running or booting").into_js());
    }
    BOOT_CANCELLED.with(|cancelled| cancelled.set(false));
    let _boot_guard = BootGuard;
    std::panic::set_hook(Box::new(|panic| {
        let error = js_sys::Error::new(&panic.to_string());
        web_sys::console::error_1(error.as_ref());
    }));
    let options = BootOptions::decode(&boot_options).map_err(BootFailure::into_js)?;
    let bundle = builder.finish().map_err(JsValue::from)?;
    boot(bundle, prelinked_scripts, canvas, options).await.map_err(BootFailure::into_js)
}

/// Stops the current player or cancels a boot that is waiting for WebGPU.
#[wasm_bindgen]
pub fn stop_web_player() {
    if BOOTING.with(Cell::get) { BOOT_CANCELLED.with(|cancelled| cancelled.set(true)); }
    let Some(runner) = ACTIVE.with(|active| active.take()) else { return; };
    if let Ok(mut player) = runner.try_borrow_mut() {
        player.stop();
        return;
    }
    wasm_bindgen_futures::spawn_local(async move { runner.borrow_mut().stop(); });
}

fn check_boot_cancelled() -> Result<(), BootFailure> {
    if BOOT_CANCELLED.with(Cell::get) {
        return Err(BootFailure::new("DeviceRequestFailed", "preflight", "Web Player startup was cancelled"));
    }
    Ok(())
}

struct BootGuard;
impl Drop for BootGuard {
    fn drop(&mut self) { BOOTING.with(|booting| booting.set(false)); }
}

async fn boot(bundle: WebBundle, scripts: JsValue, canvas: HtmlCanvasElement, options: BootOptions) -> Result<JsValue, BootFailure> {
    let window = web_sys::window().ok_or_else(|| BootFailure::new("WebGpuUnsupported", "preflight", "Browser Window unavailable"))?;
    let started = window.performance().map(|performance| performance.now());
    if let Some([width, height]) = options.size() {
        for (name, value) in [("position", "fixed".into()), ("left", "0px".into()), ("top", "0px".into()),
            ("width", format!("{width}px")), ("height", format!("{height}px"))] {
            canvas.style().set_property(name, &value).map_err(|error| BootFailure::gpu("DeviceRequestFailed", "gpu_init", format!("{error:?}")))?;
        }
    }
    let manifest = bundle.manifest();
    let startup = match options.scene.as_deref() {
        None => manifest.startup_scene.as_str(),
        Some(path) => manifest.scenes.iter().find(|scene| scene.bundle_path == path || scene.source_path == path)
            .map(|scene| scene.bundle_path.as_str()).ok_or_else(|| BootFailure::new("AssetMissing", "asset_preload", "Scene is outside the manifest").asset(path))?,
    };
    let mut vfs = Vfs::new();
    vfs.mount(0, bundle.mount().clone());
    let mounted_paths: Vec<_> = manifest.files.iter().filter(|file| file.vfs && vfs.exists(&file.path)).map(|file| file.path.clone()).collect();
    let mut sequence = 1;
    let mount_seq = sequence;
    let mut browser = BrowserSurface::request(&canvas, &options).await?;
    check_boot_cancelled()?;
    let gpu = Arc::clone(&browser.gpu);
    let memory_scope = gpu.device.push_error_scope(me_gpu::wgpu::ErrorFilter::OutOfMemory);
    let validation_scope = gpu.device.push_error_scope(me_gpu::wgpu::ErrorFilter::Validation);
    browser.configure(&window, &canvas, &options);
    #[cfg(feature = "ui")]
    let safe_area = safe_area::SafeAreaProbe::install(&window);
    let (_, script_view, _) = viewport_views(&canvas, &browser, &options, #[cfg(feature = "ui")] safe_area.as_ref());
    #[cfg(feature = "devtools-probes")]
    if options.physics_read_replay && (options.frames != Some(0) || startup != me_scene::physics_read_2d_replay::COOKED_SCENE) {
        return Err(BootFailure::new("InvalidReplayFixture", "scene_restore", "Physics read replay requires the cooked replay scene and frames=0"));
    }
    #[cfg(not(feature = "devtools-probes"))]
    if options.physics_read_replay {
        return Err(BootFailure::new("InvalidReplayFixture", "scene_restore", "Physics read replay requires devtools-probes feature"));
    }
    let frame::LoadedGameFrame { frame, #[cfg(feature = "audio")] audio } = GameFrame::load(Arc::clone(&gpu), browser.render_format, Arc::new(vfs), &mounted_paths, &bundle, startup,
        manifest.script_entry.clone(), scripts, script_view, options.physics_read_replay)?;
    sequence += 1;
    let snapshot_seq = sequence;
    let report = json!({
        "schema_version": 1, "role": "Player", "platform": "webgpu", "backend": "BrowserWebGpu",
        "session_id": options.session_id.clone().unwrap_or_else(|| js_sys::Date::now().to_string()),
        "status": "Booting", "boot_stage": "first_frame", "engine_version": manifest.engine_version,
        "build_id": manifest.build_id, "project_name": manifest.project_name, "startup_scene": startup,
        "adapter_info": browser.adapter_info(), "surface_format": browser.surface_name(),
        "render_format": format!("{}-srgb", browser.surface_name()), "viewport_locked": options.size().is_some(),
        "error_code": null, "message": null, "failed_asset": null, "error_detail": null,
    });
    let initial_steps = options.frames.unwrap_or(0);
    let mut runner = Runner { browser, frame, bundle, canvas, window, options, report, rendered: 0, steps: 0,
        input: Default::default(), input_listeners: None,
        #[cfg(feature = "ui")]
        safe_area,
        #[cfg(feature = "audio")]
        audio,
        last_ms: None, busy: false, stopped: false };
    let first = runner.tick(Tick::Fixed(initial_steps));
    let validation = validation_scope.pop().await;
    let memory = memory_scope.pop().await;
    check_boot_cancelled()?;
    if let Some(error) = validation.or(memory) {
        return Err(BootFailure::gpu("DeviceRequestFailed", "first_frame", error.to_string()));
    }
    first?;
    gpu::submitted(&gpu).await?;
    check_boot_cancelled()?;
    runner.check_device()?;
    runner.sync_report();
    sequence += 1;
    runner.report["canvas_font_first_frame"] = runner.frame.first_frame_evidence(initial_steps, mount_seq, snapshot_seq, sequence);
    runner.report["material_textures_first_frame"] = runner.frame.material_texture_evidence();
    runner.sync_animation_report();
    runner.report["status"] = json!("Ready");
    runner.report["boot_stage"] = json!("running");
    runner.report["boot_ms"] = json!(started.zip(runner.window.performance()).map(|(start, clock)| clock.now() - start));
    let result = hooks::freeze(&js(&runner.report));
    let runner = Rc::new(RefCell::new(runner));
    hooks::install(&runner).map_err(|error| BootFailure::gpu("DeviceRequestFailed", "first_frame", format!("Install runtime hooks: {error:?}")))?;
    check_boot_cancelled()?;
    ACTIVE.with(|active| active.replace(Some(runner)));
    Ok(result)
}

#[wasm_bindgen]
pub fn verify_and_mount_deferred_file(path: &str, bytes: js_sys::Uint8Array, expected_bytes: f64, blake3: &str) -> Result<(), JsValue> {
    if !expected_bytes.is_finite() || expected_bytes.fract() != 0.0 || expected_bytes < 0.0 || expected_bytes > 9_007_199_254_740_991.0 {
        return Err(BootFailure::new("AssetIntegrityMismatch", "asset_preload", "Invalid byte count").asset(path).into_js());
    }
    ACTIVE.with(|active| {
        let active = active.borrow();
        let runner = active.as_ref().ok_or_else(|| JsValue::from_str("Web Player has not started"))?;
        let mut runner = runner.borrow_mut();
        runner.bundle.verify_and_mount_deferred_js(path, &bytes, expected_bytes as u64, blake3).map_err(JsValue::from)?;
        runner.frame.mounted_mesh_file(path);
        Ok(())
    })
}

fn js(value: &Value) -> JsValue {
    js_sys::JSON::parse(&value.to_string()).expect("JSON serialization produces valid JSON")
}

fn function(value: &JsValue) -> &js_sys::Function { value.unchecked_ref() }
