//! Resumable HTTP `Range` DLC bundle downloader with chunk/full BLAKE3 verification.

use crate::dlc::{DlcBundleEntry, DlcError, extract_url_host, is_loopback_host, validate_bundle_entry, verify_bundle_file};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::http::{HeaderMap, StatusCode, header};

pub struct DlcDownloadProgress {
    pub bundle_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub resumed_from_bytes: u64,
}

pub struct DlcDownloadResult {
    pub bundle_id: String,
    pub final_path: PathBuf,
    pub blake3: [u8; 32],
    pub total_bytes: u64,
    pub resumed_from_bytes: u64,
    pub cache_hit: bool,
}

/// Downloads a verified `.mepak` bundle using cross-call `.part` HTTP `Range` resumption.
pub fn download_bundle_resumable(
    entry: &DlcBundleEntry,
    cache_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(DlcDownloadProgress),
) -> Result<DlcDownloadResult, DlcError> {
    check_cancelled(cancel)?;
    validate_bundle_entry(entry)?;
    let (is_https, is_loopback) = validate_download_url(&entry.url)?;

    reject_symlink_or_reparse(cache_dir)?;
    std::fs::create_dir_all(cache_dir)?;
    reject_symlink_or_reparse(cache_dir)?;
    let final_path = cache_dir.join(&entry.file_name);
    reject_symlink_or_reparse(&final_path)?;
    if std::fs::symlink_metadata(&final_path).is_ok_and(|m| m.is_file())
        && let Ok(blake3) = verify_bundle_file(&final_path, entry)
    {
        return Ok(DlcDownloadResult {
            bundle_id: entry.id.clone(),
            final_path,
            blake3,
            total_bytes: entry.size_bytes,
            resumed_from_bytes: 0,
            cache_hit: true,
        });
    }

    let part_path = cache_dir.join(format!("{}.part", entry.file_name));
    reject_symlink_or_reparse(&part_path)?;
    let mut resume_offset = prepare_part_file(&part_path, entry.size_bytes)?;
    if resume_offset == entry.size_bytes {
        reject_symlink_or_reparse(&part_path)?;
        match verify_bundle_file(&part_path, entry) {
            Ok(blake3) => {
                reject_symlink_or_reparse(&final_path)?;
                std::fs::rename(&part_path, &final_path)?;
                return Ok(DlcDownloadResult {
                    bundle_id: entry.id.clone(),
                    final_path,
                    blake3,
                    total_bytes: entry.size_bytes,
                    resumed_from_bytes: entry.size_bytes,
                    cache_hit: false,
                });
            }
            Err(_) => {
                let _ = std::fs::remove_file(&part_path);
                resume_offset = 0;
            }
        }
    }

    let agent = build_agent(is_https, is_loopback);
    let mut req = agent.get(&entry.url);
    if resume_offset > 0 {
        req = req.header(header::RANGE, format!("bytes={resume_offset}-"));
    }
    check_cancelled(cancel)?;
    let response = req.call().map_err(|err| DlcError::Network(err.to_string()))?;
    check_cancelled(cancel)?;

    let status = response.status();
    let (mut file, effective_resume) = match status {
        StatusCode::PARTIAL_CONTENT => {
            if resume_offset == 0 {
                return Err(DlcError::Network("unexpected 206 Partial Content without Range request".into()));
            }
            validate_partial_headers(response.headers(), resume_offset, entry.size_bytes)?;
            let mut file = open_part_file_no_follow(&part_path, false)?;
            file.seek(SeekFrom::Start(resume_offset))?;
            (file, resume_offset)
        }
        StatusCode::OK => {
            validate_full_headers(response.headers(), entry.size_bytes)?;
            let file = open_part_file_no_follow(&part_path, true)?;
            (file, 0)
        }
        other => return Err(DlcError::Network(format!("unexpected HTTP status {}", other.as_u16()))),
    };

    let mut downloaded = effective_resume;
    let remaining_limit = (entry.size_bytes - effective_resume).saturating_add(1);
    let mut reader = response.into_body().into_with_config().limit(remaining_limit).reader();
    let mut buf = [0u8; 32 * 1024];
    const PROGRESS_STEP_BYTES: u64 = 256 * 1024;
    let mut last_reported: Option<u64> = None;

    loop {
        check_cancelled(cancel)?;
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(DlcError::Network(err.to_string())),
        };
        if n == 0 {
            break;
        }
        let next = downloaded.checked_add(n as u64).ok_or(DlcError::SizeMismatch {
            expected: entry.size_bytes,
            actual: u64::MAX,
        })?;
        if next > entry.size_bytes {
            let _ = std::fs::remove_file(&part_path);
            return Err(DlcError::SizeMismatch { expected: entry.size_bytes, actual: next });
        }
        file.write_all(&buf[..n])?;
        downloaded = next;
        let should_report = last_reported.is_none()
            || downloaded == entry.size_bytes
            || downloaded.saturating_sub(last_reported.unwrap_or(0)) >= PROGRESS_STEP_BYTES;
        if should_report {
            last_reported = Some(downloaded);
            on_progress(DlcDownloadProgress {
                bundle_id: entry.id.clone(),
                downloaded_bytes: downloaded,
                total_bytes: entry.size_bytes,
                resumed_from_bytes: effective_resume,
            });
        }
    }

    file.flush()?;
    file.sync_all()?;
    drop(file);

    if downloaded != entry.size_bytes {
        return Err(DlcError::SizeMismatch { expected: entry.size_bytes, actual: downloaded });
    }

    reject_symlink_or_reparse(&part_path)?;
    let blake3 = match verify_bundle_file(&part_path, entry) {
        Ok(hash) => hash,
        Err(err) => {
            let _ = std::fs::remove_file(&part_path);
            return Err(err);
        }
    };
    reject_symlink_or_reparse(&final_path)?;
    std::fs::rename(&part_path, &final_path)?;

    Ok(DlcDownloadResult {
        bundle_id: entry.id.clone(),
        final_path,
        blake3,
        total_bytes: entry.size_bytes,
        resumed_from_bytes: effective_resume,
        cache_hit: false,
    })
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), DlcError> {
    if cancel.load(Ordering::Acquire) { Err(DlcError::Cancelled) } else { Ok(()) }
}

