use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BootStage { NativeInit, GpuInit, VfsMount, ManifestCheck, SceneRestore, FirstFrame, Running }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    VfsMountFailed, ManifestLoadFailed, AssetMissing, AssetIntegrityMismatch, SceneLoadFailed, ScriptInitFailed,
    NoCompatibleGpuAdapter, GpuDeviceRequestFailed, GpuOutOfMemory, UnhandledRustPanic,
}

#[derive(Debug)]
pub struct BootError {
    pub stage: BootStage,
    pub code: ErrorCode,
    pub asset: Option<String>,
    pub message: String,
}

impl BootError {
    pub fn new(stage: BootStage, code: ErrorCode, message: impl std::fmt::Display) -> Self {
        Self { stage, code, asset: None, message: message.to_string() }
    }

    pub fn at(mut self, path: &str) -> Self {
        self.asset = Some(path.into());
        self
    }
}

impl std::fmt::Display for BootError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{:?}", self.code)?;
        if let Some(path) = &self.asset { write!(out, " ({path})")?; }
        write!(out, ": {}", self.message)
    }
}
impl std::error::Error for BootError {}

#[cfg(target_os = "android")]
#[derive(Serialize)]
pub(crate) struct LaunchReport {
    schema_version: u32,
    pub pid: u32,
    role: &'static str,
    platform: &'static str,
    abi: &'static str,
    pub sdk_int: u32,
    pub package_id: String,
    engine_version: &'static str,
    pub build_id: String,
    pub project_name: String,
    pub startup_scene: String,
    status: &'static str,
    #[serde(rename = "boot_stage")]
    pub stage: BootStage,
    pub graphics_backend: String,
    pub audio_backend: &'static str,
    pub adapter_name: Option<String>,
    pub is_fallback_adapter: bool,
    pub surface_format: Option<String>,
    pub render_format: Option<String>,
    pub window_origin: [i32; 2],
    pub target_size: [u32; 2],
    pub scale_factor: f64,
    pub safe_area_px: [f32; 4],
    pub rendered_frames: u64,
    pub ui_click_count: u64,
    boot_ms: u64,
    error_code: Option<ErrorCode>,
    failed_asset: Option<String>,
    message: Option<String>,
    #[serde(skip)]
    started: std::time::Instant,
}

#[cfg(target_os = "android")]
impl LaunchReport {
    pub fn new() -> Self {
        let abi = match std::env::consts::ARCH { "aarch64" => "arm64-v8a", other => other };
        Self {
            schema_version: 1, pid: std::process::id(), role: "Player", platform: "android", abi, sdk_int: 0,
            package_id: String::new(), engine_version: me_project::ENGINE_VERSION, build_id: me_project::BUILD_ID.into(),
            project_name: String::new(), startup_scene: String::new(), status: "Booting", stage: BootStage::NativeInit,
            graphics_backend: "None".into(), audio_backend: "None", adapter_name: None, is_fallback_adapter: false,
            surface_format: None, render_format: None, window_origin: [0; 2], target_size: [0; 2],
            scale_factor: 1.0, safe_area_px: [0.0; 4], rendered_frames: 0, ui_click_count: 0, boot_ms: 0,
            error_code: None, failed_asset: None, message: None, started: std::time::Instant::now(),
        }
    }

    pub fn emit(&mut self, status: &'static str) {
        self.status = status;
        self.boot_ms = self.started.elapsed().as_millis() as u64;
        crate::logcat::json("MENGINE_LAUNCH_REPORT", self, status == "Failed");
    }

    pub fn fail(&mut self, error: BootError) {
        if self.status == "Failed" { return; }
        self.stage = error.stage;
        self.error_code = Some(error.code);
        self.failed_asset = error.asset;
        self.message = Some(error.message);
        self.emit("Failed");
    }
}
