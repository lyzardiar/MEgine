use super::*;
use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::{build_project, build_project_with_options}};
use me_asset::ImporterKind;
use me_project::StagingDir;
use me_scene::{
    SCENE_SCHEMA_VERSION,
    skinning_3d::{SerializedSkinnedMesh3D, StaticMesh3D},
};
use serde::Deserialize;

mod desktop_settings;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const SKIN: &str = "assets/Models/hero.gltf";
const STATIC: &str = "assets/Models/crate.glb";
const BUFFER: &str = "assets/Models/skin pose.bin";
const TEXTURE: &str = "assets/Models/Images/skin.png";
const HDR: &str = "assets/Environment/sky.hdr";
const UNUSED: &str = "assets/Models/unused.gltf";

// Valid 1x1 white RGBA PNG so strict cook decoding succeeds cleanly.
const VALID_PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
    0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn write(root: &Path, relative: &str, data: &[u8]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn fixture() -> (StagingDir, PathBuf, SceneAsset) {
    let work = test_directory();
    let project = work.path().join("project");
    write(&project, SKIN, br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"skin%20pose.bin"}],"images":[{"uri":"Images/skin.png"}]}"#);
    let glb_json = br#"{"asset":{"version":"2.0"}} "#;
    let mut glb = b"glTF".to_vec();
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&((20 + glb_json.len()) as u32).to_le_bytes());
    glb.extend_from_slice(&(glb_json.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(glb_json);
    write(&project, STATIC, &glb);
    write(&project, UNUSED, br#"{"asset":{"version":"2.0"}}"#);
    write(&project, BUFFER, &[0, 1, 2, 3]);
    write(&project, TEXTURE, VALID_PNG_1X1);
    write(&project, HDR, b"environment image");
    write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, format!("\u{feff}(hdr_texture: Some({HDR:?}), ambient_intensity: 0.75)\r\n").as_bytes());
    for path in [SKIN, STATIC, BUFFER, TEXTURE, HDR] {
        AssetMeta::for_path(path, ImporterKind::Raw).write(&project.join(path)).unwrap();
    }
    let skin_meta = AssetMeta::for_path(SKIN, ImporterKind::GltfMesh);
    skin_meta.write(&project.join(SKIN)).unwrap();
    let mut scene: SceneAsset = ron::from_str(
        r#"(schema_version:57,name:"Models",entities:[
        (stable_id:1,name:"Hero",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
        (stable_id:2,name:"Crate",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
    ])"#,
    )
    .unwrap();
    scene.schema_version = SCENE_SCHEMA_VERSION;
    scene.entities[0].skinned_mesh_3d =
        Some(SerializedSkinnedMesh3D { enabled: true, model_guid: Some(skin_meta.guid), model_path: "assets/Models/moved.gltf".into(), ..Default::default() });
    scene.entities[1].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: STATIC.into() });
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    save_scene(&project, &scene);
    write(&project, me_project::PROJECT_FILE, format!(r#"(name:"Models",engine_version:"2.0.0-alpha.0",startup_scene:{SCENE:?})"#).as_bytes());
    (work, project, scene)
}

fn save_scene(project: &Path, scene: &SceneAsset) {
    me_scene::save_scene_ron(&project.join(SCENE), scene).unwrap();
    AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&project.join(SCENE)).unwrap();
}

fn write_probe(root: &Path, scene: &Path) -> [PathBuf; 2] {
    use me_render::reflection_probe::{ReflectionProbe, encode_reflection_probe};
    let probe = ReflectionProbe { position: [1.0, 2.0, 3.0], radius: 4.0 };
    let bytes = encode_reflection_probe(probe, 32, &vec![[1.0, 2.0, 4.0]; 128 * 64]).unwrap();
    let paths = reflection_probe_paths(scene);
    for (path, bytes) in paths.iter().zip(bytes) { write(root, &slash(path), &bytes); }
    paths
}

