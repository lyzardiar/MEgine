use super::{*, publish::Bake};
use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, PROJECT_FILE, SceneWriter, StagingDir};
use me_render::reflection_probe::{encode_reflection_probe, reflection_probe_paths, validate_reflection_probe};
use std::{cell::Cell, fs, path::PathBuf};

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const PROBE: ReflectionProbe = ReflectionProbe { position: [1.0, 2.0, -1.0], radius: 4.0 };

fn project() -> StagingDir {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    fs::write(root.join(PROJECT_FILE), format!(r#"(name: "Probe", engine_version: "1.0.0", startup_scene: "{SCENE}")"#)).unwrap();
    fs::write(root.join(SCENE), format!(r#"(schema_version: {}, name: "Main", entities: [])"#, crate::format::SCENE_SCHEMA_VERSION)).unwrap();
    temp
}

fn open(root: &Path) -> Bake { Bake::open(root, Path::new(SCENE), None).unwrap() }
fn pair(intensity: f32) -> [Vec<u8>; 2] { encode_reflection_probe(PROBE, 32, &vec![[intensity; 3]; 128 * 64]).unwrap() }
fn paths(root: &Path) -> [PathBuf; 4] {
    let [a, b] = reflection_probe_paths(&root.join(SCENE));
    [AssetMeta::sidecar_path(&a), AssetMeta::sidecar_path(&b), a, b]
}

#[test]
fn first_bake_creates_distinct_sidecars_and_rebake_keeps_original_bytes() {
    let temp = project();
    let root = temp.path();
    let [meta, tex, descriptor, hdr] = paths(root);
    open(root).publish(pair(1.0), || false).unwrap();
    let a: AssetMeta = ron::de::from_bytes(&fs::read(&meta).unwrap()).unwrap();
    let b: AssetMeta = ron::de::from_bytes(&fs::read(&tex).unwrap()).unwrap();
    assert_ne!(a.guid, b.guid);
    assert_eq!((a.importer, b.importer, b.texture.srgb), (ImporterKind::Raw, ImporterKind::TextureColor, false));
    let original = [meta, tex].map(|path| {
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend_from_slice(b"\n// local import settings\n");
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    });
    open(root).publish(pair(2.0), || false).unwrap();
    for (path, bytes) in original { assert_eq!(fs::read(path).unwrap(), bytes); }
    let baked = [fs::read(descriptor).unwrap(), fs::read(hdr).unwrap()];
    assert_eq!(baked, pair(2.0));
    assert_eq!(validate_reflection_probe(&baked[0], &baked[1]).unwrap().1, 32);
}

#[test]
fn publish_another_slot_keeps_metadata_and_rolls_back_the_whole_pair_on_cancel() {
    let temp = project();
    let root = temp.path();
    let [config_meta, hdr_meta, _, hdr] = paths(root);
    let read_all = || paths(root).map(|p| fs::read(p).unwrap());
    assert!(bake_slot(root, Path::new(SCENE), None, MAX_REFLECTION_PROBES, PROBE, 32, &AtomicBool::new(false)).unwrap_err().contains("slot"));
    assert!(paths(root).iter().all(|p| !p.exists()));
    open(root).publish(pair(1.0), || false).unwrap();
    let original = read_all();
    let other = ReflectionProbe { position: [8.0, -2.0, 0.0], ..PROBE };
    let job = open(root);
    let next = job.probes.encode_slot(2, other, 64, &vec![[3.0; 3]; 256 * 128]).unwrap();
    assert_eq!(job.publish(next.clone(), || fs::read(&hdr).unwrap() != original[3]).unwrap_err(), CANCELLED);
    assert_eq!(read_all(), original);
    job.publish(next, || false).unwrap();
    drop(job);
    assert_eq!(fs::read(config_meta).unwrap(), original[0]);
    assert_eq!(fs::read(hdr_meta).unwrap(), original[1]);
    let job = open(root);
    assert_eq!(job.probes.iter().map(|(slot, p, n)| (slot, p.position, n)).collect::<Vec<_>>(), [(0, PROBE.position, 32), (2, other.position, 64)]);
    let next = job.probes.encode_slot(0, PROBE, 32, &vec![[4.0; 3]; 128 * 64]).unwrap();
    fs::write(&hdr, b"changed externally").unwrap();
    assert!(job.publish(next, || false).unwrap_err().contains("changed during reflection probe bake"));
    assert_eq!(fs::read(hdr).unwrap(), b"changed externally");
}

#[test]
fn historical_pair_can_acquire_missing_sidecars_but_orphans_and_unrelated_bytes_are_preserved() {
    let temp = project();
    let root = temp.path();
    let [meta, tex, descriptor, hdr] = paths(root);
    fs::write(&meta, b"local").unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
    let [config, pixels] = pair(1.0);
    fs::write(&hdr, &pixels).unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
    fs::write(&descriptor, b"unrelated").unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
    assert_eq!(fs::read(&descriptor).unwrap(), b"unrelated");
    fs::write(&descriptor, config).unwrap();
    open(root).publish(pair(2.0), || false).unwrap();
    assert_eq!(fs::read(meta).unwrap(), b"local");
    assert!(tex.is_file());
}

#[test]
fn ron_and_bin_share_the_bake_lock_and_serialize_with_editor_save() {
    let temp = project();
    let root = temp.path().canonicalize().unwrap();
    let bin = Path::new(SCENE).with_extension("bin");
    let job = open(&root);
    let scene = job.snapshot().unwrap();
    fs::write(root.join(&bin), crate::format::encode_scene_bin(&scene).unwrap()).unwrap();
    assert!(Bake::open(&root, &bin, None).err().unwrap().contains("in progress"));
    let writer = SceneWriter::try_lock(&root, &root.join(SCENE).canonicalize().unwrap()).unwrap();
    assert!(job.publish(pair(1.0), || false).unwrap_err().contains("in progress"));
    assert!(paths(&root).iter().all(|p| !p.exists()));
    drop(writer);
    drop(job);
    let cooked = Bake::open(&root, &bin, None).unwrap();
    assert_eq!(cooked.snapshot().unwrap(), scene);
    cooked.publish(pair(3.0), || false).unwrap();
    assert!(paths(&root).iter().all(|p| p.is_file()));
}

#[test]
fn stale_inputs_and_concurrent_output_edits_abort_before_publication() {
    let temp = project();
    let root = temp.path();
    let settings = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    fs::create_dir(settings.parent().unwrap()).unwrap();
    fs::write(&settings, r#"(hdr_texture: Some("assets/Sky.hdr"))"#).unwrap();
    let sky = root.join("assets/Sky.hdr");
    fs::write(&sky, pair(1.0)[1].as_slice()).unwrap();
    assert!(Bake::open(root, Path::new(SCENE), Some(blake3::hash(b"old"))).is_err());
    let outputs = paths(root);
    open(root).publish(pair(1.0), || false).unwrap();
    let originals = outputs.clone().map(|p| fs::read(p).unwrap());
    for path in [root.join(PROJECT_FILE), root.join(SCENE), AssetMeta::sidecar_path(&root.join(SCENE)), AssetMeta::sidecar_path(&settings), settings, sky].into_iter().chain(outputs.clone()) {
        let job = open(root);
        let old = fs::read(&path).ok();
        fs::write(&path, b"concurrent").unwrap();
        assert!(job.publish(pair(2.0), || false).is_err(), "{}", path.display());
        assert_eq!(fs::read(&path).unwrap(), b"concurrent");
        if let Some(old) = old { fs::write(path, old).unwrap(); } else { fs::remove_file(path).unwrap(); }
        assert_eq!(outputs.clone().map(|p| fs::read(p).unwrap()), originals);
    }
}

#[test]
fn cancel_before_capture_and_during_publication_restores_only_our_changes() {
    let temp = project();
    let root = temp.path();
    assert_eq!(bake(root, Path::new(SCENE), None, PROBE, 32, &AtomicBool::new(true)).unwrap_err(), CANCELLED);
    let [meta, _, descriptor, hdr] = paths(root);
    let err = open(root).publish(pair(1.0), || hdr.is_file()).unwrap_err();
    assert_eq!(err, CANCELLED);
    assert!(paths(root).iter().all(|p| !p.exists()));
    open(root).publish(pair(1.0), || false).unwrap();
    let original = paths(root).map(|p| fs::read(p).unwrap());
    let err = open(root).publish(pair(3.0), || fs::read(&hdr).unwrap() != original[3]).unwrap_err();
    assert_eq!(err, CANCELLED);
    assert_eq!(paths(root).map(|p| fs::read(p).unwrap()), original);
    let aborted = Cell::new(false);
    let err = open(root).publish(pair(3.0), || {
        if fs::read(&hdr).unwrap() == original[3] { return false; }
        fs::write(&hdr, b"other writer").unwrap();
        aborted.set(true);
        true
    }).unwrap_err();
    assert!(aborted.get() && err.contains("Could not restore"));
    assert_eq!(fs::read(hdr).unwrap(), b"other writer");
    assert_eq!(fs::read(descriptor).unwrap(), original[2]);
    assert_eq!(fs::read(meta).unwrap(), original[0]);
}

#[test]
fn frozen_settings_apply_to_the_bake_and_invalid_sky_never_reaches_the_renderer() {
    let temp = project();
    let root = temp.path();
    let settings = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    fs::create_dir(settings.parent().unwrap()).unwrap();
    fs::write(&settings, r#"(hdr_texture: Some("assets/Sky.hdr"), ibl_intensity: 0.45, main_light_shadows: Some((resolution: 4096, soft_shadows: false, softness: 1.5)))"#).unwrap();
    fs::write(root.join("assets/Sky.hdr"), b"invalid").unwrap();
    let job = open(root);
    let mut scene = ExtractedScene::default();
    apply_settings(&mut scene, job.environment.settings().unwrap());
    assert_eq!(scene.env.ibl_intensity, 0.45);
    assert_eq!(scene.pipeline.main_light_shadow_resolution, me_render::ShadowResolution::Res4096);
    assert!(!scene.pipeline.soft_shadows);
    assert_eq!(scene.pipeline.shadow_softness, 1.5);
    assert!(job.hdr_blob().is_err());
    drop(job);
    fs::write(&settings, "broken").unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
}

#[cfg(unix)]
#[test]
fn redirected_output_directory_and_sidecar_are_rejected() {
    use std::os::unix::fs::symlink;
    let temp = project();
    let root = temp.path();
    let [meta, ..] = paths(root);
    symlink(root.join(PROJECT_FILE), &meta).unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
    fs::remove_file(meta).unwrap();
    fs::rename(root.join("assets/scenes"), root.join("real")).unwrap();
    symlink(root.join("real"), root.join("assets/scenes")).unwrap();
    assert!(Bake::open(root, Path::new(SCENE), None).is_err());
}
