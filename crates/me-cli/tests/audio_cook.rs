use me_asset::{AssetMeta, ImporterKind};
use std::{fs, path::{Path, PathBuf}, process::{Command, Output}};

fn cli(command: &str, project: &Path, trailing: &[&str], output: Option<&Path>) -> Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_me-cli"));
    process.arg(command).arg(project).args(trailing);
    if let Some(path) = output { process.arg("--out").arg(path); }
    process.output().unwrap()
}

fn wav() -> Vec<u8> {
    let data = [0_i16, 8192, -8192, 0].into_iter().flat_map(i16::to_le_bytes).collect::<Vec<_>>();
    let mut bytes = Vec::from(&b"RIFF"[..]);
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes()); // PCM
    bytes.extend(1_u16.to_le_bytes()); // mono
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes
}

fn cache_files(cache: &Path) -> Vec<PathBuf> {
    fs::read_dir(cache).unwrap().flatten().filter(|entry| entry.path().is_dir())
        .flat_map(|shard| fs::read_dir(shard.path()).unwrap().flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "mcook"))
        .collect()
}

#[test]
fn audio_cook_and_windows_build_split_payload_by_load_type() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let output = stage.path().join("package");
    let static_source = project.join("assets/Short.wav");
    let streaming_source = project.join("assets/Music.WAV");
    fs::create_dir_all(project.join("assets")).unwrap();
    fs::write(&static_source, wav()).unwrap();
    fs::write(&streaming_source, wav()).unwrap();
    let guid = me_base::AssetGuid::from_hash(b"cli-test-music");
    let raw_guid = guid.0.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    let sidecar = format!("(schema_version: 2, guid: (({raw_guid})), importer: Audio, audio: (load_type: Streaming, preload_audio_data: false))");
    fs::write(AssetMeta::sidecar_path(&streaming_source), &sidecar).unwrap();

    let cook = cli("cook", &project, &["--clean"], None);
    assert!(cook.status.success(), "{}", String::from_utf8_lossy(&cook.stderr));
    assert!(String::from_utf8_lossy(&cook.stdout).contains("Cooked 2 audio clip(s)"));
    let cache = project.join("Library/Cache");
    let development = cache_files(&cache);
    assert_eq!(development.len(), 2);
    assert!(development.iter().all(|path| fs::read(path).unwrap().starts_with(b"MECOOK02")));
    assert!(!project.join("Library/AudioStreams").exists());
    assert_eq!(AssetMeta::read(&static_source, "assets/Short.wav", ImporterKind::Audio).unwrap().importer, ImporterKind::Audio);

    let build = cli("build", &project, &["--target", "windows"], Some(&output));
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    assert!(output.join("build-manifest.ron").is_file());
    assert_eq!(fs::read_to_string(AssetMeta::sidecar_path(&streaming_source)).unwrap(), sidecar);
    let stream = fs::read(output.join("Library/AudioStreams").join(format!("{guid}.mcook"))).unwrap();
    let published_cache = cache_files(&output.join("Library/Cache"));
    assert_eq!(published_cache.len(), 1);
    let short = fs::read(&published_cache[0]).unwrap();
    assert_ne!(short, stream);
    assert!(development.iter().any(|path| fs::read(path).unwrap() == stream));
    assert!(development.iter().any(|path| fs::read(path).unwrap() == short));
    assert!(!output.join("assets/Music.WAV").exists() && !output.join("assets/Short.wav").exists());

    let rebuilt = cli("build", &project, &["--target", "windows"], Some(&output));
    assert!(rebuilt.status.success(), "{}", String::from_utf8_lossy(&rebuilt.stderr));
    assert_eq!(fs::read(output.join("Library/AudioStreams").join(format!("{guid}.mcook"))).unwrap(), stream);
}

#[test]
fn invalid_audio_does_not_publish_a_sidecar_or_package() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let broken = project.join("assets/Broken.ogg");
    let output = stage.path().join("package");
    fs::create_dir_all(broken.parent().unwrap()).unwrap();
    fs::write(&broken, wav()).unwrap();
    let result = cli("build", &project, &["--target", "windows"], Some(&output));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("assets/Broken.ogg"), "{:?}", result);
    assert!(!AssetMeta::sidecar_path(&broken).exists());
    assert!(cache_files(&project.join("Library/Cache")).is_empty());
    assert!(!output.exists());
}

#[test]
fn audio_guid_collision_names_both_project_assets() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let first = project.join("assets/First.wav");
    let second = project.join("assets/Second.wav");
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    let meta = AssetMeta::for_path("assets/First.wav", ImporterKind::Audio);
    for path in [&first, &second] {
        fs::write(path, wav()).unwrap();
        meta.write(path).unwrap();
    }
    let result = cli("cook", project, &[], None);
    assert!(!result.status.success());
    let err = String::from_utf8_lossy(&result.stderr);
    for expected in [meta.guid.to_string().as_str(), "assets/First.wav", "assets/Second.wav"] {
        assert!(err.contains(expected), "{err}");
    }
}
