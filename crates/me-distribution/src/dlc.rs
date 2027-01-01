//! Cross-platform DLC manifest validation, HMAC-SHA256 signing, and BLAKE3 chunk/bundle verification.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const DLC_MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const DLC_SIGN_ALG_HMAC_SHA256: &str = "hmac-sha256-v1";
pub const MAX_DLC_BUNDLE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_DLC_BUNDLES: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum DlcError {
    #[error("DLC download cancelled")]
    Cancelled,
    #[error("invalid DLC manifest: {0}")]
    InvalidManifest(String),
    #[error("invalid DLC bundle: {0}")]
    InvalidBundle(String),
    #[error("unsupported DLC signature algorithm: `{0}`")]
    UnsupportedSignatureAlg(String),
    #[error("DLC manifest signature mismatch")]
    SignatureMismatch,
    #[error("DLC network error: {0}")]
    Network(String),
    #[error("DLC bundle size mismatch: expected {expected}, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("DLC bundle BLAKE3 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("DLC chunk {index} BLAKE3 mismatch: expected {expected}, got {actual}")]
    ChunkHashMismatch { index: usize, expected: String, actual: String },
    #[error("DLC io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlcBundleEntry {
    pub id: String,
    pub version: String,
    pub url: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub blake3_hex: String,
    pub mount_priority: i32,
    pub required: bool,
    pub chunk_size: u32,
    pub chunk_blake3: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlcManifest {
    pub schema_version: u32,
    pub channel: String,
    pub release_id: String,
    pub bundles: Vec<DlcBundleEntry>,
    pub signature_alg: String,
    pub signature_hex: String,
}

#[derive(Serialize)]
struct CanonicalManifestPayload<'a> {
    schema_version: u32,
    channel: &'a str,
    release_id: &'a str,
    bundles: &'a [DlcBundleEntry],
    signature_alg: &'a str,
}

impl DlcManifest {
    /// Validates manifest schema version, metadata, uniqueness, and every bundle entry.
    pub fn validate(&self) -> Result<(), DlcError> {
        if self.schema_version != DLC_MANIFEST_SCHEMA_VERSION {
            return Err(DlcError::InvalidManifest(format!(
                "unsupported schema_version {} (expected {DLC_MANIFEST_SCHEMA_VERSION})",
                self.schema_version
            )));
        }
        if self.channel.is_empty() || self.channel.len() > 64 || self.channel.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err(DlcError::InvalidManifest("channel must be 1..=64 printable non-whitespace chars".into()));
        }
        if self.release_id.is_empty() || self.release_id.len() > 128 || self.release_id.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err(DlcError::InvalidManifest("release_id must be 1..=128 printable non-whitespace chars".into()));
        }
        if self.bundles.len() > MAX_DLC_BUNDLES {
            return Err(DlcError::InvalidManifest(format!(
                "bundle count {} exceeds max {MAX_DLC_BUNDLES}",
                self.bundles.len()
            )));
        }
        let mut seen_ids = HashSet::with_capacity(self.bundles.len());
        let mut seen_files = HashSet::with_capacity(self.bundles.len());
        for entry in &self.bundles {
            validate_bundle_entry(entry)?;
            if !seen_ids.insert(entry.id.as_str()) {
                return Err(DlcError::InvalidManifest(format!("duplicate bundle id `{}`", entry.id)));
            }
            if !seen_files.insert(entry.file_name.as_str()) {
                return Err(DlcError::InvalidManifest(format!("duplicate bundle file_name `{}`", entry.file_name)));
            }
        }
        Ok(())
    }

    fn canonical_payload(&self) -> Vec<u8> {
        let payload = CanonicalManifestPayload {
            schema_version: self.schema_version,
            channel: &self.channel,
            release_id: &self.release_id,
            bundles: &self.bundles,
            signature_alg: &self.signature_alg,
        };
        serde_json::to_vec(&payload).expect("canonical DLC manifest payload serializes cleanly")
    }

    /// Signs the canonical manifest payload with RFC 2104 HMAC-SHA256.
    pub fn sign_hmac_sha256(&mut self, secret_key: &[u8]) {
        self.signature_alg = DLC_SIGN_ALG_HMAC_SHA256.to_owned();
        let payload = self.canonical_payload();
        let mac = hmac_sha256(secret_key, &payload);
        self.signature_hex = hex_encode(&mac);
    }

    /// Validates the manifest and verifies its HMAC-SHA256 signature in constant time.
    pub fn verify_hmac_sha256(&self, secret_key: &[u8]) -> Result<(), DlcError> {
        self.validate()?;
        if self.signature_alg != DLC_SIGN_ALG_HMAC_SHA256 {
            return Err(DlcError::UnsupportedSignatureAlg(self.signature_alg.clone()));
        }
        let provided = hex_decode_32(&self.signature_hex).ok_or(DlcError::SignatureMismatch)?;
        let expected = hmac_sha256(secret_key, &self.canonical_payload());
        if !ct_eq(&expected, &provided) {
            return Err(DlcError::SignatureMismatch);
        }
        Ok(())
    }
}

