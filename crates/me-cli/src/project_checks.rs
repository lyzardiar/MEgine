//! Project validation, host export diagnostics and headless script smoke tests.

pub(crate) mod assets;
mod migrate_meta;
mod references;
mod scripts;
#[cfg(test)]
pub(crate) mod tests;

use crate::package_scenes::{is_scene, read_scene};
use me_app::{App, CorePlugin};
use me_cli::android_apk::{self, AndroidAbi};
use me_project::{Project, relative_path};
use me_scene::{PrefabSourceRegistry, SceneAsset};
use std::{collections::BTreeSet, ffi::OsString, path::{Path, PathBuf}};

pub(crate) const USAGE: [&str; 6] = [
    "me-cli validate <project>",
    "me-cli doctor [--target web-wasm|android-apk] [--abi <csv>] [--project <dir>]",
    "me-cli test <project> [--frames <count>]",
    "me-cli migrate-meta <project> [--apply]    Preview missing model, texture and audio sidecars",
    "me-cli migrate-scenes <project> [--include-meta | --restore <backup-id>] [--dry-run]",
    "me-cli script-sdk <project>    Create or update generated TypeScript declarations",
];

pub(crate) fn run(args: &[OsString]) -> Result<(), i32> {
    let tail = &args[1..];
    let (usage, command): (_, fn(&[OsString]) -> Result<(), (i32, String)>) = match args[0].to_str() {
        Some("validate") => (USAGE[0], validate_command),
        Some("doctor") => (USAGE[1], doctor),
        Some("test") => (USAGE[2], test_command),
        Some("migrate-meta") => (USAGE[3], migrate_meta::command),
        Some("migrate-scenes") => (USAGE[4], crate::migrate_scenes::command),
        Some("script-sdk") => (USAGE[5], script_sdk),
        _ => return Err(2),
    };
    if tail.len() == 1 && (tail[0] == "--help" || tail[0] == "-h") {
        println!("Usage: {usage}");
        return Ok(());
    }
    command(tail).map_err(|(exit, message)| {
        eprintln!("me-cli {}: {message}", args[0].to_string_lossy());
        if exit == 2 { eprintln!("Usage: {usage}"); }
        exit
    })
}

type CommandError = (i32, String);

fn invalid(message: impl Into<String>) -> CommandError { (2, message.into()) }

fn open_project(args: &[OsString]) -> Result<Project, CommandError> {
    let path = args.first().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with('-'))
        .ok_or_else(|| invalid("missing <project>"))?;
    Project::open(Path::new(path)).map_err(|error| (3, error.to_string()))
}

fn script_sdk(args: &[OsString]) -> Result<(), CommandError> {
    use me_project::active_lock::{ActiveRole, ExclusiveProjectLock};
    use me_scene::project_scripts::{SdkStatus, ensure};
    if args.len() != 1 { return Err(invalid("script-sdk requires a single project path")); }
    let project = open_project(args)?;
    let _lock = ExclusiveProjectLock::acquire(&project.root, ActiveRole::Cli, "ScriptSdk", None).map_err(|err| (3, err.to_string()))?;
    let report = ensure(&project.root, true).map_err(|err| (3, err.to_string()))?;
    if matches!(report.sdk, SdkStatus::Custom | SdkStatus::Stale) {
        return Err((3, "Kept unverified scripts/sdk/mengine.d.ts. Back up custom declarations and move the file before regenerating.".into()));
    }
    println!("scripts/sdk/mengine.d.ts {:?}. tsconfig.json {}.", report.sdk, if report.config_created { "created" } else { "preserved" });
    Ok(())
}

fn validate_command(args: &[OsString]) -> Result<(), CommandError> {
    if args.len() > 1 { return Err(invalid("validate accepts a single project path")); }
    let project = open_project(args)?;
    let mut issues = Vec::new();
    let (scenes, sidecars, scripts) = validate(&project, &mut issues);
    for issue in &issues { eprintln!("error: {issue}"); }
    if !issues.is_empty() { return Err((3, format!("{} validation error(s)", issues.len()))); }
    println!("Validated {} ({} scene(s), {} sidecar(s), {} script(s))", project.manifest.name, scenes, sidecars, scripts);
    Ok(())
}