fn loopback_only_from_env() -> bool {
    std::env::var_os("MENGINE_NET_LOOPBACK_ONLY").is_some_and(|v| v == "1")
}

fn validate_download_url(url: &str) -> Result<(bool, bool), DlcError> {
    let is_https = url.starts_with("https://");
    let is_http = url.starts_with("http://");
    if !is_https && !is_http {
        return Err(DlcError::InvalidBundle(format!("download url must be https:// or loopback http://, got `{url}`")));
    }
    let host = extract_url_host(url).ok_or_else(|| DlcError::InvalidBundle(format!("invalid url `{url}`")))?;
    let is_loopback = is_loopback_host(host);
    if is_http && !is_loopback {
        return Err(DlcError::InvalidBundle(format!("plain http:// is restricted to loopback hosts, got `{host}`")));
    }
    if loopback_only_from_env() && !is_loopback {
        return Err(DlcError::Network("MENGINE_NET_LOOPBACK_ONLY blocks non-loopback DLC downloads".into()));
    }
    Ok((is_https, is_loopback))
}

fn build_agent(is_https: bool, is_loopback: bool) -> ureq::Agent {
    let mut builder = ureq::Agent::config_builder()
        .https_only(is_https)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("MEgine-DLC-Downloader/1")
        .accept("application/octet-stream")
        .accept_encoding("identity")
        .max_response_header_size(32 * 1024)
        .timeout_resolve(Some(Duration::from_secs(8)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_send_request(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(18)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_per_write(Some(Duration::from_secs(8)));
    if is_loopback {
        builder = builder.proxy(None);
    }
    ureq::Agent::new_with_config(builder.build())
}

fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.is_symlink() {
        return true;
    }
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; meta.file_attributes() & 0x0400 != 0 }
    #[cfg(not(windows))]
    { false }
}

fn reject_symlink_or_reparse(path: &Path) -> Result<(), DlcError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) => Err(DlcError::InvalidBundle(format!(
            "refusing symlink or reparse point `{}`",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(DlcError::Io(err)),
    }
}

fn open_part_file_no_follow(part_path: &Path, truncate: bool) -> Result<File, DlcError> {
    reject_symlink_or_reparse(part_path)?;
    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(truncate);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(flag) = unix_o_nofollow() { opts.custom_flags(flag); }
    }
    let file = opts.open(part_path)?;
    let meta = file.metadata()?;
    if is_link(&meta) || !meta.is_file() {
        return Err(DlcError::InvalidBundle(format!(
            "DLC part path is not a regular file `{}`",
            part_path.display()
        )));
    }
    Ok(file)
}

