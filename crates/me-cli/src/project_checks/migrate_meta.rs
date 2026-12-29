//! Materialize read-only import defaults for legacy, path-addressed sources.

use super::{CommandError, assets::Inventory, invalid, open_project, project_file, validate, validate_inventory};
use me_asset::{AssetMeta, AudioImportSettings, ImporterKind};
use me_project::{Project, ProjectError, active_lock::{ActiveRole, ExclusiveProjectLock}};
use std::{collections::BTreeSet, ffi::OsString, fs, path::{Path, PathBuf}, time::SystemTime};

pub(super) fn command(args: &[OsString]) -> Result<(), CommandError> {
    if args.len() > 2 || args.get(1).is_some_and(|flag| flag != "--apply") { return Err(invalid("expected <project> [--apply]")); }
    let project = open_project(args)?;
    let apply = args.len() == 2;
    let count = migrate(&project, apply).map_err(|error| (3, error))?;
    println!("{} {count} missing sidecar(s)", if apply { "Created" } else { "Preview only, would create" });
    Ok(())
}

struct Addition {
    relative: PathBuf,
    revision: (u64, SystemTime),
    bytes: Vec<u8>,
}

fn revision(project: &Project, relative: &Path) -> Result<(u64, SystemTime), String> {
    let source = project_file(&project.root, relative)?;
    let meta = fs::metadata(source).map_err(|error| error.to_string())?;
    Ok((meta.len(), meta.modified().map_err(|error| error.to_string())?))
}

fn plan(project: &Project) -> Result<Vec<Addition>, String> {
    let mut issues = Vec::new();
    let mut inventory = Inventory::scan(project, &mut issues);
    // In particular, never guess a new identity for a broken GUID reference.
    validate_inventory(project, &inventory, &mut issues);
    if !issues.is_empty() { return Err(issues.join("\n")); }
    let mut additions = Vec::new();
    let mut names = inventory.sources.iter().map(|path| crate::web_manifest::slash(path).to_lowercase()).collect::<BTreeSet<_>>();
    for (relative, importer) in inventory.missing {
        let name = relative.to_str().ok_or_else(|| format!("Non-UTF-8 asset: {}", relative.display()))?.replace('\\', "/");
        let sidecar = AssetMeta::sidecar_path(&relative);
        if !names.insert(format!("{}.meta", name.to_lowercase())) ||
            !fs::symlink_metadata(project.root.join(&sidecar)).is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound) {
            return Err(format!("{name}.meta: path is reserved or ambiguous"));
        }
        let revision = revision(project, &relative)?;
        let importer = match importer {
            ImporterKind::TextureColor if crate::cook::is_normal_map(&relative) => ImporterKind::TextureNormal,
            ImporterKind::TextureColor | ImporterKind::GltfMesh | ImporterKind::Audio => importer,
            _ => return Err(format!("{name}: restore the original {importer:?} sidecar before migration")),
        };
        let mut meta = AssetMeta::for_path(&name, importer);
        if importer == ImporterKind::Audio {
            let probe = me_asset::probe_audio_file(&project.root.join(&relative)).map_err(|err| format!("{name}: {err}"))?;
            meta.audio = AudioImportSettings::for_source(probe.total_frames, probe.sample_rate_hz);
        } else if name.to_ascii_lowercase().ends_with(".hdr") || name.to_ascii_lowercase().ends_with("_orm.png") {
            meta.texture.srgb = false;
        }
        if let Some((previous, _)) = inventory.guids.insert(meta.guid, (relative.clone(), importer)) {
            return Err(format!("{name}: GUID {} already used by {}", meta.guid, previous.display()));
        }
        let bytes = ron::to_string(&meta).map_err(|error| error.to_string())?.into_bytes();
        println!("{name}.meta  {importer:?}  {}", meta.guid);
        additions.push(Addition { relative, revision, bytes });
    }
    Ok(additions)
}

pub(super) fn migrate(project: &Project, apply: bool) -> Result<usize, String> {
    let _lock = apply.then(|| ExclusiveProjectLock::acquire(&project.root, ActiveRole::Cli, "MigrateMetadata", None))
        .transpose().map_err(|error| error.to_string())?;
    let additions = plan(project)?;
    if apply && !additions.is_empty() { publish(project, &additions)?; }
    Ok(additions.len())
}

fn publish(project: &Project, additions: &[Addition]) -> Result<(), String> {
    let mut written = 0;
    let result = (|| {
        for item in additions {
            let target = AssetMeta::sidecar_path(&project.root.join(&item.relative));
            let parent = target.parent().unwrap();
            let check = || {
                if revision(project, &item.relative).ok() == Some(item.revision) { Ok(()) }
                else { Err(ProjectError::at("SourceChanged", &item.relative, "re-run the preview")) }
            };
            check().map_err(|err| err.to_string())?;
            let _pin = me_project::pin_plain_directory(parent).map_err(|err| err.to_string())?;
            me_project::atomic_bytes_checked(&target, parent, &item.bytes, false, check).map_err(|err| err.to_string())?;
            written += 1;
        }
        let mut issues = Vec::new();
        validate(project, &mut issues);
        if issues.is_empty() { Ok(()) } else { Err(issues.join("\n")) }
    })();
    if let Err(mut error) = result {
        for item in additions[..written].iter().rev() {
            let relative = AssetMeta::sidecar_path(&item.relative);
            let removed = project_file(&project.root, &relative).is_ok_and(|path| {
                fs::read(&path).is_ok_and(|data| data == item.bytes) && fs::remove_file(path).is_ok()
            });
            if !removed { error.push_str(&format!("\nInspect {}: rollback skipped", relative.display())); }
        }
        return Err(error);
    }
    Ok(())
}

#[test]
fn migrate_meta_rolls_back_only_its_own_additions_on_a_late_conflict() {
    let (_dir, project) = super::tests::fixture();
    let root = &project.root;
    fs::write(root.join("scripts/main.ts"), "export {};").unwrap();
    for name in ["assets/a.glb", "assets/b.glb"] { fs::write(root.join(name), "model").unwrap(); }
    let additions = plan(&project).unwrap();
    let occupied = root.join("assets/b.glb.meta");
    fs::write(&occupied, "authored after preview").unwrap();
    assert!(publish(&project, &additions).is_err());
    assert!(!root.join("assets/a.glb.meta").exists());
    assert_eq!(fs::read_to_string(occupied).unwrap(), "authored after preview");
}
