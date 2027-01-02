//! Startup workers for ordinary headless captures and the shared timeline for fixed-frame GPU reports.
#[cfg(any(test, feature = "qa-harness"))]
mod imp {
use crate::{args::Options, presentation::ProjectEnvironment};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde::Serialize;
use serde_json::{Value, json};
use std::{ffi::OsStr, path::Path, sync::Arc, thread::{self, JoinHandle}, time::Instant};

const STARTUP_MODE: &str = "MENGINE_GPU_PROFILE_STARTUP";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode { Serial, Device, Environment, Both }

impl Mode {
    fn parse(value: Option<&OsStr>) -> Result<Self, String> {
        match value {
            None => Ok(Self::Serial),
            Some(v) if v == "serial" => Ok(Self::Serial),
            Some(v) if v == "device" => Ok(Self::Device),
            Some(v) if v == "environment" => Ok(Self::Environment),
            Some(v) if v == "both" => Ok(Self::Both),
            _ => Err(format!("{STARTUP_MODE} expects serial, device, environment or both")),
        }
    }
}

#[derive(Default)]
pub(crate) struct StartupProfile(Option<Timeline>);

struct Timeline {
    origin: Instant,
    last: Instant,
    mode: Mode,
    requested: bool,
    device: Option<Job<Result<PreparedDevice, String>>>,
    environment: Option<Job<ProjectEnvironment>>,
    fallbacks: Vec<&'static str>,
    stages: Vec<Stage>,
    device_stages: Vec<Stage>,
}

// Dropping a JoinHandle detaches the thread. Drain it on early exits before releasing the project.
struct Job<T>(Option<JoinHandle<(Stage, T)>>);

impl<T: Send + 'static> Job<T> {
    fn spawn(origin: Instant, lane: &'static str, name: &'static str, work: impl FnOnce() -> T + Send + 'static) -> std::io::Result<Self> {
        thread::Builder::new().name(format!("player-{lane}")).spawn(move || {
            let start = Instant::now();
            let value = work();
            (Stage::new(name, lane, origin, start, Instant::now()), value)
        }).map(|handle| Self(Some(handle)))
    }

    fn join(mut self) -> thread::Result<(Stage, T)> { self.0.take().unwrap().join() }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() { let _ = handle.join(); }
    }
}

struct PreparedDevice {
    gpu: Arc<GpuDevice>,
    stages: Vec<Stage>,
}

fn prepare_device(origin: Instant, lane: &'static str, disable_timestamp_query: bool) -> Result<PreparedDevice, String> {
    let config = GpuDeviceConfig { disable_timestamp_query, ..Default::default() };
    let mut stages = Vec::with_capacity(4);
    let mut last = Instant::now();
    let gpu = GpuDevice::new_headless_profiled(config, |name| {
        let now = Instant::now();
        stages.push(Stage::new(name, lane, origin, last, now));
        last = now;
    }).map_err(|error| error.to_string())?;
    Ok(PreparedDevice { gpu, stages })
}

#[derive(Serialize)]
struct Stage {
    name: &'static str,
    lane: &'static str,
    start_ms: f64,
    end_ms: f64,
}

fn ms(origin: Instant, at: Instant) -> f64 { (at - origin).as_secs_f64() * 1000.0 }

impl Stage {
    fn new(name: &'static str, lane: &'static str, origin: Instant, start: Instant, end: Instant) -> Self {
        Self { name, lane, start_ms: ms(origin, start), end_ms: ms(origin, end) }
    }
}

impl Timeline {
    fn worker_or_fallback<T>(&mut self, lane: &'static str, job: std::io::Result<Job<T>>) -> Option<Job<T>> {
        match job {
            Ok(job) => Some(job),
            Err(error) => {
                tracing::warn!(%error, lane, "Startup worker unavailable, preparing synchronously");
                self.fallbacks.push(lane);
                None
            }
        }
    }

    fn mark_at(&mut self, name: &'static str, at: Instant) {
        self.stages.push(Stage::new(name, "main", self.origin, self.last, at));
        self.last = at;
    }
}

impl StartupProfile {
    pub(crate) fn start(options: &Options, origin: Instant) -> Result<Self, String> {
        let (mode, requested) = if options.plain_capture {
            (Mode::Both, false)
        } else if options.gpu_profile_report.is_some() && !options.benchmark_overhead {
            let value = std::env::var_os(STARTUP_MODE);
            (Mode::parse(value.as_deref())?, value.is_some())
        } else { return Ok(Self::default()); };
        Ok(Self(Some(Timeline { origin, last: origin, mode, requested, device: None, environment: None,
            fallbacks: Vec::new(), stages: Vec::with_capacity(32), device_stages: Vec::new() })))
    }

    pub(crate) fn requested(&self) -> bool { self.0.as_ref().is_some_and(|trace| trace.requested) }

    pub(crate) fn mark(&mut self, name: &'static str) {
        if let Some(trace) = &mut self.0 { trace.mark_at(name, Instant::now()); }
    }