fn player_pe(section: &[u8; 8], abi: &[u8; 8]) -> [u8; 1024] {
    let mut bytes = [0; 1024];
    let pe = 128;
    let optional = pe + 24;
    let table = optional + 240;
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&(pe as u32).to_le_bytes());
    bytes[pe..pe + 4].copy_from_slice(b"PE\0\0");
    bytes[pe + 4..pe + 8].copy_from_slice(&[0x64, 0x86, 1, 0]);
    bytes[pe + 20..pe + 24].copy_from_slice(&[240, 0, 2, 0]);
    bytes[optional..optional + 2].copy_from_slice(&0x020bu16.to_le_bytes());
    bytes[optional + 16..optional + 20].copy_from_slice(&4096u32.to_le_bytes());
    bytes[table..table + 8].copy_from_slice(section);
    bytes[table + 8..table + 12].copy_from_slice(&8u32.to_le_bytes());
    bytes[table + 16..table + 20].copy_from_slice(&512u32.to_le_bytes());
    bytes[table + 20..table + 24].copy_from_slice(&512u32.to_le_bytes());
    bytes[512..520].copy_from_slice(abi);
    bytes
}

fn runtime_pe(machine: u16, dll: bool, imports: &[&str]) -> Vec<u8> {
    let mut bytes = player_pe(b".meabi\0\0", me_scene::format::SCENE_BIN_MAGIC).to_vec();
    bytes.resize(2048, 0);
    let pe = 128;
    let optional = pe + 24;
    let imports_section = optional + 240 + 40;
    let flags = if dll { 0x2002u16 } else { 0x0002 };
    bytes[pe + 4..pe + 6].copy_from_slice(&machine.to_le_bytes());
    bytes[pe + 6..pe + 8].copy_from_slice(&2u16.to_le_bytes());
    bytes[pe + 22..pe + 24].copy_from_slice(&flags.to_le_bytes());
    bytes[optional + 108..optional + 112].copy_from_slice(&2u32.to_le_bytes());
    let table_size = (imports.len() + 1) * 20;
    bytes[optional + 120..optional + 124].copy_from_slice(&0x3000u32.to_le_bytes());
    bytes[optional + 124..optional + 128].copy_from_slice(&(table_size as u32).to_le_bytes());
    bytes[imports_section..imports_section + 8].copy_from_slice(b".idata\0\0");
    for (index, value) in [1024u32, 0x3000, 1024, 1024].into_iter().enumerate() {
        let at = imports_section + 8 + index * 4;
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut name_offset = table_size;
    for (index, name) in imports.iter().enumerate() {
        let descriptor = 1024 + index * 20;
        bytes[descriptor + 12..descriptor + 16].copy_from_slice(&(0x3000 + name_offset as u32).to_le_bytes());
        let start = 1024 + name_offset;
        bytes[start..start + name.len()].copy_from_slice(name.as_bytes());
        name_offset += name.len() + 1;
    }
    bytes
}

fn test_directory() -> StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/windows-package-tests");
    fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base.canonicalize().unwrap()).unwrap()
}

#[test]
fn windows_vc_runtime_stages_static_import_closure_and_explicit_override() {
    let work = test_directory();
    let root = work.path();
    write(root, "player.exe", &runtime_pe(0x8664, false, &["MsVcP140.DlL", "VCRUNTIME140.dll"]));
    write(root, "vc/vcruntime140.dll", &runtime_pe(0x8664, true, &[]));
    write(root, "vc/MSVCP140.dll", b"invalid sibling replaced by explicit input");
    write(root, "vc/vcRuntime140_1.DLL", &runtime_pe(0x8664, true, &["VCRUNTIME140.dll"]));
    let explicit = runtime_pe(0x8664, true, &["VCRUNTIME140_1.dll"]);
    write(root, "custom/msvcp140.DLL", &explicit);

    let files = PlayerFiles::read(WindowsBuildOptions { player: Some(root.join("player.exe")),
        runtime: vec![root.join("vc/vcruntime140.dll"), root.join("custom/msvcp140.DLL")], ..Default::default() }).unwrap();
    let stage = root.join("package");
    let hashes = files.stage(&stage).unwrap();
    assert_eq!(hashes.keys().map(String::as_str).collect::<Vec<_>>(),
        ["me-player.exe", "msvcp140.DLL", "vcRuntime140_1.DLL", "vcruntime140.dll"]);
    assert_eq!(fs::read(stage.join("msvcp140.DLL")).unwrap(), explicit);
    for (name, hash) in hashes { assert_eq!(digest(&stage.join(name)).unwrap(), hash); }
}

