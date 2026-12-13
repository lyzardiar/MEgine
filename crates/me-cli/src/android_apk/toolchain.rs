use super::{AndroidAbi, AndroidBuildError, GRADLE_VERSION, NDK_VERSION, Result, TARGET_SDK, canonical_abis, process::*};
use std::{env, fs, path::{Path, PathBuf}, process::Command};

#[derive(Debug)]
pub struct AndroidToolchain {
    abis: Vec<AndroidAbi>,
    pub(super) java_home: PathBuf,
    pub(super) keytool: PathBuf,
    pub(super) sdk: PathBuf,
    pub(super) ndk: PathBuf,
    pub(super) zipalign: PathBuf,
    pub(super) apksigner: PathBuf,
    pub(super) llvm: PathBuf,
    pub(super) host_libclang: PathBuf,
    pub(super) bindgen_path: Option<std::ffi::OsString>,
    pub(super) bindgen_args: std::collections::BTreeMap<String, String>,
    pub(super) gradle: PathBuf,
    pub(super) workspace: PathBuf,
    pub(super) target: PathBuf,
}

impl AndroidToolchain {
    pub fn abis(&self) -> &[AndroidAbi] { &self.abis }

    pub(super) fn java_env(&self, command: &mut Command) {
        command.env("JAVA_HOME", &self.java_home);
    }
}

pub fn preflight(abis: &[AndroidAbi]) -> Result<AndroidToolchain> {
    preflight_for_project(Path::new("."), abis)
}

/// Resolves only installed tools. It does not generate wrappers, initialize
/// AndroidGradle, start ADB, or download dependencies.
pub fn preflight_for_project(project: &Path, abis: &[AndroidAbi]) -> Result<AndroidToolchain> {
    preflight_inner(project, abis, false)
}

/// Only the CLI implements the isolated DLL probe. Other consumers must not
/// start a second copy of the application embedding this library.
pub fn preflight_for_cli(project: &Path, abis: &[AndroidAbi]) -> Result<AndroidToolchain> {
    preflight_inner(project, abis, cfg!(windows))
}

fn preflight_inner(project: &Path, abis: &[AndroidAbi], cli_probe: bool) -> Result<AndroidToolchain> {
    let abis = canonical_abis(abis)?;
    rust(&abis)?;
    let (java_home, keytool) = jdk()?;
    let sdk = sdk()?;
    let build_tools = sdk.join("build-tools/35.0.0");
    let zipalign = executable(&build_tools, "zipalign");
    let apksigner = launcher(&build_tools, "apksigner");
    for tool in [executable(&build_tools, "aapt2"), zipalign.clone(), apksigner.clone()] {
        require_file(&tool, "AndroidBuildToolsMissing", "Run sdkmanager \"build-tools;35.0.0\".")?;
    }
    require_file(&executable(&sdk.join("platform-tools"), "adb"), "AndroidPlatformToolsMissing", "Run sdkmanager \"platform-tools\".")?;
    let (ndk, llvm) = ndk(&sdk, &abis)?;
    let gradle = gradle(project, &java_home)?;
    let workspace = workspace()?;
    let (host_libclang, bindgen_path) = if cli_probe {
        let search = bindgen_search_path(&llvm, configured_path("LIBCLANG_PATH").as_deref(), &env::var_os("PATH").unwrap_or_default())?;
        let cli = env::current_exe().map_err(AndroidBuildError::io)?;
        let path = run(command(cli).arg("--android-host-libclang-path").env("PATH", &search), 4, "AndroidHostLibclangMissing", HOST_HINT)?;
        let path = PathBuf::from(path.trim_end());
        require_file(&path, "AndroidHostLibclangMissing", HOST_HINT)?;
        (path, Some(search))
    } else {
        (probe_host_libclang()?, None)
    };
    let bindgen_args = super::bindgen::arguments(&llvm, &abis)?;
    // The managed queue owns CARGO_TARGET_DIR. Cargo adds a separate directory for each target triple.
    let target = configured_path("CARGO_TARGET_DIR").unwrap_or_else(|| workspace.join("target"));
    Ok(AndroidToolchain { abis, java_home, keytool, sdk, ndk, zipalign, apksigner, llvm, host_libclang, bindgen_path, bindgen_args,
        gradle, workspace, target })
}

