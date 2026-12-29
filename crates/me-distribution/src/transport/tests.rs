use super::*;
use std::sync::atomic::Ordering;

#[test]
fn accepts_only_release_tags_and_safe_asset_components() {
    for tag in ["mengine-v2.0.0-alpha.0+build.7", "mengine-v2.0.0"] { assert!(validate_tag(tag).is_ok()); }
    for tag in ["mengine-v", "mengine-v2", "mengine-v02.0.0", "mengine-v2.0.0-alpha..0", "mengine-v2.0.0+?", "v2.0.0", "../mengine-v2.0.0"] {
        assert!(matches!(validate_tag(tag), Err(Error::Invalid(_))), "{tag}");
    }
    for name in ["SHA256SUMS.txt.p7s", "MEgine_2.0.0+build.7-win-x64.zip"] { assert!(safe_component(name)); }
    for name in ["", ".", "..", "/file", "../file", "a%2fb", "a?b", "a#b", "a:b", "a b", "中文.zip"] { assert!(!safe_component(name), "{name}"); }
}

#[test]
fn redirects_accept_only_exact_https_asset_authorities() {
    for location in [
        "https://release-assets.githubusercontent.com/path?sig=one%2Btwo",
        "https://objects.githubusercontent.com:443/path?sig=one%2Btwo",
    ] {
        assert_eq!(redirect_uri(location).unwrap().query(), Some("sig=one%2Btwo"));
    }
    for location in [
        "http://release-assets.githubusercontent.com/path",
        "//release-assets.githubusercontent.com/path",
        "/path",
        "https://github.com/lyzardiar/MEgine/releases",
        "https://release-assets.githubusercontent.com.evil.invalid/path",
        "https://release-assets.githubusercontent.com./path",
        "https://release-assets.githubusercontent.com:444/path",
        "https://release-assets.githubusercontent.com:0443/path",
        "https://user@release-assets.githubusercontent.com/path",
        "https://release-assets.githubusercontent.com@evil.invalid/path",
        "https://release-assets.githubusercontent.com/path#fragment",
    ] {
        assert!(matches!(redirect_uri(location), Err(Error::Network("Untrusted Release asset redirect"))));
    }
}

#[test]
fn requires_unambiguous_bounded_body_framing() {
    let mut headers = HeaderMap::new();
    assert!(response_length(&headers, 3).is_err());
    headers.insert(header::TRANSFER_ENCODING, "chunked".parse().unwrap());
    assert_eq!(response_length(&headers, 3).unwrap(), None);
    headers.insert(header::CONTENT_LENGTH, "3".parse().unwrap());
    assert!(response_length(&headers, 3).is_err());
    headers.remove(header::TRANSFER_ENCODING);
    assert_eq!(response_length(&headers, 3).unwrap(), Some(3));
    assert!(matches!(response_length(&headers, 2), Err(Error::Invalid(_))));
    headers.append(header::CONTENT_LENGTH, "3".parse().unwrap());
    assert!(response_length(&headers, 3).is_err());
    headers.insert(header::CONTENT_LENGTH, "+3".parse().unwrap());
    assert!(response_length(&headers, 3).is_err());
    headers.insert(header::CONTENT_LENGTH, "3".parse().unwrap());
    headers.insert(header::CONTENT_RANGE, "bytes 0-2/3".parse().unwrap());
    assert!(response_length(&headers, 3).is_err());
}

#[test]
fn copy_checks_limits_and_declared_length() {
    let cancel = AtomicBool::new(false);
    let mut output = Vec::new();
    let mut progress = Vec::new();
    let mut offset = 0;
    copy_body(&mut &b"abc"[..], Some(3), 3, &mut offset, &mut output, &cancel, &mut |n| progress.push(n)).unwrap();
    assert_eq!((offset, output.as_slice(), progress.as_slice()), (3, &b"abc"[..], &[3][..]));
    output.clear();
    offset = 0;
    assert!(matches!(copy_body(&mut &b"abcd"[..], None, 3, &mut offset, &mut output, &cancel, &mut |_| {}), Err(Failure::Stop(Error::Invalid(_)))));
    assert_eq!(offset, 0);
    assert!(output.is_empty());
    assert!(matches!(copy_body(&mut &b"abc"[..], Some(2), 3, &mut offset, &mut output, &cancel, &mut |_| {}), Err(Failure::Stop(Error::Network("Release body exceeds its declared length")))));
    assert!(matches!(copy_body(&mut &b"ab"[..], Some(3), 3, &mut offset, &mut output, &cancel, &mut |_| {}), Err(Failure::Retry("Release body is truncated"))));
    assert_eq!(offset, 2);
}

#[test]
fn copy_observes_cancellation_before_next_read() {
    let cancel = AtomicBool::new(false);
    let bytes = vec![0_u8; 64 * 1024];
    let mut output = Vec::new();
    let mut offset = 0;
    let result = copy_body(&mut bytes.as_slice(), None, bytes.len() as u64, &mut offset, &mut output, &cancel, &mut |_| cancel.store(true, Ordering::Relaxed));
    assert!(matches!(result, Err(Failure::Stop(Error::Cancelled))));
    assert_eq!(output.len(), 32 * 1024);
    assert_eq!(offset, 32 * 1024);
    assert!(matches!(copy_body(&mut bytes.as_slice(), None, bytes.len() as u64, &mut offset, &mut output, &cancel, &mut |_| {}), Err(Failure::Stop(Error::Cancelled))));
    assert_eq!(output.len(), 32 * 1024);
}

