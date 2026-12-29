//! Project-scoped, recoverable authoring scene and sidecar upgrades.
mod backup;
mod files;
#[cfg(test)]
mod tests;

use crate::project_checks::assets::{compatible_importer, expected_importer};
use me_asset::{AssetMeta, meta::ASSET_META_SCHEMA_VERSION};
use me_project::{Project, active_lock::{ActiveRole, ExclusiveProjectLock}, cache_paths::valid_tx_id};
use me_scene::format::{SCENE_SCHEMA_VERSION, encode_scene_bin, prepare_scene_ron_canonical};
use me_scene_importer::{load_scene_bin_bytes_with_diagnostics, load_scene_ron_bytes_with_diagnostics};
use std::{collections::{BTreeMap, BTreeSet}, ffi::OsString, path::{Path, PathBuf}};

type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Options {
    include_meta: bool,
    restore: Option<String>,
    dry_run: bool,
}

impl Options {
    fn parse(args: &[OsString]) -> Result<(&Path, Self)> {
        let (project, flags) = args.split_first().filter(|(arg, _)| !arg.is_empty() && !arg.to_string_lossy().starts_with('-'))
            .ok_or("missing <project>")?;
        let mut options = Self::default();
        let mut flags = flags.iter();
        while let Some(arg) = flags.next() {
            match arg.to_str() {
                Some("--dry-run") if !options.dry_run => options.dry_run = true,
                Some("--include-meta") if !options.include_meta && options.restore.is_none() => options.include_meta = true,
                Some("--restore") if !options.include_meta && options.restore.is_none() => {
                    let id = flags.next().and_then(|value| value.to_str()).filter(|id| valid_tx_id(id)).ok_or("invalid backup ID")?;
                    options.restore = Some(id.to_owned());
                }
                _ => return Err(format!("invalid, duplicate or incompatible option: {}", arg.to_string_lossy())),
            }
        }
        Ok((Path::new(project), options))
    }
}

pub(crate) fn command(args: &[OsString]) -> std::result::Result<(), (i32, String)> {
    let (path, options) = Options::parse(args).map_err(|error| (2, error))?;
    run(path, &options).map(|_| ()).map_err(|error| (3, error))
}

fn run(path: &Path, options: &Options) -> Result<Option<String>> {
    let (project, manifest) = Project::open_with_manifest_source(path).map_err(|error| error.to_string())?;
    let root = &project.root;
    let _root = me_project::pin_plain_directory(root).map_err(|error| error.to_string())?;
    let _lock = (!options.dry_run).then(|| ExclusiveProjectLock::acquire(root, ActiveRole::Cli, "MigrateScenes", None))
        .transpose().map_err(|error| error.to_string())?;
    let revision = files::digest(&manifest);
    files::check(root, Path::new(me_project::PROJECT_FILE), &revision)?;
    let paths = files::inventory(&project, options.include_meta || options.restore.is_some())?;
    let (plan, skipped) = if let Some(id) = &options.restore {
        backup::restore(root, &revision, id, &paths).map_err(|error| format!("backup {id}: {error}"))?
    } else {
        upgrade(root, &paths)?
    };
    let verb = if options.restore.is_some() { "restore" } else { "migrate" };
    for change in &plan {
        println!("{}{} {} (v{} -> v{})", if options.dry_run { "[dry-run] " } else { "" }, verb,
            change.path.display(), change.from, change.to);
    }
    let mut backup_id = options.restore.clone();
    if !options.dry_run && !plan.is_empty() {
        if backup_id.is_none() {
            let id = backup::save(root, &revision, &plan)?;
            println!("Backup: {}/{} (use --restore {id})", backup::BASE, id);
            backup_id = Some(id);
        }
        let id = backup_id.as_deref().unwrap();
        backup::apply(root, &revision, &plan).map_err(|error| format!("{error}. Backup retained at {}/{id} (use --restore {id})", backup::BASE))?;
    }
    println!("migrate-scenes {verb} complete: {} changed, {skipped} unchanged{}",
        plan.len(), if options.dry_run { " (dry-run)" } else { "" });
    Ok(backup_id)
}

struct Change {
    path: PathBuf,
    from: u32,
    to: u32,
    before: Vec<u8>,
    after: Vec<u8>,
    companion: Option<files::Companion>,
}

