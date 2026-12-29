use crate::{Error, Result, active as check_cancelled};
use std::io::{self, Read, Write};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use ureq::http::{HeaderMap, StatusCode, Uri, header};

const API: &str = "https://api.github.com/repos/lyzardiar/MEgine/releases";
const DOWNLOAD: &str = "https://github.com/lyzardiar/MEgine/releases/download";
const MAX_REDIRECTS: u32 = 3;
const RELEASE_LIST_LIMIT: u64 = 4 * 1024 * 1024;
const RELEASE_LIMIT: u64 = 1024 * 1024;
const API_TIMEOUT: Duration = Duration::from_secs(20);
const ASSET_TIMEOUT: Duration = Duration::from_secs(300);
const IO_TIMEOUT: Duration = Duration::from_secs(8);

pub(crate) fn releases(page: u32, cancel: &AtomicBool) -> Result<Vec<u8>> {
    if page == 0 { return Err(Error::Invalid("Release page must be positive")); }
    metadata(&format!("{API}?per_page=30&page={page}"), RELEASE_LIST_LIMIT, cancel)
}

pub(crate) fn release(tag: &str, cancel: &AtomicBool) -> Result<Vec<u8>> {
    validate_tag(tag)?;
    metadata(&format!("{API}/tags/{tag}"), RELEASE_LIMIT, cancel)
}

