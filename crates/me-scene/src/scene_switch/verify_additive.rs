use super::verify::{self, Result, check};
use me_app::App;
use me_project::Project;
use serde_json::{Value, json};
use std::{fs, path::Path};

mod fixture;
mod flow;
mod observe;
#[cfg(test)]
mod tests;

pub use fixture::{MAIN, prepare};

/// Adapter for the real Editor or Player frame boundary and renderer.
pub trait Host {
    fn app(&mut self) -> &mut App;
    /// Advance the real host, optionally failing its staged preflight. Runtime
    /// scene diagnostics belong to the app. Label the injected diagnostic with
    /// "injected" and return Err for a host/driver failure.
    fn step(&mut self, inject_preflight_failure: bool) -> Result<()>;
    /// Serialize the active renderer's resident_sprite_slots() as [[slot, generation], ...].
    fn residency(&mut self) -> Result<Value>;
    /// Editor returns {"editBefore": {...}, "editAfter": {...}}. Capture editBefore
    /// before Play, and editAfter after Stop. Both contain document (project-relative),
    /// dirty, selected (stable edit selection), undoDepth, redoDepth and snapshot
    /// (serialized edit state or its digest). Player returns None.
    fn stop(&mut self) -> Result<Option<Value>>;
}

/// Run on a started host, and write the completed steps even if a check fails.
pub fn run(host: &mut impl Host, role: &str, project: &Project, output: &Path) -> Result<()> {
    fs::create_dir_all(output)?;
    let mut report = observe::Report::new(host);
    let result = flow::run(&mut report, role, project);
    if let Err(error) = &result {
        report.record_setup_failure(error.as_ref());
    }
    fs::write(output.join("verification.json"), serde_json::to_vec_pretty(&json!({
        "schemaVersion": 1, "host": role, "passed": result.is_ok(), "steps": report.steps,
    }))?)?;
    result
}
