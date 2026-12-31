use crate::ScriptFault;
use me_ecs::World;

/// Command record stride in bytes: 8B `PodCommandHeader` + 56B `SetTransformCommand` = 64B.
pub const TRANSFORM_CMD_STRIDE_BYTES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    #[error(transparent)]
    Fault(#[from] ScriptFault),
    #[cfg_attr(target_arch = "wasm32", error("JavaScript runtime error: {0}"))]
    #[cfg_attr(not(target_arch = "wasm32"), error("QuickJS runtime error: {0}"))]
    Js(String),
    #[error("missing script entry point `{0}`")]
    MissingEntryPoint(&'static str),
    #[error("invalid command ring writeback length {written} (capacity {capacity})")]
    InvalidCommandLength { written: usize, capacity: usize },
    #[error("POD command decode failed: {0}")]
    PodFrame(#[from] me_base::PodFrameError),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScriptTickMetrics {
    pub entity_count: usize,
    pub pack_us: f64,
    pub js_exec_us: f64,
    pub commit_us: f64,
    pub total_us: f64,
    pub command_bytes: usize,
    pub commands_applied: usize,
}

/// Observed QuickJS allocator and object counts for the running script host.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QuickJsMemorySample {
    /// Initialized root and published reload runtimes.
    pub runtime_count: usize,
    /// Bytes currently tracked by the QuickJS allocators.
    pub allocated_bytes: u64,
    /// Largest sampled total since Play started or a reload committed.
    pub peak_allocated_bytes: u64,
    /// JavaScript objects counted by QuickJS.
    pub object_count: u64,
}

/// Shared contract for desktop and browser script runtimes.
pub trait ScriptVm {
    fn backend_name(&self) -> &'static str;
    fn load_module(&mut self, source: &str) -> Result<(), ScriptError>;
    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError>;
    fn tick_batch_transforms(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError>;
    fn tick_per_entity_callback(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError>;
}
