mod cache_backend;
mod cache_view;
mod catalog;
mod cache_tx;
mod cli;
mod diagnostics_view;
mod engine_package;
mod headless_ui;
mod headless_cache_ui;
mod install;
mod launch_runner;
mod installs_view;
mod input;
mod new_project_modal;
mod offline_install;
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
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            cli::emit(&failure);
            ExitCode::from(cli::failure_exit(&failure))
        }
    }
}

fn run() -> Result<(), launch_runner::Failure> {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let state = if args.first().is_some_and(|arg| arg == "--state-dir") {
        if args.len() < 2 || args[1].to_string_lossy().starts_with("--") {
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
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "--verify-hub-cache-ui") {
        let [_, output] = args.as_slice() else { return Err(cli::error("--verify-hub-cache-ui requires an output directory").into()); };
        if output.is_empty() || output.to_string_lossy().starts_with("--") { return Err(cli::error("--verify-hub-cache-ui requires an output directory").into()); }
        return headless_cache_ui::verify(store, std::path::Path::new(output));
    }
    if let Some(command) = args.first().and_then(|arg| arg.to_str()).filter(|arg| matches!(*arg, "--verify-hub-ui" | "ui-selfcheck")) {
        let output = match (command, args.as_slice()) {
            ("--verify-hub-ui", [_, output]) if output != "--output-dir" => output,
            ("--verify-hub-ui", [_, flag, output]) if flag == "--output-dir" => output,
            ("ui-selfcheck", [_, flag, output]) if flag == "--out-dir" && !output.to_string_lossy().starts_with("--") => output,
            _ => return Err(cli::error(format!("{command} requires an output directory")).into()),
        };
        return headless_ui::verify(store, std::path::Path::new(output)).map_err(Into::into);
    }
    if args.is_empty() {
        #[cfg(windows)]
        // A windowed invocation does not need its own Windows console.
        unsafe { let _ = windows::Win32::System::Console::FreeConsole(); }
        return window::run(store).map_err(Into::into);
    }
    cli::execute(&store, &args)
}
