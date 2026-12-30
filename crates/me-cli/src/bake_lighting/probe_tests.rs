use super::*;
use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::build_project};
use me_asset::{AssetMeta, ImporterKind};
use me_render::reflection_probe::{BakedReflectionProbes, encode_reflection_probe};
use std::{collections::BTreeMap, fs};

#[test]
fn probe_options_preserve_defaults_and_reject_duplicates_and_bad_slots() {
    let parse = |args: &str| options(&args.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
    assert_eq!(parse("").unwrap(), (0, 64));
    assert_eq!(parse("--resolution 128").unwrap(), (0, 128));
    assert_eq!(parse("--slot 0").unwrap(), (0, 64));
    assert_eq!(parse("--slot 3 --resolution 32").unwrap(), (3, 32));
    assert_eq!(parse("--resolution 64 --slot 2").unwrap(), (2, 64));
    for invalid in ["--slot", "--slot 4", "--slot -1", "--slot x", "--slot 0 --slot 1", "--resolution 32 --resolution 64", "--resolution 48", "--unknown 3"] {
        assert_eq!(parse(invalid).unwrap_err(), usage(), "{invalid}");
    }
}

#[derive(serde::Deserialize)]
struct Manifest {
    native_asset_payload: BTreeMap<String, String>,
}

#[test]
fn desktop_package_tracks_the_complete_probe_set_and_rejects_damaged_replacements() {
    const SCENE: &str = "assets/scenes/Main.mscene.ron";
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let work = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let project = work.path().join("project");
    let package = work.path().join("package");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(name:"Probes",engine_version:"2.0.0-alpha.0",startup_scene:"{SCENE}")"#)).unwrap();
    fs::write(project.join(SCENE), format!(r#"(schema_version:{},name:"Probes",entities:[])"#, me_scene::SCENE_SCHEMA_VERSION)).unwrap();
    AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&project.join(SCENE)).unwrap();
    let probe = ReflectionProbe { position: [1.0, 2.0, 3.0], radius: 4.0 };
    let [legacy, single] = encode_reflection_probe(probe, 32, &vec![[1.0; 3]; 128 * 64]).unwrap();
    let set = BakedReflectionProbes::decode(&legacy, &single).unwrap();
    let [config, hdr] = set.encode_slot(3, ReflectionProbe { radius: 9.0, ..probe }, 64, &vec![[2.0; 3]; 256 * 128]).unwrap();
    let cooked = Path::new(SCENE).with_extension("bin");
    let [descriptor, radiance] = reflection_probe_paths(&cooked);
    fs::write(project.join(&descriptor), &config).unwrap();
    fs::write(project.join(&radiance), &hdr).unwrap();
    let key = |path: &Path| path.to_string_lossy().replace('\\', "/");
    for (asset, importer) in [(&descriptor, ImporterKind::Raw), (&radiance, ImporterKind::TextureColor)] {
        AssetMeta::for_path(&key(asset), importer).write(&project.join(asset)).unwrap();
    }
    let unused = reflection_probe_paths(Path::new("assets/scenes/Unused.mscene.ron"));
    fs::write(project.join(&unused[0]), b"unused descriptor").unwrap();
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let (_, manifest) = build().unwrap();
    let before = fs::read(&manifest).unwrap();
    let recorded: Manifest = ron::de::from_bytes(&before).unwrap();
    assert!(package.join(cooked).is_file());
    assert!(!package.join(&unused[0]).exists());
    for asset in [&descriptor, &radiance] {
        for path in [asset.to_owned(), AssetMeta::sidecar_path(asset)] {
            let bytes = fs::read(project.join(&path)).unwrap();
            assert_eq!(fs::read(package.join(&path)).unwrap(), bytes);
            assert_eq!(recorded.native_asset_payload[&key(&path)], blake3::hash(&bytes).to_hex().to_string());
        }
    }
    let saved = BakedReflectionProbes::decode(&fs::read(package.join(&descriptor)).unwrap(), &fs::read(package.join(&radiance)).unwrap()).unwrap();
    assert_eq!(saved.iter().map(|(slot, p, size)| (slot, p.radius, size)).collect::<Vec<_>>(), [(0, 4.0, 32), (3, 9.0, 64)]);

    let invalid = std::str::from_utf8(&config).unwrap().replacen("resolution: 64", "resolution: 48", 1);
    assert_ne!(invalid.as_bytes(), config.as_slice(), "the secondary slot must be changed");
    fs::write(project.join(&descriptor), invalid).unwrap();
    assert!(build().unwrap_err().contains("reflection probe resolution"));
    fs::write(project.join(&descriptor), &config).unwrap();
    fs::write(project.join(&radiance), &hdr[..hdr.len() - 1]).unwrap();
    assert!(build().unwrap_err().contains("does not match the descriptor"));
    fs::remove_file(project.join(&radiance)).unwrap();
    assert!(build().unwrap_err().contains("Missing reflection probe radiance"));
    assert_eq!(fs::read(&manifest).unwrap(), before);
    assert_eq!(fs::read(package.join(&descriptor)).unwrap(), config);
    assert_eq!(fs::read(package.join(&radiance)).unwrap(), hdr);
}
