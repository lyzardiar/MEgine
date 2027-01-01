use crate::dlc::{
    DLC_MANIFEST_SCHEMA_VERSION, DLC_SIGN_ALG_HMAC_SHA256, DlcBundleEntry, DlcError, DlcManifest,
    hash_file_blake3_and_chunks, hex_decode_32, hex_encode, hmac_sha256, validate_bundle_entry,
};
use crate::dlc_download::download_bundle_resumable;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("mengine-dlc-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_entry(url: String, file_name: &str, data: &[u8], chunk_size: u32) -> DlcBundleEntry {
    let dir = temp_dir("hash");
    let path = dir.join(file_name);
    std::fs::write(&path, data).unwrap();
    let (size_bytes, blake3_hex, chunk_blake3) = hash_file_blake3_and_chunks(&path, chunk_size).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    DlcBundleEntry {
        id: "pack.expansion".into(),
        version: "1.2.3".into(),
        url,
        file_name: file_name.into(),
        size_bytes,
        blake3_hex,
        mount_priority: 100,
        required: true,
        chunk_size,
        chunk_blake3,
    }
}

#[test]
fn hmac_sha256_matches_rfc4231_test_case_2() {
    let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        hex_encode(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn manifest_sign_verify_and_tamper_rejection() {
    let payload = b"MEPAK001-dummy-bundle-contents";
    let entry = make_entry("https://cdn.example.com/pack.mepak".into(), "pack.mepak", payload, 16);
    let mut manifest = DlcManifest {
        schema_version: DLC_MANIFEST_SCHEMA_VERSION,
        channel: "stable".into(),
        release_id: "rel-2026-01".into(),
        bundles: vec![entry],
        signature_alg: String::new(),
        signature_hex: String::new(),
    };
    let secret = b"super-secret-release-key";
    manifest.sign_hmac_sha256(secret);
    assert_eq!(manifest.signature_alg, DLC_SIGN_ALG_HMAC_SHA256);
    assert!(manifest.verify_hmac_sha256(secret).is_ok());
    assert!(matches!(manifest.verify_hmac_sha256(b"wrong-key"), Err(DlcError::SignatureMismatch)));

    // Tampering any bundle field invalidates signature.
    let mut tampered = manifest.clone();
    tampered.bundles[0].mount_priority = 999;
    assert!(matches!(tampered.verify_hmac_sha256(secret), Err(DlcError::SignatureMismatch)));

    // Changing algorithm fails cleanly.
    let mut bad_alg = manifest.clone();
    bad_alg.signature_alg = "none".into();
    assert!(matches!(bad_alg.verify_hmac_sha256(secret), Err(DlcError::UnsupportedSignatureAlg(_))));
}

#[test]
fn bundle_validation_rejects_traversal_bad_id_and_bad_chunk_hash() {
    let data = b"0123456789abcdef0123";
    let base = make_entry("https://cdn.example.com/pack.mepak".into(), "pack.mepak", data, 8);
    assert!(validate_bundle_entry(&base).is_ok());

    let mut bad_file = base.clone();
    bad_file.file_name = "../escape.mepak".into();
    assert!(matches!(validate_bundle_entry(&bad_file), Err(DlcError::InvalidBundle(_))));

    let mut bad_ext = base.clone();
    bad_ext.file_name = "pack.zip".into();
    assert!(matches!(validate_bundle_entry(&bad_ext), Err(DlcError::InvalidBundle(_))));

    let mut bad_id = base.clone();
    bad_id.id = "BAD/ID".into();
    assert!(matches!(validate_bundle_entry(&bad_id), Err(DlcError::InvalidBundle(_))));

    let mut bad_chunk = base.clone();
    bad_chunk.chunk_blake3[0] = "not-hex".into();
    assert!(matches!(validate_bundle_entry(&bad_chunk), Err(DlcError::InvalidBundle(_))));

    let mut bad_count = base.clone();
    bad_count.chunk_blake3.pop();
    assert!(matches!(validate_bundle_entry(&bad_count), Err(DlcError::InvalidBundle(_))));

    let mut bad_http = base.clone();
    bad_http.url = "http://example.com/pack.mepak".into();
    assert!(matches!(validate_bundle_entry(&bad_http), Err(DlcError::InvalidBundle(_))));

    let mut bad_spoof_host = base.clone();
    bad_spoof_host.url = "http://localhost.evil.com/pack.mepak".into();
    assert!(matches!(validate_bundle_entry(&bad_spoof_host), Err(DlcError::InvalidBundle(_))));

    for reserved in [
        "CON.mepak",
        "prn.mepak",
        "AUX.mepak",
        "nul.mepak",
        "COM1.mepak",
        "com9.mepak",
        "LPT1.mepak",
        "lpt9.mepak",
        "CON.extra.mepak",
        "pack..mepak",
        "pack..1.mepak",
        "trailing..mepak",
        "trailing .mepak",
        "pack..",
    ] {
        let mut bad_reserved = base.clone();
        bad_reserved.file_name = reserved.into();
        assert!(
            matches!(validate_bundle_entry(&bad_reserved), Err(DlcError::InvalidBundle(_))),
            "expected reserved/unsafe filename `{reserved}` to be rejected"
        );
    }
}

fn spawn_range_server(payload: Vec<u8>) -> (String, Arc<AtomicUsize>, Arc<std::sync::Mutex<Vec<Option<String>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let seen_ranges = Arc::new(std::sync::Mutex::new(Vec::new()));

    let hits_bg = Arc::clone(&hits);
    let ranges_bg = Arc::clone(&seen_ranges);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut range_hdr = None;
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("range")
                {
                    range_hdr = Some(v.trim().to_owned());
                }
            }
            hits_bg.fetch_add(1, Ordering::SeqCst);
            ranges_bg.lock().unwrap().push(range_hdr.clone());

            let mut writer = stream;
            let total = payload.len();
            if let Some(r) = range_hdr
                && let Some(start_str) = r.strip_prefix("bytes=").and_then(|s| s.strip_suffix('-'))
                && let Ok(start) = start_str.parse::<usize>()
                && start < total
            {
                let body = &payload[start..];
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{total}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    total - 1
                );
                let _ = writer.write_all(header.as_bytes());
                let _ = writer.write_all(body);
            } else {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                );
                let _ = writer.write_all(header.as_bytes());
                let _ = writer.write_all(&payload);
            }
            let _ = writer.flush();
        }
    });

    (format!("http://{addr}/pack.mepak"), hits, seen_ranges)
}

