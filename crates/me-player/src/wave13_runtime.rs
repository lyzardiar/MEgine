//! Wave 13 standalone player integration: runtime DLC `MEPAK001` VFS auto-mount on scene load.

use me_distribution::dlc::{DlcManifest, verify_bundle_file};
use me_ecs::{Resource, World, bevy_ecs};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const SIGN_KEY_ENV: &str = "MENGINE_DLC_SIGN_KEY";

#[derive(Resource, Default)]
struct DlcAutoMountState {
    initialized_project: Option<PathBuf>,
}

/// Configure `DlcMountRegistry` for `project`, clear previous DLC mounts, and mount every
/// locally present, verified bundle listed in `<project>/dlc/manifest.json`.
pub(crate) fn on_scene_loaded(world: &mut World, project: &Path) {
    on_scene_loaded_with_mode(world, project, false);
}

/// Same as [`on_scene_loaded`], preserving runtime DLC mounts on additive scene loads and
/// skipping duplicate startup remounts for the same initialized project root.
pub(crate) fn on_scene_loaded_with_mode(world: &mut World, project: &Path, is_additive: bool) {
    let already_initialized = world
        .get_resource::<DlcAutoMountState>()
        .is_some_and(|state| state.initialized_project.as_deref() == Some(project));
    let same_root = world
        .get_resource::<me_scene::DlcMountRegistry>()
        .is_some_and(|registry| registry.project_root() == Some(project));
    if same_root && (is_additive || already_initialized) {
        return;
    }

    let mut registry = world.remove_resource::<me_scene::DlcMountRegistry>().unwrap_or_default();
    registry.clear_dlc_mounts();
    registry.set_project_root(project.to_path_buf());
    let _ = mount_project_dlc(&mut registry, project);
    world.insert_resource(registry);
    world.insert_resource(DlcAutoMountState {
        initialized_project: Some(project.to_path_buf()),
    });
}

fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

fn read_manifest_file(path: &Path, sign_key: Option<&[u8]>) -> Result<Option<DlcManifest>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("stat {}: {err}", path.display())),
    };
    if is_symlink_or_reparse(&meta) {
        return Err(format!("refusing symlink or reparse point {}", path.display()));
    }
    if !meta.is_file() {
        return Err(format!("expected regular file {}", path.display()));
    }
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(format!("DLC manifest {} exceeds {MAX_MANIFEST_BYTES} bytes", path.display()));
    }
    let file = me_project::open_plain_file(path, false, false)
        .map_err(|err| format!("open {}: {err}", path.display()))?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(format!("DLC manifest {} exceeds {MAX_MANIFEST_BYTES} bytes", path.display()));
    }
    let manifest: DlcManifest = serde_json::from_slice(&bytes)
        .map_err(|err| format!("parse {}: {err}", path.display()))?;
    manifest.validate().map_err(|err| format!("validate {}: {err}", path.display()))?;
    if !manifest.signature_alg.is_empty() || !manifest.signature_hex.is_empty() {
        let Some(key) = sign_key.filter(|k| !k.is_empty()) else {
            return Err(format!("signed DLC manifest requires non-empty {SIGN_KEY_ENV}"));
        };
        manifest
            .verify_hmac_sha256(key)
            .map_err(|err| format!("verify signature {}: {err}", path.display()))?;
    }
    Ok(Some(manifest))
}

fn mount_project_dlc(registry: &mut me_scene::DlcMountRegistry, project: &Path) -> Result<(), String> {
    let env_key = std::env::var(SIGN_KEY_ENV).ok().filter(|k| !k.is_empty());
    mount_project_dlc_with_key(registry, project, env_key.as_deref().map(str::as_bytes))
}