    pub(crate) fn launch(&mut self, project: &Path, legacy: bool, disable_timestamp_query: bool) {
        let Some(trace) = &mut self.0 else { return };
        let origin = trace.origin;
        if matches!(trace.mode, Mode::Device | Mode::Both) {
            let job = Job::spawn(origin, "device", "device_init", move || prepare_device(origin, "device", disable_timestamp_query));
            trace.device = trace.worker_or_fallback("device", job);
        }
        if !legacy && matches!(trace.mode, Mode::Environment | Mode::Both) {
            let project = project.to_owned();
            let job = Job::spawn(origin, "environment", "environment_load", move || ProjectEnvironment::load(&project));
            trace.environment = trace.worker_or_fallback("environment", job);
        }
        self.mark("worker_launch");
    }

    pub(crate) fn environment(&mut self, project: &Path) -> ProjectEnvironment {
        if let Some(trace) = &mut self.0 && let Some(job) = trace.environment.take() {
            let result = job.join();
            trace.mark_at("environment_wait", Instant::now());
            if let Ok((stage, prepared)) = result {
                trace.stages.push(stage);
                return prepared;
            }
            tracing::warn!("Environment worker panicked, loading project lighting synchronously");
            trace.fallbacks.push("environment");
        }
        let prepared = ProjectEnvironment::load(project);
        self.mark("environment_load");
        prepared
    }

