//! Assemble the authenticated browser package using the production Web Player.

use crate::{audio_mixer_pack::AudioMixerPack, font_pack::FontPack, package_output::stage_web_package, sprite_normals::SpritePayload,
    toolchain_check::WebToolchain, web_manifest::ScenePlan};
use std::{collections::BTreeSet, fmt, fs, io::ErrorKind, path::{Component, Path, PathBuf}};

pub(crate) mod engine_only;
pub(crate) mod features;
mod audio;
mod modules;
mod precompile;
mod single;
mod skinned_meshes;
mod static_meshes;

pub(crate) use skinned_meshes::SkinnedMeshes;
pub(crate) use static_meshes::StaticMeshes;

#[cfg(test)]
mod animation_tests;
#[cfg(test)]
mod data_tests;
#[cfg(test)]
mod render_texture_tests;
#[cfg(test)]
mod mesh_texture_tests;
#[cfg(test)]
mod orca_tests;
#[cfg(test)]
mod physics_material_tests;
#[cfg(test)]
mod surface_shader_tests;

pub(crate) const USAGE: &str = "me-cli build <project> --target web-wasm [--preset auto|full|game-3d|game-2d|minimal-scene] [--features <csv>] [--without <csv>] [--single-js] --out <dir|file.js|file.mjs> [--release | --debug] [--opt-level z|s] [--wasm-opt auto|Oz|Os|O2|O3|off] [--scene <rel_path>]";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Profile { Debug, Release }

impl Profile {
    pub(crate) fn name(self) -> &'static str { match self { Self::Debug => "debug", Self::Release => "release" } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WebOptLevel { Z, S }

impl WebOptLevel {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "z" => Some(Self::Z),
            "s" => Some(Self::S),
            _ => None,
        }
    }

    pub(crate) fn cargo_profile(self) -> &'static str {
        match self { Self::Z => "wasm-release", Self::S => "wasm-release-s" }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WasmOptLevel { Auto, Oz, Os, O2, O3, Off }

impl WasmOptLevel {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "oz" | "-oz" => Some(Self::Oz),
            "os" | "-os" => Some(Self::Os),
            "o2" | "-o2" => Some(Self::O2),
            "o3" | "-o3" => Some(Self::O3),
            "off" | "none" => Some(Self::Off),
            _ => None,
        }
    }

    pub(crate) fn is_explicit(self) -> bool { !matches!(self, Self::Auto | Self::Off) }

    pub(crate) fn effective_flag(self, profile: Profile) -> Option<&'static str> {
        if profile == Profile::Debug { return None; }
        match self {
            Self::Auto | Self::Oz => Some("-Oz"),
            Self::Os => Some("-Os"),
            Self::O2 => Some("-O2"),
            Self::O3 => Some("-O3"),
            Self::Off => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct WebBuildError {
    pub(crate) exit: i32,
    pub(crate) code: String,
    message: String,
    pub(crate) hint: String,
}

impl WebBuildError {
    pub(crate) fn new(exit: i32, code: impl Into<String>, message: impl Into<String>, hint: &'static str) -> Self {
        Self::with_hint(exit, code, message, hint)
    }

    pub(crate) fn with_hint(exit: i32, code: impl Into<String>, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self { exit, code: code.into(), message: message.into(), hint: hint.into() }
    }

    pub(crate) fn io(error: impl fmt::Display) -> Self {
        Self::new(5, "OutputPublishIoFailed", error.to_string(), "Use a writable output directory outside the source project.")
    }

    pub(crate) fn scene(code: &str, message: impl Into<String>) -> Self {
        Self::new(3, code, message, "Check the selected project scene, its .meta and project-relative path.")
    }
}

impl From<String> for WebBuildError {
    fn from(message: String) -> Self { Self::io(message) }
}

impl fmt::Display for WebBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "me-cli error [{}]: {}\n  hint: {}", self.code, self.message, self.hint)
    }
}

