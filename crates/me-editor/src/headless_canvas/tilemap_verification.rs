//! Shared CLI dispatch for rectangular Tilemap verification.

use std::path::Path;

pub(super) fn run_if_requested(args: &[String]) -> bool {
    let Some((index, flag)) = args.iter().enumerate().find(|(_, arg)| matches!(arg.as_str(),
        "--verify-tilemap-editor" | "--verify-tilemap-topologies" | "--verify-rule-tile" | super::rule_tile_variant::FLAG | "--verify-animated-tiles")) else { return false };
    assert!(args.iter().any(|arg| arg == "--nographics"), "{flag} requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).unwrap_or_else(|| panic!("{flag} requires an output directory"));
    std::thread::scope(|scope| {
        let job = std::thread::Builder::new().name("tilemap-verification".into()).stack_size(8 * 1024 * 1024);
        let job = job.spawn_scoped(scope, || {
            let output = Path::new(output);
            match flag.as_str() {
                "--verify-tilemap-editor" => super::tilemap::verify(output),
                "--verify-tilemap-topologies" => super::tilemap::topologies::verify(output, args),
                "--verify-rule-tile" => super::rule_tile::verify(output, args),
                super::rule_tile_variant::FLAG => super::rule_tile_variant::verify(output, args),
                "--verify-animated-tiles" => super::animated_tiles::verify(output, args),
                _ => unreachable!(),
            }.map_err(|error| error.to_string())
        }).expect("spawn Tilemap verification");
        match job.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => { eprintln!("{flag}: {error}"); std::process::exit(1); }
            Err(panic) => std::panic::resume_unwind(panic),
        }
    });
    true
}
