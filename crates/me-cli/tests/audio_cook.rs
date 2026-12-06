use me_asset::{AssetMeta, ImporterKind};
use me_project::audio_mixer::{AudioMixerAsset, MixerReverbDef, read_mixer_ron};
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

const MIXER_PATH: &str = "ProjectSettings/AudioMixer.ron";

#[test]
fn audio_mixer_invalid_config_exits_three_before_cook_or_publish() {
    let mut cycle = AudioMixerAsset::builtin_default();
    let group = cycle.groups.iter_mut().find(|group| group.output.is_some()).unwrap();
    group.output = Some(group.id);
    let mut future = AudioMixerAsset::builtin_default();
    future.schema_version += 1;
    let mut wet = AudioMixerAsset::builtin_default();
    wet.groups[1].reverb = Some(MixerReverbDef { wet: f32::NAN, ..MixerReverbDef::default() });
    let mut decay = AudioMixerAsset::builtin_default();
    decay.groups[1].reverb = Some(MixerReverbDef { decay_seconds: 5.1, ..MixerReverbDef::default() });
    let mut master = AudioMixerAsset::builtin_default();
    master.groups[0].reverb = Some(MixerReverbDef::default());
    let legacy_insert = ron::to_string(&decay).unwrap().replace("schema_version:2,", "schema_version:1,");
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let mixer = project.join(MIXER_PATH);
    let source = project.join("assets/Clip.wav");
    fs::create_dir_all(mixer.parent().unwrap()).unwrap();
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, wav()).unwrap();
    for (kind, text, diagnostic) in [
        ("syntax", "(".into(), "InvalidAudioMixerRon"),
        ("route", ron::to_string(&cycle).unwrap(), "MixerSelfLoop"),
        ("schema", ron::to_string(&future).unwrap(), "UnsupportedAudioMixerSchema"),
        ("wet", ron::to_string(&wet).unwrap(), "InvalidMixerReverbWet"),
        ("decay", ron::to_string(&decay).unwrap(), "InvalidMixerReverbDecay"),
        ("master", ron::to_string(&master).unwrap(), "InvalidMixerMasterReverb"),
        ("legacy-insert", legacy_insert, "reverb requires audio mixer schema version 2"),
    ] {
        fs::write(&mixer, &text).unwrap();
        for target in ["windows", "web-wasm", "android-apk"] {
            let output = stage.path().join(format!("{kind}-{target}"));
            if target == "windows" {
                fs::create_dir(&output).unwrap();
                fs::write(output.join("previous-package.txt"), "keep me").unwrap();
            }
            let result = cli("build", &project, &["--target", target], Some(&output));
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert_eq!(result.status.code(), Some(3), "{kind}/{target}: {stderr}");
            assert!(stderr.contains("AudioMixerPreflightFailed") && stderr.contains(MIXER_PATH) && stderr.contains(diagnostic), "{stderr}");
            assert!(!project.join("Library").exists());
            assert!(!AssetMeta::sidecar_path(&source).exists());
            assert_eq!(fs::read_to_string(&mixer).unwrap(), text);
            if target == "windows" {
                assert_eq!(fs::read_to_string(output.join("previous-package.txt")).unwrap(), "keep me");
                assert_eq!(fs::read_dir(&output).unwrap().count(), 1);
            } else {
                assert!(!output.exists());
            }
        }
    }
    // Development Cook still imports assets even when the project mixer cannot be read.
    let result = cli("cook", &project, &[], None);
    assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
    assert!(AssetMeta::sidecar_path(&source).is_file());
}

#[test]
fn audio_mixer_windows_packages_original_text_and_rebuilds_without_it() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let output = stage.path().join("package");
    let mixer = project.join(MIXER_PATH);
    let packaged = output.join(MIXER_PATH);
    let mut asset = AudioMixerAsset::builtin_default();
    let no_insert = ron::to_string(&asset).unwrap();
    asset.groups[1].reverb = Some(MixerReverbDef { bypass: true, wet: 0.75, decay_seconds: 2.5 });
    fs::create_dir_all(mixer.parent().unwrap()).unwrap();
    fs::create_dir_all(project.join("assets")).unwrap();
    fs::write(project.join("assets/Clip.wav"), wav()).unwrap();
    for text in [
        no_insert.replace("schema_version:2,", "schema_version:1,"),
        no_insert.replace("schema_version:2,", ""),
        no_insert,
        ron::to_string(&asset).unwrap(),
    ] {
        let exact = format!("\u{feff}// retain author formatting\r\n{text}\r\n");
        fs::write(&mixer, &exact).unwrap();
        let result = cli("build", &project, &["--target", "windows"], Some(&output));
        assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(fs::read(&mixer).unwrap(), exact.as_bytes());
        assert_eq!(fs::read(&packaged).unwrap(), exact.as_bytes());
        assert_eq!(read_mixer_ron(&output).unwrap().as_deref(), Some(exact.as_str()));
        assert!(!AssetMeta::sidecar_path(&packaged).exists());
    }

    fs::remove_file(&mixer).unwrap();
    let cook = cli("cook", &project, &["--clean"], None);
    assert_eq!(cook.status.code(), Some(0), "{}", String::from_utf8_lossy(&cook.stderr));
    let rebuild = cli("build", &project, &["--target", "windows"], Some(&output));
    assert_eq!(rebuild.status.code(), Some(0), "{}", String::from_utf8_lossy(&rebuild.stderr));
    assert_eq!(read_mixer_ron(&output).unwrap(), None);
    assert!(!mixer.exists());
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