const HOST_HINT: &str = "Set LIBCLANG_PATH to a host LLVM library or its directory (libclang.dll, libclang.so or libclang.dylib). Verify its dependent libraries can load. Keep ANDROID_NDK_ROOT on r27c.";

// Windows needs the DLLs imported by libclang, e.g. libwinpthread-1.dll.
// Append the installed tool directories to preserve existing tool priority.
// Never mutate the parent's environment or search a game asset directory.
fn bindgen_search_path(llvm: &Path, host: Option<&Path>, path: &std::ffi::OsStr) -> Result<std::ffi::OsString> {
    let mut dirs: Vec<_> = env::split_paths(path).filter(|dir| !dir.as_os_str().is_empty()).collect();
    if let Some(host) = host {
        let host_dir = if host.is_file() { host.parent().unwrap_or(host) } else { host };
        if host_dir.is_dir() { dirs.push(host_dir.to_path_buf()); }
    }
    dirs.push(llvm.join("bin"));
    env::join_paths(dirs).map_err(|e| missing("AndroidHostLibclangMissing", e, HOST_HINT))
}

#[doc(hidden)]
pub fn probe_host_libclang() -> Result<PathBuf> {
    host_libclang(clang_sys::load_manually())
}

// Both Android ABIs generate QuickJS bindings on the host. The NDK compiler
// alone is insufficient, especially on Windows where r27c omits libclang.dll.
fn host_libclang(library: std::result::Result<clang_sys::SharedLibrary, String>) -> Result<PathBuf> {
    let library = library.map_err(|error| missing("AndroidHostLibclangMissing", error, HOST_HINT))?;
    let functions = &library.functions;
    if functions.clang_createIndex.is_none() || functions.clang_parseTranslationUnit.is_none()
        || functions.clang_disposeTranslationUnit.is_none() || functions.clang_getClangVersion.is_none()
    {
        return Err(missing("AndroidHostLibclangInvalid", format!("{} lacks the required libclang C API", library.path().display()), HOST_HINT));
    }
    Ok(absolute(library.path()))
}

fn rust(abis: &[AndroidAbi]) -> Result<()> {
    const RUST_HINT: &str = "Run rustup toolchain install 1.100.1 and select it for this workspace.";
    for tool in ["rustc", "cargo"] {
        let output = run(command(tool).arg("--version"), 4, "AndroidRustcMissing", RUST_HINT)?;
        let version = output.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == tool).then(|| words.next()).flatten()
        });
        if version != Some("1.100.1") {
            return Err(missing("AndroidRustcVersionMismatch", output.trim(), RUST_HINT));
        }
    }
    for abi in abis {
        let triple = abi.triple();
        let hint = format!("With Rust 1.100.1 active, run rustup target add {triple}.");
        let output = run(command("rustc").args(["--print", "target-libdir", "--target", triple]), 4, "AndroidRustTargetMissing", &hint)?;
        let libdir = output.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim();
        let libs: Vec<_> = fs::read_dir(libdir).into_iter().flatten().flatten().map(|file| file.file_name()).collect();
        if !["libcore-", "libstd-"].iter().all(|prefix| libs.iter().any(|file| file.to_str().is_some_and(|name| name.starts_with(prefix) && name.ends_with(".rlib")))) {
            return Err(missing("AndroidRustTargetMissing", format!("{triple}: missing libcore or libstd at {libdir}"), &hint));
        }
    }
    Ok(())
}

