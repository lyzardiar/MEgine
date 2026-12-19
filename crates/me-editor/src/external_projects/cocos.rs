mod assets;
mod instances;
pub(crate) mod native;
mod preview;
mod references;
mod scene;
#[cfg(test)]
mod tests;

use serde_json::Value;

use super::{Adapter, Dataset, Declaration, Issue, Probe, Source};
pub(crate) use assets::{Asset, AssetIndex};
pub(super) use assets::canonical_uuid;
pub(crate) use preview::{Prepared, Preview};
pub(crate) use references::Reference;
pub(crate) use scene::{Node, Scene};

pub(super) const VERSION: &str = "3.8.5";
const MANIFEST: &str = "package.json";
const PROJECT_SETTINGS: &str = "settings/v2/packages/project.json";

pub(super) struct Cocos;
pub(super) static COCOS: Cocos = Cocos;

impl Adapter for Cocos {
    fn declaration(&self) -> Declaration {
        Declaration {
            id: "cocos.creator", api_major: 1, name: "Cocos Creator", versions: &[VERSION],
            markers: &["package.json:creator", "assets/"], capabilities: &["tree", "references", "hierarchy", "preview", "compatibilityReport", "prefab"],
        }
    }

    fn retain_file(&self, path: &str) -> bool {
        path == PROJECT_SETTINGS || path.starts_with("assets/") && path.rsplit_once('.').is_some_and(|(_, extension)| {
            matches!(extension.to_ascii_lowercase().as_str(), "meta" | "scene")
        })
    }

    fn probe(&self, source: &Source) -> Probe {
        let assets = match source.exists("assets") {
            Ok(assets) => assets,
            Err(error) => return rejected("INVALID_PROJECT", error.issue("assets")),
        };
        let manifest = match source.file(MANIFEST) {
            Ok(Some(bytes)) => bytes,
            Ok(None) if !assets => return Probe { status: "NOT_RECOGNIZED", ..Probe::default() },
            Ok(None) => return rejected("INVALID_PROJECT", Issue::new("error", "INVALID_PROJECT", MANIFEST)),
            Err(error) => return rejected("INVALID_PROJECT", error.issue(MANIFEST)),
        };
        let Ok(manifest) = serde_json::from_slice::<Value>(&manifest) else {
            return rejected("INVALID_PROJECT", Issue::new("error", "INVALID_PROJECT", MANIFEST));
        };
        let creator = manifest.get("creator");
        if creator.is_none() && !assets && manifest.is_object() { return Probe { status: "NOT_RECOGNIZED", ..Probe::default() }; }
        if !creator.is_some_and(Value::is_object) || !assets {
            let mut issue = Issue::new("error", "INVALID_PROJECT", MANIFEST);
            issue.property_path = Some(if !assets { "assets/" } else { "creator" }.into());
            return rejected("INVALID_PROJECT", issue);
        }
        let name = manifest.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        let version = manifest.pointer("/creator/version").cloned();
        let status = match version.as_ref().and_then(Value::as_str) {
            Some(VERSION) => "MATCHED",
            Some(value) if semver::Version::parse(value).is_ok() => "VERSION_UNSUPPORTED",
            _ => "VERSION_UNKNOWN",
        };
        let issues = if status == "MATCHED" { Vec::new() } else {
            let mut issue = Issue::new("error", status, MANIFEST);
            issue.property_path = Some("creator.version".into());
            issue.raw_token = version.clone();
            issue.message = Some(match (status, &version) {
                ("VERSION_UNSUPPORTED", _) => "This adapter supports Creator 3.8.5.",
                (_, None) => "The Creator version field is missing.",
                _ => "The Creator version field requires a semantic version string.",
            }.into());
            vec![issue]
        };
        Probe { status, name, version, issues, ..Probe::default() }
    }