/// Validates a single DLC bundle entry for safe identifiers, paths, sizes, hashes, and URL format.
pub fn validate_bundle_entry(entry: &DlcBundleEntry) -> Result<(), DlcError> {
    if !is_safe_bundle_id(&entry.id) {
        return Err(DlcError::InvalidBundle(format!("unsafe bundle id `{}`", entry.id)));
    }
    if entry.version.is_empty() || entry.version.len() > 64 || entry.version.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(DlcError::InvalidBundle(format!("invalid version `{}` for bundle `{}`", entry.version, entry.id)));
    }
    if !is_safe_mepak_filename(&entry.file_name) {
        return Err(DlcError::InvalidBundle(format!("unsafe file_name `{}`", entry.file_name)));
    }
    if entry.size_bytes == 0 || entry.size_bytes > MAX_DLC_BUNDLE_BYTES {
        return Err(DlcError::InvalidBundle(format!(
            "size_bytes {} outside 1..={MAX_DLC_BUNDLE_BYTES}",
            entry.size_bytes
        )));
    }
    if hex_decode_32(&entry.blake3_hex).is_none() {
        return Err(DlcError::InvalidBundle(format!("invalid blake3_hex `{}`", entry.blake3_hex)));
    }
    if entry.chunk_size > 0 {
        let expected_chunks = entry.size_bytes.div_ceil(entry.chunk_size as u64) as usize;
        if entry.chunk_blake3.len() != expected_chunks {
            return Err(DlcError::InvalidBundle(format!(
                "chunk_blake3 count {} does not match expected {expected_chunks}",
                entry.chunk_blake3.len()
            )));
        }
        for (idx, digest) in entry.chunk_blake3.iter().enumerate() {
            if hex_decode_32(digest).is_none() {
                return Err(DlcError::InvalidBundle(format!("invalid chunk_blake3[{idx}] `{digest}`")));
            }
        }
    } else if !entry.chunk_blake3.is_empty() {
        return Err(DlcError::InvalidBundle("chunk_blake3 must be empty when chunk_size is 0".into()));
    }
    validate_manifest_url(&entry.url)?;
    Ok(())
}

/// Pure-Rust RFC 2104 HMAC-SHA256 using `sha2::Sha256`.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK_LEN: usize = 64;
    let mut k_block = [0u8; BLOCK_LEN];
    if key.len() > BLOCK_LEN {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK_LEN];
    let mut opad = [0x5cu8; BLOCK_LEN];
    for i in 0..BLOCK_LEN {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let mut out = [0u8; 32];
    out.copy_from_slice(&outer.finalize());
    out
}

/// Constant-time byte slice equality check.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes `(total_size, full_blake3_hex, chunk_blake3_hex_list)` for a file.
pub fn hash_file_blake3_and_chunks(path: &Path, chunk_size: u32) -> Result<(u64, String, Vec<String>), DlcError> {
    let mut file = File::open(path)?;
    let mut full_hasher = blake3::Hasher::new();
    let mut chunk_hasher = blake3::Hasher::new();
    let mut chunks = Vec::new();
    let mut buf = [0u8; 32 * 1024];
    let mut total = 0u64;
    let mut chunk_filled = 0usize;
    let chunk_limit = chunk_size as usize;

    loop {
        let to_read = if chunk_limit > 0 {
            buf.len().min(chunk_limit - chunk_filled)
        } else {
            buf.len()
        };
        let n = file.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        full_hasher.update(slice);
        total += n as u64;
        if chunk_limit > 0 {
            chunk_hasher.update(slice);
            chunk_filled += n;
            if chunk_filled == chunk_limit {
                chunks.push(hex_encode(chunk_hasher.finalize().as_bytes()));
                chunk_hasher = blake3::Hasher::new();
                chunk_filled = 0;
            }
        }
    }
    if chunk_limit > 0 && chunk_filled > 0 {
        chunks.push(hex_encode(chunk_hasher.finalize().as_bytes()));
    }
    Ok((total, hex_encode(full_hasher.finalize().as_bytes()), chunks))
}

