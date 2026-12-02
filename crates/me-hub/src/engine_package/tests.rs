use super::*;
use std::io::Cursor;
use zip::{ZipWriter, write::SimpleFileOptions};

const EDITOR: &str = "bin/editor.exe";
const CLI: &str = "bin/cli.exe";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-09d46dc0");
        fs::create_dir_all(&base).unwrap();
        let path = base.canonicalize().unwrap().join(me_project::unique_id().unwrap());
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf { self.0.join(name) }

    fn stage(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir(&path).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) && !std::thread::panicking() { panic!("{}: {error}", self.0.display()); }
    }
}

fn manifest() -> EngineManifest {
    EngineManifest {
        schema_version: SCHEMA_VERSION, engine_version: "2.0.0-alpha.0".into(), build_id: "offline-fixture-a".into(),
        host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor: EDITOR.into(), cli: CLI.into(), player: None,
    }
}

fn payload(manifest: &EngineManifest) -> BTreeMap<String, Vec<u8>> {
    BTreeMap::from([
        (EDITOR.into(), vec![12; BUFFER_BYTES * 2]), (CLI.into(), b"cli marker".to_vec()),
        (ENGINE_FILE.into(), ron::to_string(manifest).unwrap().into_bytes()),
    ])
}

fn package(manifest: &EngineManifest, files: &BTreeMap<String, Vec<u8>>) -> PackageManifest {
    PackageManifest {
        schema_version: PACKAGE_VERSION, engine_version: manifest.engine_version.clone(), build_id: manifest.build_id.clone(),
        host_os: manifest.host_os.clone(), host_arch: manifest.host_arch.clone(),
        files: files.iter().map(|(path, data)| FileEntry { path: path.clone(), size: data.len() as u64, blake3: blake3::hash(data).to_hex().to_string() }).collect(),
    }
}

fn write_zip(path: &Path, package: &PackageManifest, files: &BTreeMap<String, Vec<u8>>, method: CompressionMethod, extra: impl FnOnce(&mut ZipWriter<File>, SimpleFileOptions)) {
    let mut writer = ZipWriter::new(File::create(path).unwrap());
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, body) in files {
        // The distribution writer enables ZIP64 local sizes for large files.
        writer.start_file(name, options.large_file(name == EDITOR)).unwrap();
        writer.write_all(body).unwrap();
    }
    extra(&mut writer, options);
    writer.start_file(PACKAGE_MANIFEST, options).unwrap();
    writer.write_all(ron::to_string(package).unwrap().as_bytes()).unwrap();
    writer.finish().unwrap();
}

fn open_error(path: &Path, code: &str, detail: &str) {
    let error = OpenPackage::open(path).err().expect("invalid package accepted");
    assert_eq!(error.code, code, "{error}");
    assert!(error.message.contains("preview") && error.message.contains(detail), "{error}");
}

#[test]
fn hi04_rejects_windows_path_aliases_and_conflicts() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let files = payload(&manifest);
    let package = package(&manifest, &files);
    for bad in ["../outside.exe", "bin/../outside.exe", "/absolute", "C:/absolute", "C:relative", "bin\\backslash",
        "bin//double", "bin/AUX.txt", "bin/COM¹.txt", "bin/con .txt", "bin/LPT9", "bin/report.exe:stream", "bin/trailing.", "bin/trailing ",
        "bin/EDITOR.exe", "BIN/extra", "bin", "bin/cli.exe/extra"] {
        write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| { zip.start_file(bad, options).unwrap(); });
        open_error(&source, PATH_INVALID, &format!("{bad:?}"));
    }
    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| {
        zip.start_file("É.txt", options).unwrap();
        zip.start_file("é.txt", options).unwrap();
    });
    open_error(&source, PATH_INVALID, "equivalent");
    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| {
        zip.add_directory("orphan/", options).unwrap();
    });
    open_error(&source, PATH_INVALID, "orphan");
}