    fn open(&self, source: &Source, _probe: &Probe) -> Result<Dataset, Issue> {
        let mut issues = Vec::new();
        let assets = AssetIndex::build(source, &mut issues)?;
        let design = design_resolution(source, &mut issues);
        let mut textures = preview::TextureCache::default();
        let mut scenes = Vec::new();
        for asset in assets.entries().iter().filter(|asset| asset.kind == "scene") {
            source.check_cancelled().map_err(|error| error.issue(&asset.path))?;
            match Scene::read(source, &assets, asset, design) {
                Ok(scene) => {
                    let scene = prepare_document(scene, source, &assets, &mut textures)?;
                    issues.extend(scene.issues.iter().cloned());
                    scenes.push(scene);
                }
                Err(issue) => issues.push(issue),
            }
        }
        source.check_cancelled().map_err(|error| error.issue(""))?;
        Ok(Dataset { assets: std::sync::Arc::new(assets), scenes, issues })
    }
}

pub(super) fn read_document(source: &Source, assets: &AssetIndex, path: &str) -> Result<Scene, Issue> {
    let asset = assets.entries().iter().find(|entry| matches!(entry.kind.as_str(), "prefab" | "scene") && entry.path == path)
        .ok_or_else(|| Issue::new("error", "MISSING_ASSET", path))?;
    source.ensure_current().map_err(|error| error.issue(path))?;
    let design = design_resolution(source, &mut Vec::new());
    let scene = Scene::read(source, assets, asset, design)?;
    prepare_document(scene, source, assets, &mut preview::TextureCache::default())
}

pub(super) fn linked_dependencies(scene: &Scene) -> impl Iterator<Item = &str> {
    std::iter::once(scene).chain(scene.serialized.as_deref()).flat_map(|view| {
        let scripts = view.components.iter().filter_map(|component| component.script_path.as_deref());
        scripts.chain(view.references.iter().flat_map(|reference| {
            reference.target_path.as_deref().into_iter().chain(reference.candidates.iter().map(|item| item.path.as_str()))
        }))
    })
}

fn prepare_document(mut scene: Scene, source: &Source, assets: &AssetIndex, textures: &mut preview::TextureCache) -> Result<Scene, Issue> {
    match instances::expand(&scene, source, assets) {
        Ok(Some(mut view)) => {
            // Preserve serialized indices for export. The UI, references and image
            // all refer to the same effective hierarchy, including overrides.
            view.serialized = Some(Box::new(scene));
            scene = view;
        }
        Ok(None) => {}
        Err(issue) if matches!(issue.code, "SOURCE_CHANGED" | "CANCELLED") => return Err(issue),
        Err(issue) => scene.issues.push(issue),
    }
    source.ensure_current().map_err(|error| error.issue(&scene.path))?;
    let prepared = preview::prepare(&scene, assets, source, textures);
    source.ensure_current().map_err(|error| error.issue(&scene.path))?;
    scene.issues.extend(prepared.issues.iter().cloned());
    scene.preview = Some(prepared);
    Ok(scene)
}

fn rejected(status: &'static str, issue: Issue) -> Probe {
    Probe { status, issues: vec![issue], ..Probe::default() }
}

fn design_resolution(source: &Source, issues: &mut Vec<Issue>) -> Option<[f32; 2]> {
    let bytes = match source.file(PROJECT_SETTINGS) {
        Ok(result) => result?,
        Err(error) => { issues.push(error.issue(PROJECT_SETTINGS)); return None; }
    };
    let value = match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) => value,
        Err(_) => { issues.push(Issue::new("warning", "INVALID_PROJECT_SETTINGS", PROJECT_SETTINGS)); return None; }
    };
    let Some(resolution) = value.pointer("/general/designResolution") else { return None; };
    let dimension = |key: &str| resolution[key].as_f64().map(|n| n as f32).filter(|n| n.is_finite() && *n > 0.0);
    dimension("width").zip(dimension("height")).map(|(width, height)| [width, height]).or_else(|| {
        let mut issue = Issue::new("warning", "INVALID_PROJECT_SETTINGS", PROJECT_SETTINGS);
        issue.property_path = Some("general.designResolution".into());
        issues.push(issue);
        None
    })
}
