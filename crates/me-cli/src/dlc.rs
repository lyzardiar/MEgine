//! `me-cli dlc pack` and `me-cli dlc verify` commands for deterministic `MEPAK001` DLC bundles.

use me_distribution::dlc::{
    DLC_MANIFEST_SCHEMA_VERSION, DlcBundleEntry, DlcManifest, MAX_DLC_BUNDLE_BYTES,
    hash_file_blake3_and_chunks, validate_bundle_entry, verify_bundle_file,
};
use me_platform::{PakArchiveMount, write_pak_file};
use serde::Serialize;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "me-cli dlc pack <source-dir> --out <bundle.mepak> --id <bundle-id> --version <semver> [--chunk-size <bytes>] [--priority <i32>] [--url <url>] [--manifest <manifest.json>] [--channel <str>] [--release-id <str>] [--sign-key-env <ENV>]\nme-cli dlc verify <manifest.json> --bundles-dir <dir> [--sign-key-env <ENV>]";

const DEFAULT_CHUNK_SIZE: u32 = 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_CHANNEL: &str = "stable";
static TMP_FILE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Debug)]
struct PackArgs {
    source_dir: PathBuf,
    out: PathBuf,
    id: String,
    version: String,
    chunk_size: u32,
    priority: i32,
    url: Option<String>,
    manifest: Option<PathBuf>,
    channel: Option<String>,
    release_id: Option<String>,
    sign_key_env: Option<String>,
}

#[derive(Debug)]
struct VerifyArgs {
    manifest: PathBuf,
    bundles_dir: PathBuf,
    sign_key_env: Option<String>,
}

#[derive(Debug, Serialize)]
struct PackSummary {
    id: String,
    version: String,
    file_name: String,
    out: String,
    entry_count: usize,
    raw_bytes: u64,
    size_bytes: u64,
    blake3_hex: String,
    chunk_size: u32,
    chunk_count: usize,
    priority: i32,
    manifest: Option<String>,
    signed: bool,
}

#[derive(Debug, Serialize)]
struct VerifiedBundleReport {
    id: String,
    file_name: String,
    size_bytes: u64,
    entry_count: usize,
    blake3_hex: String,
}

#[derive(Debug, Serialize)]
struct VerifyReport {
    manifest: String,
    channel: String,
    release_id: String,
    signature_verified: bool,
    bundle_count: usize,
    bundles: Vec<VerifiedBundleReport>,
}

pub fn run(args: &[OsString]) -> Result<(), (i32, String)> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(());
    }
    let Some(sub) = args.first().and_then(|s| s.to_str()) else { return Err((2, USAGE.to_owned())); };
    let rest = &args[1..];
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    match sub {
        "pack" => {
            let parsed = parse_pack_args(rest)?;
            let key = parsed.sign_key_env.as_deref().map(read_sign_key).transpose()?;
            let summary = run_pack_with_key(&parsed, key.as_deref().map(str::as_bytes))?;
            println!("{}", serde_json::to_string(&summary).map_err(|e| (3, e.to_string()))?);
        }
        "verify" => {
            let parsed = parse_verify_args(rest)?;
            let key = parsed.sign_key_env.as_deref().map(read_sign_key).transpose()?;
            let report = run_verify_with_key(&parsed, key.as_deref().map(str::as_bytes))?;
            println!("{}", serde_json::to_string(&report).map_err(|e| (3, e.to_string()))?);
        }
        _ => return Err((2, USAGE.to_owned())),
    }
    Ok(())
}

fn next_val(args: &[OsString], idx: &mut usize, flag: &str) -> Result<OsString, (i32, String)> {
    *idx += 1;
    args.get(*idx).cloned().ok_or_else(|| (2, format!("missing value for {flag}\n{USAGE}")))
}

fn next_str(args: &[OsString], idx: &mut usize, flag: &str) -> Result<String, (i32, String)> {
    next_val(args, idx, flag)?.into_string().map_err(|_| (2, format!("{flag} must be valid UTF-8")))
}