#[test]
fn hi04_rejects_exact_duplicate_link_and_reparse_entries() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let files = payload(&manifest);
    let package = package(&manifest, &files);
    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| {
        zip.start_file("twin-A", options).unwrap();
        zip.start_file("twin-B", options).unwrap();
    });
    let mut bytes = fs::read(&source).unwrap();
    let occurrences: Vec<_> = bytes.windows(6).enumerate().filter_map(|(i, name)| (name == b"twin-B").then_some(i)).collect();
    assert_eq!(occurrences.len(), 2);
    for position in occurrences { bytes[position + 5] = b'A'; }
    fs::write(&source, bytes).unwrap();
    open_error(&source, PATH_INVALID, "duplicate");

    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| {
        zip.add_symlink("bin/link.exe", EDITOR, options).unwrap();
    });
    open_error(&source, PATH_INVALID, "bin/link.exe");
    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| { zip.start_file("reparse", options).unwrap(); });
    let mut bytes = fs::read(&source).unwrap();
    let entry = bytes.windows(53).position(|data| data.starts_with(b"PK\x01\x02") && &data[46..53] == b"reparse").unwrap();
    bytes[entry + 39] |= 4; // FILE_ATTRIBUTE_REPARSE_POINT, low DOS attributes.
    fs::write(&source, bytes).unwrap();
    open_error(&source, PATH_INVALID, "reparse");
}

#[test]
fn hi04_rejects_missing_extra_unsorted_and_oversized_payloads() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let mut files = payload(&manifest);
    let mut package = package(&manifest, &files);
    let missing = files.remove(CLI).unwrap();
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, INTEGRITY, CLI);
    files.insert(CLI.into(), missing);
    write_zip(&source, &package, &files, CompressionMethod::Stored, |zip, options| { zip.start_file("unexpected", options).unwrap(); });
    open_error(&source, INTEGRITY, "unexpected");

    let first = package.files[0].size;
    package.files[0].size += 1;
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, INTEGRITY, "declared");
    package.files[0].size = MAX_FILE_BYTES + 1;
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, INTEGRITY, "single-file limit");
    package.files[0].size = first;
    package.files.swap(0, 1);
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, INTEGRITY, "strictly sorted");
}

#[test]
fn hi04_bounds_entry_count_and_actual_bytes() {
    let f = Fixture::new();
    let source = f.path("count.me-engine.zip");
    let mut zip64 = [0; 98];
    zip64[..4].copy_from_slice(b"PK\x06\x06");
    zip64[4..12].copy_from_slice(&44u64.to_le_bytes());
    let count = (MAX_ENTRIES as u64 + 1).to_le_bytes();
    zip64[24..32].copy_from_slice(&count);
    zip64[32..40].copy_from_slice(&count);
    zip64[56..60].copy_from_slice(b"PK\x06\x07");
    zip64[72..76].copy_from_slice(&1u32.to_le_bytes());
    zip64[76..80].copy_from_slice(b"PK\x05\x06");
    zip64[84..88].fill(0xff);
    fs::write(&source, zip64).unwrap();
    open_error(&source, INTEGRITY, "entry limit");

    let paths = ["a.bin", "b.bin"];
    let files = paths.into_iter().map(|path| FileEntry { path: path.into(), size: MAX_FILE_BYTES, blake3: "00".repeat(32) }).collect();
    let entries = paths.into_iter().enumerate().map(|(index, path)| (path.into(), ZipEntry { index, bytes: MAX_FILE_BYTES })).collect();
    let err = match_payload(files, entries, &BTreeMap::new(), 1, &source).err().expect("accepted cumulative expansion over 8 GiB");
    assert_eq!(err.code, INTEGRITY);
    assert!(err.message.contains("b.bin") && err.message.contains("8 GiB"), "{err}");

    let mut output = Vec::new();
    let err = stream(Cursor::new(b"unexpected"), &mut output, 1, &AtomicBool::new(false), "extract", &source, |_| {}).unwrap_err();
    assert_eq!(err.code, INTEGRITY);
    assert!(err.message.contains("exceeded declared size"));
    assert!(output.is_empty());
}