struct Options {
    project: PathBuf,
    output: PathBuf,
    scene: Option<PathBuf>,
    profile: Profile,
    opt_level: WebOptLevel,
    wasm_opt: WasmOptLevel,
    single_js: bool,
    preset: features::EnginePreset,
    explicit_features: Vec<String>,
    without_features: Vec<String>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, WebBuildError> {
        let invalid = |message| WebBuildError::new(2, "InvalidCliArguments", message, USAGE);
        let Some(project) = args.first().filter(|path| !path.starts_with("--")) else { return Err(invalid("missing <project>".into())); };
        let project = PathBuf::from(project);
        let (mut output, mut scene, mut profile, mut target) = (None, None, None, false);
        let (mut opt_level, mut wasm_opt) = (None, None);
        let (mut preset, mut explicit_features, mut without_features) = (None, Vec::new(), Vec::new());
        let mut single_js = false;
        let mut args = args[1..].iter();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--target" | "--out" | "--scene" | "--opt-level" | "--wasm-opt" | "--preset" | "--features" | "--without" => {
                    let value = args.next().filter(|value| !value.starts_with("--"))
                        .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                    match flag.as_str() {
                        "--target" if !target && is_web_target(value) => target = true,
                        "--out" if output.is_none() => output = Some(PathBuf::from(value)),
                        "--scene" if scene.is_none() => scene = Some(PathBuf::from(value)),
                        "--opt-level" if opt_level.is_none() => opt_level = Some(WebOptLevel::parse(value)
                            .ok_or_else(|| invalid(format!("invalid --opt-level {value:?} (expected z or s)")))?),
                        "--wasm-opt" if wasm_opt.is_none() => wasm_opt = Some(WasmOptLevel::parse(value)
                            .ok_or_else(|| invalid(format!("invalid --wasm-opt {value:?} (expected auto, Oz, Os, O2, O3 or off)")))?),
                        "--preset" if preset.is_none() => preset = Some(features::EnginePreset::parse(value)
                            .ok_or_else(|| invalid(format!("invalid --preset {value:?}")))?),
                        "--features" => explicit_features.extend(features::parse_feature_csv(value).map_err(invalid)?),
                        "--without" => without_features.extend(features::parse_feature_csv(value).map_err(invalid)?),
                        _ => return Err(invalid(format!("duplicate or invalid {flag}"))),
                    }
                }
                "--single-js" if !single_js => single_js = true,
                "--release" | "--debug" if profile.is_none() => profile = Some(if flag == "--release" { Profile::Release } else { Profile::Debug }),
                "--release" | "--debug" => return Err(WebBuildError::new(2, "MutuallyExclusiveProfileFlags", "multiple build profile flags", "Pass exactly one of --release or --debug.")),
                _ => return Err(invalid(format!("unknown Web build argument {flag:?}"))),
            }
        }
        let preset = preset.unwrap_or(features::EnginePreset::Full);
        if preset == features::EnginePreset::RenderCore {
            return Err(WebBuildError::new(2, "InvalidCliArguments", "--preset render-core is standalone and does not package a project", "Use `me-cli build-engine --target web-wasm --preset render-core --out <dir|file.js>`."));
        }
        let output = output.ok_or_else(|| WebBuildError::new(2, "MissingOutDir", "--out is required for WebGPU", USAGE))?;
        if single_js && !matches!(output.extension().and_then(|ext| ext.to_str()), Some("js" | "mjs")) {
            return Err(invalid("--single-js requires a .js or .mjs file as --out".into()));
        }
        Ok(Self {
            project, output, scene, profile: profile.unwrap_or(Profile::Release),
            opt_level: opt_level.unwrap_or(WebOptLevel::Z),
            wasm_opt: wasm_opt.unwrap_or(WasmOptLevel::Auto),
            single_js,
            preset,
            explicit_features,
            without_features,
        })
    }

    fn resolve_features(&self, auto_detected: &BTreeSet<String>, fonts: &FontPack) -> Result<Vec<String>, WebBuildError> {
        let mut resolved = features::resolve_features(self.preset, &self.explicit_features, &self.without_features, auto_detected);
        if fonts.requires_web_font_assets() && resolved.iter().any(|feature| feature == "font") {
            if self.without_features.iter().any(|feature| feature == "font-assets") {
                return Err(WebBuildError::new(2, "FontAssetsRequired", "Packaged project fonts or project settings that disable system fallback require the Web feature font-assets.",
                    "Remove font-assets from --without or use --without font to disable Web text."));
            }
            if let Err(index) = resolved.binary_search_by(|feature| feature.as_str().cmp("font-assets")) {
                resolved.insert(index, "font-assets".to_owned());
            }
        }
        Ok(resolved)
    }
}

