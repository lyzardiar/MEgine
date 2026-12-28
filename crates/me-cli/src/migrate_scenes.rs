//! Batch-upgrade legacy `.mscene.ron` / `.mscene.bin` files to `SCENE_SCHEMA_VERSION`.

use me_scene::format::{SCENE_SCHEMA_VERSION, encode_scene_bin, prepare_scene_ron_canonical};
use me_scene_importer::{load_scene_bin_bytes_with_diagnostics, load_scene_ron_bytes_with_diagnostics};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct MigrateSummary {
    pub migrated: usize,
    pub skipped_current: usize,
    pub failed: usize,
}

pub(crate) fn run(project_dir: &Path, dry_run: bool) -> Result<MigrateSummary, String> {
    let root = project_dir
        .canonicalize()
        .map_err(|err| format!("{}: {err}", project_dir.display()))?;
    if !root.is_dir() {
        return Err(format!("project directory not found: {}", root.display()));
    }
    let mut files = Vec::new();
    collect_scene_files(&root, &mut files)?;
    files.sort();

    let mut summary = MigrateSummary { migrated: 0, skipped_current: 0, failed: 0 };
    for path in files {
        let rel = path.strip_prefix(&root).unwrap_or(&path).display().to_string().replace('\\', "/");
        match migrate_one(&path, &rel, dry_run) {
            Ok(Some(old_version)) => {
                if dry_run {
                    println!("[dry-run] Would migrate {rel} (v{old_version} -> v{SCENE_SCHEMA_VERSION})");
                } else {
                    println!("Migrated {rel} (v{old_version} -> v{SCENE_SCHEMA_VERSION})");
                }
                summary.migrated += 1;
            }
            Ok(None) => summary.skipped_current += 1,
            Err(err) => {
                eprintln!("Failed to migrate {rel}: {err}");
                summary.failed += 1;
            }
        }
    }
    Ok(summary)
}

fn migrate_one(path: &Path, rel: &str, dry_run: bool) -> Result<Option<u32>, String> {
    let binary = is_suffix(path, ".mscene.bin");
    let bytes = std::fs::read(path).map_err(|err| format!("read: {err}"))?;
    let (scene, diagnostics) = if binary {
        load_scene_bin_bytes_with_diagnostics(path, &bytes)
    } else {
        load_scene_ron_bytes_with_diagnostics(path, &bytes)
    }
    .map_err(|err| err.to_string())?;
    if !diagnostics.upgraded_from_legacy() {
        return Ok(None);
    }
    let old_version = diagnostics.source_schema_version;
    if !dry_run {
        let encoded = if binary {
            encode_scene_bin(&scene)
        } else {
            prepare_scene_ron_canonical(path, &scene).map(String::into_bytes)
        }
        .map_err(|err| format!("encode {rel}: {err}"))?;
        atomic_replace(path, &encoded).map_err(|err| format!("write: {err}"))?;
    }
    Ok(Some(old_version))
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".{filename}.{}.{serial}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let replaced = written.and_then(|()| std::fs::rename(&temp, path));
    if replaced.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    replaced
}

fn collect_scene_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|err| format!("{}: {err}", dir.display()))? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        if me_project::cache_paths::is_reparse_or_symlink(&meta) {
            continue;
        }
        if meta.is_dir() {
            let name = entry.file_name();
            if matches!(name.to_str(), Some(".git" | "Library" | "target" | "Temp" | "Obj" | "node_modules")) {
                continue;
            }
            collect_scene_files(&path, out)?;
        } else if meta.is_file() && (is_suffix(&path, ".mscene.ron") || is_suffix(&path, ".mscene.bin")) {
            out.push(path);
        }
    }
    Ok(())
}

fn is_suffix(path: &Path, suffix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(suffix))
}
