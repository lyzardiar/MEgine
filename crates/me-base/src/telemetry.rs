//! Unified `tracing` logging + `puffin` profiler integration for all MEngine v2 crates.

use std::sync::OnceLock;

static TELEMETRY_INIT: OnceLock<()> = OnceLock::new();

/// Idempotent engine telemetry initialization (safe to call from tests, CLI, Player, or Editor).
pub fn init_telemetry(enable_profiler: bool) {
    TELEMETRY_INIT.get_or_init(|| {
        let filter = tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(true)
            .try_init();
    });
    puffin::set_scopes_on(enable_profiler);
}

#[inline]
pub fn new_profiler_frame() {
    puffin::GlobalProfiler::lock().new_frame();
}

#[macro_export]
macro_rules! profile_scope {
    ($name:expr) => {
        $crate::telemetry::puffin::profile_scope!($name);
    };
    ($name:expr, $data:expr) => {
        $crate::telemetry::puffin::profile_scope!($name, $data);
    };
}

#[macro_export]
macro_rules! profile_function {
    () => {
        $crate::telemetry::puffin::profile_function!();
    };
}

pub use puffin;
