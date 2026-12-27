//! Check the files published by each CLI backend (the desktop CLI can exit
//! successfully without bundling a Player binary).
mod apk;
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

pub(super) fn verify(output: &Path, target: BuildTarget, development: bool, single_js: bool, expected: &[ProjectSceneEntry]) -> Result<PathBuf, String> {
    let root = output.canonicalize().map_err(|e| format!("Missing package {}: {e}", output.display()))?;
    if expected.is_empty() { return Err("No enabled startup scene.".into()); }
    if single_js && target != BuildTarget::WebWasm { return Err("Single JS requires the Web platform target.".into()); }
    if target == BuildTarget::WindowsX64 {
        artifact(&root, me_project::PROJECT_FILE)?;
        artifact(&root, "build-manifest.ron")?;
        let project = Project::open(&root).map_err(|e| e.to_string())?;
        let catalog = RuntimeSceneCatalog::from_build(&project).map_err(|e| e.to_string())?.ok_or("Missing packaged scene catalog.")?;
        let entries = catalog.enabled();
        if entries.len() != expected.len() || entries.iter().zip(expected).any(|(actual, row)| {
            actual.guid != row.guid || Path::new(&actual.path) != Path::new(&row.path)
        }) { return Err("Packaged scene order differs from the saved build list.".into()); }
        for scene in entries { artifact(&root, scene.load_path())?; }
        let player = artifact(&root, "me-player.exe")?;
        require_x64_player(&player)?;
        return Ok(player);
    }

    let single = single_js.then(|| root.join(SINGLE_JS_FILE));
    let manifest: Manifest = if let Some(path) = &single {
        let header = me_project::web_bundle::inspect(path).map_err(|e| format!("{SINGLE_JS_FILE}: {e}"))?;
        let json = serde_json::from_str::<String>(&header.manifest_literal).map_err(|e| format!("{SINGLE_JS_FILE} manifest literal: {e}"))?;
        serde_json::from_str(&json).map_err(|e| format!("{SINGLE_JS_FILE} manifest: {e}"))?
    } else {
        let filename = if target == BuildTarget::WebWasm { "mengine-web-manifest.json" } else { "mengine-android-manifest.json" };
        let json = File::open(artifact(&root, filename)?).map_err(|e| e.to_string())?;
        serde_json::from_reader(std::io::BufReader::new(json)).map_err(|e| format!("{filename}: {e}"))?
    };
    if manifest.target != target.cli_name() || manifest.startup_build_index != 0 || manifest.scenes.len() != expected.len() {
        return Err("Packaged target, startup index or scene count differs from Build Settings.".into());
    }
    for (index, (scene, row)) in manifest.scenes.iter().zip(expected).enumerate() {
        if scene.build_index != index || scene.guid != row.guid.to_string() || Path::new(&scene.source_path) != Path::new(&row.path)
            || Path::new(&scene.bundle_path) != me_project::web_bundle::scene_archive(Path::new(&row.path))
        { return Err(format!("Packaged scene {index} differs from the saved build list.")); }
    }
    if manifest.scenes[0].bundle_path != manifest.startup_scene { return Err("Packaged startup scene differs from build index 0.".into()); }

    let profile = if development { "debug" } else { "release" };
    if target == BuildTarget::WebWasm {
        if !manifest.build_id.starts_with(&format!("web-wasm-{profile}-")) { return Err("Incorrect Web build profile.".into()); }
        if let Some(path) = single {
            for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
                if entry.map_err(|e| e.to_string())?.file_name() != SINGLE_JS_FILE {
                    return Err("Unexpected extra artifact in the Single JS package.".into());
                }
            }
            manifest.verify_web_module_files()?;
            return Ok(path);
        }
        for scene in &manifest.scenes { artifact(&root, &scene.bundle_path)?; }
        artifact(&root, "mengine-web-host.js")?;
        artifact(&root, WEB_BINDINGS)?;
        let wasm = artifact(&root, WEB_WASM)?;
        let mut header = [0; 8];
        File::open(wasm).and_then(|mut file| file.read_exact(&mut header)).map_err(|e| e.to_string())?;
        if &header != b"\0asm\x01\0\0\0" { return Err("Invalid WebAssembly Player.".into()); }
        artifact(&root, "index.html")
    } else {
        if manifest.cargo_profile != profile || manifest.debuggable != Some(development) {
            return Err("Incorrect Android build profile.".into());
        }
        let name = Path::new(&manifest.apk_file);
        if name.components().count() != 1 || name.extension().is_none_or(|ext| ext != "apk") { return Err("Invalid APK filename.".into()); }
        let apk = artifact(&root, &manifest.apk_file)?;
        manifest.verify_android(&apk)?;
        Ok(apk)
    }
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    apk_sha256: String,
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
    build_id: String,
    #[serde(default)]
    cargo_profile: String,
    debuggable: Option<bool>,
    #[serde(default)]
    apk_file: String,
    #[serde(default)]
    apk_bytes: u64,
    #[serde(default)]
    files: Vec<WebFile>,
    script_entry: Option<String>,
}

impl Manifest {
    fn verify_web_module_files(&self) -> Result<(), String> {
        let require = |path: &str, minimum| {
            if self.files.iter().any(|file| file.path == path && file.bytes >= minimum) { Ok(()) }
            else { Err(format!("Missing Web module file: {path}")) }
        };
        require(WEB_BINDINGS, 1)?;
        require(WEB_WASM, 8)?;
        for scene in &self.scenes { require(&scene.bundle_path, 1)?; }
        if let Some(entry) = &self.script_entry {
            let path = me_project::relative_path(Path::new(entry)).map_err(|e| e.to_string())?;
            if !matches!(path.extension().and_then(|ext| ext.to_str()), Some("js" | "mjs")) { return Err("Invalid Web script entry.".into()); }
            require(&path.to_string_lossy().replace('\\', "/"), 0)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct WebFile {
    path: String,
    bytes: u64,
}

#[derive(Deserialize)]
struct Scene {
    build_index: usize,
    guid: String,
    source_path: String,
    bundle_path: String,
}