#[test]
fn hi04_binds_preview_to_original_and_recompression_preserves_payload_fingerprint() {
    let f = Fixture::new();
    let manifest = manifest();
    let files = payload(&manifest);
    let package = package(&manifest, &files);
    let stored = f.path("stored.me-engine.zip");
    let compressed = f.path("compressed.me-engine.zip");
    write_zip(&stored, &package, &files, CompressionMethod::Stored, |zip, options| { zip.add_directory("bin/", options).unwrap(); });
    write_zip(&compressed, &package, &files, CompressionMethod::Deflated, |_, _| {});
    let mut a = OpenPackage::open(&stored).unwrap();
    let mut b = OpenPackage::open(&compressed).unwrap();
    assert_eq!(a.preview().identity, Identity::from_manifest(&manifest));
    assert_eq!(a.preview().roles, [Role::Editor, Role::Cli]);
    assert_eq!(a.preview().payload_fingerprint, b.preview().payload_fingerprint);
    let read_bytes = fs::read(&stored).unwrap();
    #[cfg(windows)]
    assert!(OpenOptions::new().write(true).open(&stored).is_err(), "Windows package handle permitted writing");
    #[cfg(unix)]
    {
        fs::rename(&stored, f.path("original.zip")).unwrap();
        fs::write(&stored, "replacement").unwrap();
    }
    let target = f.stage("stage");
    let mut progress = Vec::new();
    let cancel = AtomicBool::new(false);
    let orig = a.extract(&target, &cancel, |done, total| progress.push((done, total))).unwrap();
    assert_eq!(orig, blake3::hash(&read_bytes).to_hex().as_str());
    assert_eq!(progress.first().unwrap().0, 0);
    assert_eq!(progress.last().unwrap().0, progress.last().unwrap().1);
    assert!(progress.windows(2).all(|pair| pair[0].0 < pair[1].0 && pair[0].1 == pair[1].1));
    let compressed_hash = b.extract(&f.stage("other"), &cancel, |_, _| {}).unwrap();
    assert_ne!(orig, compressed_hash);
    assert_eq!(tree_fingerprint(&target, &cancel).unwrap(), a.preview().payload_fingerprint);
    assert_eq!(fs::read(target.join(EDITOR)).unwrap(), files[EDITOR]);
}

#[test]
fn hi04_equal_length_tampering_does_not_run_roles() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let mut files = payload(&manifest);
    let package = package(&manifest, &files);
    files.get_mut(EDITOR).unwrap()[0] ^= 1;
    write_zip(&source, &package, &files, CompressionMethod::Deflated, |_, _| {});
    let mut open = OpenPackage::open(&source).expect("preview reads only metadata and manifests");
    let root = f.stage("stage");
    let cancel = AtomicBool::new(false);
    let err = open.extract(&root, &cancel, |_, _| {}).unwrap_err();
    assert_eq!(err.code, INTEGRITY);
    assert!(err.message.contains("extract") && err.message.contains("editor.exe") && err.message.contains("BLAKE3"));
    assert!(open.verify_roles(&root, &cancel).unwrap_err().message.contains("require a staging tree"));
}

#[test]
fn hi04_staging_is_exclusive_and_its_bytes_are_checked_before_role_probe() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let files = payload(&manifest);
    write_zip(&source, &package(&manifest, &files), &files, CompressionMethod::Deflated, |_, _| {});
    let mut open = OpenPackage::open(&source).unwrap();
    let root = f.stage("stage");
    let witness = root.join("already-present");
    fs::write(&witness, b"keep").unwrap();
    let cancel = AtomicBool::new(false);
    let err = open.extract(&root, &cancel, |_, _| {}).unwrap_err();
    assert_eq!(err.code, PATH_INVALID);
    assert_eq!(fs::read(&witness).unwrap(), b"keep");
    fs::remove_file(witness).unwrap();
    open.extract(&root, &cancel, |_, _| {}).unwrap();
    fs::write(root.join(EDITOR), vec![1; BUFFER_BYTES * 2]).unwrap();
    let err = open.verify_roles(&root, &cancel).unwrap_err();
    assert_eq!(err.code, INTEGRITY);
    assert!(err.message.contains("editor.exe"));
}

