use super::{Action, Diagnostic, Report};
use me_script::{RawJsSourceLoader, ScriptError};
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, Weak}, thread, time::{Duration, Instant}};

#[derive(serde::Serialize)]
pub(super) struct Draft {
    pub path: String,
    pub text: String,
}

#[derive(serde::Serialize)]
pub(super) struct Request {
    pub action: Action,
    pub entry: String,
    pub assets: String,
    pub caret: usize,
    pub rename: String,
    pub overlays: Vec<Draft>,
    #[serde(skip)]
    pub dirty: bool,
}

const COMPILER: &str = "node_modules/typescript/lib/typescript.js";

fn node_path(root: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "node.exe" } else { "node" };
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|path| path.is_absolute())
        .find_map(|path| path.join(name).canonicalize().ok().filter(|path| !path.starts_with(root) && path.is_file()))
}

pub(super) fn runtime(root: &Path) -> Result<(PathBuf, PathBuf), &'static str> {
    let compiler = root.join(COMPILER).canonicalize().ok().filter(|path| path.starts_with(root) && path.is_file()).ok_or("Project TypeScript compiler unavailable")?;
    Ok((node_path(root).ok_or("Node.js unavailable")?, compiler))
}

pub(super) fn run(root: &Path, request: Arc<Request>, lifetime: Weak<()>) -> Result<Report, String> {
    if lifetime.strong_count() == 0 { return Err("Query cancelled".into()); }
    let root = root.canonicalize().map_err(|error| format!("TypeScript project unavailable · {error}"))?;
    let (node, compiler) = match runtime(&root) {
        Ok(runtime) => runtime,
        Err(reason) if request.action == Action::Diagnostics => return Ok(syntax_check(&root, &request, reason)),
        Err(reason) => return Err(format!("{reason} · Project language tools unavailable")),
    };
    let project = me_project::cache_paths::to_display_path(&root);
    let mut command = Command::new(node);
    command.current_dir(&project).arg("-e").arg(include_str!("../diagnostics.cjs")).arg("--").arg(me_project::cache_paths::to_display_path(&compiler)).arg(&project)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    for key in ["NODE_OPTIONS", "NODE_PATH", "NODE_V8_COVERAGE", "NODE_COMPILE_CACHE", "NODE_REDIRECT_WARNINGS"] { command.env_remove(key); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| format!("Could not start TypeScript · {error}"))?;
    let stdin = child.stdin.take().expect("piped TypeScript input");
    let stdout = child.stdout.take().expect("piped TypeScript output");
    // A process that stops reading must not hold the timeout loop hostage.
    let writer = thread::spawn(move || {
        let mut stream = std::io::BufWriter::new(stdin);
        serde_json::to_writer(&mut stream, request.as_ref()).map_err(|error| error.to_string())?;
        stream.flush().map_err(|error| error.to_string())
    });
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes).map(|_| bytes)
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("TypeScript process failed · {status}")),
            Ok(None) if lifetime.strong_count() > 0 && Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                if lifetime.strong_count() == 0 { return Err("Query cancelled".into()); }
                return Err("TypeScript did not finish within 60 seconds".into());
            }
        }
    }
    writer.join().map_err(|_| "Could not send TypeScript inputs")??;
    let bytes = reader.join().map_err(|_| "Could not read TypeScript output")?.map_err(|error| error.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 { return Err("TypeScript output exceeds 2 MiB".into()); }
    serde_json::from_slice(&bytes).map_err(|error| format!("Invalid TypeScript output · {error}"))
}

fn syntax_check(root: &Path, request: &Request, reason: &str) -> Report {
    let path = request.entry.as_str();
    if request.dirty || !path.to_ascii_lowercase().ends_with(".ts") || !me_asset::is_script_asset(Path::new(path)) {
        return Report { limited: Some(format!("{reason} · Only saved TypeScript syntax can be checked")), ..Report::default() };
    }
    let result = RawJsSourceLoader::new(root).and_then(|loader| loader.check_typescript_syntax(path));
    let diagnostics: Vec<_> = result.err().map(|error| {
        let location = if let ScriptError::Fault(fault) = &error { fault.location.as_ref() } else { None };
        Diagnostic { message: error.to_string(), path: Some(location.map_or(path, |loc| &loc.script_path).into()), line: location.map(|loc| loc.line), column: location.map(|loc| loc.col), ..Diagnostic::default() }
    }).into_iter().collect();
    let versions = request.overlays.iter().filter(|draft| draft.path == path).map(|draft| (draft.path.clone(), super::edits::version(&draft.text))).collect();
    Report { total: diagnostics.len(), diagnostics, versions, limited: Some(format!("Syntax only · {reason}")) }
}
