use super::{Options, error};
use crate::{cache_backend::{self, Action, REBUILD_TIMEOUT, Request}, catalog::Store, launch_runner::Failure};
use std::{ffi::OsString, path::PathBuf, sync::atomic::AtomicBool, time::Duration};

#[derive(Debug, Eq, PartialEq)]
enum Command { Inspect(PathBuf), Write(Request) }

fn parse(command: &str, args: &[OsString]) -> me_project::Result<Command> {
    let (root, flags) = args.split_first().filter(|(root, _)| !root.is_empty() && !root.to_string_lossy().starts_with("--"))
        .ok_or_else(|| error("missing project directory"))?;
    let root = PathBuf::from(root);
    let (action, options) = match command {
        "cache-inspect" => { Options::parse(flags, &[], &[])?; return Ok(Command::Inspect(root)); }
        "cache-clean" => (Action::Clean, Options::parse(flags, &[], &["--clear-readonly"])?),
        "cache-rebuild" => (Action::Rebuild, Options::parse(flags, &["--engine", "--timeout-ms"], &["--clear-readonly"])?),
        "cache-recover" => {
            let options = Options::parse(flags, &["--action"], &["--clear-readonly"])?;
            let action = match options.required("--action")?.to_str() {
                Some("rollback") => Action::Rollback,
                Some("purge") => Action::Purge,
                _ => return Err(error("--action requires rollback or purge")),
            };
            (action, options)
        }
        _ => return Err(error("unknown cache command")),
    };
    let timeout = options.get("--timeout-ms").map(|raw| {
        raw.to_str().and_then(|text| text.parse::<u64>().ok()).filter(|ms| (1..=3_600_000).contains(ms))
            .map(Duration::from_millis).ok_or_else(|| error("--timeout-ms requires 1..=3600000"))
    }).transpose()?.unwrap_or(REBUILD_TIMEOUT);
    if options.get("--engine").is_some_and(std::ffi::OsStr::is_empty) { return Err(error("--engine requires a directory")); }
    Ok(Command::Write(Request { root, action, engine: options.get("--engine").map(PathBuf::from),
        clear_readonly: options.present("--clear-readonly"), timeout }))
}

pub(super) fn execute(store: &Store, command: &str, args: &[OsString]) -> Result<(), Failure> {
    let command = parse(command, args)?;
    let backend = cache_backend::BACKEND;
    let output = match command {
        Command::Inspect(root) => (backend.inspect)(&root)?.ron,
        Command::Write(request) => (backend.run)(store, &request, &AtomicBool::new(false), &|_| {})?.ron,
    };
    println!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> { items.iter().map(OsString::from).collect() }

    #[test]
    fn cache_cli_grammar_and_exit_codes() {
        let root = "含空格 工程";
        assert_eq!(parse("cache-inspect", &args(&[root])).unwrap(), Command::Inspect(root.into()));
        for (command, action, flags) in [
            ("cache-clean", Action::Clean, vec!["--clear-readonly"]),
            ("cache-rebuild", Action::Rebuild, vec!["--engine", "C:/匹配 安装", "--timeout-ms", "3600000"]),
            ("cache-recover", Action::Rollback, vec!["--action", "rollback"]),
            ("cache-recover", Action::Purge, vec!["--action", "purge"]),
        ] {
            let mut input = vec![OsString::from(root)];
            input.extend(args(&flags));
            let Command::Write(request) = parse(command, &input).unwrap() else { panic!("expected write action"); };
            assert_eq!((request.root, request.action, request.clear_readonly), (root.into(), action, action == Action::Clean));
            assert_eq!(request.timeout, if action == Action::Rebuild { Duration::from_secs(3600) } else { REBUILD_TIMEOUT });
        }
        for (command, input) in [
            ("cache-inspect", vec![]), ("cache-inspect", vec!["--clear-readonly"]), ("cache-inspect", vec![root, "--clear-readonly"]),
            ("cache-clean", vec![root, "--clear-readonly", "--clear-readonly"]), ("cache-clean", vec![root, "--engine", "install"]),
            ("cache-recover", vec![root]), ("cache-recover", vec![root, "--action", "restore"]),
            ("cache-rebuild", vec![root, "--timeout-ms", "0"]), ("cache-rebuild", vec![root, "--timeout-ms", "3600001"]),
            ("cache-rebuild", vec![root, "--engine", "--clear-readonly"]),
        ] { assert_eq!(super::super::failure_exit(&parse(command, &args(&input)).unwrap_err().into()), 2); }
        for (code, exit) in [("ReparsePointBlocked", 3), ("ReadOnlyBlocked", 3), ("QuarantinePending", 3), ("SelectEngine", 4),
            ("EngineIdentityMismatch", 4), ("CacheInUse", 5), ("RebuildFailedRestored", 5), ("CacheIoFailed", 5)]
        { assert_eq!(super::super::failure_exit(&me_project::ProjectError::new(code, "test").into()), exit); }
    }
}
