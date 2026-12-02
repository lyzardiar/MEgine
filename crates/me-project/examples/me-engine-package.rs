#[cfg(windows)]
fn main() -> std::process::ExitCode { windows::main() }

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("me-engine-package requires Windows");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod windows {
    use me_project::{ENGINE_FILE, EngineInfo, EngineManifest, ProjectError, Result, Role, SCHEMA_VERSION, StagingDir, relative_path};
    use me_project::cache_paths::{display, is_reparse_or_symlink, to_verbatim_fs_path};
    use serde::Serialize;
    use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet}, fs::{self, File}, io::{self, Read, Write}, path::{Path, PathBuf}, process::{Command, ExitCode, Stdio}, thread, time::{Duration, Instant}};
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, process::CommandExt};
    use windows_sys::Win32::{Globalization::CompareStringOrdinal, Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, MoveFileExW}};
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    const PACKAGE_FILE: &str = "me-engine-package.ron";
    const MAX_FILES: usize = 65_535;
    const MAX_FILE: u64 = 4 << 30;
    const MAX_TOTAL: u64 = 8 << 30;
    const MAX_MANIFEST: u64 = 16 << 20;
    const MAX_ROLE_REPORT: u64 = 64 << 10;

    #[derive(Serialize)]
    struct PackageManifest<'a> {
        schema_version: u32,
        engine_version: &'a str,
        build_id: &'a str,
        host_os: &'a str,
        host_arch: &'a str,
        files: Vec<PayloadFile>,
    }

    #[derive(Serialize)]
    struct PayloadFile { path: String, size: u64, blake3: String }

    #[derive(Serialize)]
    struct Receipt {
        package: String,
        engine_version: String,
        build_id: String,
        host_os: String,
        host_arch: String,
        files: usize,
        payload_bytes: u64,
        payload_fingerprint: String,
    }

    struct SourceFile { name: String, path: PathBuf, size: u64 }

    #[derive(Eq)]
    struct WindowsName(Vec<u16>);

    impl WindowsName {
        fn new(name: &str) -> Self { Self(name.encode_utf16().collect()) }
    }

    impl Ord for WindowsName {
        fn cmp(&self, other: &Self) -> Ordering {
            // Inputs are bounded UTF-16 path strings; CompareStringOrdinal returns 1, 2, or 3.
            unsafe { CompareStringOrdinal(self.0.as_ptr(), self.0.len() as i32, other.0.as_ptr(), other.0.len() as i32, 1) }.cmp(&2)
        }
    }

    impl PartialOrd for WindowsName { fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
    impl PartialEq for WindowsName { fn eq(&self, other: &Self) -> bool { self.cmp(other).is_eq() } }

    pub fn main() -> ExitCode {
        let args = std::env::args_os().skip(1).collect::<Vec<_>>();
        let usage = "Usage: me-engine-package <installation-dir> <output.me-engine.zip>";
        if args == ["--help"] || args == ["-h"] { println!("{usage}"); return ExitCode::SUCCESS; }
        let [source, output] = args.as_slice() else { eprintln!("{usage}"); return ExitCode::from(2); };
        match pack(Path::new(source), Path::new(output)) {
            Ok(receipt) => { println!("{}", ron::to_string(&receipt).expect("package receipt is serializable")); ExitCode::SUCCESS }
            Err(error) => { eprintln!("{error}"); ExitCode::from(4) }
        }
    }

    fn pack(source: &Path, output: &Path) -> Result<Receipt> {
        let root = io_at("EnginePackagePathInvalid", source, std::path::absolute(source))?;
        check_directory_chain(&root)?;
        let root = io_at("EnginePackagePathInvalid", &root, root.canonicalize())?;
        let output = output_path(output, &root)?;
        let (sources, payload_bytes) = collect(&root)?;
        let manifest_path = root.join(ENGINE_FILE);
        if !sources.iter().any(|file| file.name == ENGINE_FILE) {
            return Err(ProjectError::at("EngineIdentityMismatch", &manifest_path, "missing engine manifest"));
        }
        let manifest_bytes = read_limited(open_source(&manifest_path)?, &manifest_path, MAX_MANIFEST)?;
        let manifest: EngineManifest = ron::de::from_bytes(&manifest_bytes).map_err(|err| ProjectError::at("EngineIdentityMismatch", &manifest_path, err))?;
        if manifest.schema_version != SCHEMA_VERSION || semver::Version::parse(&manifest.engine_version).is_err()
            || manifest.build_id.trim().is_empty() || manifest.host_os != "windows" || manifest.host_arch.trim().is_empty() {
            return Err(ProjectError::at("EngineIdentityMismatch", &manifest_path, "invalid engine schema, version, build or Windows platform"));
        }

        let stage = StagingDir::new(output.parent().expect("resolved output parent"))?;
        let mut roles = verify_roles(&root, &manifest, &sources, stage.path())?;
        let temporary = stage.path().join("package.zip");
        let mut archive = ZipWriter::new(io_at("EnginePackageWriteFailed", &temporary, File::create_new(&temporary))?);
        let mut files = Vec::with_capacity(sources.len());
        for file in sources {
            let options = zip_options().large_file(file.size > u64::from(u32::MAX) / 2);
            archive.start_file(&file.name, options).map_err(|err| ProjectError::at("EnginePackageWriteFailed", &file.path, err))?;
            let digest = if file.name == ENGINE_FILE {
                copy_payload(manifest_bytes.as_slice(), &mut archive, &file)?
            } else if let Some(role) = roles.get_mut(&file.name) {
                copy_payload(role, &mut archive, &file)?
            } else {
                copy_payload(open_source(&file.path)?, &mut archive, &file)?
            };
            files.push(PayloadFile { path: file.name, size: file.size, blake3: digest.to_hex().to_string() });
        }
        let package = PackageManifest { schema_version: 1, engine_version: &manifest.engine_version, build_id: &manifest.build_id, host_os: &manifest.host_os, host_arch: &manifest.host_arch, files };
        let encoded = ron::ser::to_string_pretty(&package, ron::ser::PrettyConfig::default()).map_err(|err| ProjectError::at("EnginePackageWriteFailed", &output, err))?;
        if encoded.len() as u64 > MAX_MANIFEST || payload_bytes + encoded.len() as u64 > MAX_TOTAL {
            return Err(ProjectError::at("EnginePackageIntegrityMismatch", &output, "package manifest or expanded archive exceeds size limit"));
        }
        archive.start_file(PACKAGE_FILE, zip_options()).map_err(|err| ProjectError::at("EnginePackageWriteFailed", &output, err))?;
        io_at("EnginePackageWriteFailed", &output, archive.write_all(encoded.as_bytes()))?;
        let file = archive.finish().map_err(|err| ProjectError::at("EnginePackageWriteFailed", &output, err))?;
        io_at("EnginePackageWriteFailed", &output, file.sync_all())?;
        drop(file);
        publish(&temporary, &output)?;

        Ok(Receipt { package: display(&output), files: package.files.len(), payload_bytes, payload_fingerprint: fingerprint(&package.files),
            engine_version: manifest.engine_version, build_id: manifest.build_id, host_os: manifest.host_os, host_arch: manifest.host_arch })
    }

    fn zip_options() -> SimpleFileOptions {
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(6)).last_modified_time(zip::DateTime::default())
    }

    fn fingerprint(files: &[PayloadFile]) -> String {
        let mut hash = blake3::Hasher::new();
        hash.update(b"MENGINE-OFFLINE-PAYLOAD-V1\0");
        hash.update(&(files.len() as u32).to_le_bytes());
        for file in files {
            hash.update(&(file.path.len() as u32).to_le_bytes());
            hash.update(file.path.as_bytes());
            hash.update(&file.size.to_le_bytes());
            hash.update(blake3::Hash::from_hex(&file.blake3).expect("generated BLAKE3 digest").as_bytes());
        }
        hash.finalize().to_hex().to_string()
    }

    fn check_directory_chain(path: &Path) -> Result<()> {
        for dir in path.ancestors().filter(|dir| dir.has_root()).collect::<Vec<_>>().into_iter().rev() {
            let meta = io_at("EnginePackagePathInvalid", dir, fs::symlink_metadata(dir))?;
            if !meta.is_dir() || is_reparse_or_symlink(&meta) {
                return Err(ProjectError::at("EnginePackagePathInvalid", dir, "expected an ordinary directory"));
            }
        }
        Ok(())
    }

    fn zip_name(path: &Path) -> Result<String> {
        let relative = relative_path(path).map_err(|err| ProjectError::at("EnginePackagePathInvalid", path, err))?;
        let name = relative.iter().map(|part| part.to_str().expect("validated UTF-8 path")).collect::<Vec<_>>().join("/");
        if name.len() > usize::from(u16::MAX) || name.chars().any(|ch| ch <= '\u{1f}') {
            return Err(ProjectError::at("EnginePackagePathInvalid", path, "ZIP path contains a control character or exceeds the name limit"));
        }
        Ok(name)
    }

    fn collect(root: &Path) -> Result<(Vec<SourceFile>, u64)> {
        let mut dirs = vec![root.to_owned()];
        let mut names = BTreeSet::from([WindowsName::new(PACKAGE_FILE)]);
        let mut files = Vec::new();
        let mut total = 0;
        while let Some(dir) = dirs.pop() {
            check_directory_chain(&dir)?;
            for entry in io_at("EnginePackagePathInvalid", &dir, fs::read_dir(&dir))? {
                let path = io_at("EnginePackagePathInvalid", &dir, entry)?.path();
                let name = zip_name(path.strip_prefix(root).expect("source entry under root"))?;
                let meta = io_at("EnginePackagePathInvalid", &path, fs::symlink_metadata(&path))?;
                if is_reparse_or_symlink(&meta) || !names.insert(WindowsName::new(&name)) {
                    return Err(ProjectError::at("EnginePackagePathInvalid", &path, "reparse point, reserved package name or Windows-equivalent duplicate"));
                }
                if meta.is_dir() { dirs.push(path); continue; }
                if !meta.is_file() { return Err(ProjectError::at("EnginePackagePathInvalid", &path, "expected an ordinary file")); }
                let size = meta.len();
                if size > MAX_FILE || size > MAX_TOTAL - total || files.len() == MAX_FILES {
                    return Err(ProjectError::at("EnginePackageIntegrityMismatch", &path, "file count or expanded size exceeds package limits"));
                }
                total += size;
                files.push(SourceFile { name, path, size });
            }
        }
        files.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        Ok((files, total))
    }

    fn open_source(path: &Path) -> Result<File> {
        check_directory_chain(path.parent().expect("source file has parent"))?;
        let file = io_at("EnginePackagePathInvalid", path, File::options().read(true).share_mode(FILE_SHARE_READ).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path))?;
        let meta = io_at("EnginePackagePathInvalid", path, file.metadata())?;
        if !meta.is_file() || is_reparse_or_symlink(&meta) { return Err(ProjectError::at("EnginePackagePathInvalid", path, "expected an ordinary file")); }
        Ok(file)
    }

    fn read_limited(input: File, path: &Path, limit: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        io_at("EnginePackageIntegrityMismatch", path, input.take(limit + 1).read_to_end(&mut bytes))?;
        if bytes.len() as u64 > limit { return Err(ProjectError::at("EnginePackageIntegrityMismatch", path, "read limit exceeded")); }
        Ok(bytes)
    }

    fn copy_payload(input: impl Read, output: &mut impl Write, file: &SourceFile) -> Result<blake3::Hash> {
        let mut input = input.take(file.size + 1);
        let mut hash = blake3::Hasher::new();
        let mut buffer = [0; 64 * 1024];
        let mut copied = 0;
        loop {
            let n = io_at("EnginePackageIntegrityMismatch", &file.path, input.read(&mut buffer))?;
            if n == 0 { break; }
            copied += n as u64;
            if copied > file.size { break; }
            io_at("EnginePackageWriteFailed", &file.path, output.write_all(&buffer[..n]))?;
            hash.update(&buffer[..n]);
        }
        if copied != file.size { return Err(ProjectError::at("EnginePackageIntegrityMismatch", &file.path, "source changed length while packaging")); }
        Ok(hash.finalize())
    }

    fn verify_roles(root: &Path, manifest: &EngineManifest, files: &[SourceFile], stage: &Path) -> Result<BTreeMap<String, File>> {
        let mut checks = Vec::new();
        let mut locked = BTreeMap::new();
        for role in [Role::Editor, Role::Cli, Role::Player] {
            let Some(path) = manifest.executable(role) else { continue; };
            let key = WindowsName::new(&zip_name(path)?);
            let file = files.iter().find(|file| WindowsName::new(&file.name) == key)
                .ok_or_else(|| ProjectError::at("EngineIdentityMismatch", &root.join(path), format!("missing {} role file", role.flag())))?;
            if locked.contains_key(&file.name) { return Err(ProjectError::at("EngineIdentityMismatch", &file.path, "roles must use distinct executable paths")); }
            locked.insert(file.name.clone(), open_source(&file.path)?);
            checks.push((role, &file.path));
        }
        for (role, path) in checks {
            let report = stage.join(format!("{}.ron", role.flag()));
            let expected = manifest.expected_info(role);
            let actual = probe_role(root, path, &report)?;
            if actual != expected { return Err(ProjectError::at("EngineIdentityMismatch", path, format!("expected {expected:?}, reported {actual:?}"))); }
        }
        Ok(locked)
    }

    fn probe_role(root: &Path, path: &Path, report: &Path) -> Result<EngineInfo> {
        let stdout = io_at("EngineIdentityMismatch", report, File::create_new(report))?;
        let mut child = io_at("EngineIdentityMismatch", path, Command::new(path).arg("--engine-info").current_dir(root).creation_flags(0x0800_0000)
            .stdin(Stdio::null()).stdout(stdout).stderr(Stdio::null()).spawn())?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline && fs::metadata(report).is_ok_and(|meta| meta.len() <= MAX_ROLE_REPORT) => thread::sleep(Duration::from_millis(10)),
                result => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let detail = result.err().map_or_else(|| "--engine-info timed out or exceeded the report limit".into(), |err| err.to_string());
                    return Err(ProjectError::at("EngineIdentityMismatch", path, detail));
                }
            }
        };
        if !status.success() { return Err(ProjectError::at("EngineIdentityMismatch", path, format!("--engine-info exited with {status}"))); }
        let bytes = read_limited(io_at("EngineIdentityMismatch", path, File::open(report))?, path, MAX_ROLE_REPORT)?;
        ron::de::from_bytes(&bytes).map_err(|err| ProjectError::at("EngineIdentityMismatch", path, err))
    }

    fn output_path(path: &Path, root: &Path) -> Result<PathBuf> {
        let invalid = || ProjectError::at("EnginePackagePathInvalid", path, "expected an output filename ending in .me-engine.zip");
        let name = path.file_name().and_then(|name| name.to_str()).filter(|name| name.to_ascii_lowercase().ends_with(".me-engine.zip")).ok_or_else(invalid)?;
        zip_name(Path::new(name))?;
        let absolute = io_at("EnginePackagePathInvalid", path, std::path::absolute(path))?;
        let parent = absolute.parent().ok_or_else(invalid)?;
        check_directory_chain(parent)?;
        let parent = io_at("EnginePackagePathInvalid", parent, parent.canonicalize())?;
        if parent.starts_with(root) { return Err(ProjectError::at("EnginePackagePathInvalid", path, "output must be outside the installation directory")); }
        let target = parent.join(name);
        match fs::symlink_metadata(&target) {
            Ok(_) => Err(ProjectError::at("DestinationExists", &target, "choose a new package filename")),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(target),
            Err(err) => Err(ProjectError::at("EnginePackagePathInvalid", &target, err)),
        }
    }

    fn publish(source: &Path, target: &Path) -> Result<()> {
        let wide = |path: &Path| to_verbatim_fs_path(path).map(|path| path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>());
        let from = io_at("EnginePackageWriteFailed", source, wide(source))?;
        let to = io_at("EnginePackageWriteFailed", target, wide(target))?;
        // Both buffers are NUL-terminated. A zero flag word requests an exclusive same-volume move.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
            return Err(ProjectError::at("EnginePackageWriteFailed", target, io::Error::last_os_error()));
        }
        Ok(())
    }

    fn io_at<T>(code: &str, path: &Path, result: io::Result<T>) -> Result<T> { result.map_err(|err| ProjectError::at(code, path, err)) }
}