#[test]
fn windows_vc_runtime_reports_missing_and_wrong_machine() {
    let work = test_directory();
    let root = work.path();
    write(root, "player.exe", &runtime_pe(0x8664, false, &["VCRUNTIME140.dll", "MSVCP140.dll"]));
    write(root, "vc/VCRUNTIME140.dll", &runtime_pe(0x8664, true, &[]));
    let read = || PlayerFiles::read(WindowsBuildOptions { player: Some(root.join("player.exe")),
        runtime: vec![root.join("vc/VCRUNTIME140.dll")], ..Default::default() });

    let err = read().err().unwrap();
    assert!(err.contains("WindowsRuntimeDependencyMissing") && err.contains("player.exe") && err.contains("MSVCP140.dll"), "{err}");
    write(root, "vc/MSVCP140.dll", &runtime_pe(0x8664, true, &["VCRUNTIME140_1.dll"]));
    let err = read().err().unwrap();
    assert!(err.contains("WindowsRuntimeDependencyMissing") && err.contains("MSVCP140.dll") && err.contains("VCRUNTIME140_1.dll"), "{err}");
    write(root, "vc/VCRUNTIME140_1.dll", &runtime_pe(0xaa64, true, &[]));
    let err = read().err().unwrap();
    assert!(err.contains("WindowsRuntimeArchitectureMismatch") && err.contains("0xaa64") && err.contains("0x8664"), "{err}");

    write(root, "vc/VCRUNTIME140_1.dll", &runtime_pe(0x8664, true, &[]));
    let files = read().unwrap();
    write(root, "vc/VCRUNTIME140_1.dll", &runtime_pe(0xaa64, true, &[]));
    let err = files.stage(&root.join("changed-stage")).unwrap_err();
    assert!(err.contains("WindowsRuntimeArchitectureMismatch"), "{err}");
}

#[test]
fn windows_vc_runtime_keeps_minimal_release_and_matches_full_names() {
    let work = test_directory();
    let root = work.path();
    write(root, "player.exe", &runtime_pe(0x8664, false, &["VCRUNTIME140.dll",
        r"C:\untrusted\MSVCP140.dll", "../MSVCP140.dll", "VCRUNTIME140_1.dll.extra", "some-other.dll"]));
    write(root, "vc/VCRUNTIME140.dll", &runtime_pe(0x8664, true, &[]));
    write(root, "vc/MSVCP140.dll", &runtime_pe(0x8664, true, &[]));
    write(root, "vc/VCRUNTIME140_1.dll", &runtime_pe(0x8664, true, &[]));
    write(root, "vc/some-other.dll", b"unlisted DLL");

    let read = |runtime| PlayerFiles::read(WindowsBuildOptions { player: Some(root.join("player.exe")), runtime, ..Default::default() }).unwrap();
    let release = read(vec![root.join("vc/VCRUNTIME140.dll")]).stage(&root.join("release")).unwrap();
    assert_eq!(release.keys().map(String::as_str).collect::<Vec<_>>(), ["VCRUNTIME140.dll", "me-player.exe"]);
    let plain = read(Vec::new()).stage(&root.join("without-runtime")).unwrap();
    assert_eq!(plain.keys().map(String::as_str).collect::<Vec<_>>(), ["me-player.exe"]);
}

