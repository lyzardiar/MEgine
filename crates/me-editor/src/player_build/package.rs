//! Check the files published by each CLI backend (the desktop CLI can exit
//! successfully without bundling a Player binary).
mod apk;
mod web;
use super::{desktop, windows};
use crate::state::BuildTarget;
use me_project::{Project, ProjectSceneEntry, RuntimeSceneCatalog, contained_file};
use serde::Deserialize;
use std::{fs::{self, File}, io::{self, Read, Seek, SeekFrom}, path::{Path, PathBuf}};

pub(super) const SINGLE_JS_FILE: &str = "game.js";
const WEB_BINDINGS: &str = "pkg/me_web_player.js";
const WEB_WASM: &str = "pkg/me_web_player_bg.wasm";

fn artifact(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = contained_file(root, Path::new(relative), "BuildArtifactMissing").map_err(|e| e.to_string())?;
    if path.metadata().map_err(|e| e.to_string())?.len() == 0 { return Err(format!("Empty artifact: {}", path.display())); }
    Ok(path)
}

pub(super) fn require_x64_player(path: &Path) -> Result<(), String> {
    let inspect = || -> io::Result<bool> {
        let mut file = File::open(path)?;
        let mut header = [0; 64];
        file.read_exact(&mut header)?;
        if !header.starts_with(b"MZ") { return Ok(false); }
        let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
        file.seek(SeekFrom::Start(u64::from(offset)))?;
        let mut signature_and_machine = [0; 6];
        file.read_exact(&mut signature_and_machine)?;
        Ok(&signature_and_machine == b"PE\0\0\x64\x86")
    };
    match inspect() {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Expected a Windows x64 Player at {}.", path.display())),
        Err(error) => Err(format!("Windows x64 Player {}: {error}", path.display())),
    }
}

pub(super) fn verify(output: &Path, target: BuildTarget, development: bool, single_js: bool, expected: &[ProjectSceneEntry], windows: &windows::Settings) -> Result<PathBuf, String> {
    let root = output.canonicalize().map_err(|e| format!("Missing package {}: {e}", output.display()))?;
    if expected.is_empty() { return Err("No enabled startup scene.".into()); }
    if single_js && target != BuildTarget::WebWasm { return Err("Single JS requires the Web platform target.".into()); }
    if target == BuildTarget::WindowsX64 {
        verify_native_scenes(&root, expected)?;
        let player = artifact(&root, &windows.output_name()?)?;
        require_x64_player(&player)?;
        for runtime in &windows.runtimes { artifact(&root, windows::source_name(runtime, "dll")?)?; }
        return Ok(player);
    }
    if target.is_desktop() { return verify_desktop(&root, target, expected); }

    let profile = if development { "debug" } else { "release" };
    if target == BuildTarget::WebWasm { return web::verify(&root, single_js, profile, expected); }
    let filename = "mengine-android-manifest.json";
    let json = File::open(artifact(&root, filename)?).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_reader(std::io::BufReader::new(json)).map_err(|e| format!("{filename}: {e}"))?;
    if manifest.target != target.cli_name() || manifest.startup_build_index != 0 || manifest.scenes.len() != expected.len() {
        return Err("Packaged target, startup index or scene count differs from Build Settings.".into());
    }
    for (index, (scene, row)) in manifest.scenes.iter().zip(expected).enumerate() {
        if scene.build_index != index || scene.guid != row.guid.to_string() || Path::new(&scene.source_path) != Path::new(&row.path)
            || Path::new(&scene.bundle_path) != me_project::web_bundle::scene_archive(Path::new(&row.path))
        { return Err(format!("Packaged scene {index} differs from the saved build list.")); }
    }
    if manifest.scenes[0].bundle_path != manifest.startup_scene { return Err("Packaged startup scene differs from build index 0.".into()); }

    if manifest.cargo_profile != profile || manifest.debuggable != Some(development) {
        return Err("Incorrect Android build profile.".into());
    }
    if manifest.signing_kind != profile {
        return Err("Android signing profile differs from Build Settings. Check the CLI version and signing configuration.".into());
    }
    let name = Path::new(&manifest.apk_file);
    if name.components().count() != 1 || name.extension().is_none_or(|ext| ext != "apk") { return Err("Invalid APK filename.".into()); }
    let apk = artifact(&root, &manifest.apk_file)?;
    manifest.verify_android(&apk)?;
    Ok(apk)
}

fn verify_native_scenes(root: &Path, expected: &[ProjectSceneEntry]) -> Result<PathBuf, String> {
    artifact(root, me_project::PROJECT_FILE)?;
    let manifest = artifact(root, "build-manifest.ron")?;
    let project = Project::open(root).map_err(|error| error.to_string())?;
    let catalog = RuntimeSceneCatalog::from_build(&project).map_err(|error| error.to_string())?.ok_or("Missing packaged scene catalog.")?;
    let entries = catalog.enabled();
    if entries.len() != expected.len() || entries.iter().zip(expected).any(|(actual, row)| {
        actual.guid != row.guid || Path::new(&actual.path) != Path::new(&row.path)
    }) { return Err("Packaged scene order differs from the saved build list.".into()); }
    for scene in entries { artifact(root, scene.load_path())?; }
    Ok(manifest)
}

fn verify_desktop(root: &Path, target: BuildTarget, expected: &[ProjectSceneEntry]) -> Result<PathBuf, String> {
    #[derive(Deserialize)]
    struct DesktopManifest { target: String, player_binary: String }
    let mac = target == BuildTarget::MacOs;
    let resources = if mac { root.join(desktop::MAC_RESOURCES) } else { root.to_owned() };
    if mac && resources.canonicalize().map_err(|error| format!("{}: {error}", resources.display()))? != resources {
        return Err("Expected a regular Contents/Resources directory in the macOS bundle.".into());
    }
    let manifest = verify_native_scenes(&resources, expected)?;
    let text = fs::read_to_string(manifest).map_err(|error| error.to_string())?;
    let manifest: DesktopManifest = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| error.to_string())?;
    let binary = if mac { "../MacOS/me-player" } else { desktop::PLAYER };
    if manifest.target != target.cli_name() || manifest.player_binary != binary {
        return Err("Packaged target or Player executable differs from Build Settings.".into());
    }
    let player = artifact(root, if mac { desktop::MAC_PLAYER } else { desktop::PLAYER })?;
    desktop::require_executable(&player)?;
    if mac {
        artifact(root, "Contents/Info.plist")?;
        return Ok(root.to_owned());
    }
    Ok(player)
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    apk_sha256: String,
    #[serde(default)]
    signing_kind: String,
    #[serde(default)]
    signing_schemes: Vec<String>,
    #[serde(default)]
    abis: Vec<String>,
    #[serde(default)]
    native_libs: Vec<me_project::android_apk::AndroidNativeLibInfo>,
    #[serde(default)]
    assets: Vec<me_project::android_apk::AndroidAssetEntry>,
    target: String,
    startup_scene: String,
    startup_build_index: usize,
    scenes: Vec<Scene>,
    #[serde(default)]
    cargo_profile: String,
    debuggable: Option<bool>,
    #[serde(default)]
    apk_file: String,
    #[serde(default)]
    apk_bytes: u64,
}

#[derive(Deserialize)]
struct Scene {
    build_index: usize,
    guid: String,
    source_path: String,
    bundle_path: String,
}