fn upgrade(root: &Path, paths: &BTreeSet<PathBuf>) -> Result<(Vec<Change>, usize)> {
    let mut plan = Vec::new();
    let mut identities = BTreeMap::new();
    for path in paths {
        let before = files::read(root, path)?;
        let result = if files::is_meta(path) {
            upgrade_meta(path, &before, &mut identities)
        } else {
            upgrade_scene(&root.join(path), &before)
        };
        let Some((from, to, after)) = result.map_err(|error| format!("{}: {error}", path.display()))? else { continue; };
        plan.push(Change { path: path.clone(), from, to, before, after, companion: None });
    }
    let changing = plan.iter().map(|item| item.path.clone()).collect::<BTreeSet<_>>();
    for item in &mut plan {
        item.companion = files::companion(root, &item.path, &changing)?;
    }
    let skipped = paths.len() - plan.len();
    Ok((plan, skipped))
}

fn upgrade_scene(path: &Path, bytes: &[u8]) -> Result<Option<(u32, u32, Vec<u8>)>> {
    let binary = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bin"));
    let load = if binary { load_scene_bin_bytes_with_diagnostics } else { load_scene_ron_bytes_with_diagnostics };
    let (scene, diagnostics) = load(path, bytes).map_err(|err| err.to_string())?;
    if !diagnostics.upgraded_from_legacy() { return Ok(None); }
    let encoded = if binary {
        encode_scene_bin(&scene)
    } else {
        prepare_scene_ron_canonical(path, &scene).map(String::into_bytes)
    }.map_err(|err| err.to_string())?;
    let (decoded, check) = load(path, &encoded).map_err(|err| err.to_string())?;
    let ids = |value: &me_scene::SceneAsset| value.entities.iter().map(|entity| (entity.stable_id, entity.parent_id)).collect::<BTreeSet<_>>();
    if check.source_schema_version != SCENE_SCHEMA_VERSION || decoded.entities.len() != scene.entities.len() || ids(&decoded) != ids(&scene) {
        return Err("scene round-trip validation failed".into());
    }
    Ok(Some((diagnostics.source_schema_version, SCENE_SCHEMA_VERSION, encoded)))
}

fn upgrade_meta(path: &Path, bytes: &[u8], identities: &mut BTreeMap<me_base::AssetGuid, PathBuf>) -> Result<Option<(u32, u32, Vec<u8>)>> {
    let mut meta = AssetMeta::parse_bytes(bytes).map_err(|error| format!("cannot upgrade metadata without explicit settings: {error}"))?;
    if meta.guid.is_zero() { return Err("empty GUID".into()); }
    if let Some(other) = identities.insert(meta.guid, path.to_owned()) {
        return Err(format!("GUID {} also used by {}", meta.guid, other.display()));
    }
    if let Some(expected) = expected_importer(&path.with_extension("")) && !compatible_importer(expected, meta.importer) {
        return Err(format!("expected {expected:?} metadata, found {:?}", meta.importer));
    }
    if meta.schema_version == ASSET_META_SCHEMA_VERSION { return Ok(None); }
    if meta.schema_version != 1 || ASSET_META_SCHEMA_VERSION != 2 || bytes.starts_with(me_base::MEBIN_MAGIC) {
        return Err(format!("no lossless converter for metadata v{}", meta.schema_version));
    }
    // v1 -> v2 only adds defaulted fields. Patch the scalar, retaining BOM, comments and vendor fields.
    let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    meta.schema_version = ASSET_META_SCHEMA_VERSION;
    let expected = ron::to_string(&meta).map_err(|error| error.to_string())?;
    for (offset, field) in source.match_indices("schema_version") {
        let Some(value) = source[offset + field.len()..].trim_start().strip_prefix(':').map(str::trim_start) else { continue; };
        if !value.starts_with('1') { continue; }
        let mut encoded = bytes.to_vec();
        encoded[source.len() - value.len()] = b'2';
        if let Ok(check) = AssetMeta::parse_bytes(&encoded) && ron::to_string(&check).is_ok_and(|text| text == expected) {
            return Ok(Some((1, ASSET_META_SCHEMA_VERSION, encoded)));
        }
    }
    Err("expected a losslessly editable v1 schema_version scalar".into())
}