#[cfg(unix)]
#[test]
fn windows_vc_runtime_refuses_linked_automatic_sources() {
    use std::os::unix::fs::symlink;

    let work = test_directory();
    let root = work.path();
    write(root, "player.exe", &runtime_pe(0x8664, false, &["MSVCP140.dll"]));
    write(root, "vc/VCRUNTIME140.dll", &runtime_pe(0x8664, true, &[]));
    write(root, "elsewhere/MSVCP140.dll", &runtime_pe(0x8664, true, &[]));
    symlink(root.join("elsewhere/MSVCP140.dll"), root.join("vc/MSVCP140.dll")).unwrap();
    symlink(root.join("vc"), root.join("junction")).unwrap();
    for (dir, code) in [("vc", "WindowsRuntimePeInvalid"), ("junction", "WindowsRuntimeDirectoryInvalid")] {
        let err = PlayerFiles::read(WindowsBuildOptions { player: Some(root.join("player.exe")),
            runtime: vec![root.join(dir).join("VCRUNTIME140.dll")], ..Default::default() }).err().unwrap();
        assert!(err.contains(code), "{err}");
    }
}

#[derive(Deserialize)]
struct Manifest {
    target: String,
    player_binary: String,
    #[serde(default)]
    player_payload: BTreeMap<String, String>,
    #[serde(default)]
    native_asset_payload: BTreeMap<String, String>,
}

#[test]
fn windows_packages_referenced_native_assets_and_player_and_retires_previous_files() {
    let (work, project, mut scene) = fixture();
    let environment = format!("\u{feff}(
    // Project shadow quality
    hdr_texture: Some({HDR:?}),
    ambient_intensity: 0.75,
    background_intensity: Some(NaN),
    main_light_shadows: Some((resolution: 2048, soft_shadows: false, softness: 2.0)),
)");
    write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, environment.replace('\n', "\r\n").as_bytes());
    let environment_path = project.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    AssetMeta::for_path(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ImporterKind::Raw).write(&environment_path).unwrap();
    let executable = work.path().join("LAN-player.exe");
    let dll = work.path().join("vcruntime140.dll");
    let player = player_pe(b".meabi\0\0", me_scene::format::SCENE_BIN_MAGIC);
    fs::write(&executable, player).unwrap();
    fs::write(&dll, b"runtime").unwrap();
    let package = work.path().join("package");
    let build = |name: &str, runtime| {
        build_project_with_options(
            &project,
            &package,
            AudioMixerPack::preflight(&project).unwrap(),
            WindowsBuildOptions { exe_name: Some(name.into()), player: Some(executable.clone()), runtime },
        )
    };
    let (_, manifest) = build("Arena LAN", vec![dll.clone()]).unwrap();
    let recorded: Manifest = ron::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
    assert_eq!(recorded.target, "windows");
    assert_eq!(recorded.player_binary, "Arena LAN.exe");
    assert_eq!(fs::read(package.join(&recorded.player_binary)).unwrap(), player.as_slice());
    assert_eq!(fs::read(package.join("vcruntime140.dll")).unwrap(), b"runtime");
    assert_eq!(recorded.player_payload.len(), 2);
    for asset in [SKIN, STATIC, BUFFER, TEXTURE, HDR, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH] {
        assert_eq!(fs::read(package.join(asset)).unwrap(), fs::read(project.join(asset)).unwrap());
        assert!(recorded.native_asset_payload.contains_key(asset));
        let meta = format!("{asset}.meta");
        assert_eq!(fs::read(package.join(&meta)).unwrap(), fs::read(project.join(&meta)).unwrap());
        assert!(recorded.native_asset_payload.contains_key(&meta));
    }
    let settings = ProjectEnvironmentSettings::load(&package).unwrap();
    assert_eq!(settings.background_intensity, None);
    assert_eq!(settings.main_light_shadows, Some(me_project::MainLightShadows { resolution: 2048, soft_shadows: false, softness: 2.0 }));
    assert!(!package.join(UNUSED).exists());
    assert!(!package.join("me-player.exe").exists());

    scene.entities[0].skinned_mesh_3d = None;
    save_scene(&project, &scene);
    fs::remove_file(&environment_path).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&environment_path)).unwrap();
    write(&package, "notes.txt", b"keep");
    let (_, manifest) = build("Arena.EXE", vec![]).unwrap();
    let recorded: Manifest = ron::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
    assert_eq!(recorded.player_binary, "Arena.EXE");
    assert!(package.join(STATIC).is_file());
    assert_eq!(fs::read(package.join("notes.txt")).unwrap(), b"keep");
    for removed in [SKIN, BUFFER, TEXTURE, HDR, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, "Arena LAN.exe", "vcruntime140.dll"] {
        assert!(!package.join(removed).exists(), "stale {removed}");
        assert!(!package.join(format!("{removed}.meta")).exists(), "stale {removed}.meta");
    }
}

