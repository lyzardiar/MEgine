use me_asset::{AssetMeta, ImporterKind};
use me_base::{AssetGuid, FontAssetRef};
use me_project::{PROJECT_FILE, PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings, StagingDir};
use me_scene::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, UiText, save_scene_ron};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::Command};

const MAIN: &str = "assets/scenes/Main.mscene.ron";
const PREFAB: &str = "assets/prefabs/Panel.prefab.ron";
const DEFAULT: &str = "assets/Fonts/Default.ttf";
const FALLBACK: &str = "assets/Fonts/Fallback.ttc";
const INACTIVE: &str = "assets/Fonts/Inactive.ttf";
const PREFAB_FONT: &str = "assets/Fonts/Prefab.ttf";
const DORMANT: &str = "assets/scenes/Dormant.ttf";
const REQUIRED: [&str; 4] = [DEFAULT, FALLBACK, INACTIVE, PREFAB_FONT];
const FONT: &[u8] = include_bytes!("../../me-ui/assets/fonts/lucide.ttf");
const TARGETS: [&str; 2] = ["windows", "web-wasm"];

struct Fixture {
    _stage: StagingDir,
    project: PathBuf,
    out: PathBuf,
    settings: ProjectFontSettings,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/canvas-font-assets");
        fs::create_dir_all(&base).unwrap();
        let stage = StagingDir::new(&base).unwrap();
        let project = stage.path().join("Fonts Project");
        let out = stage.path().join("packages");
        for parent in ["assets/Fonts", "assets/scenes", "assets/prefabs", "ProjectSettings"] {
            fs::create_dir_all(project.join(parent)).unwrap();
        }
        fs::create_dir(&out).unwrap();
        fs::write(project.join(PROJECT_FILE), format!(r#"(name: "Font closure", engine_version: "2.0.0-alpha.0", startup_scene: "{MAIN}")"#)).unwrap();
        let default_font = font(&project, DEFAULT, FONT, 0);
        let fallback = font(&project, FALLBACK, &collection(0), 1);
        let inactive = font(&project, INACTIVE, FONT, 0);
        let prefab = font(&project, PREFAB_FONT, FONT, 0);
        font(&project, DORMANT, FONT, 0);
        let settings = ProjectFontSettings { default_font: Some(default_font.clone()), fallback_fonts: vec![fallback], ..Default::default() };
        settings.save(&project).unwrap();
        append_note(&project.join(PROJECT_FONT_SETTINGS_REL_PATH));
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version:12, name:"Fonts", entities:[(
            stable_id:41, name:"Inactive", tag:"", parent_id:None, active:false,
            translation:(0.0,0.0,0.0), rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0),
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        scene.entities[0].ui_text = Some(UiText { font: Some(inactive), fallback_fonts: vec![FontAssetRef { guid: default_font.guid, path: "assets/Fonts/Old name.ttf".into() }], ..Default::default() });
        save_scene_ron(&project.join(MAIN), &scene).unwrap();
        AssetMeta::for_path(MAIN, ImporterKind::Scene).write(&project.join(MAIN)).unwrap();
        scene.entities[0].stable_id = 99;
        scene.entities[0].ui_text = Some(UiText { font: Some(prefab), ..Default::default() });
        let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Panel".into(), entities: scene.entities };
        fs::write(project.join(PREFAB), ron::to_string(&prefab).unwrap()).unwrap();
        Self { _stage: stage, project, out, settings }
    }

    fn command(&self, command: &str, extra: &[&str], exit: i32) -> (String, String) {
        let cli = std::env::var_os("MENGINE_QA_CLI").unwrap_or_else(|| env!("CARGO_BIN_EXE_me-cli").into());
        let result = Command::new(cli).arg(command).arg(&self.project).args(extra).output().unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
        assert_eq!(result.status.code(), Some(exit), "{command} {extra:?}\n{stdout}\n{stderr}");
        (stdout, stderr)
    }

    fn build(&self, target: &str, output: &Path, exit: i32) -> String {
        let mut extra = vec!["--target", target, "--out", output.to_str().unwrap()];
        if target == "web-wasm" { extra.push("--debug"); }
        self.command("build", &extra, exit).1
    }

    fn clean_staging(&self) {
        assert!(fs::read_dir(&self.out).unwrap().all(|item| !item.unwrap().file_name().to_string_lossy().starts_with(".mengine-stage-")));
    }
}

fn append_note(file: &Path) {
    let text = fs::read_to_string(file).unwrap();
    fs::write(file, format!("{text}\n// preserve original authored bytes\n")).unwrap();
}

fn font(project: &Path, relative: &str, bytes: &[u8], face_index: u32) -> FontAssetRef {
    let path = project.join(relative);
    fs::write(&path, bytes).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Font);
    meta.font.face_index = face_index;
    meta.write(&path).unwrap();
    append_note(&AssetMeta::sidecar_path(&path));
    FontAssetRef { guid: Some(meta.guid), path: relative.into() }
}

fn table_entries(sfnt: &[u8]) -> impl Iterator<Item = usize> {
    let count = u16::from_be_bytes(sfnt[4..6].try_into().unwrap());
    (0..usize::from(count)).map(|index| 12 + 16 * index)
}

fn set_fs_type(sfnt: &mut [u8], fs_type: u16) {
    let table = table_entries(sfnt).find(|&offset| &sfnt[offset..offset + 4] == b"OS/2").unwrap();
    let offset = u32::from_be_bytes(sfnt[table + 8..table + 12].try_into().unwrap()) as usize + 8;
    sfnt[offset..offset + 2].copy_from_slice(&fs_type.to_be_bytes());
}

fn collection(first_face_fs_type: u16) -> Vec<u8> {
    let mut bytes = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
    let offsets = [20_u32, 20 + FONT.len() as u32];
    for offset in offsets { bytes.extend_from_slice(&offset.to_be_bytes()); }
    for (face, offset) in offsets.into_iter().enumerate() {
        let mut sfnt = FONT.to_vec();
        if face == 0 { set_fs_type(&mut sfnt, first_face_fs_type); }
        for entry in table_entries(FONT) {
            let start = entry + 8;
            let original = u32::from_be_bytes(sfnt[start..start + 4].try_into().unwrap());
            sfnt[start..start + 4].copy_from_slice(&(original + offset).to_be_bytes());
        }
        bytes.extend_from_slice(&sfnt);
    }
    bytes
}

#[derive(Deserialize)]
struct Desktop {
    fonts_packaged: usize,
    font_bytes: u64,
    font_sources: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Web { files: Vec<WebFile> }

#[derive(Deserialize)]
struct WebFile {
    path: String,
    bytes: u64,
    blake3: String,
    required: Option<bool>,
    vfs: Option<bool>,
    font_sources: Option<Vec<String>>,
}

fn witnesses() -> BTreeMap<String, Vec<String>> {
    [
        (DEFAULT, vec!["project.default_font".to_owned(), format!("scene:{MAIN}#41:UiText.fallback_fonts[0]")]),
        (FALLBACK, vec!["project.fallback_fonts[0]".to_owned()]),
        (INACTIVE, vec![format!("scene:{MAIN}#41:UiText.font")]),
        (PREFAB_FONT, vec![format!("prefab:{PREFAB}#99:UiText.font")]),
    ].into_iter().map(|(path, sources)| (path.into(), sources)).collect()
}

#[test]
fn font_closure_keeps_four_origins_and_original_files_in_desktop_and_web() {
    let fixture = Fixture::new();
    let published_files: BTreeMap<_, _> = REQUIRED.into_iter().flat_map(|file| [file.to_owned(), format!("{file}.meta")])
        .chain([PROJECT_FONT_SETTINGS_REL_PATH.into()]).map(|file| {
            let bytes = fs::read(fixture.project.join(&file)).unwrap();
            (file, bytes)
        }).collect();
    let expected_bytes = REQUIRED.iter().map(|path| published_files[*path].len() as u64).sum::<u64>();
    let (stdout, _) = fixture.command("cook", &[], 0);
    assert!(stdout.contains(&format!("Font dependencies: 4 file(s), {expected_bytes} bytes")), "{stdout}");
    for target in TARGETS {
        let output = fixture.out.join(target);
        fixture.build(target, &output, 0);
        for (path, original) in &published_files {
            assert_eq!(fs::read(output.join(path)).unwrap(), *original);
            assert_eq!(fs::read(fixture.project.join(path)).unwrap(), *original);
        }
        assert!(!output.join(DORMANT).exists());
        assert!(!AssetMeta::sidecar_path(&output.join(DORMANT)).exists());
        if target == "windows" {
            let manifest: Desktop = ron::from_str(&fs::read_to_string(output.join("build-manifest.ron")).unwrap()).unwrap();
            assert_eq!((manifest.fonts_packaged, manifest.font_bytes), (4, expected_bytes));
            assert_eq!(manifest.font_sources, witnesses());
        } else {
            let manifest: Web = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
            assert_eq!(manifest.files.iter().filter(|item| item.font_sources.is_some()).count(), published_files.len());
            let witnesses = witnesses();
            for (path, bytes) in &published_files {
                let entry = manifest.files.iter().find(|entry| entry.path == *path).unwrap();
                assert_eq!((entry.bytes, entry.blake3.as_str()), (bytes.len() as u64, blake3::hash(bytes).to_hex().as_str()));
                assert_eq!((entry.required, entry.vfs), (Some(true), Some(true)));
                if let Some(origins) = witnesses.get(path.strip_suffix(".meta").unwrap_or(path)) {
                    assert_eq!(entry.font_sources.as_ref(), Some(origins));
                }
            }
            assert!(!manifest.files.iter().any(|entry| entry.path == DORMANT || entry.path == "mengine-web-manifest.json"));
        }
        println!("{target}: exit 0, four fonts ({expected_bytes} bytes), nine byte-exact files, all origins present");
    }
    fs::remove_file(fixture.project.join(PROJECT_FONT_SETTINGS_REL_PATH)).unwrap();
    for target in TARGETS {
        let output = fixture.out.join(target);
        fs::write(output.join("user-note.txt"), b"keep unrelated output").unwrap();
        if target == "web-wasm" {
            let obsolete = output.join(FALLBACK);
            fs::write(&obsolete, b"user-modified file").unwrap();
            assert!(fixture.build(target, &output, 5).contains("FontPackageFileChanged"));
            assert_eq!(fs::read(&obsolete).unwrap(), b"user-modified file");
            assert!(output.join(PROJECT_FONT_SETTINGS_REL_PATH).is_file());
            fs::write(&obsolete, &published_files[FALLBACK]).unwrap();
        }
        fixture.build(target, &output, 0);
        assert!(!output.join(PROJECT_FONT_SETTINGS_REL_PATH).exists());
        assert!(!output.join(FALLBACK).exists());
        assert!(!AssetMeta::sidecar_path(&output.join(FALLBACK)).exists());
        assert_eq!(fs::read(output.join("user-note.txt")).unwrap(), b"keep unrelated output");
        println!("{target}: rebuilding removed the obsolete fallback and settings, kept unrelated output");
    }
    fixture.clean_staging();
}

#[test]
fn font_preflight_blocks_invalid_inputs_before_touching_published_output() {
    let fixture = Fixture::new();
    let font_path = fixture.project.join(DEFAULT);
    let meta_path = AssetMeta::sidecar_path(&font_path);
    let config = fixture.project.join(PROJECT_FONT_SETTINGS_REL_PATH);
    let fallback = fixture.project.join(FALLBACK);
    let duplicate = fixture.project.join("assets/Fonts/Duplicate.ttf");
    let fallback_meta = AssetMeta::sidecar_path(&fallback);
    let (font_bytes, meta_bytes, config_bytes, fallback_bytes, fallback_meta_bytes) =
        (fs::read(&font_path).unwrap(), fs::read(&meta_path).unwrap(), fs::read(&config).unwrap(),
         fs::read(&fallback).unwrap(), fs::read(&fallback_meta).unwrap());
    let old_package = fixture.out.join("published");
    fs::create_dir(&old_package).unwrap();
    fs::write(old_package.join("sentinel"), b"keep old package").unwrap();
    let fresh = fixture.out.join("fresh");
    let reject = |label, code| {
        if code != "FontEmbeddingRestricted" {
            assert!(fixture.command("cook", &[], 1).1.contains(code));
        }
        for target in TARGETS {
            let stderr = fixture.build(target, &fresh, if target == "web-wasm" { 3 } else { 1 });
            assert!(stderr.contains(code), "{label} {target}: {stderr}");
            assert!(!fresh.exists());
            assert!(fixture.build(target, &old_package, if target == "web-wasm" { 3 } else { 1 }).contains(code));
        }
        assert_eq!(fs::read(old_package.join("sentinel")).unwrap(), b"keep old package");
        assert_eq!(fs::read_dir(&old_package).unwrap().count(), 1);
        fixture.clean_staging();
        println!("{label}: Windows/WebGPU exit 1, existing output preserved, no staging left");
    };

    fs::write(&font_path, b"invalid").unwrap();
    reject("corrupt font", "CorruptFontBinary");
    fs::write(&font_path, &font_bytes).unwrap();
    fs::remove_file(&font_path).unwrap();
    reject("missing font", "FileMissing");
    fs::write(&font_path, &font_bytes).unwrap();
    fs::remove_file(&meta_path).unwrap();
    reject("missing sidecar", "SidecarMissing");
    fs::write(&meta_path, &meta_bytes).unwrap();
    let mut settings = fixture.settings.clone();
    settings.default_font.as_mut().unwrap().guid = Some(AssetGuid::from_hash(b"unmatched"));
    settings.save(&fixture.project).unwrap();
    reject("GUID conflict", "GuidConflict");
    fs::write(&config, &config_bytes).unwrap();
    fs::copy(&font_path, &duplicate).unwrap();
    fs::copy(&meta_path, AssetMeta::sidecar_path(&duplicate)).unwrap();
    reject("duplicate GUID", "DuplicateGuid");
    fs::remove_file(AssetMeta::sidecar_path(&duplicate)).unwrap();
    fs::remove_file(&duplicate).unwrap();
    let escaped = FontAssetRef { guid: None, path: "../Outside.ttf".into() };
    let mut settings = fixture.settings.clone();
    settings.default_font = Some(escaped);
    fs::write(&config, ron::to_string(&settings).unwrap()).unwrap();
    reject("escaping reference", "InvalidRelativePath");
    fs::write(&config, &config_bytes).unwrap();
    let outside = fixture._stage.path().join("Outside Fonts");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("Outside.ttf"), &font_bytes).unwrap();
    let alias = fixture.project.join("assets/Fonts/Linked");
    directory_alias(&outside, &alias);
    let mut settings = fixture.settings.clone();
    settings.default_font.as_mut().unwrap().path = "assets/Fonts/Linked/Outside.ttf".into();
    settings.save(&fixture.project).unwrap();
    reject("font path through external directory alias", "InvalidPath");
    #[cfg(windows)]
    fs::remove_dir(alias).unwrap();
    #[cfg(unix)]
    fs::remove_file(alias).unwrap();
    fs::write(&config, "(broken").unwrap();
    reject("damaged config", "InvalidFontSettings");
    fs::write(&config, &config_bytes).unwrap();
    for bits in [0x0002, 0x0200] {
        let mut restricted = FONT.to_vec();
        set_fs_type(&mut restricted, bits);
        fs::write(&font_path, restricted).unwrap();
        reject("restricted OS/2.fsType", "FontEmbeddingRestricted");
    }
    fs::write(&font_path, &font_bytes).unwrap();
    fs::write(&fallback, collection(0x0002)).unwrap();
    reject("restricted unselected collection face", "FontEmbeddingRestricted");
    fs::write(&fallback, &fallback_bytes).unwrap();
    let mut invalid_face = AssetMeta::read(&fallback, FALLBACK, ImporterKind::Font).unwrap();
    invalid_face.font.face_index = 2;
    invalid_face.write(&fallback).unwrap();
    reject("invalid collection face", "FaceIndexOutOfBounds");
    fs::write(&fallback_meta, &fallback_meta_bytes).unwrap();
    assert_eq!(fs::read(&config).unwrap(), config_bytes);
    fs::write(&fresh, b"not a directory").unwrap();
    assert!(fixture.build("web-wasm", &fresh, 5).contains("regular package output directory"));
    assert_eq!(fs::read(&fresh).unwrap(), b"not a directory");
    fixture.clean_staging();
}

#[cfg(windows)]
fn directory_alias(destination: &Path, alias: &Path) {
    use std::os::windows::process::CommandExt;
    let result = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command",
        "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:MENGINE_TEST_FONT_ALIAS -Target $env:MENGINE_TEST_FONT_OUTSIDE | Out-Null"])
        .env("MENGINE_TEST_FONT_ALIAS", alias).env("MENGINE_TEST_FONT_OUTSIDE", destination)
        .creation_flags(0x08000000).output().unwrap();
    assert!(result.status.success(), "create isolated font junction: {}", String::from_utf8_lossy(&result.stderr));
}

#[cfg(unix)]
fn directory_alias(destination: &Path, alias: &Path) {
    std::os::unix::fs::symlink(destination, alias).unwrap();
}