struct ScriptedBody {
    data: &'static [u8],
    end: Option<io::ErrorKind>,
}

impl Read for ScriptedBody {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if !self.data.is_empty() { return self.data.read(buffer); }
        self.end.take().map_or(Ok(0), |kind| Err(kind.into()))
    }
}

#[test]
fn asset_retries_connection_and_resumes_from_last_written_byte() {
    let cancel = AtomicBool::new(false);
    let mut output = Vec::new();
    let mut epochs = Vec::new();
    let mut progress = Vec::new();
    let size = download_asset(6, &mut output, &cancel, &mut |n| progress.push(n), |_, offset| {
        epochs.push(offset);
        match epochs.len() {
            1 => Err(request_failure(ureq::Error::Timeout(ureq::Timeout::Connect))),
            2 => Ok(Response::builder().status(200).header(header::CONTENT_LENGTH, "6")
                .body(ScriptedBody { data: b"abc", end: Some(io::ErrorKind::TimedOut) }).unwrap()),
            3 => Ok(Response::builder().status(206).header(header::CONTENT_LENGTH, "3").header(header::CONTENT_RANGE, "bytes 3-5/6")
                .body(ScriptedBody { data: b"def", end: None }).unwrap()),
            _ => unreachable!(),
        }
    }).unwrap();
    assert_eq!(size, 6);
    assert_eq!(output, b"abcdef");
    assert_eq!(epochs, [0, 0, 3]);
    assert_eq!(progress, [3, 6]);
}

#[test]
fn asset_resume_requires_exact_range_length_and_total() {
    fn headers(range: &str, length: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert(header::CONTENT_RANGE, range.parse().unwrap());
        map.insert(header::CONTENT_LENGTH, length.parse().unwrap());
        map
    }
    assert!(asset_response(StatusCode::PARTIAL_CONTENT, &headers("bytes 3-5/6", "3"), 3, 6).is_ok());
    for range in ["bytes 0-5/6", "bytes 3-4/6", "bytes 3-5/7", "bytes 3-5/*", "bytes 3-6/6", "bytes 3-5", "bytes +3-5/6", "bytes 3-5/6, bytes 3-5/6"] {
        assert!(asset_response(StatusCode::PARTIAL_CONTENT, &headers(range, "3"), 3, 6).is_err(), "{range}");
    }
    assert!(asset_response(StatusCode::PARTIAL_CONTENT, &headers("bytes 3-5/6", "2"), 3, 6).is_err());
    assert!(asset_response(StatusCode::PARTIAL_CONTENT, &headers("bytes 3-5/6", "4"), 3, 6).is_err());
    assert!(asset_response(StatusCode::OK, &headers("bytes 3-5/6", "3"), 3, 6).is_err());
    assert!(asset_response(StatusCode::PARTIAL_CONTENT, &headers("bytes 0-5/6", "6"), 0, 6).is_err());
    let mut missing = headers("bytes 3-5/6", "3");
    missing.remove(header::CONTENT_RANGE);
    assert!(asset_response(StatusCode::PARTIAL_CONTENT, &missing, 3, 6).is_err());
    missing.remove(header::CONTENT_LENGTH);
    assert!(asset_response(StatusCode::OK, &missing, 0, 6).is_err());
}

#[test]
fn asset_does_not_append_when_origin_ignores_range() {
    let cancel = AtomicBool::new(false);
    let mut output = Vec::new();
    let mut attempts = 0;
    let result = download_asset(6, &mut output, &cancel, &mut |_| {}, |_, offset| {
        attempts += 1;
        assert_eq!(offset, if attempts == 1 { 0 } else { 3 });
        let data: &'static [u8] = if attempts == 1 { b"abc" } else { b"abcdef" };
        Ok(Response::builder().status(200).header(header::CONTENT_LENGTH, "6")
            .body(ScriptedBody { data, end: None }).unwrap())
    });
    assert!(matches!(result, Err(Error::Network("Release download did not resume"))));
    assert_eq!(attempts, 2);
    assert_eq!(output, b"abc");
}

#[test]
fn retry_stops_on_attempt_budget_deadline_or_cancellation() {
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let result = retry::<()>(2, Duration::from_secs(2), &cancel, |_| {
        calls += 1;
        Err(request_failure(ureq::Error::Timeout(ureq::Timeout::RecvResponse)))
    });
    assert!(matches!(result, Err(Error::Network("Release response headers timed out"))));
    assert_eq!(calls, 2);
    let result = retry::<()>(5, Duration::ZERO, &cancel, |_| panic!("expired budget attempted I/O"));
    assert!(matches!(result, Err(Error::Network("Release transfer deadline elapsed"))));
    let result = retry::<()>(5, Duration::from_secs(2), &cancel, |_| {
        calls += 1;
        cancel.store(true, Ordering::Release);
        Err(Failure::Retry("temporary failure"))
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(calls, 3);
}
