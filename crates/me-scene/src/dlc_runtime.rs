//! Runtime DLC archive mount registry backed by `me_platform::vfs::Vfs`.

use bevy_ecs::prelude::Resource;
use me_platform::vfs::{PakArchiveMount, Vfs};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub const MAX_DLC_READ_BYTES: usize = 1024 * 1024;
pub const MAX_DLC_ID_LEN: usize = 64;
const PROJECT_MOUNT_ID: &str = "__project__";

/// Metadata for one mounted `MEPAK001` DLC archive bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountedDlcBundle {
    pub id: String,
    pub priority: i32,
    pub entry_count: u32,
    pub blake3_hex: String,
    pub source_path: String,
}

/// ECS resource managing project overlay root and hot-mounted DLC `.mepak` archives.
#[derive(Resource, Clone)]
pub struct DlcMountRegistry {
    vfs: Arc<Vfs>,
    project_root: Option<PathBuf>,
    mounts: Vec<MountedDlcBundle>,
}

impl Default for DlcMountRegistry {
    fn default() -> Self {
        Self {
            vfs: Arc::new(Vfs::new()),
            project_root: None,
            mounts: Vec::new(),
        }
    }
}

impl DlcMountRegistry {
    pub fn set_project_root(&mut self, root: PathBuf) {
        if self.project_root.as_ref() == Some(&root) {
            return;
        }
        self.project_root = Some(root.clone());
        #[cfg(not(target_arch = "wasm32"))]
        self.vfs.mount_named(
            PROJECT_MOUNT_ID,
            i32::MIN,
            Arc::new(me_platform::vfs::OsDirectoryMount::new(&root)),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = root;
    }

    pub fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }

    pub fn mount_pak_relative(
        &mut self,
        id: &str,
        rel_path: &str,
        expected_blake3_hex: Option<&str>,
        priority: i32,
    ) -> Result<MountedDlcBundle, String> {
        validate_dlc_id(id)?;
        let expected_hash = expected_blake3_hex.map(parse_blake3_hex).transpose()?;
        let norm_rel = validate_dlc_rel_path(rel_path)?;
        let root = self
            .project_root
            .as_ref()
            .ok_or_else(|| "ProjectRootNotConfigured".to_owned())?;
        #[cfg(not(target_arch = "wasm32"))]
        let pak = {
            let verified_path = verify_plain_path_chain(root, &norm_rel)?;
            let file = me_project::open_plain_file(&verified_path, false, false)
                .map_err(|err| format!("DlcFileOpenFailed: {err}"))?;
            PakArchiveMount::from_reader_bounded(file, expected_hash)
                .map_err(|err| format!("DlcPakInvalid: {err}"))?
        };
        #[cfg(target_arch = "wasm32")]
        let pak: PakArchiveMount = {
            let _ = (root, norm_rel, expected_hash);
            return Err("DlcFilesystemUnsupportedOnWasm".into());
        };

        let bundle = MountedDlcBundle {
            id: id.to_owned(),
            priority,
            entry_count: pak.entry_count() as u32,
            blake3_hex: encode_hex(&pak.archive_blake3()),
            source_path: norm_rel.to_string_lossy().replace('\\', "/"),
        };
        self.vfs.mount_named(id, priority, Arc::new(pak));
        self.record_mount(bundle.clone());
        Ok(bundle)
    }

    pub fn mount_pak_bytes(
        &mut self,
        id: &str,
        bytes: Vec<u8>,
        priority: i32,
    ) -> Result<MountedDlcBundle, String> {
        validate_dlc_id(id)?;
        let pak = PakArchiveMount::from_bytes(bytes)
            .map_err(|err| format!("DlcPakInvalid: {err}"))?;
        let bundle = MountedDlcBundle {
            id: id.to_owned(),
            priority,
            entry_count: pak.entry_count() as u32,
            blake3_hex: encode_hex(&pak.archive_blake3()),
            source_path: "<memory>".into(),
        };
        self.vfs.mount_named(id, priority, Arc::new(pak));
        self.record_mount(bundle.clone());
        Ok(bundle)
    }