fn parse_pack_args(args: &[OsString]) -> Result<PackArgs, (i32, String)> {
    let (mut source_dir, mut out, mut id, mut version) = (None, None, None, None);
    let (mut chunk_size, mut priority) = (DEFAULT_CHUNK_SIZE, 0i32);
    let (mut url, mut manifest, mut channel, mut release_id, mut sign_key_env) = (None, None, None, None, None);
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].to_str().unwrap_or("");
        match flag {
            "--out" => out = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--id" => id = Some(next_str(args, &mut i, flag)?),
            "--version" => version = Some(next_str(args, &mut i, flag)?),
            "--chunk-size" => {
                let raw = next_str(args, &mut i, flag)?;
                chunk_size = raw.parse().map_err(|_| (2, format!("invalid --chunk-size `{raw}`")))?;
            }
            "--priority" => {
                let raw = next_str(args, &mut i, flag)?;
                priority = raw.parse().map_err(|_| (2, format!("invalid --priority `{raw}`")))?;
            }
            "--url" => url = Some(next_str(args, &mut i, flag)?),
            "--manifest" => manifest = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--channel" => channel = Some(next_str(args, &mut i, flag)?),
            "--release-id" => release_id = Some(next_str(args, &mut i, flag)?),
            "--sign-key-env" => sign_key_env = Some(next_str(args, &mut i, flag)?),
            other if other.starts_with('-') => return Err((2, format!("unknown option `{other}`\n{USAGE}"))),
            _ if source_dir.is_none() => source_dir = Some(PathBuf::from(&args[i])),
            _ => return Err((2, format!("unexpected positional argument\n{USAGE}"))),
        }
        i += 1;
    }
    Ok(PackArgs {
        source_dir: source_dir.ok_or_else(|| (2, format!("missing <source-dir>\n{USAGE}")))?,
        out: out.ok_or_else(|| (2, format!("missing --out <bundle.mepak>\n{USAGE}")))?,
        id: id.ok_or_else(|| (2, format!("missing --id <bundle-id>\n{USAGE}")))?,
        version: version.ok_or_else(|| (2, format!("missing --version <semver>\n{USAGE}")))?,
        chunk_size,
        priority,
        url,
        manifest,
        channel,
        release_id,
        sign_key_env,
    })
}

fn parse_verify_args(args: &[OsString]) -> Result<VerifyArgs, (i32, String)> {
    let (mut manifest, mut bundles_dir, mut sign_key_env) = (None, None, None);
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].to_str().unwrap_or("");
        match flag {
            "--bundles-dir" => bundles_dir = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--sign-key-env" => sign_key_env = Some(next_str(args, &mut i, flag)?),
            other if other.starts_with('-') => return Err((2, format!("unknown option `{other}`\n{USAGE}"))),
            _ if manifest.is_none() => manifest = Some(PathBuf::from(&args[i])),
            _ => return Err((2, format!("unexpected positional argument\n{USAGE}"))),
        }
        i += 1;
    }
    Ok(VerifyArgs {
        manifest: manifest.ok_or_else(|| (2, format!("missing <manifest.json>\n{USAGE}")))?,
        bundles_dir: bundles_dir.ok_or_else(|| (2, format!("missing --bundles-dir <dir>\n{USAGE}")))?,
        sign_key_env,
    })
}

fn read_sign_key(env_name: &str) -> Result<String, (i32, String)> {
    if env_name.is_empty() {
        return Err((2, "--sign-key-env must not be empty".to_owned()));
    }
    match std::env::var(env_name) {
        Ok(val) if !val.is_empty() => Ok(val),
        Ok(_) => Err((2, format!("signing key environment variable `{env_name}` is empty"))),
        Err(_) => Err((2, format!("signing key environment variable `{env_name}` is not set"))),
    }
}

fn validate_bundle_id(id: &str) -> Result<(), (i32, String)> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'));
    if ok { Ok(()) } else { Err((2, format!("invalid bundle id `{id}`"))) }
}

fn validate_output_mepak(path: &Path) -> Result<String, (i32, String)> {
    let name = path.file_name().and_then(|s| s.to_str())
        .ok_or_else(|| (2, "output path must have a valid UTF-8 .mepak file name".to_owned()))?;
    if me_distribution::dlc::is_safe_mepak_filename(name) {
        Ok(name.to_owned())
    } else {
        Err((2, format!("invalid .mepak output file name `{name}`")))
    }
}

fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        return (meta.file_attributes() & 0x0400) != 0;
    }
    #[cfg(not(windows))]
    false
}

fn require_plain_dir(path: &Path, label: &str) -> Result<(), (i32, String)> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| (3, format!("{label} `{}` not accessible: {e}", path.display())))?;
    if is_symlink_or_reparse(&meta) {
        return Err((3, format!("{label} `{}` must not be a symlink or reparse point", path.display())));
    }
    if !meta.is_dir() {
        return Err((3, format!("{label} `{}` must be a directory", path.display())));
    }
    Ok(())
}

fn require_plain_file(path: &Path, label: &str) -> Result<fs::Metadata, (i32, String)> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| (3, format!("{label} `{}` not accessible: {e}", path.display())))?;
    if is_symlink_or_reparse(&meta) {
        return Err((3, format!("{label} `{}` must not be a symlink or reparse point", path.display())));
    }
    if !meta.is_file() {
        return Err((3, format!("{label} `{}` must be a regular file", path.display())));
    }
    Ok(meta)
}