fn is_web_target(value: &str) -> bool { crate::export::ExportTarget::parse(value) == Ok(crate::export::ExportTarget::WebWasm) }

pub(crate) fn run(args: &[String]) -> Result<(), WebBuildError> {
    let options = Options::parse(args)?;
    let (opt_level, wasm_opt) = (options.opt_level, options.wasm_opt);
    run_with_features(args, move |profile, features| {
        let toolchain = WebToolchain::probe()?;
        let wasm = toolchain.compile(profile, opt_level, Some(features))?;
        Ok(move |stage: &Path| toolchain.bindings(&wasm, stage, profile, wasm_opt).map(|_| ()))
    })
}

#[cfg(test)]
fn run_with_bindings<B>(args: &[String], compile: impl FnOnce(Profile) -> Result<B, WebBuildError>) -> Result<(), WebBuildError>
where B: FnOnce(&Path) -> Result<(), WebBuildError> {
    run_with_features(args, move |profile, _| compile(profile))
}

fn run_with_features<B>(args: &[String], compile: impl FnOnce(Profile, &[String]) -> Result<B, WebBuildError>) -> Result<(), WebBuildError>
where B: FnOnce(&Path) -> Result<(), WebBuildError> {
    let options = Options::parse(args)?;
    let root = options.project.canonicalize().map_err(|error| WebBuildError::scene("SceneFileMissing", format!("{}: {error}", options.project.display())))?;
    if let Ok(meta) = fs::symlink_metadata(&options.output) {
        let valid = if options.single_js { meta.is_file() } else { meta.is_dir() };
        if !valid || crate::font_pack::reparse(&meta) {
            return Err(WebBuildError::io(format!("{}: expected a regular output {}", options.output.display(), if options.single_js { "file" } else { "directory" })));
        }
    }
    let output = resolve_output(&options.output).map_err(WebBuildError::io)?;
    if output.starts_with(&root) || root.starts_with(&output) {
        return Err(WebBuildError::new(2, "UnsafeOutDirInsideProject", output.display().to_string(), "Choose an --out path disjoint from the project."));
    }
    let previous = if options.single_js { single::revision(&output).map_err(WebBuildError::io)? } else { None };
    let mixer = AudioMixerPack::preflight(&root)?;
    let _cache_lock = me_project::active_lock::SharedProjectLock::acquire(&root, me_project::active_lock::ActiveRole::Cli, "Build")
        .map_err(|error| WebBuildError::new(if error.is_activity_conflict() { 5 } else { 1 }, "ProjectActivityLock", error.to_string(), "Retry after the project cache operation finishes."))?;
    let mut plan = ScenePlan::read(&root, options.scene.as_deref())?;
    let render_textures = crate::render_texture_pkg::RenderTexturePack::collect(&root, plan.records())
        .map_err(|error| WebBuildError::scene(&error.code, error.message))?;
    let mesh_textures = crate::mesh_texture_pkg::MeshTexturePack::collect(&root, plan.records())
        .map_err(|error| WebBuildError::scene(&error.code, error.message))?;
    let surface_shaders = crate::surface_shader_pack::SurfaceShaderPack::collect(&root, plan.records())
        .map_err(|error| WebBuildError::scene(&error.code, error.message))?;
    let meshes = static_meshes::StaticMeshes::collect(&root, plan.records())
        .map_err(|error| WebBuildError::scene("StaticMeshPreflightFailed", error))?;
    let inputs = crate::editor_scenes::root(&root);
    let skinned = skinned_meshes::SkinnedMeshes::collect(inputs, plan.records())
        .map_err(|error| WebBuildError::scene("SkinnedMeshPreflightFailed", error))?;
    let scripts = scripts(&root, plan.script_entry())?;
    let fonts = FontPack::collect(&root, true, plan.records()).map_err(asset_error)?;
    let (mut summary, sprites) = SpritePayload::cook_for_web(&root, plan.startup(), plan.records()).map_err(asset_error)?;
    summary.fonts_packaged = fonts.count();
    summary.font_bytes = fonts.bytes();
    plan.materials.publish(&crate::web_cook::web_cache_root(&root).map_err(asset_error)?).map_err(asset_error)?;
    let assemble = |stage: &Path| -> Result<_, WebBuildError> {
        let paths = modules::stage_scripts(&root, stage, &scripts, options.single_js).map_err(|error| WebBuildError::new(3,
            "ScriptPreflightFailed", error, "Check TypeScript syntax and relative ES module imports."))?;
        plan.remap_web_scripts(&paths);
        meshes.stage(&root, stage).map_err(|error| WebBuildError::scene("StaticMeshPreflightFailed", error))?;
        skinned.stage(inputs, stage).map_err(|error| WebBuildError::scene("SkinnedMeshPreflightFailed", error))?;
        plan.archive(&root, stage, options.profile)?;
        render_textures.stage(stage).map_err(WebBuildError::io)?;
        let sprite_payload = sprites.stage_assets(&root, stage, &summary).map_err(asset_error)?;
        fonts.stage(stage).map_err(WebBuildError::io)?;
        mixer.stage(stage).map_err(WebBuildError::io)?;
        crate::build_cmd::stage_input_actions(inputs, stage).map_err(WebBuildError::io)?;
        if !options.single_js {
            let html = me_project::web_bundle::host::directory_html();
            fs::write(stage.join("index.html"), html).map_err(WebBuildError::io)?;
            fs::write(stage.join("mengine-web-host.js"), me_project::web_bundle::host::SCRIPT).map_err(WebBuildError::io)?;
        }
        let maps = mesh_textures.stage(&root, stage).map_err(WebBuildError::io)?;
        if let Some(path) = maps.keys().find(|path| path.starts_with("pkg/")) {
            return Err(WebBuildError::io(format!("Mesh texture outside the Web VFS: {path}")));
        }
        let shaders = surface_shaders.stage(&root, stage).map_err(WebBuildError::io)?;
        if let Some(path) = shaders.keys().find(|path| path.starts_with("pkg/")) {
            return Err(WebBuildError::io(format!("Surface shader outside the Web VFS: {path}")));
        }
        crate::project_data_pack::stage(&root, stage, crate::project_data_pack::Sidecars::Portable)
            .map_err(|error| asset_error(error.to_string()))?;
        let auto_detected = if options.preset == features::EnginePreset::Auto {
            features::analyze_staged_features(stage, plan.assets(), fonts.count()).map_err(WebBuildError::io)?
        } else {
            Default::default()
        };
        let mut resolved_features = options.resolve_features(&auto_detected, &fonts)?;
        if sprite_payload.values().any(|path| path.ends_with(".ktx2")) {
            if options.without_features.iter().any(|feature| feature == "ktx2") {
                return Err(WebBuildError::new(2, "RequiredEngineFeatureExcluded", "KTX2 Sprite payload requires ktx2", "Allow ktx2 or unset ME_BASISU_BIN."));
            }
            if let Err(index) = resolved_features.binary_search_by(|feature| feature.as_str().cmp("ktx2")) {
                resolved_features.insert(index, "ktx2".into());
            }
        }
        if !shaders.is_empty() {
            if options.without_features.iter().any(|feature| feature == "surface-shader") {
                return Err(WebBuildError::new(2, "RequiredEngineFeatureExcluded", "Surface shader payload requires surface-shader", "Allow surface-shader or clear the authored bindings."));
            }
            if let Err(index) = resolved_features.binary_search_by(|feature| feature.as_str().cmp("surface-shader")) {
                resolved_features.insert(index, "surface-shader".into());
            }
        }
        if resolved_features.iter().any(|feature| feature == "audio") { audio::stage(&root, stage, plan.assets(), &mixer)?; }
        let bindings = compile(options.profile, &resolved_features)?;
        bindings(stage)?;
        if options.profile == Profile::Release {
            precompile::precompile_stage(stage)?;
        }
        let manifest = plan.manifest_with_features(
            stage,
            &fonts,
            sprite_payload,
            &sprites.authored.animation_sources,
            options.profile,
            options.preset.slug(),
            &resolved_features,
        )?;
        Ok((summary, manifest))
    };
    if options.single_js {
        let (summary, bytes) = single::publish(&output, previous, options.profile, assemble)?;
        println!("Built WebGPU ES module at {} ({} bytes, {} fonts)", output.display(), bytes, summary.fonts_packaged);
    } else {
        let (summary, manifest) = stage_web_package(&output, assemble)?;
        println!("Built WebGpu package at {} ({} fonts, {} bytes, manifest: {})",
            output.display(), summary.fonts_packaged, summary.font_bytes, manifest.display());
    }
    Ok(())
}

