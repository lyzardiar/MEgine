//! Startup timeline for standalone, fixed-frame GPU reports. All lanes share the process clock.
use crate::args::Options;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde::Serialize;
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

#[derive(Default)]
pub(crate) struct StartupProfile(Option<Timeline>);

struct Timeline {
    origin: Instant,
    last: Instant,
    stages: Vec<Stage>,
    device_stages: Vec<Stage>,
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
    fn mark_at(&mut self, name: &'static str, at: Instant) {
        self.stages.push(Stage::new(name, "main", self.origin, self.last, at));
        self.last = at;
    }
}

impl StartupProfile {
    pub(crate) fn start(options: &Options, origin: Instant) -> Self {
        if options.gpu_profile_report.is_none() || options.benchmark_overhead { return Self::default(); }
        Self(Some(Timeline { origin, last: origin, stages: Vec::with_capacity(32), device_stages: Vec::new() }))
    }

    pub(crate) fn mark(&mut self, name: &'static str) {
        if let Some(trace) = &mut self.0 { trace.mark_at(name, Instant::now()); }
    }

    pub(crate) fn device(&mut self, disable_timestamp_query: bool) -> Result<Arc<GpuDevice>, String> {
        let trace = self.0.as_mut().expect("continuous GPU report");
        let config = GpuDeviceConfig { disable_timestamp_query, ..Default::default() };
        let mut last = trace.last;
        let gpu = GpuDevice::new_headless_profiled(config, |name| {
            let now = Instant::now();
            trace.device_stages.push(Stage::new(name, "main", trace.origin, last, now));
            last = now;
        }).map_err(|error| format!("initialize GPU profiler device: {error}"))?;
        self.mark("device_init");
        Ok(gpu)
    }

    // Serialize after the final fence. Don't charge JSON construction to startup or the frame loop.
    pub(crate) fn report(self, report: &mut Value, loop_start: Instant, completed: Instant) {
        let Some(mut trace) = self.0 else { return };
        trace.mark_at("profile_setup", loop_start);
        report["process_entry_to_gpu_complete_ms"] = json!(ms(trace.origin, completed));
        report["startup"] = json!({
            "schema_version": 1, "mode": "serial", "before_loop_ms": ms(trace.origin, loop_start),
            "stages": trace.stages, "device_stages": trace.device_stages,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_continuous_gpu_reports_collect_startup() {
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        let origin = Instant::now();
        assert!(StartupProfile::start(&options, origin).0.is_none());
        options.gpu_profile_report = Some("report.json".into());
        assert!(StartupProfile::start(&options, origin).0.is_some());
        options.benchmark_overhead = true;
        assert!(StartupProfile::start(&options, origin).0.is_none());
    }

    #[test]
    fn startup_and_frame_window_share_exact_boundaries() {
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.gpu_profile_report = Some("report.json".into());
        let origin = Instant::now();
        let mut profile = StartupProfile::start(&options, origin);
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
