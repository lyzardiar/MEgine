mod binding;
mod binding_view;
mod cache_backend;
mod cache_view;
mod catalog;
mod cache_tx;
mod cli;
mod diagnostics_view;
mod engine_package;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_ui;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_cache_ui;
mod install;
mod launch_runner;
mod installs_view;
mod input;
mod new_project_modal;
mod offline_install;
mod online;
mod path_fmt;
mod projects_view;
mod renderer;
mod shell;
mod state;
mod templates;
mod window;

use catalog::Store;
use std::{ffi::OsString, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(failure) => {
            cli::emit(&failure);
            ExitCode::from(cli::failure_exit(&failure))
        }
    }
}

fn run() -> Result<ExitCode, launch_runner::Failure> {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let explicit_state = args.first().is_some_and(|arg| arg == "--state-dir");
    let state = if explicit_state {
        if args.len() < 2 || args[1].is_empty() || args[1].to_string_lossy().starts_with("--") {
            return Err(cli::error("--state-dir requires a directory").into());
        }
        let path = PathBuf::from(args.remove(1));
        args.remove(0);
        path
    } else {
        std::env::home_dir().ok_or_else(|| cli::error("cannot resolve user directory; pass --state-dir"))?.join(".mengine")
    };
    let state = std::path::absolute(state).map_err(|err| cli::error(err.to_string()))?;
    let store = Store::new(state);
    if args == ["--help"] || args == ["-h"] {
        println!("{}", cli::USAGE);
        return Ok(ExitCode::SUCCESS);
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if let Some(code) = dispatch_qa(&store, explicit_state, &args)? {
        return Ok(code);
    }
    #[cfg(not(any(test, feature = "qa-harness")))]
    if let Some(flag) = args
        .first()
        .and_then(|arg| arg.to_str())
        .filter(|arg| arg.starts_with("--verify-hub-") || *arg == "ui-selfcheck")
    {
        eprintln!("error: '{flag}' requires building me-hub with `--features qa-harness`");
        return Ok(ExitCode::from(2));
    }
    if args.is_empty() {
        #[cfg(windows)]
        // A windowed invocation does not need its own Windows console.
        unsafe { let _ = windows::Win32::System::Console::FreeConsole(); }
        window::run(store)?;
        return Ok(ExitCode::SUCCESS);
    }
    cli::execute(&store, &args)
}

#[cfg(any(test, feature = "qa-harness"))]
fn dispatch_qa(store: &Store, explicit_state: bool, args: &[OsString]) -> Result<Option<ExitCode>, launch_runner::Failure> {
    if args.first().is_some_and(|arg| arg == "--verify-hub-binding-ui") {
        let invalid = || cli::error("usage: me-hub --state-dir DIR --verify-hub-binding-ui FROM-INSTALL TO-INSTALL OUTPUT-DIR");
        let [_, from, to, output] = args else { return Err(invalid().into()); };
        if !explicit_state || args[1..].iter().any(|arg| arg.is_empty() || arg.to_string_lossy().starts_with("--")) { return Err(invalid().into()); }
        headless_ui::verify_binding(store.clone(), from.as_ref(), to.as_ref(), output.as_ref())?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if args.first().is_some_and(|arg| arg == "--verify-hub-pinning-ui") {
        let invalid = || cli::error("usage: me-hub --state-dir DIR --verify-hub-pinning-ui DIR");
        let [_, output] = args else { return Err(invalid().into()); };
        if !explicit_state || output.is_empty() || output.to_string_lossy().starts_with("--") { return Err(invalid().into()); }
        headless_ui::verify_pinning(store.clone(), std::path::Path::new(output))?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if args.first().is_some_and(|arg| arg == "--verify-hub-cache-ui") {
        let [_, output] = args else { return Err(cli::error("--verify-hub-cache-ui requires an output directory").into()); };
        if output.is_empty() || output.to_string_lossy().starts_with("--") { return Err(cli::error("--verify-hub-cache-ui requires an output directory").into()); }
        headless_cache_ui::verify(store.clone(), std::path::Path::new(output))?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if args.first().is_some_and(|arg| arg == "--verify-hub-offline-ui") {
        let invalid = || cli::error("--verify-hub-offline-ui requires a package path and an output directory");
        let [_, package, output] = args else { return Err(invalid().into()); };
        if [package, output].iter().any(|arg| arg.is_empty() || arg.to_string_lossy().starts_with("--")) { return Err(invalid().into()); }
        headless_ui::verify_offline(store.clone(), std::path::Path::new(package), std::path::Path::new(output))?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if let Some(command) = args.first().and_then(|arg| arg.to_str()).filter(|arg| matches!(*arg, "--verify-hub-ui" | "ui-selfcheck")) {
        let output = match (command, args) {
            ("--verify-hub-ui", [_, output]) if output != "--output-dir" => output,
            ("--verify-hub-ui", [_, flag, output]) if flag == "--output-dir" => output,
            ("ui-selfcheck", [_, flag, output]) if flag == "--out-dir" && !output.to_string_lossy().starts_with("--") => output,
            _ => return Err(cli::error(format!("{command} requires an output directory")).into()),
        };
        headless_ui::verify(store.clone(), std::path::Path::new(output))?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    Ok(None)
}
