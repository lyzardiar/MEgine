use crate::{Error, Result, active as check_cancelled};
use std::io::{self, Read, Write};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};
use ureq::http::{HeaderMap, Response, StatusCode, Uri, header};

const API: &str = "https://api.github.com/repos/lyzardiar/MEgine/releases";
const DOWNLOAD: &str = "https://github.com/lyzardiar/MEgine/releases/download";
const MAX_REDIRECTS: u32 = 3;
const RELEASE_LIST_LIMIT: u64 = 4 * 1024 * 1024;
const RELEASE_LIMIT: u64 = 1024 * 1024;
const API_TIMEOUT: Duration = Duration::from_secs(60);
const ASSET_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const API_ATTEMPTS: u32 = 3;
const ASSET_ATTEMPTS: u32 = 5;

pub(crate) fn releases(page: u32, cancel: &AtomicBool) -> Result<Vec<u8>> {
    if page == 0 { return Err(Error::Invalid("Release page must be positive")); }
    metadata(&format!("{API}?per_page=30&page={page}"), RELEASE_LIST_LIMIT, cancel)
}

pub(crate) fn release(tag: &str, cancel: &AtomicBool) -> Result<Vec<u8>> {
    validate_tag(tag)?;
    metadata(&format!("{API}/tags/{tag}"), RELEASE_LIMIT, cancel)
}

pub(crate) fn asset(tag: &str, name: &str, expected: u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<u64> {
    validate_tag(tag)?;
    if !safe_component(name) { return Err(Error::Invalid("Invalid Release asset name")); }
    let origin = endpoint(&format!("{DOWNLOAD}/{tag}/{name}"))?;
    let agent = agent(Source::Asset);
    download_asset(expected, writer, cancel, progress, |deadline, offset| {
        let response = request(&agent, &origin, Source::Asset, deadline, offset, cancel)?;
        Ok(response.map(|body| body.into_with_config().limit((expected - offset).saturating_add(1)).reader()))
    })
}

fn metadata(url: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let origin = endpoint(url)?;
    let agent = agent(Source::Api);
    retry(API_ATTEMPTS, API_TIMEOUT, cancel, |deadline| {
        let response = request(&agent, &origin, Source::Api, deadline, 0, cancel)?;
        if response.status() != StatusCode::OK { return Err(Error::Network("Unexpected Release response status").into()); }
        let declared = response_length(response.headers(), max)?;
        let mut reader = response.into_body().into_with_config().limit(max.saturating_add(1)).reader();
        let mut body = Vec::new();
        let mut offset = 0;
        copy_body(&mut reader, declared, max, &mut offset, &mut body, cancel, &mut |_| {})?;
        Ok(body)
    })
}

fn download_asset<R: Read>(expected: u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64), mut send: impl FnMut(Instant, u64) -> Attempt<Response<R>>) -> Result<u64> {
    let mut offset = 0;
    retry(ASSET_ATTEMPTS, ASSET_TIMEOUT, cancel, |deadline| {
        let response = send(deadline, offset)?;
        asset_response(response.status(), response.headers(), offset, expected)?;
        let result = copy_body(&mut response.into_body(), Some(expected), expected, &mut offset, writer, cancel, progress);
        match result {
            Ok(()) => Ok(offset),
            Err(Failure::Retry(message)) if offset == expected => Err(Error::Network(message).into()),
            Err(error) => Err(error),
        }
    })
}

#[derive(Clone, Copy)]
enum Source {
    Api,
    Asset,
}

