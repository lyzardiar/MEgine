//! Locked host tooling for the browser Player and its JavaScript bindings.

use crate::web_build::{Profile, WebBuildError};
use std::{env, fs, io::Read, path::{Path, PathBuf}, process::{Command, Output}};

const TARGET: &str = "wasm32-unknown-unknown";
const BINDGEN: &str = "wasm-bindgen 0.2.130";
pub(crate) const BINDINGS_JS: &str = "pkg/me_web_player.js";
pub(crate) const BINDINGS_WASM: &str = "pkg/me_web_player_bg.wasm";

pub(crate) struct WebToolchain {
    root: PathBuf,
    target: PathBuf,
    bindgen: PathBuf,
}

impl WebToolchain {
    pub(crate) fn probe() -> Result<Self, WebBuildError> {
        let workspace = || WebBuildError::new(4, "EngineWorkspaceNotFound", "me-web-player workspace is unavailable",
            "Set ME_ENGINE_ROOT to an integrated MEngine workspace.");
        let root = env::var_os("ME_ENGINE_ROOT").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let root = root.canonicalize().map_err(|_| workspace())?;
        if !root.join("crates/me-web-player/Cargo.toml").is_file() { return Err(workspace()); }

        let rust_missing = |message: String| WebBuildError::new(4, "WebToolchainRustcMissing", message,
            "Install the Rust 1.100.1 toolchain through rustup.");
        let rustc = query(Command::new("rustc").arg("--version")).map_err(&rust_missing)?;
        query(Command::new("cargo").arg("--version")).map_err(&rust_missing)?;
        let version = rustc.split_whitespace().nth(1).and_then(|version| {
            let mut parts = version.split('.');
            Some((parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?))
        });
        if version.is_none_or(|version| version < (1, 100, 1)) {
            return Err(WebBuildError::new(4, "WebToolchainVersionMismatch", rustc, "Use Rust 1.100.1 or later."));
        }
        let no_target = |message: String| WebBuildError::new(4, "WebTargetNotInstalled", message, "Run rustup target add wasm32-unknown-unknown.");
        let lib = query(Command::new("rustc").args(["--print", "target-libdir", "--target", TARGET])).map_err(&no_target)?;
        if !fs::read_dir(&lib).ok().is_some_and(|entries| entries.flatten().any(|entry| {
            let name = entry.file_name();
            name.to_str().is_some_and(|name| name.starts_with("libcore-") && name.ends_with(".rlib"))
        })) { return Err(no_target(lib)); }

        let target = env::var_os("CARGO_TARGET_DIR").map(|dir| root.join(dir)).unwrap_or_else(|| root.join("target"));
        let bindgen = env::var_os("ME_WASM_BINDGEN_BIN").map(PathBuf::from).unwrap_or_else(|| {
            let cached = target.join(TARGET).join("tools/wasm-bindgen-0.2.130").join(format!("wasm-bindgen{}", env::consts::EXE_SUFFIX));
            if cached.is_file() { cached } else { PathBuf::from("wasm-bindgen") }
        });
        let version = query(Command::new(&bindgen).arg("--version"))
            .map_err(|message| WebBuildError::new(4, "WasmBindgenCliMissing", message, "Install wasm-bindgen-cli 0.2.130 or set ME_WASM_BINDGEN_BIN."))?;
        if version != BINDGEN {
            return Err(WebBuildError::new(4, "WasmBindgenVersionMismatch", version, "Use wasm-bindgen-cli exactly 0.2.130."));
        }
        Ok(Self { root, target, bindgen })
    }

    pub(crate) fn compile(&self, profile: Profile) -> Result<PathBuf, WebBuildError> {
        let mut cargo = Command::new("cargo");
        cargo.current_dir(&self.root).args(["build", "-p", "me-web-player", "--lib", "--target", TARGET, "--locked", "--message-format=short", "-q"]);
        if profile == Profile::Release { cargo.arg("--release"); }
        let failed = |message: String| WebBuildError::new(5, "WasmCargoBuildFailed", message, "Check the me-web-player compiler diagnostics and the Web target dependencies.");
        let output = cargo.output().map_err(|error| failed(error.to_string()))?;
        if !output.status.success() { return Err(failed(diagnostic(output))); }
        let artifact = self.target.join(TARGET).join(profile.name()).join("me_web_player.wasm");
        if !artifact.is_file() { return Err(failed(format!("missing {}", artifact.display()))); }
        Ok(artifact)
    }

    pub(crate) fn bindings(&self, artifact: &Path, out: &Path, profile: Profile) -> Result<(), WebBuildError> {
        let failed = |message: String| WebBuildError::new(5, "WasmBindgenExecFailed", message, "Check the locked wasm-bindgen CLI and use --debug to inspect the exports.");
        let pkg = out.join("pkg");
        fs::create_dir_all(&pkg).map_err(|error| failed(error.to_string()))?;
        let mut command = Command::new(&self.bindgen);
        command.arg(artifact).args(["--target", "web", "--out-name", "me_web_player", "--no-typescript", "--out-dir"]).arg(&pkg);
        // Keep the Web name section in debug, without shipping Cargo's DWARF sections.
        if profile == Profile::Release { command.args(["--remove-name-section", "--remove-producers-section"]); }
        let output = command.output().map_err(|error| failed(error.to_string()))?;
        if !output.status.success() { return Err(failed(diagnostic(output))); }
        let mut wasm_header = [0; 8];
        fs::File::open(out.join(BINDINGS_WASM)).and_then(|mut file| file.read_exact(&mut wasm_header))
            .map_err(|error| failed(error.to_string()))?;
        let js = fs::read_to_string(out.join(BINDINGS_JS)).map_err(|error| failed(error.to_string()))?;
        let expected = ["boot_web_player", "WebBundleBuilder", "verify_raw_blake3", "verify_and_mount_deferred_file"];
        if &wasm_header != b"\0asm\x01\0\0\0" || expected.iter().any(|name| !js.contains(name)) {
            return Err(failed("binding output is missing the production Web Player ABI".into()));
        }
        if fs::read_dir(&pkg).map_err(|error| failed(error.to_string()))?.count() != 2 {
            return Err(failed("expected self-contained binding JavaScript and Wasm".into()));
        }
        Ok(())
    }
}

fn query(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|error| error.to_string())?;
    if !output.status.success() { return Err(diagnostic(output)); }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn diagnostic(output: Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.trim().is_empty() { output.status.to_string() } else { stderr.trim().to_owned() }
}