fn jdk() -> Result<(PathBuf, PathBuf)> {
    const HINT: &str = "Set JAVA_HOME to a complete JDK 17 through 21 installation.";
    let configured = configured_path("JAVA_HOME");
    let java = configured.as_ref().map(|home| executable(&home.join("bin"), "java"))
        .or_else(|| path_tool("java", false)).ok_or_else(|| missing("AndroidJdkMissing", "java is absent from PATH", HINT))?;
    require_file(&java, "AndroidJdkMissing", HINT)?;
    let output = run(command(&java).args(["-XshowSettings:properties", "-version"]), 4, "AndroidJdkMissing", HINT)?;
    let property = |key| output.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    });
    let version = property("java.version").unwrap_or("unknown");
    let major = version.strip_prefix("1.").unwrap_or(version).split(['.', '-', '+']).next().and_then(|value| value.parse::<u32>().ok());
    match major {
        Some(17..=21) => {}
        Some(..17) => return Err(missing("AndroidJdkTooOld", format!("{}: Java {version}", java.display()), HINT)),
        _ => return Err(missing("AndroidJdkUnsupported", format!("{}: Java {version}", java.display()), HINT)),
    }
    let home = configured.or_else(|| property("java.home").map(PathBuf::from))
        .ok_or_else(|| missing("AndroidJdkMissing", "java.home was not reported by the PATH Java", HINT))?;
    require_file(&executable(&home.join("bin"), "java"), "AndroidJdkMissing", HINT)?;
    let keytool = executable(&home.join("bin"), "keytool");
    require_file(&keytool, "AndroidJdkMissing", HINT)?;
    Ok((home, keytool))
}

fn sdk() -> Result<PathBuf> {
    const HINT: &str = "Set ANDROID_HOME and run sdkmanager \"platforms;android-35\".";
    let sdk = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].into_iter().filter_map(configured_path).find(|path| path.is_dir())
        .ok_or_else(|| missing("AndroidSdkMissing", "ANDROID_HOME and ANDROID_SDK_ROOT do not identify an SDK directory", HINT))?;
    require_file(&sdk.join(format!("platforms/android-{TARGET_SDK}/android.jar")), "AndroidSdkPlatformMissing", HINT)?;
    Ok(sdk)
}

fn ndk(sdk: &Path, abis: &[AndroidAbi]) -> Result<(PathBuf, PathBuf)> {
    const HINT: &str = "Set ANDROID_NDK_ROOT to r27c or run sdkmanager \"ndk;27.2.12479018\".";
    let ndk = configured_path("ANDROID_NDK_ROOT").unwrap_or_else(|| sdk.join("ndk").join(NDK_VERSION));
    let props = ndk.join("source.properties");
    let properties = fs::read_to_string(&props).map_err(|error| missing("AndroidNdkMissing", format!("{}: {error}", props.display()), HINT))?;
    let revision = properties.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "Pkg.Revision").then(|| value.trim())
    });
    if revision != Some(NDK_VERSION) {
        return Err(missing("AndroidNdkVersionMismatch", format!("{}: Pkg.Revision={}", props.display(), revision.unwrap_or("missing")), HINT));
    }
    let host = match env::consts::OS {
        "windows" => "windows-x86_64",
        "linux" => "linux-x86_64",
        "macos" => "darwin-x86_64",
        other => return Err(missing("AndroidNdkMissing", format!("unsupported NDK host {other}"), HINT)),
    };
    let llvm = ndk.join("toolchains/llvm/prebuilt").join(host);
    for tool in ["clang", "llvm-readelf", "llvm-ar", "llvm-strip"] {
        require_file(&executable(&llvm.join("bin"), tool), "AndroidNdkMissing", HINT)?;
    }
    for abi in abis {
        require_file(&llvm.join("sysroot/usr/lib").join(abi.triple()).join(format!("{}/libc.so", super::MIN_SDK)), "AndroidNdkMissing", HINT)?;
    }
    Ok((ndk, llvm))
}

fn gradle(project: &Path, java_home: &Path) -> Result<PathBuf> {
    const HINT: &str = "Set ME_GRADLE_BIN to Gradle 8.10.2 or provision the offline gradle-8.10.2-bin wrapper distribution and AGP 8.7.2 cache.";
    let wrapper = project.join("Library/AndroidGradle");
    let program = configured_path("ME_GRADLE_BIN")
        // Invoke the installed distribution directly so version probing cannot download it.
        .or_else(|| (launcher(&wrapper, "gradlew").is_file() && pinned_wrapper(&wrapper)).then(cached_gradle).flatten())
        .or_else(|| path_tool("gradle", true))
        .or_else(|| path_tool("gradle", false))
        .or_else(cached_gradle)
        .ok_or_else(|| missing("AndroidGradleMissing", "Gradle launcher and installed wrapper distribution are absent", HINT))?;
    require_file(&program, "AndroidGradleMissing", HINT)?;
    let java_arg = java_property(java_home);
    let version = run(command(&program).env("JAVA_HOME", java_home).args(["--version", "--offline", "--no-daemon", "--console=plain"]).arg(java_arg), 4, "AndroidGradleMissing", HINT)?;
    if !version.lines().any(|line| line.trim() == format!("Gradle {GRADLE_VERSION}")) {
        let summary = version.lines().find(|line| line.starts_with("Gradle ")).unwrap_or("version not reported");
        return Err(missing("AndroidGradleVersionMismatch", format!("{}: {summary}", program.display()), HINT));
    }
    Ok(program)
}