#[derive(Debug)]
enum Failure {
    Retry(&'static str),
    Stop(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self { Self::Stop(error) }
}

type Attempt<T> = std::result::Result<T, Failure>;

fn retry<T>(attempts: u32, budget: Duration, cancel: &AtomicBool, mut operation: impl FnMut(Instant) -> Attempt<T>) -> Result<T> {
    let deadline = Instant::now() + budget;
    for attempt in 0..attempts {
        check_cancelled(cancel)?;
        if Instant::now() >= deadline { break; }
        match operation(deadline) {
            Ok(value) => return Ok(value),
            Err(Failure::Stop(error)) => return Err(error),
            Err(Failure::Retry(message)) => {
                let until = Instant::now() + Duration::from_millis(250 << attempt);
                if attempt + 1 == attempts || until >= deadline { return Err(Error::Network(message)); }
                while let Some(wait) = until.checked_duration_since(Instant::now()).filter(|wait| !wait.is_zero()) {
                    check_cancelled(cancel)?;
                    thread::sleep(wait.min(Duration::from_millis(50)));
                }
            }
        }
    }
    Err(Error::Network("Release transfer deadline elapsed"))
}

fn agent(source: Source) -> ureq::Agent {
    let accept = match source {
        Source::Api => "application/vnd.github+json",
        Source::Asset => "application/octet-stream",
    };
    let config = ureq::Agent::config_builder()
        .https_only(true).proxy(None).max_redirects(0).http_status_as_error(false)
        .user_agent("MEgine-Release-Manager/1").accept(accept).accept_encoding("identity")
        .max_response_header_size(32 * 1024).timeout_resolve(Some(Duration::from_secs(8)))
        .timeout_connect(Some(Duration::from_secs(12))).timeout_send_request(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(18))).timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_per_write(Some(Duration::from_secs(8))).build();
    ureq::Agent::new_with_config(config)
}

fn endpoint(url: &str) -> Result<Uri> {
    url.parse().map_err(|_| Error::Invalid("Invalid Release endpoint"))
}

fn request(agent: &ureq::Agent, origin: &Uri, source: Source, deadline: Instant, offset: u64, cancel: &AtomicBool) -> Attempt<Response<ureq::Body>> {
    let mut uri = origin.clone();
    for redirects in 0..=MAX_REDIRECTS {
        check_cancelled(cancel)?;
        // ureq 3.6.1 may expose signed Location and query values at TRACE.
        if log::log_enabled!(target: "ureq::util", log::Level::Trace) || log::log_enabled!(target: "ureq_proto::util", log::Level::Trace) {
            return Err(Error::Network("Release transfer requires HTTP trace logging to be disabled").into());
        }
        let timeout = deadline.checked_duration_since(Instant::now()).filter(|value| !value.is_zero()).ok_or(Error::Network("Release transfer deadline elapsed"))?;
        let host = uri.host().ok_or(Error::Invalid("Missing Release endpoint host"))?;
        let proxy = crate::proxy::for_host(host)?;
        let mut get = agent.get(uri).config().proxy(proxy).timeout_global(Some(timeout)).build();
        if offset != 0 { get = get.header(header::RANGE, format!("bytes={offset}-")); }
        let response = get.call();
        check_cancelled(cancel)?;
        let response = response.map_err(request_failure)?;
        match response.status() {
            StatusCode::OK | StatusCode::PARTIAL_CONTENT => return Ok(response),
            StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND | StatusCode::SEE_OTHER | StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT => {
                if !matches!(source, Source::Asset) || redirects == MAX_REDIRECTS {
                    return Err(Error::Network("Release redirect is not allowed").into());
                }
                let location = single_header(response.headers(), header::LOCATION)?.ok_or(Error::Network("Missing Release redirect location"))?;
                uri = redirect_uri(location)?;
            }
            StatusCode::NOT_FOUND => return Err(Error::Network("Release or asset not found").into()),
            StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => return Err(Error::Network("GitHub refused the Release request").into()),
            StatusCode::REQUEST_TIMEOUT | StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT => {
                return Err(Failure::Retry("GitHub temporarily unavailable"));
            }
            _ => return Err(Error::Network("Unexpected Release response status").into()),
        }
    }
    Err(Error::Network("Too many Release redirects").into())
}

fn request_failure(error: ureq::Error) -> Failure {
    match error {
        ureq::Error::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => Failure::Retry("Release connection timed out"),
        ureq::Error::Timeout(ureq::Timeout::RecvResponse | ureq::Timeout::PerRead) => Failure::Retry("Release response headers timed out"),
        ureq::Error::Timeout(_) => Failure::Retry("Release request timed out"),
        ureq::Error::ConnectionFailed => Failure::Retry("Release connection failed"),
        ureq::Error::Io(error) if interrupted_io(&error) => Failure::Retry("Release connection interrupted"),
        _ => Error::Network("Release request failed").into(),
    }
}

fn interrupted_io(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionRefused)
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
    if headers.contains_key(header::CONTENT_RANGE) { return Err(Error::Network("Unexpected Release body range")); }
    framed_length(headers, max)
}

