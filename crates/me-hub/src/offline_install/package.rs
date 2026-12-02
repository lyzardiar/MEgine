use super::{Preview, target_for};
use super::paths::engine_root;
use crate::{catalog::Store, engine_package::{Identity, OpenPackage, PackagePreview}};
use me_project::{EngineManifest, ProjectError, Result, SCHEMA_VERSION};
use std::{path::Path, sync::atomic::AtomicBool};

pub(super) use crate::engine_package::tree_fingerprint;

pub(super) trait Package {
    fn preview(&self) -> &PackagePreview;
    fn extract(&mut self, root: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<String>;
    fn verify_roles(&self, root: &Path, cancel: &AtomicBool) -> Result<()>;
}

impl Package for OpenPackage {
    fn preview(&self) -> &PackagePreview { self.preview() }
    fn extract(&mut self, root: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<String> { self.extract(root, cancel, progress) }
    fn verify_roles(&self, root: &Path, cancel: &AtomicBool) -> Result<()> { self.verify_roles(root, cancel) }
}

pub(super) fn preview(store: &Store, package: &Path) -> Result<Preview> {
    let open = OpenPackage::open(package)?;
    let info = open.preview();
    let target = target_for(&engine_root(store)?, &info.identity);
    Ok(Preview { identity: info.identity.clone(), roles: info.roles.clone(), target: me_project::cache_paths::to_display_path(&target),
        payload_fingerprint: info.payload_fingerprint.clone() })
}

pub(super) fn identity_of_install(manifest: &EngineManifest) -> Result<Identity> {
    let identity = Identity::from_manifest(manifest);
    if manifest.schema_version != SCHEMA_VERSION || semver::Version::parse(&identity.engine_version).is_err() || identity.build_id.is_empty() {
        return Err(ProjectError::new("EngineIdentityMismatch", "invalid engine schema, version or build ID"));
    }
    Ok(identity)
}

pub(super) fn identity_digest(identity: &Identity) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"MEngine offline installation identity v1\0");
    for field in [&identity.host_os, &identity.host_arch, &identity.engine_version, &identity.build_id] {
        hasher.update(&(field.len() as u64).to_le_bytes()).update(field.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}