fn validate(project: &Project, issues: &mut Vec<String>) -> (usize, usize, usize) {
    let files = assets::Inventory::scan(project, issues);
    for (path, kind) in &files.missing {
        issues.push(format!("{}: missing {kind:?} metadata", me_asset::AssetMeta::sidecar_path(path).display()));
    }
    if let Err(error) = me_asset::project_data::validate(&project.root) { issues.push(error.to_string()); }
    validate_inventory(project, &files, issues)
}

fn validate_inventory(project: &Project, files: &assets::Inventory, issues: &mut Vec<String>) -> (usize, usize, usize) {
    let mut paths = files.sources.iter().filter(|path| {
        is_scene(path, ".mscene.ron") || is_scene(path, ".mscene.bin") && !files.sources.contains(&path.with_extension("ron"))
    }).cloned().collect::<BTreeSet<_>>();
    paths.extend(scene_paths(project, issues));
    let mut prefab_registry = None;
    let mut scenes = Vec::new();
    for path in paths {
        if let Some(scene) = record(load_scene(project, &path, &mut prefab_registry), issues) { scenes.push((path, scene)); }
    }
    if let Some(mut bindings) = record(crate::typed_data::TypedDataBindings::new(&project.root, &project.manifest.script_entry), issues) {
        for (path, scene) in &mut scenes { record(bindings.check(path, scene), issues); }
        if let Some(mut prefabs) = record(crate::package_scenes::read_runtime_prefabs(&project.root, prefab_registry), issues) {
            for (path, scene) in &mut prefabs {
                if let Some(scene) = scene { record(bindings.check(path, scene), issues); }
            }
        }
    }
    references::check(project, files, &mut scenes, issues);
    let scripts = scripts::check(project, files, &scenes, issues);
    (scenes.len(), files.sidecars, scripts)
}

fn scene_paths(project: &Project, issues: &mut Vec<String>) -> Vec<PathBuf> {
    let list = match project.scene_list() {
        Ok(list) => list,
        Err(error) => { issues.push(error.to_string()); return Vec::new(); }
    };
    for warning in list.warnings {
        if !list.issues.iter().any(|(enabled, issue)| *enabled && issue.code == warning.code && issue.message == warning.message) { eprintln!("warning: {warning}"); }
    }
    for (enabled, issue) in list.issues {
        if enabled && (project.manifest.scenes.is_some() || issue.code != "SceneMetaMissing") { issues.push(issue.to_string()); }
    }
    if let Err(error) = list.catalog.startup() { issues.push(error.to_string()); }
    list.catalog.enabled().iter().map(|entry| PathBuf::from(&entry.path)).collect()
}

fn project_file(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let relative = relative_path(path).map_err(|error| error.to_string())?;
    crate::font_pack::regular_source(root, &relative)?.ok_or_else(|| format!("{}: file is missing", relative.display()))
}

fn load_scene(project: &Project, path: &Path, prefabs: &mut Option<PrefabSourceRegistry>) -> Result<SceneAsset, String> {
    if ![".mscene.ron", ".mscene.bin"].iter().any(|suffix| is_scene(path, suffix)) {
        return Err(format!("{}: expected an .mscene.ron or .mscene.bin scene", path.display()));
    }
    let source = project_file(&project.root, path)?;
    let (scene, _) = read_scene(&project.root, path, &source, prefabs)?;
    me_scene::format::validate_scene_for_restore(&scene).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(scene)
}

fn record<T, E: std::fmt::Display>(result: Result<T, E>, issues: &mut Vec<String>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => { issues.push(error.to_string()); None }
    }
}