fn pinned_wrapper(directory: &Path) -> bool {
    fs::read_to_string(directory.join("gradle/wrapper/gradle-wrapper.properties")).is_ok_and(|text| {
        text.lines().any(|line| line.trim_start().starts_with("distributionUrl=") && line.trim_end().ends_with("gradle-8.10.2-bin.zip"))
    })
}

fn cached_gradle() -> Option<PathBuf> {
    let home = configured_path("GRADLE_USER_HOME").or_else(|| home().map(|home| home.join(".gradle")))?;
    let distributions = home.join("wrapper/dists").join(format!("gradle-{GRADLE_VERSION}-bin"));
    let mut candidates: Vec<_> = fs::read_dir(distributions).ok()?.flatten().map(|entry| {
        launcher(&entry.path().join(format!("gradle-{GRADLE_VERSION}/bin")), "gradle")
    }).filter(|program| program.is_file()).collect();
    candidates.sort();
    candidates.into_iter().next()
}

fn workspace() -> Result<PathBuf> {
    let root = configured_path("ME_ENGINE_ROOT").unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    require_file(&root.join("crates/me-android-player/Cargo.toml"), "EngineWorkspaceNotFound", "Set ME_ENGINE_ROOT to the integrated MEngine workspace containing me-android-player.")?;
    Ok(root)
}

pub(super) fn java_property(path: &Path) -> std::ffi::OsString {
    let mut value = std::ffi::OsString::from("-Dorg.gradle.java.home=");
    value.push(path);
    value
}

fn configured_path(key: &str) -> Option<PathBuf> {
    env::var_os(key).filter(|value| !value.is_empty()).map(|path| absolute(Path::new(&path)))
}

fn require_file(path: &Path, code: &'static str, hint: &str) -> Result<()> {
    if path.is_file() { Ok(()) } else { Err(missing(code, format!("missing {}", path.display()), hint)) }
}

fn missing(code: &'static str, message: impl std::fmt::Display, hint: &str) -> AndroidBuildError {
    AndroidBuildError::new(4, code, message, hint)
}

#[cfg(test)]
#[test]
fn isolated_probe_keeps_path_order_and_uses_the_same_runtime_directories_as_bindgen() {
    let llvm = Path::new("ndk with spaces");
    let executable = std::env::current_exe().unwrap();
    let host = executable.parent().unwrap();
    for configured in [&executable as &Path, host] {
        let search = bindgen_search_path(llvm, Some(configured), std::ffi::OsStr::new("build tools")).unwrap();
        assert_eq!(env::split_paths(&search).collect::<Vec<_>>(),
            [PathBuf::from("build tools"), host.to_owned(), llvm.join("bin")]);
    }
}

#[cfg(test)]
#[test]
fn missing_host_libclang_reports_a_toolchain_error_before_baking() {
    let err = host_libclang(Err("incompatible host architecture".to_string())).unwrap_err();
    assert_eq!((err.exit, err.code), (4, "AndroidHostLibclangMissing"));
    assert!(err.message.contains("incompatible host architecture"));
    assert!(err.hint.contains("LIBCLANG_PATH") && err.hint.contains("r27c"));
}

#[cfg(test)]
#[test]
fn empty_abi_selection_stops_before_host_tool_probes() {
    let error = preflight(&[]).unwrap_err();
    assert_eq!((error.exit, error.code), (2, "UnsupportedAndroidAbi"));
    assert_eq!(error.to_string().lines().count(), 2);
}
