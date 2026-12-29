use crate::{Error, Plan, Result, signature, transport};
use serde::{Deserialize, Deserializer, de::{self, MapAccess, Visitor}};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fmt};

pub(super) const SUMS: &str = "SHA256SUMS.txt";
pub(super) const CMS: &str = "SHA256SUMS.txt.p7s";
pub(super) const INDEX: &str = "release.json";
pub(super) const MAX_MANIFEST: u64 = 256 * 1024;
pub(super) const MAX_ARCHIVE: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Deserialize)]
struct Manifest {
    version: String,
    build_id: String,
    commit: String,
    target: String,
    signing: Signing,
    #[serde(deserialize_with = "artifacts")]
    artifacts: BTreeMap<String, Artifact>,
}

#[derive(Deserialize)]
struct Signing {
    certificate_sha256: String,
    signature: String,
}

#[derive(Deserialize)]
struct Artifact { bytes: u64, sha256: String }

// A second entry with the same key must not replace the first one during deserialization.
fn artifacts<'de, D: Deserializer<'de>>(source: D) -> std::result::Result<BTreeMap<String, Artifact>, D::Error> {
    struct Items;
    impl<'de> Visitor<'de> for Items {
        type Value = BTreeMap<String, Artifact>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("three unique release archives") }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Self::Value, M::Error> {
            let mut items = BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if items.len() == 3 || items.insert(key, value).is_some() { return Err(de::Error::custom("unexpected release archive")); }
            }
            Ok(items)
        }
    }
    source.deserialize_map(Items)
}

/// Authenticate the original bytes before interpreting either document.
pub fn verify(tag: &str, sums: &[u8], cms: &[u8], index: &[u8]) -> Result<Plan> {
    transport::validate_tag(tag)?;
    signature::verify(sums, cms).map_err(Error::Invalid)?;
    signed_plan(tag, sums, index)
}

fn digest(data: &[u8]) -> String { format!("{:x}", Sha256::digest(data)) }

fn hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn checksums(bytes: &[u8]) -> Result<BTreeMap<&str, &str>> {
    let mut table = BTreeMap::new();
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Invalid("checksum list is not UTF-8"))?;
    for line in text.lines() {
        let (hash, name) = line.split_once("  ").ok_or(Error::Invalid("malformed checksum row"))?;
        if table.len() == 4 || !hex(hash, 64) || name.is_empty() || table.insert(name, hash).is_some() {
            return Err(Error::Invalid("invalid or duplicate checksum row"));
        }
    }
    if table.len() != 4 { return Err(Error::Invalid("incomplete checksum list")); }
    Ok(table)
}

fn matches_build(id: &str, commit: &str) -> bool {
    if !hex(commit, 40) { return false; }
    let prefix = format!("win-x64-{}", &commit[..12]);
    if id == prefix { return true; }
    let Some(revision) = id.strip_prefix(&prefix).and_then(|s| s.strip_prefix('-')) else { return false; };
    revision.len() <= 48 && revision.starts_with(|c: char| c.is_ascii_alphanumeric()) && !revision.ends_with('.')
        && revision.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

pub(super) fn signed_plan(tag: &str, sums: &[u8], index: &[u8]) -> Result<Plan> {
    let table = checksums(sums)?;
    if index.len() as u64 > MAX_MANIFEST || table.get(INDEX).copied() != Some(digest(index).as_str()) {
        return Err(Error::Invalid("release.json digest mismatch"));
    }
    let manifest: Manifest = serde_json::from_slice(index).map_err(|_| Error::Invalid("malformed release.json"))?;
    if manifest.target != "x86_64-pc-windows-msvc" || format!("mengine-v{}", manifest.version) != tag
        || !matches_build(&manifest.build_id, &manifest.commit) || manifest.signing.signature != CMS
        || manifest.signing.certificate_sha256 != digest(signature::CERTIFICATE) {
        return Err(Error::Invalid("release target, tag, build or signing identity mismatch"));
    }
    let key = format!("{}-{}", manifest.version, manifest.build_id);
    let file = format!("MEngine-Editor-{key}.me-engine.zip");
    let get = |name: &str| -> Result<&Artifact> {
        let item = manifest.artifacts.get(name).ok_or(Error::Invalid("missing release archive"))?;
        if !(1..=MAX_ARCHIVE).contains(&item.bytes) || table.get(name).copied() != Some(item.sha256.as_str()) {
            return Err(Error::Invalid("archive size or digest mismatch"));
        }
        Ok(item)
    };
    get(&format!("MEngine-{key}.zip"))?;
    get(&format!("MEngine-Hub-{key}.zip"))?;
    let archive = get(&file)?;
    let (bytes, sha256) = (archive.bytes, archive.sha256.clone());
    Ok(Plan { tag: tag.to_owned(), version: manifest.version, build_id: manifest.build_id, file, bytes, sha256 })
}