    pub fn unmount(&mut self, id: &str) -> bool {
        if id == PROJECT_MOUNT_ID {
            return false;
        }
        let removed = self.vfs.unmount_named(id);
        self.mounts.retain(|entry| entry.id != id);
        removed
    }

    pub fn list(&self) -> Vec<MountedDlcBundle> {
        self.mounts.clone()
    }

    pub fn read_text(&self, virtual_path: &str) -> Option<String> {
        let norm = me_platform::vfs::normalize_virtual_path(virtual_path).ok()?;
        let lower = norm.to_ascii_lowercase();
        if !(lower.starts_with("assets/") || lower.starts_with("dlc/")) {
            return None;
        }
        let stamp = self.vfs.stamp(&norm).ok()?;
        if stamp.len > MAX_DLC_READ_BYTES as u64 {
            return None;
        }
        let bytes = self.vfs.read_bytes(&norm).ok()?;
        if bytes.len() > MAX_DLC_READ_BYTES {
            return None;
        }
        String::from_utf8(bytes).ok()
    }

    pub fn vfs(&self) -> Arc<Vfs> {
        Arc::clone(&self.vfs)
    }

    pub fn clear_dlc_mounts(&mut self) {
        for entry in self.mounts.drain(..) {
            self.vfs.unmount_named(&entry.id);
        }
    }

    fn record_mount(&mut self, bundle: MountedDlcBundle) {
        self.mounts.retain(|entry| entry.id != bundle.id);
        self.mounts.push(bundle);
        self.mounts
            .sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn is_symlink_or_reparse(meta: &std::fs::Metadata) -> bool {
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

#[cfg(not(target_arch = "wasm32"))]
fn verify_plain_path_chain(root: &Path, rel: &Path) -> Result<PathBuf, String> {
    let root_meta = std::fs::symlink_metadata(root)
        .map_err(|err| format!("DlcFileOpenFailed: stat {}: {err}", root.display()))?;
    if is_symlink_or_reparse(&root_meta) || !root_meta.is_dir() {
        return Err("DlcFileOpenFailed: project root must be a plain directory".into());
    }
    let mut cur = root.to_path_buf();
    let comps: Vec<_> = rel.components().collect();
    if comps.is_empty() {
        return Err("InvalidDlcPath: empty relative path".into());
    }
    for (idx, comp) in comps.iter().enumerate() {
        let Component::Normal(seg) = comp else {
            return Err("InvalidDlcPath: non-normal path component".into());
        };
        cur.push(seg);
        let meta = std::fs::symlink_metadata(&cur)
            .map_err(|err| format!("DlcFileOpenFailed: stat {}: {err}", cur.display()))?;
        if is_symlink_or_reparse(&meta) {
            return Err(format!(
                "DlcFileOpenFailed: refusing symlink or reparse point {}",
                cur.display()
            ));
        }
        let is_last = idx + 1 == comps.len();
        if is_last {
            if !meta.is_file() {
                return Err(format!("DlcFileOpenFailed: expected regular file {}", cur.display()));
            }
        } else if !meta.is_dir() {
            return Err(format!("DlcFileOpenFailed: expected directory {}", cur.display()));
        }
    }
    Ok(cur)
}

fn validate_dlc_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_DLC_ID_LEN || id.starts_with("__") {
        return Err("InvalidDlcId".into());
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("InvalidDlcId".into());
    }
    Ok(())
}

fn validate_dlc_rel_path(rel_path: &str) -> Result<PathBuf, String> {
    let norm = me_project::relative_path(Path::new(rel_path))
        .map_err(|err| format!("InvalidDlcPath: {err}"))?;
    let mut comps = norm.components();
    let Some(Component::Normal(first)) = comps.next() else {
        return Err("InvalidDlcPath: must reside under dlc/".into());
    };
    if first != "dlc" {
        return Err("InvalidDlcPath: must reside under dlc/".into());
    }
    let has_mepak = norm
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext == "mepak");
    if !has_mepak {
        return Err("InvalidDlcPath: must end with .mepak".into());
    }
    Ok(norm)
}

fn parse_blake3_hex(hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("InvalidBlake3Hex".into());
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err("InvalidBlake3Hex".into()),
    }
}

fn encode_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
