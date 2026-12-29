use super::{WebBuildError, run_with_bindings};
use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::{NativePlayer, build_native_project}, toolchain_check::{BINDINGS_JS, BINDINGS_WASM}};
use me_asset::{AssetMeta, ImporterKind, project_data};
use me_base::AssetGuid;
use me_platform::MemoryMount;
use me_project::{PROJECT_FILE, StagingDir, web_bundle::manifest::WebManifest};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const JSON: &str = "assets/Data/Live/Nested.JSON";
const MOVED: &str = "assets/Data/Live/Moved.JSON";
const TEXT: &str = "assets/Data/ReadMe.txt";
const UNMARKED: &str = "assets/Data/Unmarked.json";
const FOREIGN: &str = "assets/Data/OtherImporter.json";
const OUTSIDE: &str = "assets/Tooling/Private.json";
const CONFIG: &str = "ProjectSettings/Private.json";
const LINKED: &str = "assets/Data/Linked/External.json";
const JSON_BYTES: &[u8] = b"\xef\xbb\xbf{\"count\":7}\r\n";
const TEXT_DATA: &str = "工具文本\r\n";

struct Fixture { stage: StagingDir, project: PathBuf }

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&base).unwrap();
        let stage = StagingDir::new(&base).unwrap();
        let project = stage.path().join("project");
        fs::create_dir_all(project.join("assets/scenes")).unwrap();
        let scene = me_scene::capture_scene_document(&mut me_ecs::World::new(), "Data");
        me_scene::save_scene_ron(&project.join(SCENE), &scene).unwrap();
        AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&project.join(SCENE)).unwrap();
        fs::write(project.join(PROJECT_FILE), format!(r#"(name: "ProjectData", engine_version: "2.0.0-alpha.0", startup_scene: "{SCENE}")"#)).unwrap();
        Self { stage, project }
    }

    fn file(&self, path: &str, bytes: &[u8], importer: Option<ImporterKind>) -> Option<AssetGuid> {
        let destination = self.project.join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(&destination, bytes).unwrap();
        importer.map(|importer| {
            let meta = AssetMeta::for_path(path, importer);
            meta.write(&destination).unwrap();
            meta.guid
        })
    }

    fn desktop(&self, target: &str) -> Result<PathBuf, String> {
        let output = self.stage.path().join(target);
        let mixer = AudioMixerPack::preflight(&self.project).map_err(|error| error.to_string())?;
        build_native_project(&self.project, &output, mixer, target, |_| {
            Ok(NativePlayer { binary: "me-player".into(), payload: BTreeMap::new(), bundle_hash: None, desktop_files: None })
        }).map_err(String::from)?;
        Ok(output)
    }

    fn web(&self, output: &Path, single: bool) -> Result<(), WebBuildError> {
        let mut args = vec![self.project.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--out".into(),
            output.to_string_lossy().into_owned(), "--debug".into()];
        if single { args.push("--single-js".into()); }
        run_with_bindings(&args, |_| Ok(|stage: &Path| {
            fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
            fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
            fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
        }))
    }
}

