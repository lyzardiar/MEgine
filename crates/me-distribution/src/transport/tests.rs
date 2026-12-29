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
    assert_eq!(copy_body(&mut &b"abc"[..], Some(3), 3, &mut output, &cancel, &mut |n| progress.push(n)).unwrap(), 3);
    assert_eq!(output, b"abc");
    assert_eq!(progress, [3]);
    output.clear();
    assert!(matches!(copy_body(&mut &b"abcd"[..], None, 3, &mut output, &cancel, &mut |_| {}), Err(Error::Invalid(_))));
    assert!(output.len() <= 3);
    assert!(matches!(copy_body(&mut &b"ab"[..], Some(3), 3, &mut output, &cancel, &mut |_| {}), Err(Error::Network("Release body is truncated"))));
    assert!(matches!(copy_body(&mut &b"abc"[..], Some(2), 3, &mut output, &cancel, &mut |_| {}), Err(Error::Network("Release body exceeds its declared length"))));
}

#[test]
fn copy_observes_cancellation_before_next_read() {
    let cancel = AtomicBool::new(false);
    let bytes = vec![0_u8; 64 * 1024];
    let mut output = Vec::new();
    let result = copy_body(&mut bytes.as_slice(), None, bytes.len() as u64, &mut output, &cancel, &mut |_| cancel.store(true, Ordering::Relaxed));
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(output.len(), 32 * 1024);
    assert!(matches!(copy_body(&mut bytes.as_slice(), None, 3, &mut output, &cancel, &mut |_| {}), Err(Error::Cancelled)));
    assert_eq!(output.len(), 32 * 1024);
}