fn read_plain_limited(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, (i32, String)> {
    let meta = require_plain_file(path, label)?;
    if meta.len() > max_bytes {
        return Err((3, format!("{label} `{}` exceeds max size {max_bytes}", path.display())));
    }
    let file = me_project::open_plain_file(path, false, false)
        .map_err(|e| (3, format!("failed to open {label} `{}`: {e}", path.display())))?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes + 1).read_to_end(&mut buf)
        .map_err(|e| (3, format!("failed to read {label} `{}`: {e}", path.display())))?;
    if buf.len() as u64 > max_bytes {
        return Err((3, format!("{label} `{}` exceeds max size {max_bytes}", path.display())));
    }
    Ok(buf)
}

fn collect_source_entries(root: &Path, max_bytes: u64) -> Result<(Vec<(String, Vec<u8>)>, u64), (i32, String)> {
    require_plain_dir(root, "source directory")?;
    let (mut entries, mut total) = (Vec::new(), 0u64);
    walk_dir_deterministic(root, "", max_bytes, &mut total, &mut entries)?;
    Ok((entries, total))
}

fn walk_dir_deterministic(
    dir: &Path,
    prefix: &str,
    max_bytes: u64,
    total_bytes: &mut u64,
    out: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), (i32, String)> {
    let mut children: Vec<_> = fs::read_dir(dir)
        .map_err(|e| (3, format!("failed to read directory `{}`: {e}", dir.display())))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| (3, format!("failed to enumerate directory `{}`: {e}", dir.display())))?;
    children.sort_by_key(|entry| entry.file_name());

    for child in children {
        let path = child.path();
        let name = child.file_name().into_string()
            .map_err(|_| (3, format!("non-UTF-8 file name in `{}`", dir.display())))?;
        let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| (3, format!("failed to stat `{}`: {e}", path.display())))?;
        if is_symlink_or_reparse(&meta) {
            return Err((3, format!("refusing symlink or reparse point `{}` in DLC source", path.display())));
        }
        if meta.is_dir() {
            walk_dir_deterministic(&path, &rel, max_bytes, total_bytes, out)?;
        } else if meta.is_file() {
            let remaining = max_bytes.saturating_sub(*total_bytes);
            let bytes = read_plain_limited(&path, remaining, "DLC source file")?;
            *total_bytes = total_bytes.checked_add(bytes.len() as u64)
                .ok_or_else(|| (3, "DLC bundle input size overflow".to_owned()))?;
            if *total_bytes > max_bytes {
                return Err((3, format!("DLC bundle input exceeds max size {max_bytes} bytes")));
            }
            out.push((rel, bytes));
        } else {
            return Err((3, format!("unsupported file type `{}` in DLC source", path.display())));
        }
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), (i32, String)> {
    if let Some(parent) = path.parent() && !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent).map_err(|e| (3, format!("failed to create `{}`: {e}", parent.display())))?;
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if is_symlink_or_reparse(&meta) || !meta.is_file() => {
            return Err((3, format!("refusing symlink, reparse point, or non-file destination `{}`", path.display())));
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err((3, format!("failed to stat `{}`: {err}", path.display()))),
    }
    let seq = TMP_FILE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let base = path.file_name().and_then(|s| s.to_str()).unwrap_or("manifest.json");
    let tmp_name = format!("{base}.tmp.{}.{seq}", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = File::create(&tmp_path).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() });
    if let Err(err) = write_res.and_then(|()| fs::rename(&tmp_path, path)) {
        let _ = fs::remove_file(&tmp_path);
        return Err((3, format!("failed to write `{}`: {err}", path.display())));
    }
    Ok(())
}

