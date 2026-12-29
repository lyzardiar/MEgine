use super::*;
use std::io::Cursor;

pub(super) const TAG: &str = "mengine-v2.0.0-alpha.0";
pub(super) const SUM_BYTES: &[u8] = include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt");
pub(super) const INDEX_BYTES: &[u8] = include_bytes!("../tests/fixtures/release.json");
const SIG_BYTES: &[u8] = include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt.p7s");

#[test]
fn published_metadata_requires_the_pinned_signature_and_exact_tag() {
    let result = verify(TAG, SUM_BYTES, SIG_BYTES, INDEX_BYTES);
    if cfg!(windows) { assert_eq!(result.unwrap().bytes(), 122_663_780); }
    else { assert!(result.is_err()); }
    assert!(verify(TAG, SUM_BYTES, b"", INDEX_BYTES).is_err());
    assert!(verify("mengine-v2.1.0", SUM_BYTES, SIG_BYTES, INDEX_BYTES).is_err());
    assert!(verify(TAG, SUM_BYTES, SIG_BYTES, &INDEX_BYTES[1..]).is_err());
}

#[test]
fn checksum_rows_are_unique_and_complete() {
    let read = |sums: &[u8]| manifest::signed_plan(TAG, sums, INDEX_BYTES);
    let plan = read(SUM_BYTES).unwrap();
    assert_eq!(plan.build_id(), "win-x64-76274f634056");
    assert_eq!(plan.version(), "2.0.0-alpha.0");
    assert_eq!(plan.sha256(), "997fc6e5e30dfe8085fbc79b12db702b4cb03756d5a528f407855d4a4d50c394");
    let lines = std::str::from_utf8(SUM_BYTES).unwrap().lines().collect::<Vec<_>>();
    for row in 0..4 {
        let mut rows = lines.clone();
        rows.remove(row);
        assert!(read(rows.join("\n").as_bytes()).is_err());
        rows.insert(row, lines[(row + 1) % 4]);
        assert!(read(rows.join("\n").as_bytes()).is_err());
    }
    assert!(read(&[SUM_BYTES, b"\n"].concat()).is_err());
    let mut wrong = SUM_BYTES.to_vec();
    wrong[0] = b'0';
    assert!(read(&wrong).is_err());
}

#[test]
fn index_identity_is_bound_to_tag_commit_target_signer_and_archives() {
    let sums = std::str::from_utf8(SUM_BYTES).unwrap();
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let read = |index: &[u8]| {
        let sums = sums.replace(&hash(INDEX_BYTES), &hash(index));
        manifest::signed_plan(TAG, sums.as_bytes(), index)
    };
    let original: serde_json::Value = serde_json::from_slice(INDEX_BYTES).unwrap();
    let plan = read(INDEX_BYTES).unwrap();
    for field in ["/target", "/version", "/build_id", "/commit", "/signing/certificate_sha256", "/signing/signature"] {
        let mut input = original.clone();
        *input.pointer_mut(field).unwrap() = "different".into();
        assert!(read(&serde_json::to_vec(&input).unwrap()).is_err(), "{field}");
    }
    for (field, value) in [("bytes", 0.into()), ("bytes", u64::MAX.into()), ("sha256", "0".repeat(64).into())] {
        let mut input = original.clone();
        input["artifacts"][plan.filename()][field] = value;
        assert!(read(&serde_json::to_vec(&input).unwrap()).is_err());
    }
    let key = plan.filename();
    let text = std::str::from_utf8(INDEX_BYTES).unwrap();
    let duplicate = format!(r#""{key}": {}, "{key}":"#, original["artifacts"][key]);
    assert!(read(text.replace(&format!(r#""{key}":"#), &duplicate).as_bytes()).is_err());
}

#[test]
fn exact_bytes_are_rewound_before_the_zip_reader_gets_the_handle() {
    let mut plan = manifest::signed_plan(TAG, SUM_BYTES, INDEX_BYTES).unwrap();
    let raw = b"verified bytes";
    plan.bytes = raw.len() as u64;
    plan.sha256 = format!("{:x}", Sha256::digest(raw));
    let mut file = Cursor::new(raw.as_slice());
    file.set_position(3);
    let cancel = AtomicBool::new(false);
    plan.check_archive(&mut file, &cancel).unwrap();
    assert_eq!(file.position(), 0);
    for bad in [&raw[..10], b"modified bytes", b"verified bytes+"] {
        assert!(plan.check_archive(&mut Cursor::new(bad), &cancel).is_err());
    }
    cancel.store(true, Ordering::Release);
    assert!(matches!(plan.check_archive(&mut file, &cancel), Err(Error::Cancelled)));
}
