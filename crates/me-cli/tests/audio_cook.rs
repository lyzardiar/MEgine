use me_asset::{AssetMeta, ImporterKind};
use me_project::audio_mixer::{AudioMixerAsset, MixerCompressorDef, MixerEchoDef, MixerFilterDef, MixerLowPassDef, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH as MIXER_PATH, read_mixer_ron};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}, process::{Command, Output}};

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

fn package_fingerprints(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, [u8; 32]>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            package_fingerprints(root, &path, files);
        } else {
            let mut digest = Sha256::new();
            io::copy(&mut fs::File::open(&path).unwrap(), &mut digest).unwrap();
            files.insert(path.strip_prefix(root).unwrap().to_owned(), digest.finalize().into());
        }
    }
}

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
    let legacy_insert = ron::to_string(&decay).unwrap().replacen("schema_version:8,", "schema_version:1,", 1);
    let mut master_low_pass = AudioMixerAsset::builtin_default();
    master_low_pass.groups[0].low_pass = Some(MixerLowPassDef::default());
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let mixer = project.join(MIXER_PATH);
    let source = project.join("assets/Clip.wav");
    fs::create_dir_all(mixer.parent().unwrap()).unwrap();
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, wav()).unwrap();

    let valid_project = stage.path().join("valid-project");
    fs::create_dir_all(valid_project.join("assets")).unwrap();
    fs::copy(&source, valid_project.join("assets/Clip.wav")).unwrap();
    let mut valid = AudioMixerAsset::builtin_default();
    valid.groups[1].low_pass = Some(MixerLowPassDef::default());
    valid.groups[2].echo = Some(MixerEchoDef::default());
    valid.save(&valid_project).unwrap();
    let published = stage.path().join("published");
    let result = cli("build", &valid_project, &["--target", "windows"], Some(&published));
    assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
    let mut before = BTreeMap::new();
    package_fingerprints(&published, &published, &mut before);
    assert!(before.contains_key(Path::new(MIXER_PATH)));

    let mut cases = vec![
        ("syntax", "(".into(), "InvalidAudioMixerRon"),
        ("route", ron::to_string(&cycle).unwrap(), "MixerSelfLoop"),
        ("schema", ron::to_string(&future).unwrap(), "UnsupportedAudioMixerSchema"),
        ("wet", ron::to_string(&wet).unwrap(), "InvalidMixerReverbWet"),
        ("decay", ron::to_string(&decay).unwrap(), "InvalidMixerReverbDecay"),
        ("master", ron::to_string(&master).unwrap(), "InvalidMixerMasterReverb"),
        ("legacy-insert", legacy_insert, "reverb requires audio mixer schema version 2"),
        ("master-low-pass", ron::to_string(&master_low_pass).unwrap(), "InvalidMixerMasterLowPass"),
    ];
    let mut legacy_base = valid.clone();
    legacy_base.groups[2].echo = None;
    for (kind, cutoff_hz) in [("too-low", 19.9), ("too-high", 20_000.1), ("nan", f32::NAN), ("positive-infinity", f32::INFINITY), ("negative-infinity", f32::NEG_INFINITY)] {
        let mut invalid = legacy_base.clone();
        invalid.groups[1].low_pass = Some(MixerLowPassDef { cutoff_hz, bypass: true });
        cases.push((kind, ron::to_string(&invalid).unwrap(), "InvalidMixerLowPassCutoff"));
    }
    let with_low_pass = ron::to_string(&legacy_base).unwrap();
    let with_none = ron::to_string(&AudioMixerAsset::builtin_default()).unwrap().replacen("name:\"Music\",", "name:\"Music\",low_pass:None,", 1);
    for (kind, fields, version) in [
        ("implicit-v1-low-pass", &with_low_pass, ""), ("implicit-v1-none", &with_none, ""),
        ("v1-low-pass", &with_low_pass, "schema_version:1,"), ("v1-none", &with_none, "schema_version:1,"),
        ("v2-low-pass", &with_low_pass, "schema_version:2,"), ("v2-none", &with_none, "schema_version:2,"),
    ] {
        cases.push((kind, fields.replacen("schema_version:8,", version, 1), "low_pass requires audio mixer schema version 3"));
    }
    let no_insert = ron::to_string(&AudioMixerAsset::builtin_default()).unwrap();
    for (version, none_case, some_case) in [
        ("", "implicit-v1-echo-none", "implicit-v1-echo-some"),
        ("schema_version:1,", "v1-echo-none", "v1-echo-some"),
        ("schema_version:2,", "v2-echo-none", "v2-echo-some"),
        ("schema_version:3,", "v3-echo-none", "v3-echo-some"),
    ] {
        let legacy = no_insert.replacen("schema_version:8,", version, 1);
        for (kind, value) in [(none_case, "None"), (some_case, "Some((delay_ms:250.0,feedback:0.35,wet:0.25,bypass:false))")] {
            let text = legacy.replacen("name:\"Music\",", &format!("name:\"Music\",echo:{value},"), 1);
            cases.push((kind, text, "echo requires audio mixer schema version 4"));
        }
    }
    let echo = MixerEchoDef { bypass: true, ..MixerEchoDef::default() };
    for (kind, index, effect, diagnostic) in [
        ("master-echo", 0, echo, "InvalidMixerMasterEcho"),
        ("echo-delay-nan", 2, MixerEchoDef { delay_ms: f32::NAN, ..echo }, "InvalidMixerEchoDelay"),
        ("echo-delay-low", 2, MixerEchoDef { delay_ms: 0.9, ..echo }, "InvalidMixerEchoDelay"),
        ("echo-delay-high", 2, MixerEchoDef { delay_ms: 2000.1, ..echo }, "InvalidMixerEchoDelay"),
        ("echo-feedback-infinite", 2, MixerEchoDef { feedback: f32::INFINITY, ..echo }, "InvalidMixerEchoFeedback"),
        ("echo-feedback-low", 2, MixerEchoDef { feedback: -0.001, ..echo }, "InvalidMixerEchoFeedback"),
        ("echo-feedback-high", 2, MixerEchoDef { feedback: 0.951, ..echo }, "InvalidMixerEchoFeedback"),
        ("echo-wet-neg-infinite", 2, MixerEchoDef { wet: f32::NEG_INFINITY, ..echo }, "InvalidMixerEchoWet"),
        ("echo-wet-low", 2, MixerEchoDef { wet: -0.001, ..echo }, "InvalidMixerEchoWet"),
        ("echo-wet-high", 2, MixerEchoDef { wet: 1.001, ..echo }, "InvalidMixerEchoWet"),
    ] {
        let mut invalid = valid.clone();
        invalid.groups[index].echo = Some(effect);
        cases.push((kind, ron::to_string(&invalid).unwrap(), diagnostic));
    }
    let mut compressor = legacy_base.clone();
    compressor.groups[1].compressor = Some(MixerCompressorDef::default());
    let with_compressor = ron::to_string(&compressor).unwrap();
    let without_value = with_low_pass.replacen("name:\"Music\",", "name:\"Music\",compressor:None,", 1);
    for (kind, text) in [("v3-compressor", with_compressor), ("v3-compressor-none", without_value)] {
        cases.push((kind, text.replacen("schema_version:8,", "schema_version:3,", 1), "compressor requires audio mixer schema version 5"));
    }
    compressor.groups[1].compressor.as_mut().unwrap().attack_ms = f32::INFINITY;
    cases.push(("invalid-compressor", ron::to_string(&compressor).unwrap(), "InvalidMixerCompressor"));
    let mut processing = valid.clone();
    processing.schema_version = 5;
    processing.groups[1].processing.high_pass = Some(MixerFilterDef::default());
    cases.push(("v5-processing", ron::to_string(&processing).unwrap(), "processing requires audio mixer schema version 6"));
    processing.schema_version = 6;
    processing.groups[1].processing.high_pass.as_mut().unwrap().q = 0.0;
    cases.push(("invalid-high-pass", ron::to_string(&processing).unwrap(), "InvalidMixerProcessing"));
    let mut legacy_sends = valid.clone();
    legacy_sends.schema_version = 7;
    legacy_sends.groups[1].sends.push(me_project::audio_mixer::MixerSendDef {
        target: me_project::audio_mixer::MixerGroupId::SFX,
        level: 0.5,
        pre_fader: false,
    });
    cases.push(("v7-sends", ron::to_string(&legacy_sends).unwrap(), "sends requires audio mixer schema version 8"));
    for (kind, text, diagnostic) in cases {
        fs::write(&mixer, &text).unwrap();
        for (target, existing) in [("windows", true), ("windows", false), ("web-wasm", false), ("android-apk", false)] {
            let output = if existing { published.clone() } else { stage.path().join(format!("{kind}-{target}")) };
            let result = cli("build", &project, &["--target", target], Some(&output));
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert_eq!(result.status.code(), Some(3), "{kind}/{target}: {stderr}");
            assert!(stderr.contains("AudioMixerPreflightFailed") && stderr.contains(MIXER_PATH) && stderr.contains(diagnostic), "{stderr}");
            assert!(stderr.contains("echo settings") && stderr.contains("processing (high-pass, band-pass, EQ, ducking)"), "{stderr}");
            assert!(!project.join("Library").exists());
            assert!(!AssetMeta::sidecar_path(&source).exists());
            assert_eq!(fs::read_to_string(&mixer).unwrap(), text);
            if existing {
                let mut after = BTreeMap::new();
                package_fingerprints(&published, &published, &mut after);
                assert_eq!(after, before, "{kind} changed the published package");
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
    let v2 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:2,", 1);
    asset.groups[1].low_pass = Some(MixerLowPassDef { cutoff_hz: 1234.5, bypass: true });
    let v3 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:3,", 1);
    asset.groups[1].echo = Some(MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: true });
    let v4 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:4,", 1);
    fs::create_dir_all(mixer.parent().unwrap()).unwrap();
    fs::create_dir_all(project.join("assets")).unwrap();
    fs::write(project.join("assets/Clip.wav"), wav()).unwrap();
    for text in [no_insert.replacen("schema_version:8,", "schema_version:1,", 1), no_insert.replacen("schema_version:8,", "", 1), v2, v3, v4, no_insert] {
        let exact = format!("\u{feff}// retain author formatting\r\n{text}\r\n");
        fs::write(&mixer, exact).unwrap();
        assert_windows_mixer_package(&project, &output, &mixer, &packaged);
    }
    asset.schema_version = 5;
    asset.groups[1].compressor = Some(MixerCompressorDef { threshold_db: -18.25, ratio: 2.75, attack_ms: 10.25, release_ms: 123.5, bypass: true });
    let v5 = ron::to_string(&asset).unwrap();
    asset.schema_version = 6;
    asset.groups[1].processing.high_pass = Some(MixerFilterDef::default());
    let v6 = ron::to_string(&asset).unwrap();
    for text in [v5, v6] {
        fs::write(&mixer, format!("\u{feff}// retain author formatting\r\n{text}\r\n")).unwrap();
        assert_windows_mixer_package(&project, &output, &mixer, &packaged);
    }

    fn assert_windows_mixer_package(project: &Path, output: &Path, mixer: &Path, packaged: &Path) {
        let exact = fs::read(mixer).unwrap();
        let result = cli("build", project, &["--target", "windows"], Some(output));
        assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
        let source = fs::read(mixer).unwrap();
        let copied = fs::read(packaged).unwrap();
        assert_eq!(source, exact);
        assert_eq!(copied, source);
        assert_eq!(Sha256::digest(&copied), Sha256::digest(&source));
        assert_eq!(read_mixer_ron(output).unwrap().as_deref(), Some(std::str::from_utf8(&exact).unwrap()));
        assert!(!AssetMeta::sidecar_path(packaged).exists());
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
