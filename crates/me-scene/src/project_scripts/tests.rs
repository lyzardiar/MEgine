use super::*;

struct ProjectDir(PathBuf);

impl ProjectDir {
    fn new() -> Self {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!("mengine-sdk-test-{}", me_project::unique_id().unwrap()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn sdk_path(&self) -> PathBuf { self.0.join(SDK_PATH) }

    fn sdk(&self, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.sdk_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn config(&self) -> PathBuf { self.0.join("tsconfig.json") }

    fn ensure(&self, refresh: bool) -> io::Result<Report> { ensure(&self.0, refresh) }
}

impl Drop for ProjectDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn old_sdk() -> String { with_integrity(&format!("{GENERATED_HEADER}export interface OldSdk {{}}\n")) }

#[test]
fn initialized_project_has_shared_reflected_declarations_and_is_idempotent() {
    let project = ProjectDir::new();
    assert_eq!(project.ensure(false).unwrap(), Report { sdk: SdkStatus::Created, config_created: true });
    let source = fs::read_to_string(project.sdk_path()).unwrap();
    assert_eq!(source, declarations());
    assert!(generated(&source));
    for name in ["LocalTransform", "Light2D", "SpriteRenderer"] {
        assert!(source.contains(&format!("export interface {name} {{")), "{name}");
    }
    #[cfg(feature = "navigation")]
    assert!(source.contains("export interface NavAgent3D {"));
    #[cfg(feature = "physics-3d")]
    assert!(source.contains("export interface RigidBody3D {"));
    let config = fs::read_to_string(project.config()).unwrap();
    assert_eq!(config, TSCONFIG);
    let value: serde_json::Value = serde_json::from_str(&config).unwrap();
    assert_eq!(value["compilerOptions"]["paths"]["@mengine/sdk"][0], "./scripts/sdk/mengine.d.ts");
    let original = open_existing(&project.sdk_path()).unwrap().unwrap();
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Current, config_created: false });
    assert!(same_open_file(&original, &open_existing(&project.sdk_path()).unwrap().unwrap()).unwrap());
}

#[test]
fn generated_upgrade_is_explicit_and_preserves_line_endings() {
    let project = ProjectDir::new();
    let old = old_sdk().replace('\n', "\r\n");
    let sdk = project.sdk(&old);
    assert_eq!(project.ensure(false).unwrap(), Report { sdk: SdkStatus::Stale, config_created: false });
    assert_eq!(fs::read_to_string(&sdk).unwrap(), old);
    assert!(!project.config().exists());
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Updated, config_created: true });
    assert_eq!(fs::read_to_string(sdk).unwrap(), declarations().replace('\n', "\r\n"));
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Current, config_created: false });
}

#[test]
fn custom_sdk_and_existing_configuration_bytes_are_preserved() {
    let project = ProjectDir::new();
    let customised = format!("\u{feff}{}// Local extensions\r\n", old_sdk().replace('\n', "\r\n"));
    let sdk = project.sdk(&customised);
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Custom, config_created: false });
    assert_eq!(fs::read(&sdk).unwrap(), customised.as_bytes());
    assert!(!project.config().exists());

    let config = b"\xef\xbb\xbf{\r\n  // Keep existing JSONC, too\r\n  \"extends\": \"./existing.json\",\r\n}\r\n";
    fs::write(project.config(), config).unwrap();
    let modified = old_sdk().replace("OldSdk", "EditedSdk");
    fs::write(&sdk, &modified).unwrap();
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Custom, config_created: false });
    assert_eq!(fs::read_to_string(&sdk).unwrap(), modified);
    fs::write(sdk, old_sdk()).unwrap();
    assert_eq!(project.ensure(true).unwrap(), Report { sdk: SdkStatus::Updated, config_created: false });
    assert_eq!(fs::read(project.config()).unwrap().as_slice(), &config[..]);
}

#[test]
fn read_only_generated_sdk_is_preserved() {
    let project = ProjectDir::new();
    let old = old_sdk();
    let sdk = project.sdk(&old);
    let original = fs::metadata(&sdk).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&sdk, readonly).unwrap();
    let result = project.ensure(true);
    fs::set_permissions(&sdk, original).unwrap();
    assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(fs::read_to_string(sdk).unwrap(), old);
    assert!(!project.config().exists());
}

#[test]
fn competing_writer_and_replaced_file_cannot_publish() {
    let project = ProjectDir::new();
    let old = old_sdk();
    let sdk = project.sdk(&old);
    let writer = SceneWriter::try_lock(&project.0, &sdk).unwrap();
    assert!(project.ensure(true).is_err());
    assert!(!project.config().exists());
    assert_eq!(fs::read_to_string(&sdk).unwrap(), old);
    drop(writer);

    let previous = Revision::read(&sdk).unwrap().unwrap();
    fs::rename(&sdk, sdk.with_extension("old")).unwrap();
    fs::write(&sdk, &old).unwrap();
    let directories = [PinnedDirectory::open(sdk.parent().unwrap()).unwrap()];
    assert!(publish(&sdk, declarations().as_bytes(), &directories, Some(&previous)).is_err());
    assert!(publish(&sdk, declarations().as_bytes(), &directories, None).is_err());
    assert_eq!(fs::read_to_string(sdk).unwrap(), old);
}

#[test]
fn linked_sdk_is_rejected_without_replacing_either_name() {
    let project = ProjectDir::new();
    let sdk = project.sdk(old_sdk());
    let shared = project.0.join("shared.d.ts");
    fs::hard_link(&sdk, &shared).unwrap();
    assert!(project.ensure(true).is_err());
    assert_eq!(fs::read_to_string(sdk).unwrap(), old_sdk());
    assert_eq!(fs::read_to_string(shared).unwrap(), old_sdk());
    assert!(!project.config().exists());
}

#[cfg(unix)]
#[test]
fn directory_and_config_symlinks_are_rejected() {
    use std::os::unix::fs::symlink;
    let project = ProjectDir::new();
    let outside = ProjectDir::new();
    symlink(&outside.0, project.0.join("scripts")).unwrap();
    assert!(project.ensure(true).is_err());
    assert!(!outside.0.join("sdk").exists());
    fs::remove_file(project.0.join("scripts")).unwrap();

    symlink(outside.config(), project.config()).unwrap();
    assert!(project.ensure(true).is_err());
    assert!(!project.sdk_path().exists());
    assert!(!outside.config().exists());
}
