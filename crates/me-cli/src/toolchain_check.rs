//! Locked host tooling for the browser Player and its JavaScript bindings.

use crate::web_build::{Profile, WasmOptLevel, WebOptLevel, WebBuildError};
use std::{env, fs, io::Read, path::{Path, PathBuf}, process::{Command, Output}};

const TARGET: &str = "wasm32-unknown-unknown";
const BINDGEN: &str = "wasm-bindgen 0.2.130";
pub(crate) const BINDINGS_JS: &str = "pkg/me_web_player.js";
pub(crate) const BINDINGS_WASM: &str = "pkg/me_web_player_bg.wasm";

pub(crate) struct WebToolchain {
    root: PathBuf,
    target: PathBuf,
    bindgen: PathBuf,
    wasm_opt: Option<PathBuf>,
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
        let wasm_opt = discover_wasm_opt(&target);
        Ok(Self { root, target, bindgen, wasm_opt })
    }

    pub(crate) fn compile(&self, profile: Profile, opt_level: WebOptLevel, features: Option<&[String]>) -> Result<PathBuf, WebBuildError> {
        self.compile_package("me-web-player", "me_web_player.wasm", profile, opt_level, features)
    }

    pub(crate) fn compile_package(&self, package: &str, artifact_name: &str, profile: Profile, opt_level: WebOptLevel, features: Option<&[String]>) -> Result<PathBuf, WebBuildError> {
        let mut cargo = Command::new("cargo");
        cargo.current_dir(&self.root).args(["build", "-p", package, "--lib", "--target", TARGET, "--locked", "--message-format=short", "-q"]);
        let profile_dir = match profile {
            Profile::Debug => "debug",
            Profile::Release => {
                let cargo_profile = opt_level.cargo_profile();
                cargo.args(["--profile", cargo_profile]);
                cargo_profile
            }
        };
        let mut feature_args: Vec<String> = features.map(|list| list.to_vec()).unwrap_or_default();
        if profile == Profile::Debug && package == "me-web-player" && !feature_args.iter().any(|f| f == "ron-format") {
            feature_args.push("ron-format".into());
        }
        if features.is_some() {
            cargo.arg("--no-default-features");
        }
        if !feature_args.is_empty() {
            cargo.args(["--features", &feature_args.join(",")]);
        }
        let failed = |message: String| WebBuildError::new(5, "WasmCargoBuildFailed", message, "Check the Web player compiler diagnostics and target dependencies.");
        let output = cargo.output().map_err(|error| failed(error.to_string()))?;
        if !output.status.success() { return Err(failed(diagnostic(output))); }
        let artifact = self.target.join(TARGET).join(profile_dir).join(artifact_name);
        if !artifact.is_file() { return Err(failed(format!("missing {}", artifact.display()))); }
        Ok(artifact)
    }

    pub(crate) fn bindings(&self, artifact: &Path, out: &Path, profile: Profile, wasm_opt: WasmOptLevel) -> Result<Option<&'static str>, WebBuildError> {
        self.bindings_for(artifact, out, "me_web_player", BINDINGS_JS, BINDINGS_WASM,
            &["boot_web_player", "WebBundleBuilder", "verify_raw_blake3", "verify_and_mount_deferred_file"], profile, wasm_opt)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bindings_for(&self, artifact: &Path, out: &Path, out_name: &str, js_rel: &str, wasm_rel: &str,
        expected_exports: &[&str], profile: Profile, wasm_opt: WasmOptLevel) -> Result<Option<&'static str>, WebBuildError> {
        let failed = |message: String| WebBuildError::new(5, "WasmBindgenExecFailed", message, "Check the locked wasm-bindgen CLI and use --debug to inspect the exports.");
        let pkg = out.join("pkg");
        fs::create_dir_all(&pkg).map_err(|error| failed(error.to_string()))?;
        let mut command = Command::new(&self.bindgen);
        command.arg(artifact).args(["--target", "web", "--out-name", out_name, "--no-typescript", "--out-dir"]).arg(&pkg);
        // Keep the Web name section in debug, without shipping Cargo's DWARF sections.
        if profile == Profile::Release { command.args(["--remove-name-section", "--remove-producers-section"]); }
        let output = command.output().map_err(|error| failed(error.to_string()))?;
        if !output.status.success() { return Err(failed(diagnostic(output))); }
        let applied_opt = self.optimize_wasm(&out.join(wasm_rel), profile, wasm_opt)?;
        let mut wasm_header = [0; 8];
        fs::File::open(out.join(wasm_rel)).and_then(|mut file| file.read_exact(&mut wasm_header))
            .map_err(|error| failed(error.to_string()))?;
        let js = fs::read_to_string(out.join(js_rel)).map_err(|error| failed(error.to_string()))?;
        if &wasm_header != b"\0asm\x01\0\0\0" || expected_exports.iter().any(|name| !js.contains(name)) {
            return Err(failed("binding output is missing the required Web ABI".into()));
        }
        if fs::read_dir(&pkg).map_err(|error| failed(error.to_string()))?.count() != 2 {
            return Err(failed("expected self-contained binding JavaScript and Wasm".into()));
        }
        Ok(applied_opt)
    }

    fn optimize_wasm(&self, wasm_path: &Path, profile: Profile, level: WasmOptLevel) -> Result<Option<&'static str>, WebBuildError> {
        let Some(flag) = level.effective_flag(profile) else { return Ok(None); };
        let Some(bin) = &self.wasm_opt else {
            if level.is_explicit() {
                return Err(WebBuildError::new(4, "WasmOptMissing", "wasm-opt binary not found",
                    "Install Binaryen wasm-opt, cache it under target/wasm32-unknown-unknown/tools/, or set ME_WASM_OPT_BIN."));
            }
            return Ok(None);
        };
        let optimized = wasm_path.with_extension("opt.wasm");
        let output = Command::new(bin)
            .args([flag, "--all-features", "--strip-debug", "--strip-producers", "-o"])
            .arg(&optimized)
            .arg(wasm_path)
            .output()
            .map_err(|error| WebBuildError::new(5, "WasmOptExecFailed", error.to_string(), "Verify the wasm-opt binary or pass --wasm-opt off."))?;
        if !output.status.success() {
            let _ = fs::remove_file(&optimized);
            return Err(WebBuildError::new(5, "WasmOptExecFailed", diagnostic(output), "Verify Binaryen version compatibility or pass --wasm-opt off."));
        }
        if !level.is_explicit() {
            let before_gz = gzip_wasm(&fs::read(wasm_path).map_err(WebBuildError::io)?, profile)?.len();
            let after_gz = gzip_wasm(&fs::read(&optimized).map_err(WebBuildError::io)?, profile)?.len();
            if after_gz >= before_gz {
                let _ = fs::remove_file(&optimized);
                return Ok(None);
            }
        }
        fs::rename(&optimized, wasm_path)
            .or_else(|_| fs::copy(&optimized, wasm_path).and_then(|_| fs::remove_file(&optimized)))
            .map_err(WebBuildError::io)?;
        Ok(Some(flag))
    }
}

