//! Optional, file-coordinated barriers after normal Canvas replay frames.

use super::replay_sample::ReplaySample;
use me_app::App;
use serde::{Deserialize, Serialize};
use std::{collections::{HashSet, VecDeque}, fs, io, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: u32,
    timeout_ms: u64,
    #[serde(default)]
    gates: Vec<Gate>,
    samples: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gate {
    id: String,
    frame: usize,
    #[serde(default)]
    capture: bool,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt<'a> {
    id: &'a str,
    pid: u32,
    frame: usize,
    fixed_step: u64,
    capture: Option<&'a str>,
}

pub(super) struct ReplayControl {
    directory: PathBuf,
    timeout: Duration,
    gates: VecDeque<Gate>,
    sample: Option<ReplaySample>,
}

impl Plan {
    fn validate(&self, frames: usize) -> Result<(), String> {
        if self.schema != 1 { return Err(format!("unsupported Canvas replay control schema {}", self.schema)); }
        if !(1..=120_000).contains(&self.timeout_ms) { return Err("Canvas replay control timeout_ms must be within 1..=120000".into()); }
        if self.gates.is_empty() && self.samples.is_none() { return Err("Canvas replay control requires gates or samples".into()); }
        let mut ids = HashSet::new();
        let mut previous = 0;
        for gate in &self.gates {
            if gate.id.is_empty() || gate.id.len() > 64 || !gate.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return Err(format!("invalid Canvas replay gate ID {:?}", gate.id));
            }
            if !ids.insert(gate.id.to_ascii_lowercase()) { return Err(format!("duplicate Canvas replay gate ID {:?}", gate.id)); }
            if gate.frame <= previous || gate.frame > frames {
                return Err(format!("Canvas replay gate {:?} frame {} must be ordered within 1..={frames}", gate.id, gate.frame));
            }
            previous = gate.frame;
        }
        Ok(())
    }
}

impl ReplayControl {
    pub(super) fn load(path: &Path, frames: usize) -> Result<Self, String> {
        let input = fs::read(path).map_err(|err| format!("read Canvas replay control {}: {err}", path.display()))?;
        let plan: Plan = serde_json::from_slice(&input).map_err(|err| format!("parse Canvas replay control {}: {err}", path.display()))?;
        plan.validate(frames)?;
        let directory = path.with_extension("gates");
        if !plan.gates.is_empty() {
            fs::create_dir(&directory).map_err(|err| format!("create fresh Canvas replay gate directory {}: {err}", directory.display()))?;
        }
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let sample = plan.samples.map(|sample| ReplaySample::load(&parent.join(sample))).transpose()?;
        if let Some(sample) = &sample { sample.validate_frames(frames)?; }
        Ok(Self { directory, timeout: Duration::from_millis(plan.timeout_ms), gates: plan.gates.into(), sample })
    }

    pub(super) fn counter_frame(&self, frame: usize) -> bool { self.sample.as_ref().is_some_and(|sample| sample.counter_frame(frame)) }

    pub(super) fn after_step(&mut self, app: &mut App, frame: usize, fixed_step: u64, counters: Option<serde_json::Value>, capture: impl FnOnce(&mut App, &Path) -> Result<(), String>) -> Result<(), String> {
        if let Some(sample) = &mut self.sample { sample.sample(&mut app.world, frame, fixed_step, counters)?; }
        if !self.gates.front().is_some_and(|gate| gate.frame == frame) { return Ok(()); }
        let gate = self.gates.pop_front().expect("Canvas replay gate matches this frame");
        let basename = format!("gate-{}", gate.id);
        let png = gate.capture.then(|| format!("{basename}.png"));
        if let Some(png) = &png { capture(app, &self.directory.join(png))?; }
        let receipt = Receipt { id: &gate.id, pid: std::process::id(), frame, fixed_step, capture: png.as_deref() };
        publish(&self.directory.join(format!("{basename}.arrived.json")), &receipt)?;
        let release = self.directory.join(format!("{basename}.release.json"));
        wait_for_release(&release, &receipt, self.timeout)?;
        publish(&self.directory.join(format!("{basename}.released.json")), &receipt)
    }

    pub(super) fn queue_exit(self, world: &mut me_ecs::World) -> Result<(), String> {
        if let Some(sample) = self.sample { sample.queue_exit(world)?; }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), String> {
        if let Some(gate) = self.gates.front() { return Err(format!("Canvas replay did not reach gate {:?} at frame {}", gate.id, gate.frame)); }
        if let Some(sample) = &mut self.sample { sample.finish()?; }
        Ok(())
    }
}

fn publish(path: &Path, receipt: &Receipt<'_>) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    let bytes = serde_json::to_vec(receipt).map_err(|err| err.to_string())?;
    fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, path))
        .map_err(|err| format!("publish Canvas replay receipt {}: {err}", path.display()))
}

fn wait_for_release(path: &Path, receipt: &Receipt<'_>, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return Err(format!("Canvas replay gate {:?} timed out at frame {}", receipt.id, receipt.frame)); }
        match fs::read(path) {
            Ok(data) => {
                let release: Receipt<'_> = serde_json::from_slice(&data).map_err(|err| format!("parse Canvas replay release {}: {err}", path.display()))?;
                if &release != receipt { return Err(format!("Canvas replay release {} does not match its arrival", path.display())); }
                return Ok(());
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => thread::sleep(remaining.min(Duration::from_millis(10))),
            Err(err) => return Err(format!("read Canvas replay release {}: {err}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests;
