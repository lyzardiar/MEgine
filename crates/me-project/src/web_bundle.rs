//! Shared header for the single-file Web export. The editor can inspect it without running project JavaScript.
pub mod manifest;
pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod hdr;
#[cfg(not(target_arch = "wasm32"))]
pub mod host;

use std::path::{Path, PathBuf};
#[cfg(any(windows, unix))]
use std::io::{self, BufRead, BufReader, Read};

/// Modern scenes share one prepared environment. Orca scenes keep their own sidecars.
pub const PROJECT_ENVIRONMENT_KEY: &str = "Library/Cache/web_project";
pub const STATIC_MESH_DIR: &str = "Library/Cache/web_mesh";

/// A Single JS row can reuse an earlier entity's encoded payload by its manifest path.
pub const SINGLE_REF_CODEC: &str = "ref";

#[cfg(not(target_arch = "wasm32"))]
pub fn single_ref_kind(file: &manifest::WebFileEntry) -> Option<bool> {
    // The editor validates Wasm modules, their bindings, and binary scenes by path.
    (file.bytes >= 512 && file.vfs && !file.path.ends_with(".mscene.bin")).then(|| hdr::is_entry(&file.path))
}

const MAGIC: &str = "// MEngine Web bundle v1 ";
const HEADER: usize = MAGIC.len() + 64 + 1;
const PREFIX: &str = "const manifest = ";

/// Both Orca JSON and RON scenes are published as versioned binary scene archives.
pub fn scene_archive(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|ext| ext == "mscene") { path.with_extension("mscene.bin") }
    else { path.with_extension("bin") }
}

/// Keep cache keys identical across host and browser, including GUID-only records.
pub fn static_mesh_key(hint: &str, guid: Option<me_base::AssetGuid>) -> crate::Result<Option<String>> {
    if hint.is_empty() {
        return Ok(guid.filter(|guid| !guid.is_zero()).map(|guid| format!("by-guid/{guid}")));
    }
    Ok(Some(crate::relative_path(Path::new(hint))?.to_string_lossy().replace('\\', "/")))
}

pub struct BundleHeader {
    pub digest: blake3::Hash,
    /// JSON string literal containing the original Web manifest.
    pub manifest_literal: String,
}

pub fn begin(manifest_literal: &str) -> String {
    format!("{MAGIC}{:064}\n{PREFIX}{manifest_literal};\n", 0)
}

pub fn seal(source: &mut String) {
    let digest = blake3::hash(&source.as_bytes()[HEADER..]).to_hex();
    source.replace_range(MAGIC.len()..HEADER - 1, digest.as_str());
}

#[cfg(any(windows, unix))]
pub fn inspect(path: &Path) -> io::Result<BundleHeader> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "expected an unmodified MEngine Web module");
    let mut reader = BufReader::new(crate::open_plain_file(path, false, false)?);
    let mut header = [0; HEADER];
    reader.read_exact(&mut header)?;
    let hex = std::str::from_utf8(&header).ok().and_then(|s| s.strip_prefix(MAGIC)?.strip_suffix('\n')).ok_or_else(invalid)?;
    let digest = blake3::Hash::from_hex(hex).map_err(|_| invalid())?;
    let mut line = String::new();
    reader.by_ref().take(64 * 1024 * 1024).read_line(&mut line)?;
    let literal = line.strip_prefix(PREFIX).and_then(|s| s.strip_suffix(";\n")).ok_or_else(invalid)?;
    let mut hash = blake3::Hasher::new();
    hash.update(line.as_bytes()).update_reader(reader)?;
    if hash.finalize() != digest { return Err(invalid()); }
    Ok(BundleHeader { digest, manifest_literal: literal.into() })
}
