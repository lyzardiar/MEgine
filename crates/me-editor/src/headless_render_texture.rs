//! Shared authoring and runtime verification entry.

mod authoring;
mod runtime_suite;

use std::path::PathBuf;

pub(crate) type Result = std::result::Result<(), Box<dyn std::error::Error>>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let position = args.iter().position(|arg| arg == "--verify-camera-render-texture")?;
    let output = args.get(position + 1).filter(|arg| !arg.starts_with("--")).map(PathBuf::from);
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-camera-render-texture requires --nographics".into()); }
        let output = output.ok_or("--verify-camera-render-texture requires an output directory")?;
        std::fs::create_dir_all(&output)?;
        authoring::verify(&output)?;
        if args.iter().any(|arg| arg == "--authoring-only") { return Ok(()); }
        runtime_suite::verify(&output)
    })())
}
