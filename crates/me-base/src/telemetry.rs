//! Unified `tracing` logging + `puffin` profiler integration for all MEngine v2 crates.

use std::sync::OnceLock;

#[cfg(not(target_arch = "wasm32"))]
mod file;
#[cfg(not(target_arch = "wasm32"))]
pub use file::{editor_log_path, export_log, player_log_path};

static TELEMETRY_INIT: OnceLock<()> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
pub fn init_application_log(enable_profiler: bool, path: Option<std::path::PathBuf>, console: impl for<'a> tracing_subscriber::fmt::MakeWriter<'a> + Send + Sync + 'static) {
    use tracing_subscriber::{fmt, prelude::*};
    TELEMETRY_INIT.get_or_init(|| {
        let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
        let disk = path.map(|path| fmt::layer().with_ansi(false).without_time().with_level(false).with_writer(file::Log(path)));
        let subscriber = tracing_subscriber::registry().with(filter);
        #[cfg(target_os = "android")]
        let subscriber = subscriber.with(fmt::layer().with_ansi(false).without_time().with_writer(console));
        #[cfg(not(target_os = "android"))]
        let subscriber = subscriber.with(fmt::layer().with_writer(console));
        let _ = subscriber.with(disk).try_init();
    });
    puffin::set_scopes_on(enable_profiler);
}

/// Idempotent engine telemetry initialization (safe to call from tests, CLI, Player, or Editor).
pub fn init_telemetry(enable_profiler: bool) {
    TELEMETRY_INIT.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let filter = tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
            let _ = tracing_subscriber::fmt().with_env_filter(filter).with_target(true).try_init();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO)
                .with_ansi(false).without_time().with_writer(web_console::Console).try_init();
        }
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

#[cfg(target_arch = "wasm32")]
mod web_console {
    use std::io::{self, Write};
    use tracing::{Level, Metadata};
    use tracing_subscriber::fmt::MakeWriter;

    pub(super) struct Console;
    pub(super) struct Line { level: Level, bytes: Vec<u8> }

    impl<'a> MakeWriter<'a> for Console {
        type Writer = Line;
        fn make_writer(&'a self) -> Line { Line { level: Level::INFO, bytes: Vec::new() } }
        fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Line { Line { level: *meta.level(), bytes: Vec::new() } }
    }

    impl Write for Line {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> { self.bytes.write(bytes) }
        fn flush(&mut self) -> io::Result<()> {
            if self.bytes.is_empty() { return Ok(()); }
            let text = String::from_utf8_lossy(&self.bytes).trim_end().into();
            match self.level {
                Level::ERROR => web_sys::console::error_1(&text),
                Level::WARN => web_sys::console::warn_1(&text),
                Level::INFO => web_sys::console::info_1(&text),
                _ => web_sys::console::debug_1(&text),
            }
            self.bytes.clear();
            Ok(())
        }
    }

    impl Drop for Line {
        fn drop(&mut self) { let _ = self.flush(); }
    }
}
