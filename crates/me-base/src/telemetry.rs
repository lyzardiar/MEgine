//! Unified `tracing` logging + `puffin` profiler integration for all MEngine v2 crates.

use std::sync::OnceLock;

static TELEMETRY_INIT: OnceLock<()> = OnceLock::new();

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