#[test]
fn windows_scene_probe_payload_adopts_matching_legacy_output_and_retires_tracked_files() {
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let (_, manifest) = build().unwrap();
    let previous = fs::read(&manifest).unwrap();
    let scene = Path::new(SCENE);
    let [descriptor, hdr] = write_probe(&project, scene);
    let descriptor_meta = AssetMeta::sidecar_path(&descriptor);
    let hdr_meta = AssetMeta::sidecar_path(&hdr);
    for (path, importer) in [(&descriptor, ImporterKind::Raw), (&hdr, ImporterKind::TextureColor)] {
        AssetMeta::for_path(&slash(path), importer).write(&project.join(path)).unwrap();
    }
    let [unselected_descriptor, unselected_hdr] = write_probe(&project, Path::new("assets/scenes/Unselected.mscene.ron"));
    let descriptor_bytes = fs::read(project.join(&descriptor)).unwrap();
    write(&package, &slash(&descriptor), &descriptor_bytes);
    write(&package, &slash(&descriptor_meta), b"unrelated metadata");
    let error = build().unwrap_err();
    assert!(error.contains("Refusing to replace unrelated Windows data file") && error.contains("lighting.ron.meta"), "{error}");
    assert_eq!(fs::read(package.join(&descriptor_meta)).unwrap(), b"unrelated metadata");
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    assert!(!package.join(&hdr).exists());

    fs::copy(project.join(&descriptor_meta), package.join(&descriptor_meta)).unwrap();
    build().unwrap();
    let manifest: Manifest = ron::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
    assert_eq!(reflection_probe_paths(&scene.with_extension("bin")), [descriptor.clone(), hdr.clone()]);
    assert!(package.join(scene.with_extension("bin")).is_file());
    assert!(!package.join(unselected_descriptor).exists());
    assert!(!package.join(unselected_hdr).exists());
    for path in [&descriptor, &hdr, &descriptor_meta, &hdr_meta] {
        let bytes = fs::read(project.join(path)).unwrap();
        assert_eq!(fs::read(package.join(path)).unwrap(), bytes);
        assert_eq!(manifest.native_asset_payload[&slash(path)], blake3::hash(&bytes).to_hex().to_string());
    }

    write(&package, &slash(&hdr), b"modified package radiance");
    let error = build().unwrap_err();
    assert!(error.contains("WindowsPackageFileChanged") && error.contains("lighting.hdr"), "{error}");
    fs::copy(project.join(&hdr), package.join(&hdr)).unwrap();
    for path in [&descriptor, &hdr, &descriptor_meta, &hdr_meta] { fs::remove_file(project.join(path)).unwrap(); }
    build().unwrap();
    for path in [descriptor, hdr, descriptor_meta, hdr_meta] { assert!(!package.join(path).exists()); }
}