#[test]
fn hi04_rejects_reparse_ancestors_and_hard_links() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let files = payload(&manifest);
    write_zip(&source, &package(&manifest, &files), &files, CompressionMethod::Stored, |_, _| {});
    let mut open = OpenPackage::open(&source).unwrap();
    let outside = f.stage("sibling");
    let real = outside.join("inner");
    fs::create_dir(&real).unwrap();
    let alias = f.path("alias");
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("cmd.exe");
        crate::install::hide_console(&mut command);
        let output = command.args(["/D", "/C", "mklink", "/J"]).arg(me_project::cache_paths::to_display_path(&alias))
            .arg(me_project::cache_paths::to_display_path(&outside)).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &alias).unwrap();
    let cancel = AtomicBool::new(false);
    let err = open.extract(&alias.join("inner"), &cancel, |_, _| {}).unwrap_err();
    assert_eq!(err.code, PATH_INVALID);
    assert!(err.message.contains("alias"));
    assert!(fs::read_dir(&real).unwrap().next().is_none());
    assert_eq!(tree_fingerprint(&alias.join("inner"), &cancel).unwrap_err().code, PATH_INVALID);
    #[cfg(windows)]
    fs::remove_dir(&alias).unwrap();
    #[cfg(unix)]
    fs::remove_file(&alias).unwrap();

    let payload = real.join("linked");
    fs::write(outside.join("outside-witness"), b"untouched").unwrap();
    fs::hard_link(outside.join("outside-witness"), &payload).unwrap();
    let error = tree_fingerprint(&real, &cancel).unwrap_err();
    assert_eq!(error.code, PATH_INVALID);
    assert!(error.message.contains("linked"));
}

#[test]
fn hi04_role_paths_must_be_distinct_and_platform_must_match() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let mut manifest = manifest();
    manifest.cli = "BIN\\Editor.exe".into();
    let files = payload(&manifest);
    write_zip(&source, &package(&manifest, &files), &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, IDENTITY, "distinct role executable");
    manifest.cli = CLI.into();
    let files = payload(&manifest);
    let mut package = package(&manifest, &files);
    package.build_id = "other-build".into();
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, IDENTITY, ENGINE_FILE);
    manifest.host_arch = "other-arch".into();
    let files = payload(&manifest);
    package.host_arch = manifest.host_arch.clone();
    package.build_id = manifest.build_id.clone();
    package.files = files.iter().map(|(path, body)| FileEntry { path: path.clone(), size: body.len() as u64, blake3: blake3::hash(body).to_hex().to_string() }).collect();
    write_zip(&source, &package, &files, CompressionMethod::Stored, |_, _| {});
    open_error(&source, IDENTITY, "other-arch");
}

#[test]
fn hi04_cancels_between_payload_chunks_and_during_fingerprint() {
    let f = Fixture::new();
    let source = f.path("samples.me-engine.zip");
    let manifest = manifest();
    let files = payload(&manifest);
    write_zip(&source, &package(&manifest, &files), &files, CompressionMethod::Deflated, |_, _| {});
    let mut open = OpenPackage::open(&source).unwrap();
    let root = f.stage("stage");
    let cancel = AtomicBool::new(false);
    let err = open.extract(&root, &cancel, |done, _| {
        if done > files[CLI].len() as u64 { cancel.store(true, Ordering::Release); }
    }).unwrap_err();
    assert_eq!(err.code, "Cancelled");
    assert!(err.message.contains("editor.exe"));
    assert_eq!(tree_fingerprint(&root, &cancel).unwrap_err().code, "Cancelled");
}

#[test]
#[ignore = "requires the fixed Windows distribution-tool fixtures and their receipt fingerprints"]
fn hi04_packager_fixtures_match_receipts_and_probe_roles() {
    let source = PathBuf::from(std::env::var_os("ME_HUB_OFFLINE_FIXTURES").expect("fixture directory"));
    let a = std::env::var("ME_HUB_OFFLINE_FIXTURE_A_HASH").expect("fixture A payload fingerprint");
    let b = std::env::var("ME_HUB_OFFLINE_FIXTURE_B_HASH").expect("fixture B payload fingerprint");
    let cancel = AtomicBool::new(false);
    let target = Fixture::new();
    let mut original_hashes = Vec::new();
    for (name, expected) in [("a.me-engine.zip", &a), ("a-repacked.me-engine.zip", &a), ("b.me-engine.zip", &b)] {
        let mut package = OpenPackage::open(&source.join(name)).unwrap();
        assert_eq!(&package.preview().payload_fingerprint, expected);
        let root = target.stage(name);
        original_hashes.push(package.extract(&root, &cancel, |_, _| {}).unwrap());
        package.verify_roles(&me_project::cache_paths::to_display_path(&root), &cancel).unwrap();
        assert_eq!(&tree_fingerprint(&root, &cancel).unwrap(), expected);
    }
    assert_ne!(original_hashes[0], original_hashes[1]);
}
