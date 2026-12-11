//! Fixed-step fixture operations and telemetry for the production audio capture.

use super::{MOCK_SAMPLE_RATE, STEP_FRAMES};
use crate::create_output_parent;
use me_ecs::{Entity, World};
use me_project::StagingDir;
use me_scene::spatial_audio_replay::{Replay, VERSION, WINDOW};
use std::{fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

pub(super) struct CaptureTrace {
    replay: Replay,
    output: PathBuf,
}

impl CaptureTrace {
    pub(super) fn load(input: &Path, output: &Path, steps: u32) -> Result<Self, String> {
        Ok(Self { replay: Replay::load(input, steps)?, output: output.into() })
    }

    pub(super) fn begin(self, world: &mut World) -> Result<TraceWriter, String> {
        let sources = self.replay.bind_sources(world)?;
        let report = StagedReport::new(self.output)?;
        let mut writer = BufWriter::new(fs::File::create(report.temporary()).map_err(|error| report.error(error))?);
        write!(writer, "{{\"version\":{VERSION},\"step_hz\":60,\"sample_rate\":{MOCK_SAMPLE_RATE},\"frames_per_step\":{STEP_FRAMES},\"window\":[{},{}],\"steps\":[", WINDOW.start, WINDOW.end)
            .map_err(|error| report.error(error))?;
        Ok(TraceWriter { sources, replay: self.replay, report, writer })
    }
}

pub(super) struct StagedReport {
    stage: StagingDir,
    output: PathBuf,
}

impl StagedReport {
    pub(super) fn new(output: PathBuf) -> Result<Self, String> {
        create_output_parent(&output)?;
        let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
        Ok(Self { stage, output })
    }

    pub(super) fn temporary(&self) -> PathBuf { self.stage.path().join("capture.json") }
    pub(super) fn error(&self, error: impl std::fmt::Display) -> String { format!("write {}: {error}", self.output.display()) }
    pub(super) fn publish(self) -> Result<(), String> { fs::rename(self.temporary(), &self.output).map_err(|error| self.error(error)) }
}

pub(super) struct TraceWriter {
    sources: Vec<(u64, Entity)>,
    replay: Replay,
    report: StagedReport,
    writer: BufWriter<fs::File>,
}

impl TraceWriter {
    pub(super) fn apply(&self, world: &mut World, step: u32) -> Result<(), String> { self.replay.apply(world, step) }

    pub(super) fn record(&mut self, world: &World, step: u32, pcm: &[f32]) -> Result<(), String> {
        let trace = self.replay.observe(world, &self.sources, step, pcm);
        self.writer.write_all(if step == 1 { b"\n" } else { b",\n" }).map_err(|error| self.report.error(error))?;
        serde_json::to_writer(&mut self.writer, &trace).map_err(|error| self.report.error(error))
    }

    pub(super) fn finish(mut self) -> Result<StagedReport, String> {
        self.writer.write_all(b"\n]}\n").and_then(|()| self.writer.flush()).map_err(|error| self.report.error(error))?;
        Ok(self.report)
    }
}