#[test]
fn project_data_is_closed_over_desktop_web_packages_and_rebuilds() {
    let fixture = Fixture::new();
    let json = fixture.file(JSON, JSON_BYTES, Some(ImporterKind::Raw)).unwrap();
    let text = fixture.file(TEXT, TEXT_DATA.as_bytes(), Some(ImporterKind::Raw)).unwrap();
    fixture.file(UNMARKED, b"not JSON", None);
    fixture.file(FOREIGN, b"not JSON", Some(ImporterKind::Script));
    fixture.file(OUTSIDE, b"not JSON", Some(ImporterKind::Raw));
    fixture.file(CONFIG, b"not JSON", Some(ImporterKind::Raw));
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let external = fixture.stage.path().join("external");
        fs::create_dir(&external).unwrap();
        fs::write(external.join("External.json"), JSON_BYTES).unwrap();
        AssetMeta::for_path(LINKED, ImporterKind::Raw).write(&external.join("External.json")).unwrap();
        symlink(&external, fixture.project.join("assets/Data/Linked")).unwrap();
    }
    let originals = [(json, JSON.to_owned()), (text, TEXT.to_owned())];
    assert_eq!(project_data::scan(&fixture.project).unwrap(), originals);
    for target in ["windows", "linux", "macos"] {
        let output = fixture.desktop(target).unwrap();
        assert_eq!(project_data::scan(&output).unwrap(), originals);
        assert_eq!(fs::read(output.join(JSON)).unwrap(), JSON_BYTES);
        assert_eq!(fs::read(AssetMeta::sidecar_path(&output.join(JSON))).unwrap(),
            fs::read(AssetMeta::sidecar_path(&fixture.project.join(JSON))).unwrap());
        for path in [UNMARKED, FOREIGN, OUTSIDE, CONFIG, LINKED] { assert!(!output.join(path).exists(), "{path}"); }
    }

    let web = fixture.stage.path().join("web");
    fixture.web(&web, false).unwrap();
    let index = WebManifest::checked(serde_json::from_slice(&fs::read(web.join("mengine-web-manifest.json")).unwrap())).unwrap();
    let mount = MemoryMount::new();
    let mut paths = Vec::new();
    for path in [JSON.to_owned(), format!("{JSON}.meta"), TEXT.to_owned(), format!("{TEXT}.meta")] {
        let entry = index.file(&path).unwrap();
        let bytes = fs::read(web.join(&path)).unwrap();
        assert!(entry.required && entry.vfs);
        assert_eq!(entry.blake3, blake3::hash(&bytes).to_hex().to_string());
        if path.ends_with(".meta") { assert!(bytes.starts_with(me_base::MEBIN_MAGIC)); }
        mount.insert(&path, bytes).unwrap();
        paths.push(path);
    }
    assert_eq!(project_data::mounted_entries(&mount, &paths).unwrap(), originals);
    assert_eq!(fs::read(web.join(JSON)).unwrap(), JSON_BYTES);
    for path in [UNMARKED, FOREIGN, OUTSIDE, CONFIG, LINKED] { assert!(index.file(path).is_none(), "{path}"); }
    let single = fixture.stage.path().join("Game.mjs");
    fixture.web(&single, true).unwrap();
    let embedded = fs::read_to_string(&single).unwrap();
    for path in [JSON, TEXT] {
        assert!(embedded.contains(&format!(r#"["{path}","#)));
        assert!(embedded.contains(&format!(r#"["{path}.meta","#)));
    }
    for path in [UNMARKED, FOREIGN, OUTSIDE, CONFIG, LINKED] { assert!(!embedded.contains(path), "{path}"); }

    let windows = fixture.stage.path().join("windows");
    fs::write(windows.join(JSON), b"{}").unwrap();
    assert!(fixture.desktop("windows").unwrap_err().contains("WindowsPackageFileChanged"));
    fs::write(windows.join(JSON), JSON_BYTES).unwrap();
    fs::write(web.join(JSON), b"{}").unwrap();
    assert!(fixture.web(&web, false).unwrap_err().to_string().contains("Web data package file changed"));
    fs::write(web.join(JSON), JSON_BYTES).unwrap();

    let source = fixture.project.join(JSON);
    let moved = fixture.project.join(MOVED);
    fs::rename(&source, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    fixture.desktop("windows").unwrap();
    fixture.web(&web, false).unwrap();
    fixture.web(&single, true).unwrap();
    for output in [windows, web] {
        assert!(!output.join(JSON).exists() && !AssetMeta::sidecar_path(&output.join(JSON)).exists());
        assert_eq!(fs::read(output.join(MOVED)).unwrap(), JSON_BYTES);
    }
    let embedded = fs::read_to_string(single).unwrap();
    assert!(!embedded.contains(JSON) && embedded.contains(MOVED));
    assert_eq!(project_data::scan(&fixture.project).unwrap()[0], (json, MOVED.into()));
}

#[test]
fn marked_data_is_indexed_before_read_but_exports_require_valid_contents() {
    let fixture = Fixture::new();
    assert!(project_data::scan(&fixture.project).unwrap().is_empty());
    fs::create_dir(fixture.project.join("assets/Data")).unwrap();
    assert!(project_data::scan(&fixture.project).unwrap().is_empty());
    project_data::validate(&fixture.project).unwrap();
    let source = fixture.project.join(JSON);
    let json = fixture.file(JSON, b"not JSON", Some(ImporterKind::Raw)).unwrap();
    assert_eq!(project_data::scan(&fixture.project).unwrap(), [(json, JSON.to_owned())]);
    assert!(project_data::validate(&fixture.project).unwrap_err().to_string().contains("invalid JSON"));
    assert!(fixture.desktop("windows").unwrap_err().contains("invalid JSON"));
    let web = fixture.stage.path().join("web");
    assert!(fixture.web(&web, false).unwrap_err().to_string().contains("invalid JSON"));
    fs::write(&source, JSON_BYTES).unwrap();
    let text_guid = fixture.file(TEXT, &[0xff], Some(ImporterKind::Raw)).unwrap();
    let originals = [(json, JSON.to_owned()), (text_guid, TEXT.to_owned())];
    assert_eq!(project_data::scan(&fixture.project).unwrap(), originals);
    assert!(project_data::validate(&fixture.project).unwrap_err().to_string().contains("expected UTF-8"));
    let text = fixture.project.join(TEXT);
    fs::write(&text, vec![b'a'; 1024 * 1024 + 1]).unwrap();
    assert_eq!(project_data::scan(&fixture.project).unwrap(), originals);
    assert!(project_data::validate(&fixture.project).unwrap_err().to_string().contains("exceeds 1 MiB"));
    fs::write(&text, TEXT_DATA).unwrap();
    fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&text)).unwrap();
    assert!(project_data::scan(&fixture.project).unwrap_err().to_string().contains("already used"));
}

#[cfg(any(unix, windows))]
#[test]
fn data_exports_reject_hard_linked_sources_and_sidecars() {
    let fixture = Fixture::new();
    let source = fixture.project.join(JSON);
    let alias = fixture.stage.path().join("alias");
    let guid = fixture.file(JSON, JSON_BYTES, Some(ImporterKind::Raw)).unwrap();
    fs::hard_link(&source, &alias).unwrap();
    assert_eq!(project_data::scan(&fixture.project).unwrap(), [(guid, JSON.to_owned())]);
    assert!(project_data::validate(&fixture.project).unwrap_err().to_string().contains("hard links"));
    assert!(fixture.desktop("windows").unwrap_err().contains("hard links"));
    let web = fixture.stage.path().join("web");
    assert!(fixture.web(&web, false).unwrap_err().to_string().contains("hard links"));
    assert!(!fixture.stage.path().join("windows").exists() && !web.exists());

    fs::remove_file(&alias).unwrap();
    fs::hard_link(AssetMeta::sidecar_path(&source), alias).unwrap();
    assert!(project_data::scan(&fixture.project).unwrap_err().to_string().contains("hard links"));
    assert!(project_data::validate(&fixture.project).unwrap_err().to_string().contains("hard links"));
}