fn scripts(root: &Path, entry: &str) -> Result<Vec<(String, PathBuf)>, WebBuildError> {
    let script_error = |message: String| WebBuildError::new(3, "ScriptPreflightFailed", message, "Check the project script entry and ES module sources.");
    let files = crate::script_imports::project_scripts(root).map_err(script_error)?;
    if !entry.is_empty() {
        let path = me_project::relative_path(Path::new(entry)).map_err(|error| script_error(error.to_string()))?;
        let relative = crate::web_manifest::slash(&path);
        if !files.contains(&relative) {
            return Err(script_error(format!("missing or unsupported script entry: {entry}")));
        }
    }
    files.into_iter().map(|relative| {
        let source = crate::font_pack::regular_source(root, Path::new(&relative)).map_err(script_error)?
            .ok_or_else(|| script_error(format!("missing script: {relative}")))?;
        Ok((relative, source))
    }).collect()
}

#[test]
fn web_scripts_keep_flat_project_spelling_once() {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = project.path();
    for dir in ["scenes", "Scripts"] { fs::create_dir(root.join(dir)).unwrap(); }
    let entry = "Scripts/MixerProbe.ts";
    fs::write(root.join(entry), "export default {};").unwrap();
    let files = scripts(root, entry).unwrap();
    assert_eq!(files.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), [entry]);
}