pub(crate) fn asset(tag: &str, name: &str, max: u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<u64> {
    validate_tag(tag)?;
    if !safe_component(name) { return Err(Error::Invalid("Invalid Release asset name")); }
    download(&format!("{DOWNLOAD}/{tag}/{name}"), Source::Asset, max, writer, cancel, progress)
}

fn metadata(url: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    download(url, Source::Api, max, &mut body, cancel, &mut |_| {})?;
    Ok(body)
}

#[derive(Clone, Copy)]
enum Source {
    Api,
    Asset,
}

fn download(url: &str, source: Source, max: u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<u64> {
    check_cancelled(cancel)?;
    let mut uri: Uri = url.parse().map_err(|_| Error::Invalid("Invalid Release endpoint"))?;
    let (budget, accept) = match source {
        Source::Api => (API_TIMEOUT, "application/vnd.github+json"),
        Source::Asset => (ASSET_TIMEOUT, "application/octet-stream"),
    };
    let deadline = Instant::now() + budget;
    let config = ureq::Agent::config_builder()
        .https_only(true).proxy(None).max_redirects(0).http_status_as_error(false)
        .user_agent("MEgine-Release-Manager/1").accept(accept).accept_encoding("identity")
        .max_response_header_size(32 * 1024).timeout_resolve(Some(IO_TIMEOUT))
        .timeout_connect(Some(IO_TIMEOUT)).timeout_send_request(Some(IO_TIMEOUT)).timeout_recv_response(Some(IO_TIMEOUT))
        .timeout_per_read(Some(IO_TIMEOUT)).timeout_per_write(Some(IO_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    for redirects in 0..=MAX_REDIRECTS {
        check_cancelled(cancel)?;
        // ureq 3.6.1 may expose signed Location and query values at TRACE.
        if log::log_enabled!(target: "ureq::util", log::Level::Trace) || log::log_enabled!(target: "ureq_proto::util", log::Level::Trace) {
            return Err(Error::Network("Release transfer requires HTTP trace logging to be disabled"));
        }
        let timeout = deadline.checked_duration_since(Instant::now()).filter(|value| !value.is_zero()).ok_or(Error::Network("Release transfer timed out"))?;
        let response = agent.get(uri).config().timeout_global(Some(timeout)).build().call();
        check_cancelled(cancel)?;
        let response = response.map_err(|error| match error {
            ureq::Error::Timeout(_) => Error::Network("Release transfer timed out"),
            _ => Error::Network("Release request failed"),
        })?;
        match response.status() {
            StatusCode::OK => {
                let declared = response_length(response.headers(), max)?;
                let mut reader = response.into_body().into_with_config().limit(max.saturating_add(1)).reader();
                return copy_body(&mut reader, declared, max, writer, cancel, progress);
            }
            StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND | StatusCode::SEE_OTHER | StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT => {
                if !matches!(source, Source::Asset) || redirects == MAX_REDIRECTS {
                    return Err(Error::Network("Release redirect is not allowed"));
                }
                let location = single_header(response.headers(), header::LOCATION)?.ok_or(Error::Network("Missing Release redirect location"))?;
                uri = redirect_uri(location)?;
            }
            StatusCode::NOT_FOUND => return Err(Error::Network("Release or asset not found")),
            StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => return Err(Error::Network("GitHub refused the Release request")),
            _ => return Err(Error::Network("Unexpected Release response status")),
        }
    }
    Err(Error::Network("Too many Release redirects"))
}

fn redirect_uri(location: &str) -> Result<Uri> {
    const ERROR: Error = Error::Network("Untrusted Release asset redirect");
    if !location.starts_with("https://") || location.contains(['#', '\\']) { return Err(ERROR); }
    let uri: Uri = location.parse().map_err(|_| ERROR)?;
    let authority = uri.authority().ok_or(ERROR)?.as_str();
    if !matches!(authority, "release-assets.githubusercontent.com" | "release-assets.githubusercontent.com:443"
        | "objects.githubusercontent.com" | "objects.githubusercontent.com:443") {
        return Err(ERROR);
    }
    Ok(uri)
}

fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>> {
    let all = headers.get_all(name);
    let mut values = all.iter();
    let first = values.next().map(|value| value.to_str()).transpose().map_err(|_| Error::Network("Invalid Release response header"))?;
    if values.next().is_some() { return Err(Error::Network("Duplicate Release response header")); }
    Ok(first)
}

fn response_length(headers: &HeaderMap, max: u64) -> Result<Option<u64>> {
    let length = single_header(headers, header::CONTENT_LENGTH)?;
    let transfer = single_header(headers, header::TRANSFER_ENCODING)?;
    let encoding = single_header(headers, header::CONTENT_ENCODING)?;
    if headers.contains_key(header::CONTENT_RANGE) || encoding.is_some_and(|value| !value.eq_ignore_ascii_case("identity")) {
        return Err(Error::Network("Unexpected Release body encoding or range"));
    }
    match (length, transfer) {
        (Some(length), None) if !length.is_empty() && length.bytes().all(|byte| byte.is_ascii_digit()) => {
            let length: u64 = length.parse().map_err(|_| Error::Network("Invalid Release body length"))?;
            if length > max { return Err(Error::Invalid("Release body exceeds its size limit")); }
            Ok(Some(length))
        }
        (None, Some(value)) if value.eq_ignore_ascii_case("chunked") => Ok(None),
        _ => Err(Error::Network("Invalid Release body framing")),
    }
}

fn copy_body(reader: &mut dyn Read, declared: Option<u64>, max: u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<u64> {
    let mut total = 0;
    let mut buffer = [0; 32 * 1024];
    loop {
        check_cancelled(cancel)?;
        let remaining = max - total;
        let read_limit = remaining.saturating_add(1).min(buffer.len() as u64) as usize;
        let read = reader.read(&mut buffer[..read_limit]);
        check_cancelled(cancel)?;
        let read = match read {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(match ureq::Error::from(error) {
                ureq::Error::Timeout(_) => Error::Network("Release transfer timed out"),
                ureq::Error::BodyExceedsLimit(_) => Error::Invalid("Release body exceeds its size limit"),
                _ => Error::Network("Release body read failed"),
            }),
        };
        if read == 0 { break; }
        if read as u64 > remaining { return Err(Error::Invalid("Release body exceeds its size limit")); }
        total += read as u64;
        if declared.is_some_and(|length| total > length) { return Err(Error::Network("Release body exceeds its declared length")); }
        writer.write_all(&buffer[..read])?;
        progress(total);
    }
    if declared.is_some_and(|length| total != length) { return Err(Error::Network("Release body is truncated")); }
    Ok(total)
}

fn safe_component(value: &str) -> bool {
    !value.is_empty() && value.len() <= 255 && !matches!(value, "." | "..")
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
}

pub(crate) fn validate_tag(tag: &str) -> Result<()> {
    let version = tag.strip_prefix("mengine-v").filter(|_| safe_component(tag)).ok_or(Error::Invalid("Invalid MEgine Release tag"))?;
    semver::Version::parse(version).map(|_| ()).map_err(|_| Error::Invalid("Invalid MEgine Release tag"))
}

#[cfg(test)]
mod tests;