#[test]
fn windows_scene_probe_preflight_uses_frozen_bytes_and_rechecks_sources() {
    let work = test_directory();
    let project = work.path().join("project");
    let frozen = work.path().join("frozen");
    let stage = work.path().join("stage");
    let scene = Path::new(SCENE);
    let [descriptor, hdr] = write_probe(&frozen, scene);
    for path in [&descriptor, &hdr] { write(&project, &slash(path), b"different live bytes"); }
    let mut assets = NativeAssets::default();
    assets.add_scene_probes(&frozen, [scene]).unwrap();
    let recorded = assets.stage(&project, &frozen, &stage).unwrap();
    assert_eq!(recorded.len(), 2);
    for path in [&descriptor, &hdr] {
        let bytes = fs::read(frozen.join(path)).unwrap();
        assert_eq!(fs::read(stage.join(path)).unwrap(), bytes);
        assert_eq!(recorded[&slash(path)], blake3::hash(&bytes).to_hex().to_string());
    }
    write(&frozen, &slash(&hdr), b"changed after preflight");
    let error = assets.stage(&project, &frozen, &work.path().join("restage")).unwrap_err();
    assert!(error.contains("Native asset changed after preflight") && error.contains("lighting.hdr"), "{error}");
}

#[test]
fn windows_scene_probe_preflight_rejects_incomplete_pairs_mismatched_radiance_and_invalid_metadata() {
    let work = test_directory();
    let scene = Path::new(SCENE);
    let root = work.path();
    let preflight = || NativeAssets::default().add_scene_probes(root, [scene]).map_err(|error| error.to_string());
    preflight().unwrap();
    let [descriptor, hdr] = write_probe(root, scene);
    fs::remove_file(root.join(&descriptor)).unwrap();
    assert!(preflight().unwrap_err().contains("Missing reflection probe descriptor"));
    write_probe(root, scene);
    fs::remove_file(root.join(&hdr)).unwrap();
    assert!(preflight().unwrap_err().contains("Missing reflection probe radiance"));
    write_probe(root, scene);
    write(root, &slash(&hdr), b"mismatched radiance");
    assert!(preflight().unwrap_err().contains("reflection probe radiance does not match the descriptor"));
    write_probe(root, scene);
    let meta = root.join(AssetMeta::sidecar_path(&hdr));
    fs::create_dir(&meta).unwrap();
    assert!(preflight().unwrap_err().contains("InvalidPath"));
    #[cfg(unix)]
    {
        fs::remove_dir(&meta).unwrap();
        std::os::unix::fs::symlink(root.join(&descriptor), &meta).unwrap();
        assert!(preflight().unwrap_err().contains("InvalidPath"));
    }
}

#[test]
fn cavern_lantern_notice_is_tracked_without_overwriting_unrelated_or_edited_files() {
    use crate::scaffold::SAMPLE_NOTICE;
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let notice = package.join(SAMPLE_NOTICE);
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let mut manifest = me_project::Project::open(&project).unwrap().manifest;
    manifest.template = Some(me_project::ProjectTemplate::CavernLantern);
    me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, true).unwrap();
    assert!(build().unwrap_err().contains(SAMPLE_NOTICE));
    assert!(!package.exists());
    write(&project, SAMPLE_NOTICE, b"Original source");
    write(&package, SAMPLE_NOTICE, b"User notes");
    assert!(build().unwrap_err().contains("Refusing to replace unrelated"));
    assert_eq!(fs::read(&notice).unwrap(), b"User notes");
    fs::remove_file(&notice).unwrap();
    let (_, report) = build().unwrap();
    let recorded: Manifest = ron::from_str(&fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(fs::read(&notice).unwrap(), b"Original source");
    assert_eq!(recorded.native_asset_payload[SAMPLE_NOTICE], digest(&notice).unwrap());
    write(&project, SAMPLE_NOTICE, b"Updated source");
    build().unwrap();
    assert_eq!(fs::read(&notice).unwrap(), b"Updated source");
    write(&package, SAMPLE_NOTICE, b"Edited externally");
    assert!(build().unwrap_err().contains("WindowsPackageFileChanged"));
    assert_eq!(fs::read(&notice).unwrap(), b"Edited externally");
    fs::write(&notice, b"Updated source").unwrap();
    manifest.template = None;
    me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, true).unwrap();
    build().unwrap();
    assert!(!notice.exists());
}