/// Verifies exact file size, every chunk BLAKE3 digest (if configured), and full-file BLAKE3 digest.
pub fn verify_bundle_file(path: &Path, entry: &DlcBundleEntry) -> Result<[u8; 32], DlcError> {
    let meta = std::fs::metadata(path)?;
    if meta.len() != entry.size_bytes {
        return Err(DlcError::SizeMismatch { expected: entry.size_bytes, actual: meta.len() });
    }
    let chunk_size = if entry.chunk_blake3.is_empty() { 0 } else { entry.chunk_size };
    let (actual_len, full_hex, chunk_hexes) = hash_file_blake3_and_chunks(path, chunk_size)?;
    if actual_len != entry.size_bytes {
        return Err(DlcError::SizeMismatch { expected: entry.size_bytes, actual: actual_len });
    }
    if !entry.chunk_blake3.is_empty() {
        if chunk_hexes.len() != entry.chunk_blake3.len() {
            return Err(DlcError::InvalidBundle(format!(
                "chunk count mismatch: expected {}, got {}",
                entry.chunk_blake3.len(),
                chunk_hexes.len()
            )));
        }
        for (index, (expected, actual)) in entry.chunk_blake3.iter().zip(chunk_hexes.iter()).enumerate() {
            let exp_bytes = hex_decode_32(expected).ok_or_else(|| {
                DlcError::InvalidBundle(format!("invalid expected chunk digest at index {index}"))
            })?;
            let act_bytes = hex_decode_32(actual).expect("hex_encode produces valid 64 lowercase hex");
            if !ct_eq(&exp_bytes, &act_bytes) {
                return Err(DlcError::ChunkHashMismatch {
                    index,
                    expected: expected.clone(),
                    actual: actual.clone(),
                });
            }
        }
    }
    let expected_full = hex_decode_32(&entry.blake3_hex)
        .ok_or_else(|| DlcError::InvalidBundle(format!("invalid blake3_hex `{}`", entry.blake3_hex)))?;
    let actual_full = hex_decode_32(&full_hex).expect("hex_encode produces valid 64 lowercase hex");
    if !ct_eq(&expected_full, &actual_full) {
        return Err(DlcError::HashMismatch { expected: entry.blake3_hex.clone(), actual: full_hex });
    }
    Ok(actual_full)
}

pub(crate) fn is_loopback_host(host: &str) -> bool {
    let bare = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(host);
    bare.eq_ignore_ascii_case("localhost")
        || bare.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub(crate) fn extract_url_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return None;
    }
    if let Some(ipv6_rest) = authority.strip_prefix('[') {
        let end = ipv6_rest.find(']')?;
        let after = &ipv6_rest[end + 1..];
        if !after.is_empty() && !after.starts_with(':') {
            return None;
        }
        if let Some(port) = after.strip_prefix(':')
            && (port.is_empty() || port.parse::<u16>().is_err())
        {
            return None;
        }
        return Some(&authority[..end + 2]);
    }
    match authority.split_once(':') {
        Some((host, port)) if !host.is_empty() && port.parse::<u16>().is_ok() => Some(host),
        Some(_) => None,
        None => Some(authority),
    }
}

fn validate_manifest_url(url: &str) -> Result<(), DlcError> {
    if url.is_empty() || url.len() > 2048 || url.bytes().any(|b| b <= 0x20 || b == 0x7f) || url.contains('\\') {
        return Err(DlcError::InvalidBundle(format!("invalid url `{url}`")));
    }
    if url.starts_with("https://") {
        if extract_url_host(url).is_none() {
            return Err(DlcError::InvalidBundle(format!("invalid https url `{url}`")));
        }
        return Ok(());
    }
    if url.starts_with("http://") {
        let host = extract_url_host(url)
            .ok_or_else(|| DlcError::InvalidBundle(format!("invalid http url `{url}`")))?;
        if !is_loopback_host(host) {
            return Err(DlcError::InvalidBundle(format!(
                "plain http:// is only allowed for loopback hosts, got `{host}`"
            )));
        }
        return Ok(());
    }
    if url.contains("://") || url.starts_with('/') || url.contains(':') || url.split('/').any(|s| s == "..") {
        return Err(DlcError::InvalidBundle(format!("unsafe relative offline url `{url}`")));
    }
    Ok(())
}

fn is_safe_bundle_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

/// Returns `true` when `name` is a safe `.mepak` filename (not a traversal or reserved Windows device name).
pub fn is_safe_mepak_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".mepak") else {
        return false;
    };
    if name.is_empty()
        || name.len() > 128
        || name.starts_with('.')
        || name.contains("..")
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        || stem.is_empty()
        || stem.ends_with(['.', ' '])
    {
        return false;
    }
    let device_stem = stem.split('.').next().unwrap_or(stem);
    !is_windows_reserved_device_name(device_stem)
}

fn is_windows_reserved_device_name(stem: &str) -> bool {
    stem.eq_ignore_ascii_case("CON")
        || stem.eq_ignore_ascii_case("PRN")
        || stem.eq_ignore_ascii_case("AUX")
        || stem.eq_ignore_ascii_case("NUL")
        || matches!(stem.len(), 4)
            && matches!(stem.as_bytes()[3], b'1'..=b'9')
            && (stem[..3].eq_ignore_ascii_case("COM") || stem[..3].eq_ignore_ascii_case("LPT"))
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn hex_decode_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble_lower(bytes[i * 2])?;
        let lo = hex_nibble_lower(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble_lower(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}