fn run_pack_with_key(args: &PackArgs, sign_key: Option<&[u8]>) -> Result<PackSummary, (i32, String)> {
    validate_bundle_id(&args.id)?;
    let file_name = validate_output_mepak(&args.out)?;
    let (entries, raw_bytes) = collect_source_entries(&args.source_dir, MAX_DLC_BUNDLE_BYTES)?;
    let entry_count = entries.len();
    let (_, packed_bytes) = write_pak_file(&args.out, &entries)
        .map_err(|e| (3, format!("failed to write pak `{}`: {e}", args.out.display())))?;
    if packed_bytes > MAX_DLC_BUNDLE_BYTES {
        return Err((3, format!("packed bundle exceeds max size {MAX_DLC_BUNDLE_BYTES} bytes")));
    }
    let (size_bytes, blake3_hex, chunk_blake3) = hash_file_blake3_and_chunks(&args.out, args.chunk_size)
        .map_err(|e| (3, format!("failed to hash pak `{}`: {e}", args.out.display())))?;
    let entry = DlcBundleEntry {
        id: args.id.clone(),
        version: args.version.clone(),
        url: args.url.clone().unwrap_or_else(|| file_name.clone()),
        file_name: file_name.clone(),
        size_bytes,
        blake3_hex: blake3_hex.clone(),
        mount_priority: args.priority,
        required: false,
        chunk_size: args.chunk_size,
        chunk_blake3,
    };
    let chunk_count = entry.chunk_blake3.len();
    validate_bundle_entry(&entry).map_err(|e| (2, e.to_string()))?;

    let mut signed = false;
    if let Some(manifest_path) = &args.manifest {
        let mut manifest = if matches!(fs::symlink_metadata(manifest_path), Err(ref e) if e.kind() == std::io::ErrorKind::NotFound) {
            DlcManifest {
                schema_version: DLC_MANIFEST_SCHEMA_VERSION,
                channel: args.channel.clone().unwrap_or_else(|| DEFAULT_CHANNEL.to_owned()),
                release_id: args.release_id.clone().unwrap_or_else(|| format!("{}-{}", args.id, args.version)),
                bundles: Vec::new(),
                signature_alg: String::new(),
                signature_hex: String::new(),
            }
        } else {
            let bytes = read_plain_limited(manifest_path, MAX_MANIFEST_BYTES, "DLC manifest")?;
            serde_json::from_slice(&bytes)
                .map_err(|e| (3, format!("invalid DLC manifest JSON `{}`: {e}", manifest_path.display())))?
        };
        if let Some(channel) = &args.channel { manifest.channel = channel.clone(); }
        if let Some(release_id) = &args.release_id { manifest.release_id = release_id.clone(); }
        manifest.bundles.retain(|b| b.id != entry.id);
        manifest.bundles.push(entry);
        manifest.bundles.sort_by(|a, b| a.id.cmp(&b.id));
        if let Some(key) = sign_key {
            manifest.sign_hmac_sha256(key);
            signed = true;
        } else {
            manifest.signature_alg.clear();
            manifest.signature_hex.clear();
        }
        manifest.validate().map_err(|e| (3, e.to_string()))?;
        let mut json = serde_json::to_vec_pretty(&manifest).map_err(|e| (3, e.to_string()))?;
        json.push(b'\n');
        write_atomic(manifest_path, &json)?;
    }

    Ok(PackSummary {
        id: args.id.clone(),
        version: args.version.clone(),
        file_name,
        out: args.out.display().to_string(),
        entry_count,
        raw_bytes,
        size_bytes,
        blake3_hex,
        chunk_size: args.chunk_size,
        chunk_count,
        priority: args.priority,
        manifest: args.manifest.as_ref().map(|p| p.display().to_string()),
        signed,
    })
}

fn run_verify_with_key(args: &VerifyArgs, sign_key: Option<&[u8]>) -> Result<VerifyReport, (i32, String)> {
    let manifest_bytes = read_plain_limited(&args.manifest, MAX_MANIFEST_BYTES, "DLC manifest")?;
    let manifest: DlcManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| (3, format!("invalid DLC manifest JSON `{}`: {e}", args.manifest.display())))?;
    manifest.validate().map_err(|e| (3, e.to_string()))?;
    let signature_verified = if let Some(key) = sign_key {
        manifest.verify_hmac_sha256(key).map_err(|e| (3, e.to_string()))?;
        true
    } else {
        false
    };

    require_plain_dir(&args.bundles_dir, "bundles directory")?;
    let mut bundles = Vec::with_capacity(manifest.bundles.len());
    for entry in &manifest.bundles {
        let path = args.bundles_dir.join(&entry.file_name);
        require_plain_file(&path, "bundle")?;
        let expected_hash = verify_bundle_file(&path, entry)
            .map_err(|e| (3, format!("bundle `{}` verification failed: {e}", entry.id)))?;
        let mount = PakArchiveMount::from_file_verified(&path, Some(expected_hash))
            .map_err(|e| (3, format!("bundle `{}` archive verification failed: {e}", entry.id)))?;
        bundles.push(VerifiedBundleReport {
            id: entry.id.clone(),
            file_name: entry.file_name.clone(),
            size_bytes: entry.size_bytes,
            entry_count: mount.entry_count(),
            blake3_hex: entry.blake3_hex.clone(),
        });
    }

    Ok(VerifyReport {
        manifest: args.manifest.display().to_string(),
        channel: manifest.channel,
        release_id: manifest.release_id,
        signature_verified,
        bundle_count: bundles.len(),
        bundles,
    })
}

#[cfg(test)]
mod tests;