#[test]
fn cavern_lantern_notice_checks_input_again_before_publication() {
    use crate::scaffold::SAMPLE_NOTICE;
    let work = test_directory();
    let project = work.path().join("project");
    let mut assets = NativeAssets::default();
    write(&project, SAMPLE_NOTICE, b"Original");
    assets.add_sample_notice(&project).unwrap();
    write(&project, SAMPLE_NOTICE, b"Changed");
    assert!(assets.stage(&project, &project, &work.path().join("stage")).unwrap_err().contains("changed after preflight"));
    #[cfg(unix)]
    {
        let notice = project.join(SAMPLE_NOTICE);
        fs::remove_file(&notice).unwrap();
        let outside = work.path().join("outside.txt");
        fs::write(&outside, b"Original").unwrap();
        std::os::unix::fs::symlink(outside, notice).unwrap();
        assert!(assets.add_sample_notice(&project).is_err());
    }
}

#[test]
fn windows_rejects_missing_invalid_and_incompatible_players() {
    let (work, project, _) = fixture();
    let player = work.path().join("LAN-player.exe");
    let package = work.path().join("package");
    let build_error = || String::from(build_project_with_options(
        &project, &package, AudioMixerPack::preflight(&project).unwrap(),
        WindowsBuildOptions { player: Some(player.clone()), ..Default::default() },
    ).unwrap_err());
    assert!(build_error().contains("WindowsPlayerMissing"));
    fs::write(&player, me_scene::format::SCENE_BIN_MAGIC).unwrap();
    assert!(build_error().contains("WindowsPlayerInvalid"));
    fs::write(&player, player_pe(b".rdata\0\0", me_scene::format::SCENE_BIN_MAGIC)).unwrap();
    assert!(build_error().contains("WindowsPlayerSceneAbiMissing"));
    fs::write(&player, player_pe(b".meabi\0\0", b"MSCENE96")).unwrap();
    let error = build_error();
    assert!(error.contains("WindowsPlayerSceneAbiMismatch") && error.contains("MSCENE96"));
    assert!(!package.exists());

    fs::write(&player, player_pe(b".meabi\0\0", me_scene::format::SCENE_BIN_MAGIC)).unwrap();
    let files = PlayerFiles::read(WindowsBuildOptions { player: Some(player.clone()), ..Default::default() }).unwrap();
    fs::write(&player, player_pe(b".meabi\0\0", b"MSCENE96")).unwrap();
    assert!(files.stage(&package).unwrap_err().contains("WindowsPlayerSceneAbiMismatch"));
}

#[test]
fn windows_packages_runtime_prefab_sources_and_their_model_dependencies() {
    let (work, project, mut scene) = fixture();
    let path = "assets/Prefabs/Drone.prefab.ron";
    let material = "assets/Prefabs/Drone.pmat2d.ron";
    use me_asset::physics_material_2d::{PhysicsMaterial2DAsset, cook::{TABLE_PATH, decode_table}, encode};
    write(&project, material, &encode(&PhysicsMaterial2DAsset { friction: 0.32, ..Default::default() }).unwrap());
    let material_meta = AssetMeta::for_path(material, ImporterKind::PhysicsMaterial2D);
    material_meta.write(&project.join(material)).unwrap();
    scene.entities[0].collider_2d = Some(me_physics::Collider2D::default());
    scene.entities[0].collider_2d_material_path = material.into();
    let prefab = me_scene::PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Drone".into(), entities: vec![scene.entities.remove(0)] };
    write(&project, path, ron::to_string(&prefab).unwrap().as_bytes());
    let meta = AssetMeta::for_path(path, ImporterKind::Prefab);
    meta.write(&project.join(path)).unwrap();
    save_scene(&project, &scene);

    let package = work.path().join("package");
    let (_, manifest) = build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).unwrap();
    let recorded: Manifest = ron::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
    for asset in [path, &format!("{path}.meta"), SKIN, BUFFER, TEXTURE] {
        assert_eq!(fs::read(package.join(asset)).unwrap(), fs::read(project.join(asset)).unwrap());
        assert!(recorded.native_asset_payload.contains_key(asset));
    }
    let mut registry = me_scene::PrefabSourceRegistry::scan(&package).unwrap();
    let source = me_scene::PrefabSourceRef { guid: Some(meta.guid), path: path.into() };
    assert!(registry.register(&source).template.is_some());
    let cache = package.join("Library/Cache");
    let table = decode_table(&fs::read(cache.join(TABLE_PATH)).unwrap()).unwrap();
    assert_eq!(table[&material_meta.guid].friction, 0.32);
    let aliases: me_scene::physics_material_2d::RuntimePrefabAliases = ron::from_str(&fs::read_to_string(cache.join(me_scene::physics_material_2d::RUNTIME_PREFAB_ALIASES)).unwrap()).unwrap();
    assert_eq!(aliases[&(None, material.into())], material_meta.guid);
    assert!(!package.join(material).exists());
}