#[test]
fn web_scripts_include_the_template_entry_and_its_siblings_once() {
    let staging = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = staging.path();
    fs::create_dir_all(root.join("scripts/lib")).unwrap();
    for path in ["scripts/main.js", "scripts/lib/game.mjs", "scripts/sdk.d.ts"] { fs::write(root.join(path), "").unwrap(); }
    for nested in [false, true] {
        if nested { fs::create_dir(root.join("assets")).unwrap(); }
        let files = scripts(root, "scripts/main.js").unwrap();
        assert_eq!(files.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), ["scripts/lib/game.mjs", "scripts/main.js"]);
        assert_eq!(scripts(root, "scripts/missing.js").unwrap_err().code, "ScriptPreflightFailed");
    }
}

#[test]
fn web_project_selects_font_assets_from_pack_and_settings() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/web-project-font-features");
    fs::create_dir_all(&base).unwrap();
    let staging = me_project::StagingDir::new(&base).unwrap();
    let root = staging.path();
    let mut settings = me_project::ProjectFontSettings::legacy_default();
    let auto_text = BTreeSet::from(["font".to_owned()]);
    let resolve = |preset, extra: &[&str], fonts: &FontPack| {
        let args = ["project", "--target", "web-wasm", "--out", "web", "--preset", preset].into_iter()
            .chain(extra.iter().copied()).map(str::to_owned).collect::<Vec<_>>();
        Options::parse(&args).unwrap().resolve_features(&auto_text, fonts)
    };
    let has_font_assets = |preset, extra: &[&str], fonts: &FontPack| resolve(preset, extra, fonts).unwrap().iter().any(|feature| feature == "font-assets");
    let legacy = FontPack::collect(root, true, []).unwrap();
    assert_eq!(resolve("auto", &["--without", "font-assets"], &legacy).unwrap(), ["font", "ui"]);
    assert!(has_font_assets("auto", &["--features", "font-assets"], &legacy));
    settings.save(root).unwrap();
    let system_fallback = FontPack::collect(root, true, []).unwrap();
    assert!(!has_font_assets("full", &[], &system_fallback));

    settings.allow_system_fallback = false;
    settings.save(root).unwrap();
    let no_system_fallback = FontPack::collect(root, true, []).unwrap();
    assert_eq!(no_system_fallback.count(), 0);
    let relative = "assets/Font.ttf";
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join(relative), include_bytes!("../../me-ui/assets/fonts/lucide.ttf")).unwrap();
    let meta = me_asset::AssetMeta::for_path(relative, me_asset::ImporterKind::Font);
    meta.write(&root.join(relative)).unwrap();
    settings.allow_system_fallback = true;
    settings.default_font = Some(me_base::FontAssetRef { guid: Some(meta.guid), path: relative.into() });
    settings.save(root).unwrap();
    let packed_font = FontPack::collect(root, true, []).unwrap();
    assert_eq!(packed_font.count(), 1);

    for fonts in [&no_system_fallback, &packed_font] {
        for preset in ["auto", "game-2d", "full"] {
            assert!(has_font_assets(preset, &[], fonts));
            assert_eq!(resolve(preset, &["--without", "font-assets"], fonts).unwrap_err().code, "FontAssetsRequired");
            assert!(!has_font_assets(preset, &["--without", "font,font-assets"], fonts));
            assert!(!has_font_assets(preset, &["--without", "ui,font-assets"], fonts));
        }
        assert!(!has_font_assets("minimal-scene", &[], fonts));
        assert!(has_font_assets("minimal-scene", &["--features", "font"], fonts));
    }
}

fn asset_error(message: String) -> WebBuildError {
    if let Some(error) = animation_error(&message) { return error; }
    WebBuildError::new(3, "AssetCookFailed", message, "Inspect the reported project asset and sidecar.")
}

pub(crate) fn animation_error(message: &str) -> Option<WebBuildError> {
    let reason = message.strip_prefix("AnimationAssetPreflightFailed: ")?;
    Some(WebBuildError::new(3, "AnimationAssetPreflightFailed", reason, "Inspect the referenced motion, Sprite and sidecars."))
}

pub(crate) fn resolve_output(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        if component == Component::ParentDir { normalized.pop(); }
        else { normalized.push(component); }
    }
    let mut parent = normalized.as_path();
    loop {
        match parent.canonicalize() {
            Ok(path) if parent == normalized => return Ok(path),
            Ok(parent_path) => return Ok(parent_path.join(normalized.strip_prefix(parent).expect("an ancestor of output"))),
            Err(error) if error.kind() == ErrorKind::NotFound => parent = parent.parent().ok_or(error)?,
            Err(error) => return Err(error),
        }
    }
}