fn doctor(args: &[OsString]) -> Result<(), CommandError> {
    let mut target = None;
    let mut abis = None;
    let mut project = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--target") if target.is_none() => {
                target = Some(args.next().and_then(|value| value.to_str()).filter(|value| matches!(*value, "web-wasm" | "android-apk"))
                    .ok_or_else(|| invalid("--target requires web-wasm or android-apk"))?);
            }
            Some("--abi" | "--abis") if abis.is_none() => {
                let value = args.next().and_then(|value| value.to_str()).ok_or_else(|| invalid("--abi requires an ABI list"))?;
                let values = value.split(',').map(|value| match value {
                    "arm64-v8a" => Ok(AndroidAbi::Arm64V8a),
                    "x86_64" => Ok(AndroidAbi::X86_64),
                    _ => Err(invalid(format!("unsupported Android ABI {value:?}"))),
                }).collect::<Result<BTreeSet<_>, _>>()?;
                abis = Some(values.into_iter().collect::<Vec<_>>());
            }
            Some("--project") if project.is_none() => {
                let path = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with('-'))
                    .ok_or_else(|| invalid("--project requires a directory"))?;
                let root = PathBuf::from(path);
                if !root.is_dir() { return Err(invalid(format!("{}: expected a directory", root.display()))); }
                project = Some(root);
            }
            _ => return Err(invalid(format!("duplicate or invalid argument {flag:?}"))),
        }
    }
    if target == Some("web-wasm") && (abis.is_some() || project.is_some()) {
        return Err(invalid("--abi and --project apply to Android"));
    }
    let mut failed = false;
    if target != Some("android-apk") {
        match crate::toolchain_check::WebToolchain::probe() {
            Ok(_) => println!("web-wasm: ready"),
            Err(error) => { eprintln!("web-wasm: {error}"); failed = true; }
        }
    }
    if target != Some("web-wasm") {
        let abis = abis.unwrap_or_else(|| vec![AndroidAbi::Arm64V8a]);
        let root = project.as_deref().unwrap_or_else(|| Path::new("."));
        match android_apk::preflight_for_cli(root, &abis) {
            Ok(_) => println!("android-apk: ready ({})", abis.iter().map(|abi| abi.name()).collect::<Vec<_>>().join(", ")),
            Err(error) => { eprintln!("android-apk: {error}"); failed = true; }
        }
    }
    if failed { return Err((4, "export toolchain checks failed".into())); }
    Ok(())
}

fn test_command(args: &[OsString]) -> Result<(), CommandError> {
    let frames = match args.get(1..) {
        None | Some([]) => 2,
        Some([flag, value]) if flag == "--frames" => value.to_str().and_then(|value| value.parse::<u32>().ok()).filter(|value| *value > 0)
            .ok_or_else(|| invalid("--frames requires a positive frame count"))?,
        _ => return Err(invalid("expected <project> [--frames <count>]")),
    };
    let project = open_project(args)?;
    let data = me_asset::project_data::scan(&project.root).map_err(|error| (3, error.to_string()))?;
    let mut issues = Vec::new();
    let paths = scene_paths(&project, &mut issues);
    if !issues.is_empty() { return Err((3, issues.join("\n"))); }
    let mut prefabs = None;
    let mut passed = 0;
    let mut failed = 0;
    for path in paths {
        match load_scene(&project, &path, &mut prefabs).and_then(|scene| run_scene(&project, &scene, frames, &data)) {
            Ok(()) => { println!("PASS {}", path.display()); passed += 1; }
            Err(error) => { eprintln!("FAIL {}: {error}", path.display()); failed += 1; }
        }
    }
    println!("Headless project tests: {passed} passed, {failed} failed ({frames} frames per scene)");
    if failed != 0 { return Err((5, "headless project tests failed".into())); }
    Ok(())
}

fn run_scene(project: &Project, scene: &SceneAsset, frames: u32, data: &[(me_base::AssetGuid, String)]) -> Result<(), String> {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(me_render::RenderPlugin).add_plugin(me_physics::PhysicsPlugin)
        .add_plugin(me_scene::ScenePlugin).add_plugin(me_script::ScriptPlugin);
    me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|error| error.to_string())?;
    let entry = (!project.manifest.script_entry.is_empty()).then(|| project.manifest.script_entry.clone());
    let options = me_script::ScriptSessionOptions::player(&project.root, entry).with_adapter(me_scene::SceneScriptHost);
    let sources = me_script::ScriptAssetSources::project(&project.root, data.iter().cloned()).map_err(|error| error.to_string())?;
    app.world.insert_resource(sources);
    me_script::begin_play_session(&mut app.world, options).map_err(|error| error.to_string())?;
    let mut errors = Vec::new();
    collect_script_errors(&mut app, &mut errors);
    for _ in 0..frames {
        if !errors.is_empty() { break; }
        app.tick_fixed_once();
        collect_script_errors(&mut app, &mut errors);
    }
    me_script::end_play_session(&mut app.world);
    collect_script_errors(&mut app, &mut errors);
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

fn collect_script_errors(app: &mut App, errors: &mut Vec<String>) {
    for log in app.world.non_send_mut::<me_script::ScriptHost>().drain_logs() {
        if log.level == me_script::ScriptLogLevel::Error {
            errors.push(format!("{}: {}", log.origin.hook, log.formatted_message()));
        }
    }
}