fn mount_project_dlc_with_key(
    registry: &mut me_scene::DlcMountRegistry,
    project: &Path,
    sign_key: Option<&[u8]>,
) -> Result<(), String> {
    let dlc_dir = project.join("dlc");
    let dlc_meta = match fs::symlink_metadata(&dlc_dir) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            let msg = format!("failed to stat DLC directory {}: {err}", dlc_dir.display());
            tracing::error!("{msg}");
            return Err(msg);
        }
    };
    if is_symlink_or_reparse(&dlc_meta) || !dlc_meta.is_dir() {
        let msg = format!("refusing non-plain DLC directory {}", dlc_dir.display());
        tracing::error!("{msg}");
        return Err(msg);
    }

    let manifest_path = dlc_dir.join("manifest.json");
    let manifest = match read_manifest_file(&manifest_path, sign_key) {
        Ok(Some(m)) => m,
        Ok(None) => return Ok(()),
        Err(err) => {
            tracing::error!("Skipping DLC manifest auto-mount: {err}");
            return Err(err);
        }
    };

    let mut mounted_ids = Vec::new();
    for entry in &manifest.bundles {
        let pak_path = dlc_dir.join(&entry.file_name);
        let failure = match fs::symlink_metadata(&pak_path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if entry.required {
                    Some(format!("required DLC bundle `{}` is missing at {}", entry.id, pak_path.display()))
                } else {
                    continue;
                }
            }
            Err(err) => Some(format!("failed to stat {}: {err}", pak_path.display())),
            Ok(meta) if is_symlink_or_reparse(&meta) || !meta.is_file() => {
                Some(format!("{} is not a plain file", pak_path.display()))
            }
            Ok(meta) if entry.chunk_blake3.is_empty() && meta.len() != entry.size_bytes => {
                Some(format!("size mismatch for {} (expected {}, got {})", pak_path.display(), entry.size_bytes, meta.len()))
            }
            Ok(_) => {
                let chunk_err = if !entry.chunk_blake3.is_empty() {
                    verify_bundle_file(&pak_path, entry).err().map(|err| err.to_string())
                } else {
                    None
                };
                if let Some(err) = chunk_err {
                    Some(format!("corrupt bundle: {err}"))
                } else {
                    let rel = format!("dlc/{}", entry.file_name);
                    match registry.mount_pak_relative(&entry.id, &rel, Some(&entry.blake3_hex), entry.mount_priority) {
                        Ok(_) => {
                            mounted_ids.push(entry.id.clone());
                            None
                        }
                        Err(err) => Some(format!("mount failed: {err}")),
                    }
                }
            }
        };
        if let Some(err) = failure {
            if entry.required {
                for id in mounted_ids.drain(..) {
                    registry.unmount(&id);
                }
                let msg = format!("Aborting DLC auto-mount for required bundle `{}`: {err}", entry.id);
                tracing::error!("{msg}");
                return Err(msg);
            }
            tracing::warn!("Skipping DLC bundle `{}`: {err}", entry.id);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_distribution::dlc::{
        DLC_MANIFEST_SCHEMA_VERSION, DlcBundleEntry, hash_file_blake3_and_chunks,
    };

    fn write_dlc_fixture(project: &Path, bundle_bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
        let base_cfg = project.join("assets/config.txt");
        fs::create_dir_all(base_cfg.parent().unwrap()).unwrap();
        fs::write(&base_cfg, b"base").unwrap();

        let dlc_dir = project.join("dlc");
        fs::create_dir_all(&dlc_dir).unwrap();
        let pak_path = dlc_dir.join("exp1.mepak");
        me_platform::write_pak_file(&pak_path, &[("assets/config.txt".to_owned(), bundle_bytes.to_vec())]).unwrap();

        let (size_bytes, blake3_hex, chunk_blake3) = hash_file_blake3_and_chunks(&pak_path, 1024 * 1024).unwrap();
        let manifest = DlcManifest {
            schema_version: DLC_MANIFEST_SCHEMA_VERSION,
            channel: "stable".to_owned(),
            release_id: "exp1-1.0.0".to_owned(),
            bundles: vec![DlcBundleEntry {
                id: "exp1".to_owned(),
                version: "1.0.0".to_owned(),
                url: "exp1.mepak".to_owned(),
                file_name: "exp1.mepak".to_owned(),
                size_bytes,
                blake3_hex,
                mount_priority: 10,
                required: false,
                chunk_size: 1024 * 1024,
                chunk_blake3,
            }],
            signature_alg: String::new(),
            signature_hex: String::new(),
        };
        let manifest_path = dlc_dir.join("manifest.json");
        fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        (pak_path, manifest_path)
    }

    #[test]
    fn on_scene_loaded_auto_mounts_verified_dlc_override() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        write_dlc_fixture(project, b"dlc_v2");

        let mut world = World::new();
        on_scene_loaded(&mut world, project);

        let registry = world.resource::<me_scene::DlcMountRegistry>();
        assert_eq!(registry.read_text("assets/config.txt").as_deref(), Some("dlc_v2"));
        assert_eq!(registry.list().len(), 1);
    }

    #[test]
    fn on_scene_loaded_skips_corrupt_dlc_and_falls_back_to_base() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let (pak_path, _) = write_dlc_fixture(project, b"dlc_v2");
        let mut bytes = fs::read(&pak_path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        fs::write(&pak_path, bytes).unwrap();

        let mut world = World::new();
        on_scene_loaded(&mut world, project);

        let registry = world.resource::<me_scene::DlcMountRegistry>();
        assert_eq!(registry.read_text("assets/config.txt").as_deref(), Some("base"));
        assert!(registry.list().is_empty());
    }

    #[test]
    fn signed_manifest_requires_valid_key() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let (_, manifest_path) = write_dlc_fixture(project, b"dlc_signed");
        let mut manifest: DlcManifest =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest.sign_hmac_sha256(b"good-key");
        fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();

        let mut reg = me_scene::DlcMountRegistry::default();
        reg.set_project_root(project.to_path_buf());
        assert!(mount_project_dlc_with_key(&mut reg, project, None).is_err());
        assert!(reg.list().is_empty());
        assert!(mount_project_dlc_with_key(&mut reg, project, Some(b"bad-key")).is_err());
        assert!(reg.list().is_empty());
        mount_project_dlc_with_key(&mut reg, project, Some(b"good-key")).unwrap();
        assert_eq!(reg.read_text("assets/config.txt").as_deref(), Some("dlc_signed"));
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn missing_or_corrupt_required_bundle_aborts_and_rolls_back_partial_mounts() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let (_, manifest_path) = write_dlc_fixture(project, b"opt_payload");
        let mut manifest: DlcManifest =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest.bundles.push(DlcBundleEntry {
            id: "req1".to_owned(),
            version: "1.0.0".to_owned(),
            url: "req1.mepak".to_owned(),
            file_name: "req1.mepak".to_owned(),
            size_bytes: 16,
            blake3_hex: "a".repeat(64),
            mount_priority: 20,
            required: true,
            chunk_size: 1024,
            chunk_blake3: vec!["a".repeat(64)],
        });
        fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();

        let mut reg = me_scene::DlcMountRegistry::default();
        reg.set_project_root(project.to_path_buf());
        let err = mount_project_dlc_with_key(&mut reg, project, None).unwrap_err();
        assert!(err.contains("req1"), "unexpected error: {err}");
        assert!(reg.list().is_empty(), "partial mounts must be rolled back");
        assert_eq!(reg.read_text("assets/config.txt").as_deref(), Some("base"));
    }

    #[test]
    fn additive_scene_load_preserves_script_mounted_runtime_dlc() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        write_dlc_fixture(project, b"dlc_base");

        let runtime_pak = project.join("dlc/runtime.mepak");
        me_platform::write_pak_file(
            &runtime_pak,
            &[("assets/runtime.txt".to_owned(), b"script-mounted".to_vec())],
        )
        .unwrap();

        let mut world = World::new();
        on_scene_loaded(&mut world, project);
        world
            .resource_mut::<me_scene::DlcMountRegistry>()
            .mount_pak_relative("runtime", "dlc/runtime.mepak", None, 50)
            .unwrap();

        on_scene_loaded_with_mode(&mut world, project, true);
        let registry = world.resource::<me_scene::DlcMountRegistry>();
        assert_eq!(registry.read_text("assets/runtime.txt").as_deref(), Some("script-mounted"));
        assert_eq!(registry.read_text("assets/config.txt").as_deref(), Some("dlc_base"));
        assert_eq!(registry.list().len(), 2);
    }
}