fn framed_length(headers: &HeaderMap, max: u64) -> Result<Option<u64>> {
    let length = single_header(headers, header::CONTENT_LENGTH)?;
    let transfer = single_header(headers, header::TRANSFER_ENCODING)?;
    let encoding = single_header(headers, header::CONTENT_ENCODING)?;
    if encoding.is_some_and(|value| !value.eq_ignore_ascii_case("identity")) {
        return Err(Error::Network("Unexpected Release body encoding"));
    }
    match (length, transfer) {
        (Some(length), None) => {
            let length = decimal(length).ok_or(Error::Network("Invalid Release body length"))?;
            if length > max { return Err(Error::Invalid("Release body exceeds its size limit")); }
            Ok(Some(length))
        }
        (None, Some(value)) if value.eq_ignore_ascii_case("chunked") => Ok(None),
        _ => Err(Error::Network("Invalid Release body framing")),
    }
}

fn asset_response(status: StatusCode, headers: &HeaderMap, offset: u64, expected: u64) -> Result<()> {
    if offset == 0 {
        if status != StatusCode::OK { return Err(Error::Network("Unexpected Release asset response status")); }
        if response_length(headers, expected)? != Some(expected) { return Err(Error::Network("Unexpected Release asset length")); }
    } else {
        if status != StatusCode::PARTIAL_CONTENT { return Err(Error::Network("Release download did not resume")); }
        let content_range = single_header(headers, header::CONTENT_RANGE)?.and_then(parse_range);
        if offset >= expected || content_range != Some((offset, expected - 1, expected)) {
            return Err(Error::Network("Invalid Release asset Content-Range"));
        }
        if framed_length(headers, expected - offset)? != Some(expected - offset) {
            return Err(Error::Network("Unexpected Release asset length"));
        }
    }
    Ok(())
}

fn parse_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, size) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = range.split_once('-')?;
    Some((decimal(first)?, decimal(last)?, decimal(size)?))
}

fn decimal(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) { return None; }
    value.parse().ok()
}

fn copy_body(reader: &mut dyn Read, declared: Option<u64>, max: u64, offset: &mut u64, writer: &mut dyn Write, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Attempt<()> {
    let mut buffer = [0; 32 * 1024];
    loop {
        check_cancelled(cancel)?;
        let remaining = max - *offset;
        let read_limit = remaining.saturating_add(1).min(buffer.len() as u64) as usize;
        let read = reader.read(&mut buffer[..read_limit]);
        check_cancelled(cancel)?;
        let read = match read {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(body_failure(error)),
        };
        if read == 0 { break; }
        if read as u64 > remaining { return Err(Error::Invalid("Release body exceeds its size limit").into()); }
        let next = *offset + read as u64;
        if declared.is_some_and(|length| next > length) { return Err(Error::Network("Release body exceeds its declared length").into()); }
        writer.write_all(&buffer[..read]).map_err(Error::Io)?;
        *offset = next;
        progress(next);
    }
    if declared.is_some_and(|length| *offset != length) { return Err(Failure::Retry("Release body is truncated")); }
    Ok(())
}

fn body_failure(error: io::Error) -> Failure {
    match ureq::Error::from(error) {
        ureq::Error::Timeout(_) => Failure::Retry("Release body read timed out"),
        ureq::Error::Io(error) if error.kind() == io::ErrorKind::TimedOut => Failure::Retry("Release body read timed out"),
        ureq::Error::Io(error) if interrupted_io(&error) => Failure::Retry("Release body connection interrupted"),
        ureq::Error::BodyExceedsLimit(_) => Error::Invalid("Release body exceeds its size limit").into(),
        _ => Error::Network("Release body read failed").into(),
    }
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
