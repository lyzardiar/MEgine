//! One-way conversion into native scenes, Prefabs and editable asset sidecars.
mod audio;
mod behaviours;
mod camera;
mod catalog;
mod components;
mod convert;
mod creator_scripts;
mod defaults;
mod fonts;
mod generated_ui;
mod motion;
mod overlays;
mod ports;
mod prefab;
mod recipe;
mod resources;
mod sequence;
mod skeletons;
pub(super) mod sprites;
#[cfg(test)]
mod tests;
mod widgets;

use crate::external_projects::inspect::{output_path, write_json};
use catalog::Catalog;
use convert::{Converter, entity_id};
use me_asset::{AssetMeta, ImporterKind};
use me_project::{Project, ProjectManifest, ProjectSceneEntry, ProjectTemplate, StagingDir};
use serde_json::json;
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
};

struct Options {
    root: PathBuf,
    destination: PathBuf,
    documents: Vec<String>,
    ports: Vec<PathBuf>,
    font: Option<String>,
    builtin_assets: Option<PathBuf>,
    creator_scripts: Option<PathBuf>,
    script_sprites: Vec<resources::ScriptSprite>,
    script_spine_clips: Vec<resources::ScriptSpineClip>,
    overlays: Vec<overlays::Overlay>,
    headless: bool,
}
const USAGE: &str = "--import-cocos <source> --import-to <new project> [--import-recipe <trusted.meimport.json> | --import-document assets/path.scene|.prefab ...] [--import-port <trusted-native-bindings.json>]... [--import-font assets/path.ttf|.otf] [--nographics]";

fn push_document(
    path: String,
    documents: &mut Vec<String>,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    let lower = path.to_ascii_lowercase();
    if !path.starts_with("assets/")
        || ![".scene", ".prefab"]
            .iter()
            .any(|suffix| lower.ends_with(suffix))
        || path.split('/').any(|part| part == ".")
        || me_project::relative_path(Path::new(&path)).is_err()
    {
        return Err(format!(
            "Expected a safe, project-relative scene or Prefab: {path}"
        ));
    }
    if !seen.insert(path.clone()) {
        return Err(format!("Duplicate import document: {path}"));
    }
    documents.push(path);
    Ok(())
}