#[test]
fn native_packages_particle_mesh_referenced_by_guid() {
    let (work, project, mut scene) = fixture();
    let meta = AssetMeta::for_path(STATIC, ImporterKind::GltfMesh);
    meta.write(&project.join(STATIC)).unwrap();
    let row = &mut scene.entities[1];
    row.static_mesh_3d = None;
    row.particle_system_3d = Some(Default::default());
    let modules = row.particle_modules_3d.insert(Default::default());
    modules.mesh_guid = Some(meta.guid);
    modules.render_mesh = true;

    let assets = NativeAssets::collect(&project, &project, [(Path::new(SCENE), &scene)]).unwrap();
    let package = work.path().join("package");
    let staged = assets.stage(&project, &project, &package).unwrap();
    for asset in [STATIC, &format!("{STATIC}.meta")] {
        assert!(staged.contains_key(asset));
        assert_eq!(fs::read(package.join(asset)).unwrap(), fs::read(project.join(asset)).unwrap());
    }
}

#[test]
fn windows_rejects_unsafe_names_and_authored_paths() {
    for name in ["../Game", r"foo\Game.exe", "C:Game.exe", "Game.exe:alternate", "NUL.exe", "Com¹.txt", "Lpt2.Game.exe", "Game. ", ".exe"] {
        let options = WindowsBuildOptions { exe_name: Some(name.into()), ..Default::default() };
        assert!(PlayerFiles::read(options).err().unwrap().contains("executable name"), "{name}");
    }
    let (work, project, scene) = fixture();
    let collect = || NativeAssets::collect(&project, &project, [(Path::new(SCENE), &scene)]);
    for uri in ["../../escape.bin", "%2e%2e/escape.bin", "/escape.bin", "file:escape.bin", "https://example.test/remote.bin", "C%3Aescape.bin", "%5cescape.bin"]
    {
        write(&project, SKIN, format!(r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":{uri:?}}}]}}"#).as_bytes());
        assert!(collect().err().unwrap().to_string().contains("invalid external glTF URI"), "{uri}");
    }
    write(&project, SKIN, br#"{"asset":{"version":"2.0"}}"#);
    write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, br#"(hdr_texture: Some("../outside.hdr"))"#);
    write(work.path(), "outside.hdr", b"outside");
    assert_eq!(collect().err().unwrap().code, "EnvironmentPreflightFailed");

    for (resolution, softness) in [(512, "1.0"), (2048, "0.19"), (2048, "NaN")] {
        write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, format!("(main_light_shadows: Some((resolution: {resolution}, soft_shadows: true, softness: {softness})))").as_bytes());
        let error = collect().err().unwrap();
        assert_eq!(error.code, "EnvironmentPreflightFailed");
        assert!(error.to_string().contains("Main light shadows"));
    }
}