    pub(crate) fn device(&mut self, disable_timestamp_query: bool) -> Result<Arc<GpuDevice>, String> {
        let Some(trace) = &mut self.0 else {
            return GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query, ..Default::default() }).map_err(|error| error.to_string());
        };
        let prepared = if let Some(job) = trace.device.take() {
            let (stage, result) = job.join().map_err(|_| "GPU initialization worker panicked")?;
            trace.mark_at("device_wait", Instant::now());
            trace.stages.push(stage);
            result?
        } else {
            let result = prepare_device(trace.origin, "main", disable_timestamp_query)?;
            trace.mark_at("device_init", Instant::now());
            result
        };
        trace.device_stages = prepared.stages;
        Ok(prepared.gpu)
    }

    // Serialize after the final fence. Don't charge JSON construction to startup or the frame loop.
    pub(crate) fn report(self, report: &mut Value, loop_start: Instant, completed: Instant) {
        let Some(mut trace) = self.0 else { return };
        trace.mark_at("profile_setup", loop_start);
        report["process_entry_to_gpu_complete_ms"] = json!(ms(trace.origin, completed));
        report["startup"] = json!({
            "schema_version": 1, "mode": trace.mode, "fallbacks": trace.fallbacks, "before_loop_ms": ms(trace.origin, loop_start),
            "stages": trace.stages, "device_stages": trace.device_stages,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn profile() -> StartupProfile {
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.gpu_profile_report = Some("report.json".into());
        StartupProfile::start(&options, Instant::now()).unwrap()
    }

    #[test]
    fn startup_mode_rejects_typos_and_defaults_to_serial() {
        assert_eq!(Mode::parse(None), Ok(Mode::Serial));
        assert_eq!(Mode::parse(Some(OsStr::new("device"))), Ok(Mode::Device));
        assert_eq!(Mode::parse(Some(OsStr::new("environment"))), Ok(Mode::Environment));
        assert_eq!(Mode::parse(Some(OsStr::new("both"))), Ok(Mode::Both));
        assert!(Mode::parse(Some(OsStr::new("devices"))).is_err());
    }

    #[test]
    fn legacy_skips_project_environment_and_does_not_start_a_device_in_environment_mode() {
        let mut profile = profile();
        profile.0.as_mut().unwrap().mode = Mode::Environment;
        profile.launch(Path::new("unused"), true, true);
        let trace = profile.0.unwrap();
        assert!(trace.environment.is_none() && trace.device.is_none());
    }

    #[test]
    fn environment_worker_has_its_own_clock_lane_and_main_wait() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let mut profile = profile();
        profile.0.as_mut().unwrap().mode = Mode::Environment;
        profile.launch(project.path(), false, true);
        profile.mark("renderer");
        let _ = profile.environment(project.path());
        let trace = profile.0.unwrap();
        assert!(trace.environment.is_none() && trace.device.is_none() && trace.fallbacks.is_empty());
        let worker = trace.stages.iter().find(|s| s.lane == "environment").unwrap();
        let wait = trace.stages.iter().find(|s| s.name == "environment_wait").unwrap();
        assert_eq!((worker.name, wait.lane), ("environment_load", "main"));
        assert!(worker.start_ms <= worker.end_ms && worker.end_ms <= wait.end_ms);
        assert_eq!(trace.stages.iter().filter(|s| s.name == "environment_load").count(), 1);
    }

    #[test]
    fn failed_environment_worker_reloads_on_main_and_reports_fallback() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let mut profile = profile();
        let trace = profile.0.as_mut().unwrap();
        trace.environment = Some(Job::spawn(trace.origin, "environment", "environment_load", || panic!("simulated load failure")).unwrap());
        let _ = profile.environment(project.path());
        let trace = profile.0.unwrap();
        assert_eq!(trace.fallbacks, ["environment"]);
        assert!(trace.stages.iter().all(|stage| stage.lane == "main"));
        assert_eq!(trace.stages.last().unwrap().name, "environment_load");
    }

    #[test]
    fn unavailable_worker_falls_back_and_reports_the_lane() {
        let mut profile = profile();
        let trace = profile.0.as_mut().unwrap();
        trace.device = trace.worker_or_fallback("device", Err(std::io::Error::other("thread unavailable")));
        assert!(trace.device.is_none());
        assert_eq!(trace.fallbacks, ["device"]);
    }

    #[test]
    fn worker_error_and_panic_are_not_retried_on_another_device() {
        for panic in [false, true] {
            let mut profile = profile();
            let trace = profile.0.as_mut().unwrap();
            trace.device = Some(Job::spawn(trace.origin, "device", "device_init", move || {
                assert!(!panic, "simulated driver panic");
                Err("unavailable".to_owned())
            }).unwrap());
            let error = profile.device(true).err().unwrap();
            assert_eq!(error, if panic { "GPU initialization worker panicked" } else { "unavailable" });
            assert!(profile.0.unwrap().device.is_none());
        }
    }

    #[test]
    fn early_scene_failure_drains_worker_before_releasing_activity() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut profile = profile();
        let trace = profile.0.as_mut().unwrap();
        trace.device = Some(Job::spawn(trace.origin, "device", "device_init", move || {
            tx.send(()).unwrap();
            Err("secondary error".into())
        }).unwrap());
        drop(profile);
        rx.try_recv().unwrap();
        assert!(matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)));
    }

    #[test]
    fn plain_capture_prepares_both_workers_and_keeps_specialized_modes_serial() {
        let parse = |args: &[&str]| Options::parse(args.iter().copied().map(std::ffi::OsString::from)).unwrap().unwrap();
        let start = |args: &[&str]| StartupProfile::start(&parse(args), Instant::now()).unwrap();
        for args in [
            &["--headless-capture"][..],
            &["--project", "fixture", "--scene", "scene.ron", "--width", "320", "--height", "180", "--frames", "0",
              "--headless-capture", "view.png", "--input-overrides", "input.ron", "--hub-result", "result.json"],
        ] {
            let profile = start(args);
            assert!(!profile.requested());
            assert_eq!(profile.0.unwrap().mode, Mode::Both);
        }
        for args in [
            &["--nographics", "--out", "proof"][..],
            &["--headless-capture", "view.png", "--dark-room"],
            &["--canvas-event-script", "replay.ron", "--headless-capture", "view.png"],
            &["--headless-capture", "view.png", "--frames", "1", "--nav-state-report", "path.ron"],
            &["--width", "2560", "--height", "1440", "--warmup-frames", "1", "--bench-frames", "2", "--headless-capture", "final.png"],
        ] {
            assert!(start(args).0.is_none(), "{args:?}");
        }
    }

    #[test]
    fn windowed_and_overhead_runs_skip_startup_workers() {
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        let origin = Instant::now();
        assert!(StartupProfile::start(&options, origin).unwrap().0.is_none());
        options.gpu_profile_report = Some("report.json".into());
        assert!(StartupProfile::start(&options, origin).unwrap().0.is_some());
        options.benchmark_overhead = true;
        assert!(StartupProfile::start(&options, origin).unwrap().0.is_none());
    }

    #[test]
    fn startup_and_frame_window_share_exact_boundaries() {
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.gpu_profile_report = Some("report.json".into());
        let origin = Instant::now();
        let mut profile = StartupProfile::start(&options, origin).unwrap();
        let at = |us| origin + Duration::from_micros(us);
        profile.0.as_mut().unwrap().mark_at("arguments", at(500));
        profile.0.as_mut().unwrap().mark_at("project", at(1750));
        let mut report = json!({});
        profile.report(&mut report, at(3000), at(12000));
        assert_eq!(report["process_entry_to_gpu_complete_ms"], 12.0);
        let startup = &report["startup"];
        assert_eq!(startup["before_loop_ms"], 3.0);
        let stages = startup["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 3);
        assert_eq!(stages[0]["start_ms"], 0.0);
        assert_eq!(stages[1]["end_ms"], 1.75);
        assert!(stages.windows(2).all(|pair| pair[0]["end_ms"] == pair[1]["start_ms"]));
        assert_eq!(stages[2]["end_ms"], startup["before_loop_ms"]);
    }
}
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use imp::StartupProfile;

#[cfg(not(any(test, feature = "qa-harness")))]
#[derive(Default)]
pub(crate) struct StartupProfile;

#[cfg(not(any(test, feature = "qa-harness")))]
impl StartupProfile {
    pub(crate) fn start(_options: &crate::args::Options, _origin: std::time::Instant) -> Result<Self, String> {
        Ok(Self)
    }

    pub(crate) fn mark(&mut self, _name: &'static str) {}

    pub(crate) fn launch(&mut self, _project: &std::path::Path, _legacy: bool, _disable_timestamp_query: bool) {}

    pub(crate) fn environment(&mut self, project: &std::path::Path) -> crate::presentation::ProjectEnvironment {
        crate::presentation::ProjectEnvironment::load(project)
    }
}