#[cfg(unix)]
fn unix_o_nofollow() -> Option<i32> {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd", target_os = "dragonfly"))]
    { return Some(0x0100); }
    #[cfg(all(any(target_os = "linux", target_os = "android"), any(target_arch = "aarch64", target_arch = "arm")))]
    { return Some(0x8000); }
    #[cfg(all(any(target_os = "linux", target_os = "android"), not(any(target_arch = "aarch64", target_arch = "arm"))))]
    { return Some(0x20000); }
    #[allow(unreachable_code)]
    None
}

fn prepare_part_file(part_path: &Path, expected_size: u64) -> Result<u64, DlcError> {
    match std::fs::symlink_metadata(part_path) {
        Ok(meta) => {
            if is_link(&meta) || !meta.is_file() {
                return Err(DlcError::InvalidBundle(format!(
                    "DLC part path is not a regular file `{}`",
                    part_path.display()
                )));
            }
            let len = meta.len();
            if len > expected_size {
                open_part_file_no_follow(part_path, true)?;
                Ok(0)
            } else {
                Ok(len)
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(err) => Err(DlcError::Io(err)),
    }
}

fn validate_full_headers(headers: &HeaderMap, expected_size: u64) -> Result<(), DlcError> {
    if headers.contains_key(header::CONTENT_RANGE) {
        return Err(DlcError::Network("unexpected Content-Range in 200 OK response".into()));
    }
    if let Some(len) = single_header(headers, header::CONTENT_LENGTH)? {
        let parsed = len.parse::<u64>().map_err(|_| DlcError::Network("invalid Content-Length header".into()))?;
        if parsed != expected_size {
            return Err(DlcError::SizeMismatch { expected: expected_size, actual: parsed });
        }
    }
    Ok(())
}

fn validate_partial_headers(headers: &HeaderMap, offset: u64, expected_size: u64) -> Result<(), DlcError> {
    let raw = single_header(headers, header::CONTENT_RANGE)?
        .ok_or_else(|| DlcError::Network("missing Content-Range in 206 response".into()))?;
    let (start, end, total) = parse_content_range(raw)
        .ok_or_else(|| DlcError::Network(format!("invalid Content-Range `{raw}`")))?;
    if start != offset || end != expected_size - 1 || total != expected_size {
        return Err(DlcError::Network(format!(
            "unexpected Content-Range `{raw}` (expected bytes {offset}-{}/{expected_size})",
            expected_size - 1
        )));
    }
    if let Some(len) = single_header(headers, header::CONTENT_LENGTH)? {
        let parsed = len.parse::<u64>().map_err(|_| DlcError::Network("invalid Content-Length header".into()))?;
        let expected_part = expected_size - offset;
        if parsed != expected_part {
            return Err(DlcError::SizeMismatch { expected: expected_part, actual: parsed });
        }
    }
    Ok(())
}

fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>, DlcError> {
    let mut values = headers.get_all(name).iter();
    let first = values
        .next()
        .map(|v| v.to_str())
        .transpose()
        .map_err(|_| DlcError::Network("invalid non-ASCII HTTP header".into()))?;
    if values.next().is_some() {
        return Err(DlcError::Network("duplicate HTTP response header".into()));
    }
    Ok(first)
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}