// Compare wasm-opt candidates with the same encoder used by both single-file exporters.
pub(crate) fn gzip_wasm(bytes: &[u8], profile: Profile) -> Result<Vec<u8>, WebBuildError> {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    // Keep fast debug exports and the existing encoding for payloads below one DEFLATE window.
    if profile == Profile::Release && bytes.len() >= 32 * 1024 {
        let mut encoder = libdeflater::Compressor::new(libdeflater::CompressionLvl::best());
        let mut gzip = vec![0; encoder.gzip_compress_bound(bytes.len())];
        let written = encoder.gzip_compress(bytes, &mut gzip).map_err(WebBuildError::io)?;
        gzip.truncate(written);
        return Ok(gzip);
    }
    let level = if profile == Profile::Release { Compression::default() } else { Compression::fast() };
    let mut encoder = GzEncoder::new(Vec::new(), level);
    encoder.write_all(bytes).map_err(WebBuildError::io)?;
    encoder.finish().map_err(WebBuildError::io)
}

fn discover_wasm_opt(target: &Path) -> Option<PathBuf> {
    let exe = format!("wasm-opt{}", env::consts::EXE_SUFFIX);
    if let Some(explicit) = env::var_os("ME_WASM_OPT_BIN") {
        let path = PathBuf::from(explicit);
        if query(Command::new(&path).arg("--version")).is_ok() { return Some(path); }
    }
    let tools = target.join(TARGET).join("tools");
    let direct = tools.join(&exe);
    if direct.is_file() && query(Command::new(&direct).arg("--version")).is_ok() { return Some(direct); }
    if let Ok(entries) = fs::read_dir(&tools) {
        let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs.into_iter().rev() {
            for candidate in [dir.join("bin").join(&exe), dir.join(&exe)] {
                if candidate.is_file() && query(Command::new(&candidate).arg("--version")).is_ok() {
                    return Some(candidate);
                }
            }
        }
    }
    let path_bin = PathBuf::from(&exe);
    query(Command::new(&path_bin).arg("--version")).ok().map(|_| path_bin)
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