fn parse(args: &[OsString]) -> Result<Options, String> {
    let (mut root, mut destination) = (None, None);
    let mut documents = Vec::new();
    let mut seen = HashSet::new();
    let mut ports = Vec::new();
    let mut font = None;
    let mut recipe_path = None;
    let mut headless = false;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if flag == "--nographics" || flag == "-nographics" {
            headless = true;
            continue;
        }
        let value = args
            .next()
            .filter(|p| !p.is_empty() && !p.to_string_lossy().starts_with("--"))
            .ok_or(USAGE)?;
        match flag.to_str() {
            Some("--import-cocos") if root.is_none() => root = Some(PathBuf::from(value)),
            Some("--import-to") if destination.is_none() => {
                destination = Some(PathBuf::from(value))
            }
            Some("--import-font") if font.is_none() => {
                font = Some(value.to_str().ok_or(USAGE)?.replace('\\', "/"))
            }
            Some("--import-recipe") if recipe_path.is_none() => {
                recipe_path = Some(PathBuf::from(value))
            }
            Some("--import-port") => ports.push(PathBuf::from(value)),
            Some("--import-document") => {
                let path = value.to_str().ok_or(USAGE)?.replace('\\', "/");
                push_document(path, &mut documents, &mut seen)?;
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    let root = root.ok_or(USAGE)?;
    let mut builtin_assets = None;
    let mut creator_scripts = None;
    let mut script_sprites = Vec::new();
    let mut script_spine_clips = Vec::new();
    let mut overlays = Vec::new();
    if let Some(path) = recipe_path {
        if !documents.is_empty() || !ports.is_empty() || font.is_some() {
            return Err(
                "An import recipe cannot be combined with ad hoc documents, scripts or fonts"
                    .into(),
            );
        }
        let recipe = recipe::load(&path, &root)?;
        for item in recipe.documents {
            push_document(item, &mut documents, &mut seen)?;
        }
        ports = recipe.ports;
        font = recipe.font;
        builtin_assets = recipe.builtin_assets;
        creator_scripts = recipe.creator_scripts;
        script_sprites = recipe.script_sprites;
        script_spine_clips = recipe.script_spine_clips;
        overlays = recipe.overlays;
    }
    Ok(Options {
        root,
        destination: destination.ok_or(USAGE)?,
        documents,
        ports,
        font,
        builtin_assets,
        creator_scripts,
        script_sprites,
        script_spine_clips,
        overlays,
        headless,
    })
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn stem(path: &str) -> String {
    let raw = Path::new(path)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Scene");
    let value = raw
        .chars()
        .take(56)
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    if value.is_empty() || me_project::relative_path(Path::new(&format!("{value}.ron"))).is_err() {
        format!("Scene_{value}")
    } else {
        value
    }
}

fn publish(options: Options) -> Result<PathBuf, String> {
    // Reserve a sibling staging directory. An existing output is never an update
    // target: it may contain authored edits even if the source id still matches.
    let target = output_path(&options.root, &options.destination)?;
    let parent = target.parent().ok_or("Missing output parent")?;
    if options
        .builtin_assets
        .as_ref()
        .is_some_and(|dir| target.starts_with(dir))
    {
        return Err("Output must be outside the built-in assets folder".into());
    }
    if options
        .creator_scripts
        .as_ref()
        .is_some_and(|dir| target.starts_with(dir))
    {
        return Err("Output must be outside the Creator script bundle".into());
    }
    let catalog = Catalog::open(&options.root, options.builtin_assets.as_deref())?;
    let mut documents = options.documents;
    if documents.is_empty() {
        documents.extend(
            catalog
                .assets
                .entries()
                .iter()
                .filter(|asset| asset.kind == "scene")
                .map(|a| a.path.clone()),
        );
    }
    if documents.is_empty() {
        return Err("No scenes found. Select a .prefab with --import-document.".into());
    }
    let mut ports = ports::Ports::load(&options.ports, &catalog, &documents)?;
    let stage = StagingDir::new(parent).map_err(error)?;
    let project = stage.path();
    for dir in ["assets/scenes", "assets/prefabs", "Migration"] {
        fs::create_dir_all(project.join(dir)).map_err(error)?;
    }
    let font = options
        .font
        .as_deref()
        .map(|path| fonts::import(project, &catalog, path))
        .transpose()?;
    let mut scenes = Vec::new();
    let mut summaries = Vec::new();
    let mut converter = Converter {
        project,
        catalog: &catalog,
        sprites: Default::default(),
        script_images: Default::default(),
    };
    // Authoring nodes can use the same initial atlas slice as the running script.
    resources::import(
        &mut converter,
        &options.script_sprites,
        &options.script_spine_clips,
    )?;
    for path in documents {
        let src = catalog.read(&path)?;
        let name = ports.output_name(&path)?.to_owned();
        let (animations, mut native_ports) = ports.bake_skeletons(project, &catalog, &src)?;
        let (mut scene, mut details) = converter.scene(&src, &name, animations)?;
        native_ports.extend(ports.attach(&mut converter, &src, &mut scene, &mut details)?);
        let prefab_path = if path.to_ascii_lowercase().ends_with(".prefab") {
            let relative = format!("assets/prefabs/{name}.prefab.ron");
            scene = prefab::with_prefab(project, &relative, &scene, entity_id(src.root))?;
            Some(relative)
        } else {
            None
        };
        let relative = ports.scene_path(&path)?;
        let saved = project.join(&relative);
        me_scene::save_scene_ron(&saved, &scene).map_err(error)?;
        let reloaded = me_scene_importer::load_scene_ron(&saved).map_err(error)?;
        if reloaded.entities.len() != scene.entities.len() {
            return Err(format!("Lost scene records while saving {relative}"));
        }
        let meta = AssetMeta::for_path(&relative, ImporterKind::Scene);
        meta.write(&saved).map_err(error)?;
        let map_path = format!("Migration/{name}.json");
        let data = json!({
            "source":path, "nativeScene":relative,"nativePrefab":prefab_path,
            "document":src.id,"nativeSceneGuid":meta.guid.to_string(),"conversion":details,"nativePorts":native_ports,
            "components":src.components,"references":src.references,"diagnostics":src.issues,
            "sourceInstances":src.serialized.as_ref().map(|original|original.nodes.iter()
                .filter(|n|n.prefab_asset_path.is_some()).map(|n|json!({"sourceNode":n.object_index,"asset":n.prefab_asset_path,"assetId":n.prefab_asset_id})).collect::<Vec<_>>())
        });
        write_json(&project.join(&map_path), &data)?;
        summaries.push(json!({"source":path,"scene":relative,"prefab":prefab_path,"map":map_path,"nodes":src.nodes.len(),
            "entities":scene.entities.len(),"nativePorts":native_ports.len(),"components":details.converted,"limitations":details.limitations.len()}));
        scenes.push(ProjectSceneEntry {
            guid: meta.guid,
            path: relative,
            enabled: true,
        });
    }
    let counts = overlays::apply(project, &options.overlays, &ports)?;
    for summary in &mut summaries {
        if let Some(count) = summary["source"].as_str().and_then(|path| counts.get(path)) {
            summary["entities"] = json!(count);
        }
    }
    let manifest = ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION,
        name: stem(
            target
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("Imported"),
        ),
        engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None,
        template: Some(ProjectTemplate::Canvas2D),
        startup_scene: scenes[0].path.clone(),
        scenes: Some(scenes),
        script_entry: String::new(),
    };
    me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, false)
        .map_err(error)?;
    ports.validate_index(project)?;
    Project::open(project)
        .and_then(|p| p.scene_list())
        .map_err(error)?;
    write_json(
        &project.join("Migration/cocos-import.json"),
        &json!({
            "schema":1,"sourceVersion":super::VERSION, "sourceFingerprint":catalog.source.fingerprint(),
            "indexed":catalog.assets.entries().len(), "indexIssues":catalog.issues, "documents":summaries,
            "importedFont":font.as_ref().map(|f|json!({"source":options.font,"path":f.path,"guid":f.guid.map(|g|g.to_string())})),
            "creatorScriptSettings":options.creator_scripts.as_ref().map(|_|me_project::creator_scripts::SETTINGS_PATH),
            "notes":["Entry 0 is the native startup scene.","Nested Prefab occurrences are expanded with supported overrides.",
            "Only selected native behaviours and explicitly mapped TypeScript components run. Check the document maps for bindings and limitations."]
        }),
    )?;
    if let Some(bundle) = &options.creator_scripts {
        creator_scripts::install(bundle, project)?;
        me_project::creator_scripts::compile_if_enabled(project).map_err(error)?;
    }
    catalog.validate()?;
    stage.publish(&target).map_err(error)?;
    Ok(target)
}

/// Replace the import command with the ordinary native startup path. No Cocos
/// session, retained source lock or custom workspace participates after publish.
pub(crate) fn import(args: &[OsString]) -> Result<Vec<OsString>, String> {
    let options = parse(args)?;
    let headless = options.headless;
    let target = publish(options)?;
    println!(
        "Imported native project at {}. See Migration/cocos-import.json for compatibility details.",
        target.display()
    );
    let mut args = vec!["--project".into(), target.into_os_string()];
    if headless {
        args.push("--nographics".into());
    }
    Ok(args)
}