#[test]
fn resumable_download_uses_range_hits_cache_and_rejects_corrupt_payload() {
    let mut payload = Vec::with_capacity(4096);
    for i in 0..4096usize {
        payload.push((i.wrapping_mul(37).wrapping_add(11) & 0xff) as u8);
    }
    let half = payload.len() / 2;
    let (url, hits, seen_ranges) = spawn_range_server(payload.clone());
    let entry = make_entry(url, "pack.mepak", &payload, 1024);
    let cache_dir = temp_dir("resume");
    let part_path = cache_dir.join("pack.mepak.part");
    std::fs::write(&part_path, &payload[..half]).unwrap();

    let cancel = AtomicBool::new(false);
    let mut progress_calls = 0usize;
    let res = download_bundle_resumable(&entry, &cache_dir, &cancel, |p| {
        progress_calls += 1;
        assert_eq!(p.total_bytes, payload.len() as u64);
        assert_eq!(p.resumed_from_bytes, half as u64);
    })
    .unwrap();

    assert!(!res.cache_hit);
    assert_eq!(res.resumed_from_bytes, half as u64);
    assert_eq!(res.total_bytes, payload.len() as u64);
    assert_eq!(res.blake3, hex_decode_32(&entry.blake3_hex).unwrap());
    assert!(progress_calls >= 1);
    assert_eq!(std::fs::read(&res.final_path).unwrap(), payload);
    assert!(!part_path.exists());
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(seen_ranges.lock().unwrap().as_slice(), &[Some(format!("bytes={half}-"))]);

    // Second call must hit cache without touching the HTTP server.
    let cached = download_bundle_resumable(&entry, &cache_dir, &cancel, |_| {}).unwrap();
    assert!(cached.cache_hit);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Corrupted payload must fail BLAKE3 verification and never commit final `.mepak`.
    let mut bad_payload = payload.clone();
    bad_payload[1500] ^= 0xff;
    let (bad_url, _, _) = spawn_range_server(bad_payload);
    let bad_entry = make_entry(bad_url, "bad.mepak", &payload, 1024);
    let bad_cache = temp_dir("corrupt");
    let err = download_bundle_resumable(&bad_entry, &bad_cache, &cancel, |_| {});
    assert!(matches!(err, Err(DlcError::ChunkHashMismatch { index: 1, .. })));
    assert!(!bad_cache.join("bad.mepak").exists());
    assert!(!bad_cache.join("bad.mepak.part").exists());

    let _ = std::fs::remove_dir_all(&cache_dir);
    let _ = std::fs::remove_dir_all(&bad_cache);
}
