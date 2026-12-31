use me_base::AssetGuid;
use me_project::{StagingDir, audio_mixer::*};
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn audio_mixer_shared_contract() {
    fixed_ids_and_ron();
    stable_identity();
    validation_order();
    depth_and_order();
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    disk_round_trip_and_protection(temp.path());
}

fn fixed_ids_and_ron() {
    let mixer = AudioMixerAsset::builtin_default();
    let expected = [
        ("Master", "0cc68116-2c59-50ee-8b96-070ba539f7f7", "((12,198,129,22,44,89,80,238,139,150,7,11,165,57,247,247))"),
        ("Music", "49ae57f7-5537-515f-ab47-8c8c51b067d6", "((73,174,87,247,85,55,81,95,171,71,140,140,81,176,103,214))"),
        ("Sfx", "178d5335-087e-5da5-a61f-587c81a45185", "((23,141,83,53,8,126,93,165,166,31,88,124,129,164,81,133))"),
        ("Ui", "123f46ee-dfd5-58d6-ac59-c26b8a051dba", "((18,63,70,238,223,213,88,214,172,89,194,107,138,5,29,186))"),
    ];
    for (group, (name, uuid, tuple)) in mixer.groups.iter().zip(expected) {
        assert_eq!(group.name, name);
        assert_eq!(group.id.0.to_string(), uuid);
        assert_eq!(ron::to_string(&group.id).unwrap(), tuple);
        assert_eq!(group.output, (name != "Master").then_some(MixerGroupId::MASTER));
        assert_eq!(group.volume, 1.0);
        assert!(!group.muted);
        assert!(group.low_pass.is_none());
        assert!(group.compressor.is_none());
        assert!(group.echo.is_none());
    }
    assert_eq!(mixer.groups.len(), expected.len());
    assert_eq!(mixer.snapshots.len(), 1);
    let default = &mixer.snapshots[0];
    assert_eq!(default.name, "Default");
    assert_eq!(default.id, mixer.default_snapshot);
    assert_eq!(default.id.0.to_string(), "4bea1b12-ede6-53d5-a5d5-187055133b90");
    assert_eq!(ron::to_string(&default.id).unwrap(), "((75,234,27,18,237,230,83,213,165,213,24,112,85,19,59,144))");
    assert!(default.overrides.is_empty());

    let ron = ron::to_string(&mixer).unwrap();
    let aliases = ron.replace("schema_version:8,", "").replace("default_snapshot:", "startup_snapshot:").replace("output:", "parent:");
    let aliases = aliases.replace(",volume:1.0,muted:false", "").replace("scene_load_policy:ResetToStartupSnapshot,", "");
    assert_eq!(AudioMixerAsset::from_ron(&aliases).unwrap(), mixer);

    let mut configured = mixer;
    configured.snapshots[0].overrides.insert(MixerGroupId::SFX, MixerGroupOverride { volume: 0.5, muted: None });
    let stored = ron::to_string(&configured).unwrap();
    assert!(stored.contains(&format!("overrides:{{{}:(volume:0.5)}}", expected[2].2)));
    assert_eq!(AudioMixerAsset::from_ron(&stored).unwrap(), configured);

    let binding = MixerGroupRef { id: MixerGroupId::SFX, name_hint: String::new() };
    assert_eq!(ron::to_string(&binding).unwrap(), format!("(id:{})", expected[2].2));
    let archive = rkyv::to_bytes::<rkyv::rancor::Error>(&binding).unwrap();
    assert_eq!(rkyv::from_bytes::<MixerGroupRef, rkyv::rancor::Error>(&archive).unwrap(), binding);
}

fn stable_identity() {
    let mut mixer = AudioMixerAsset::builtin_default();
    let id = MixerGroupId::new_v4().unwrap();
    let snapshot_id = MixerSnapshotId::new_v4().unwrap();
    for guid in [id.0, snapshot_id.0] {
        assert_eq!(guid.as_bytes()[6] >> 4, 4);
        assert_eq!(guid.as_bytes()[8] >> 6, 2);
    }
    mixer.groups.push(group(id, "Weapons", MixerGroupId::SFX));
    mixer.snapshots.push(MixerSnapshotDef { id: snapshot_id, name: "Combat".into(), overrides: BTreeMap::new() });
    let reference = MixerGroupRef { id, name_hint: "Weapons".into() };
    mixer.groups[4].name = "Effects".into();
    mixer.groups[4].output = Some(MixerGroupId::UI);
    mixer.snapshots[1].name = "Action".into();
    let edited = AudioMixerAsset::from_ron(&ron::to_string(&mixer).unwrap()).unwrap();
    assert_eq!(edited.groups[4].id, id);
    assert_eq!(edited.snapshots[1].id, snapshot_id);
    assert_eq!(edited.resolve_group(&reference), id);

    mixer.groups.pop();
    mixer.snapshots.pop();
    let replacement = MixerGroupId::new_v4().unwrap();
    assert_ne!(replacement, id);
    mixer.groups.push(group(replacement, "Weapons", MixerGroupId::SFX));
    let replacement_snapshot = MixerSnapshotId::new_v4().unwrap();
    assert_ne!(replacement_snapshot, snapshot_id);
    mixer.snapshots.push(MixerSnapshotDef { id: replacement_snapshot, name: "Combat".into(), overrides: BTreeMap::new() });
    validate_mixer_graph(&mixer).unwrap();
    assert_eq!(mixer.resolve_group(&reference), MixerGroupId::MASTER);
    assert_eq!(reference.name_hint, "Weapons");
}

fn custom_id(n: u8) -> MixerGroupId { MixerGroupId(AssetGuid([n; 16])) }

fn group(id: MixerGroupId, name: &str, parent: MixerGroupId) -> MixerGroupDef {
    MixerGroupDef { id, name: name.into(), output: Some(parent), volume: 1.0, muted: false, reverb: None, low_pass: None, compressor: None, echo: None, processing: Default::default(), insert_order: None, sends: Vec::new() }
}

#[test]
fn mixer_legacy_read_is_lossless_until_explicit_current_save() {
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut authored = AudioMixerAsset::builtin_default();
    assert_eq!(authored.schema_version, 8);
    authored.groups[1].volume = 0.5;
    let current = ron::to_string(&authored).unwrap();
    let v1 = current.replacen("schema_version:8,", "schema_version:1,", 1);
    let implicit_v1 = current.replacen("schema_version:8,", "", 1);
    for legacy in [&v1, &implicit_v1] {
        let exact = format!("\u{feff}// Keep legacy text\r\n{legacy}\r\n");
        fs::write(&path, &exact).unwrap();
        let AudioMixerLoadState::Ready(loaded) = AudioMixerAsset::load_state(project) else { panic!("legacy mixer did not load"); };
        assert_eq!(loaded, authored);
        assert!(loaded.groups.iter().all(|group| group.reverb.is_none()));
        assert_eq!(read_mixer_ron(project).unwrap().as_deref(), Some(exact.as_str()));
        assert_eq!(fs::read(&path).unwrap(), exact.as_bytes());
        loaded.save(project).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("schema_version: 8"));
        assert!(!saved.contains("reverb:"));
        assert!(!saved.contains("low_pass:"));
        assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), loaded);

        for insert in ["None", "Some((bypass:false,wet:0.25,decay_seconds:1.2))"] {
            let forbidden = legacy.replacen("name:\"Music\",", &format!("name:\"Music\",reverb:{insert},"), 1);
            fs::write(&path, &forbidden).unwrap();
            assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::BlockedCorruptFile(_)));
            assert!(read_mixer_ron(project).unwrap_err().message.contains("reverb requires"));
            assert!(loaded.save(project).is_err());
            assert_eq!(fs::read(&path).unwrap(), forbidden.as_bytes());
        }
    }

    authored.groups[1].reverb = Some(MixerReverbDef { bypass: true, wet: 0.75, decay_seconds: 2.5 });
    let v2 = ron::to_string(&authored).unwrap().replace("schema_version:8,", "schema_version:2,");
    let exact = format!("\u{feff}// Keep v2 reverb text\r\n{v2}\r\n");
    fs::write(&path, &exact).unwrap();
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::Ready(loaded) if loaded == authored));
    assert_eq!(read_mixer_ron(project).unwrap().as_deref(), Some(exact.as_str()));
    assert_eq!(fs::read(&path).unwrap(), exact.as_bytes());
    authored.save(project).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("schema_version: 8"));
    assert!(!saved.contains("low_pass:"));
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), authored);

    for legacy in [&implicit_v1, &v1, &v2] {
        for insert in ["None", "Some((cutoff_hz:5000.0,bypass:false))"] {
            let forbidden = legacy.replacen("name:\"Music\",", &format!("name:\"Music\",low_pass:{insert},"), 1);
            fs::write(&path, &forbidden).unwrap();
            assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::BlockedCorruptFile(_)));
            assert!(read_mixer_ron(project).unwrap_err().message.contains("low_pass requires audio mixer schema version 3"));
            assert!(authored.save(project).unwrap_err().message.contains("low_pass requires audio mixer schema version 3"));
            assert_eq!(fs::read(&path).unwrap(), forbidden.as_bytes());
        }
    }

    authored.groups[1].low_pass = Some(MixerLowPassDef { cutoff_hz: 1234.5, bypass: true });
    let v3 = ron::to_string(&authored).unwrap().replacen("schema_version:8,", "schema_version:3,", 1);
    let exact = format!("\u{feff}// Keep v3 insert text\r\n{v3}\r\n");
    fs::write(&path, &exact).unwrap();
    let AudioMixerLoadState::Ready(loaded) = AudioMixerAsset::load_state(project) else { panic!("v3 mixer did not load"); };
    assert_eq!(loaded, authored);
    assert_eq!(read_mixer_ron(project).unwrap().as_deref(), Some(exact.as_str()));
    assert_eq!(fs::read(&path).unwrap(), exact.as_bytes());
    loaded.save(project).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("schema_version: 8") && !saved.contains("echo:"));
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), authored);

    for legacy in [&implicit_v1, &v1, &v2, &v3] {
        for insert in ["None", "Some((delay_ms:250.0,feedback:0.35,wet:0.25,bypass:false))"] {
            let forbidden = legacy.replacen("name:\"Music\",", &format!("name:\"Music\",echo:{insert},"), 1);
            fs::write(&path, &forbidden).unwrap();
            assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::BlockedCorruptFile(_)));
            let error = read_mixer_ron(project).unwrap_err();
            assert_eq!(error.code, "InvalidAudioMixerRon");
            assert!(error.message.contains("echo requires audio mixer schema version 4"));
            assert!(authored.save(project).unwrap_err().message.contains("echo requires audio mixer schema version 4"));
            assert_eq!(fs::read(&path).unwrap(), forbidden.as_bytes());
        }
    }
}

#[test]
fn mixer_reverb_validation_is_shared_by_load_and_save() {
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let mut asset = AudioMixerAsset::builtin_default();
    let default = MixerReverbDef::default();
    assert_eq!(default, MixerReverbDef { bypass: false, wet: 0.25, decay_seconds: 1.2 });
    asset.groups[1].reverb = Some(MixerReverbDef { bypass: true, wet: 0.0, decay_seconds: 0.2 });
    asset.groups[2].reverb = Some(MixerReverbDef { wet: 1.0, decay_seconds: 5.0, ..default });
    asset.save(project).unwrap();
    let saved = fs::read(&path).unwrap();
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::Ready(loaded) if loaded == asset));

    let mut cases = vec![(0, default, "InvalidMixerMasterReverb")];
    for wet in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
        cases.push((1, MixerReverbDef { bypass: true, wet, ..default }, "InvalidMixerReverbWet"));
    }
    for decay_seconds in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.19, 5.01] {
        cases.push((1, MixerReverbDef { bypass: true, decay_seconds, ..default }, "InvalidMixerReverbDecay"));
    }
    for (index, reverb, code) in cases {
        let mut invalid = asset.clone();
        invalid.groups[index].reverb = Some(reverb);
        assert_eq!(invalid.save(project).unwrap_err().code, code);
        assert_eq!(fs::read(&path).unwrap(), saved);
        assert_eq!(AudioMixerAsset::from_ron(&ron::to_string(&invalid).unwrap()).unwrap_err().code, code);
    }
}

#[test]
fn mixer_low_pass_round_trip_and_write_protection() {
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let mut asset = AudioMixerAsset::builtin_default();
    let default = MixerLowPassDef::default();
    assert_eq!(default, MixerLowPassDef { cutoff_hz: 5000.0, bypass: false });
    asset.groups[1].reverb = Some(MixerReverbDef { wet: 1.0, decay_seconds: 0.5, ..MixerReverbDef::default() });
    asset.groups[1].low_pass = Some(MixerLowPassDef { cutoff_hz: 20.0, ..default });
    asset.groups[2].low_pass = Some(MixerLowPassDef { cutoff_hz: 20_000.0, bypass: true });
    asset.save(project).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved.matches("low_pass:").count(), 2);
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), asset);
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::Ready(loaded) if loaded == asset));

    let mut cases = vec![(0, default, "InvalidMixerMasterLowPass")];
    for cutoff_hz in [19.9, 20_000.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        cases.push((1, MixerLowPassDef { cutoff_hz, bypass: true }, "InvalidMixerLowPassCutoff"));
    }
    for (index, low_pass, code) in cases {
        let mut invalid = asset.clone();
        invalid.groups[index].low_pass = Some(low_pass);
        assert_eq!(invalid.save(project).unwrap_err().code, code);
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        assert_eq!(AudioMixerAsset::from_ron(&ron::to_string(&invalid).unwrap()).unwrap_err().code, code);
    }
    let future = saved.replace("schema_version: 8", "schema_version: 9");
    fs::write(&path, &future).unwrap();
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::BlockedNewerSchema { version: 9, .. }));
    assert_eq!(asset.save(project).unwrap_err().code, "UnsupportedAudioMixerSchema");
    assert_eq!(fs::read_to_string(&path).unwrap(), future);
}

#[test]
fn cmp05_compressor_archive_versions_and_validation() {
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    let path = root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    assert!(matches!(AudioMixerAsset::load_state(root), AudioMixerLoadState::Legacy));
    assert!(!path.exists());
    let mut asset = AudioMixerAsset::builtin_default();
    let empty = ron::to_string(&asset).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    for version in ["", "schema_version:1,", "schema_version:2,", "schema_version:3,", "schema_version:4,", "schema_version:5,", "schema_version:6,", "schema_version:7,", "schema_version:8,"] {
        let source = empty.replacen("schema_version:8,", version, 1);
        fs::write(&path, &source).unwrap();
        let AudioMixerLoadState::Ready(loaded) = AudioMixerAsset::load_state(root) else { panic!("failed to load {version}"); };
        assert_eq!(loaded, asset);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    let parameters = MixerCompressorDef { threshold_db: -18.25, ratio: 2.75, attack_ms: 10.25, release_ms: 123.5, bypass: true };
    asset.groups[1].low_pass = Some(MixerLowPassDef::default());
    asset.groups[1].reverb = Some(MixerReverbDef::default());
    let v3 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:3,", 1);
    fs::write(&path, &v3).unwrap();
    let AudioMixerLoadState::Ready(legacy) = AudioMixerAsset::load_state(root) else { panic!("failed to load v3"); };
    assert_eq!(legacy, asset);
    assert_eq!(fs::read_to_string(&path).unwrap(), v3);
    asset.groups[1].echo = Some(MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: true });
    let v4 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:4,", 1);
    fs::write(&path, &v4).unwrap();
    let AudioMixerLoadState::Ready(legacy) = AudioMixerAsset::load_state(root) else { panic!("failed to load v4"); };
    assert_eq!(legacy, asset);
    assert_eq!(fs::read_to_string(&path).unwrap(), v4);
    asset.groups[1].compressor = Some(parameters);
    asset.save(root).unwrap();
    let AudioMixerLoadState::Ready(reopened) = AudioMixerAsset::load_state(root) else { panic!("failed to reopen current mixer"); };
    assert_eq!(reopened, asset);
    let good = fs::read_to_string(&path).unwrap();
    assert!(good.contains("schema_version: 8"));
    assert_eq!(good.matches("echo:").count(), 1);
    assert_eq!(good.matches("compressor:").count(), 1);

    let value = ron::to_string(&Some(parameters)).unwrap();
    for version in ["", "schema_version:1,", "schema_version:2,", "schema_version:3,", "schema_version:4,"] {
        for seen in ["None", &value] {
            let legacy = empty.replacen("schema_version:8,", version, 1)
                .replacen("name:\"Music\",", &format!("name:\"Music\",compressor:{seen},"), 1);
            fs::write(&path, legacy).unwrap();
            assert!(read_mixer_ron(root).unwrap_err().message.contains("compressor requires"));
        }
    }
    for (index, compressor, code) in [
        (0, parameters, "InvalidMixerMasterCompressor"),
        (1, MixerCompressorDef { ratio: f32::NAN, ..parameters }, "InvalidMixerCompressor"),
        (1, MixerCompressorDef { threshold_db: -80.1, ..parameters }, "InvalidMixerCompressor"),
        (1, MixerCompressorDef { attack_ms: 0.0, ..parameters }, "InvalidMixerCompressor"),
        (1, MixerCompressorDef { release_ms: f32::INFINITY, ..parameters }, "InvalidMixerCompressor"),
    ] {
        let mut invalid = asset.clone();
        invalid.groups[index].compressor = Some(compressor);
        fs::write(&path, &good).unwrap();
        assert_eq!(invalid.save(root).unwrap_err().code, code);
        assert_eq!(fs::read_to_string(&path).unwrap(), good);
        fs::write(&path, ron::to_string(&invalid).unwrap()).unwrap();
        assert_eq!(read_mixer_ron(root).unwrap_err().code, code);
    }
    fs::write(&path, good.replacen("compressor:", "compressor: None, compressor:", 1)).unwrap();
    assert_eq!(read_mixer_ron(root).unwrap_err().code, "InvalidAudioMixerRon");
}

#[test]
fn mixer_v4_echo_round_trip_and_shared_validation() {
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let mut asset = AudioMixerAsset::builtin_default();
    let default = MixerEchoDef::default();
    assert_eq!(default, MixerEchoDef { delay_ms: 250.0, feedback: 0.35, wet: 0.25, bypass: false });
    asset.groups[1].low_pass = Some(MixerLowPassDef { cutoff_hz: 1234.5, bypass: true });
    asset.groups[1].reverb = Some(MixerReverbDef { bypass: true, wet: 0.75, decay_seconds: 2.5 });
    asset.groups[1].echo = Some(MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: true });
    asset.groups[2].echo = Some(MixerEchoDef { delay_ms: 1.0, feedback: 0.0, wet: 0.0, bypass: false });
    asset.groups[3].echo = Some(MixerEchoDef { delay_ms: 2000.0, feedback: 0.95, wet: 1.0, bypass: false });
    asset.save(project).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("schema_version: 8"));
    let v4 = saved.replacen("schema_version: 8", "schema_version: 4", 1);
    assert_eq!(AudioMixerAsset::from_ron(&v4).unwrap(), asset);
    assert_eq!(saved.matches("echo:").count(), 3);
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), asset);
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::Ready(loaded) if loaded == asset));

    let bypassed = MixerEchoDef { bypass: true, ..default };
    let mut cases = vec![(0, bypassed, "InvalidMixerMasterEcho")];
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        cases.push((1, MixerEchoDef { delay_ms: value, ..bypassed }, "InvalidMixerEchoDelay"));
        cases.push((1, MixerEchoDef { feedback: value, ..bypassed }, "InvalidMixerEchoFeedback"));
        cases.push((1, MixerEchoDef { wet: value, ..bypassed }, "InvalidMixerEchoWet"));
    }
    for delay_ms in [0.9, 2000.1] { cases.push((1, MixerEchoDef { delay_ms, ..bypassed }, "InvalidMixerEchoDelay")); }
    for feedback in [-0.001, 0.951] { cases.push((1, MixerEchoDef { feedback, ..bypassed }, "InvalidMixerEchoFeedback")); }
    for wet in [-0.001, 1.001] { cases.push((1, MixerEchoDef { wet, ..bypassed }, "InvalidMixerEchoWet")); }
    for (index, echo, code) in cases {
        let mut invalid = asset.clone();
        invalid.groups[index].echo = Some(echo);
        assert_eq!(invalid.save(project).unwrap_err().code, code);
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        assert_eq!(AudioMixerAsset::from_ron(&ron::to_string(&invalid).unwrap()).unwrap_err().code, code);
    }
}

fn add_chain(mixer: &mut AudioMixerAsset, depth: usize) {
    let mut parent = MixerGroupId::SFX;
    for n in 2..=depth as u8 {
        let id = custom_id(n);
        mixer.groups.push(group(id, &format!("Chain{n}"), parent));
        parent = id;
    }
}

fn validation_order() {
    type Gate = (&'static str, fn(&mut AudioMixerAsset));
    let gates: [Gate; 16] = [
        ("UnsupportedAudioMixerSchema", |m| m.schema_version = 0),
        ("InvalidMixerGroupCount", |m| {
            for i in m.groups.len()..=MAX_MIXER_GROUPS {
                m.groups.push(group(custom_id(i as u8), &format!("Extra{i}"), MixerGroupId::MASTER));
            }
        }),
        ("InvalidMixerGroupId", |m| m.groups[4].id = m.groups[5].id),
        ("MissingBuiltinMixerGroup", |m| m.groups[3].id = custom_id(90)),
        ("InvalidMixerMaster", |m| m.groups[0].name = "Main".into()),
        ("MissingMixerOutput", |m| m.groups[1].output = None),
        ("InvalidMixerGroupName", |m| m.groups[1].name = " Music".into()),
        ("InvalidMixerGroupVolume", |m| m.groups[1].volume = f32::NAN),
        ("MixerSelfLoop", |m| m.groups[4].output = Some(m.groups[4].id)),
        ("DanglingOutputTarget", |m| m.groups[1].output = Some(custom_id(100))),
        ("CycleDetected", |m| {
            m.groups[4].output = Some(m.groups[5].id);
            m.groups[5].output = Some(m.groups[4].id);
        }),
        ("MixerDepthExceeded", |m| add_chain(m, 9)),
        ("DuplicateMixerGroupName", |m| m.groups[1].name = "sFx".into()),
        ("InvalidMixerSnapshotCount", |m| {
            for i in 1..=MAX_MIXER_SNAPSHOTS as u8 {
                m.snapshots.push(MixerSnapshotDef { id: MixerSnapshotId(custom_id(i).0), name: format!("Extra{i}"), overrides: BTreeMap::new() });
            }
        }),
        ("InvalidMixerSnapshotName", |m| m.snapshots[0].name = "default".into()),
        ("UnknownMixerOverrideGroup", |m| {
            m.snapshots[0].overrides.insert(custom_id(100), MixerGroupOverride { volume: 1.0, muted: None });
        }),
    ];
    let mut base = AudioMixerAsset::builtin_default();
    base.groups.push(group(custom_id(80), "A", MixerGroupId::MUSIC));
    base.groups.push(group(custom_id(81), "B", MixerGroupId::MUSIC));
    for (i, (code, change)) in gates.iter().enumerate() {
        let mut invalid = base.clone();
        change(&mut invalid);
        assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, *code, "gate {}", i + 1);
        if let Some((_, later)) = gates.get(i + 1) {
            let mut both = base.clone();
            later(&mut both);
            change(&mut both);
            assert_eq!(validate_mixer_graph(&both).unwrap_err().code, *code, "precedence at gate {}", i + 1);
        }
    }

    let mut invalid = base.clone();
    invalid.groups[4].id = MixerGroupId::default();
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "InvalidMixerGroupId");
    for name in ["", "weapons/laser", "weapons\\laser", "weapons\nlaser", &"声".repeat(22)] {
        invalid = base.clone();
        invalid.groups[4].name = name.into();
        assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "InvalidMixerGroupName");
    }
    invalid = base.clone();
    invalid.default_snapshot = MixerSnapshotId::default();
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "DanglingDefaultMixerSnapshot");
    invalid.snapshots.clear();
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "InvalidMixerSnapshotCount");
    invalid.snapshots.push(MixerSnapshotDef { id: MixerSnapshotId(custom_id(1).0), name: "New".into(), overrides: BTreeMap::new() });
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "MissingDefaultMixerSnapshot");
    invalid = base.clone();
    invalid.snapshots.push(MixerSnapshotDef { id: MixerSnapshotId(custom_id(1).0), name: "Default".into(), overrides: BTreeMap::new() });
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "DuplicateMixerSnapshotName");
    invalid = base;
    invalid.snapshots[0].overrides.insert(MixerGroupId::MASTER, MixerGroupOverride { volume: f32::INFINITY, muted: Some(true) });
    assert_eq!(validate_mixer_graph(&invalid).unwrap_err().code, "InvalidMixerOverrideVolume");
}

fn depth_and_order() {
    let mut mixer = AudioMixerAsset::builtin_default();
    add_chain(&mut mixer, 8);
    mixer.groups.push(group(custom_id(90), "Music", MixerGroupId::SFX));
    let order = mixer.topological_order().unwrap();
    assert_eq!(order[0], MixerGroupId::MASTER);
    assert_eq!(order.last(), Some(&custom_id(8)));
    for (position, id) in order.iter().enumerate() {
        let node = mixer.groups.iter().find(|g| &g.id == id).unwrap();
        if let Some(parent) = node.output { assert!(order[..position].contains(&parent)); }
    }
    mixer.groups.reverse();
    assert_eq!(mixer.topological_order().unwrap(), order);
}

fn disk_round_trip_and_protection(project: &Path) {
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    assert!(read_mixer_ron(project).unwrap().is_none());
    let state = AudioMixerAsset::load_state(project);
    assert!(matches!(state, AudioMixerLoadState::Legacy));
    let (mut mixer, diagnostic) = state.for_runtime();
    assert_eq!(mixer, AudioMixerAsset::builtin_default());
    assert!(diagnostic.is_none());
    assert_eq!(fs::read_dir(project).unwrap().count(), 0);

    mixer.save(project).unwrap();
    let first = read_mixer_ron(project).unwrap().unwrap();
    assert_eq!(AudioMixerAsset::from_ron(&first).unwrap(), mixer);
    mixer.groups[1].volume = 0.25;
    mixer.save(project).unwrap();
    let second = read_mixer_ron(project).unwrap().unwrap();
    assert_ne!(first, second);
    assert_eq!(AudioMixerAsset::from_ron(&second).unwrap(), mixer);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    let exact = format!("\u{feff}// Retain authored formatting\r\n{second}\r\n");
    fs::write(&path, &exact).unwrap();
    assert_eq!(read_mixer_ron(project).unwrap().as_deref(), Some(exact.as_str()));
    assert!(matches!(AudioMixerAsset::load_state(project), AudioMixerLoadState::Ready(asset) if asset == mixer));
    assert_eq!(fs::read(&path).unwrap(), exact.as_bytes());

    let mut cyclic = mixer.clone();
    cyclic.groups[1].output = Some(MixerGroupId::SFX);
    cyclic.groups[2].output = Some(MixerGroupId::MUSIC);
    let cycle = ron::to_string(&cyclic).unwrap();
    let invalid_sources: [(&[u8], &str, Option<u32>); 5] = [
        (b"(groups: [", "InvalidAudioMixerRon", None),
        (b"\xff", "InvalidAudioMixerRon", None),
        (cycle.as_bytes(), "CycleDetected", None),
        (b"(schema_version: 0, groups: [])", "UnsupportedAudioMixerSchema", None),
        (b"(groups: FutureGroups(1, 2), schema_version: 42)", "UnsupportedAudioMixerSchema", Some(42)),
    ];
    for (bytes, code, version) in invalid_sources {
        fs::write(&path, bytes).unwrap();
        let state = AudioMixerAsset::load_state(project);
        match (&state, version) {
            (AudioMixerLoadState::BlockedNewerSchema { version: actual, .. }, Some(expected)) => assert_eq!(*actual, expected),
            (AudioMixerLoadState::BlockedCorruptFile(_), None) => {}
            _ => panic!("unexpected disk state {state:?}"),
        }
        let (fallback, diagnostic) = state.for_runtime();
        assert_eq!(fallback, AudioMixerAsset::builtin_default());
        let (packed_fallback, packed_diagnostic) = AudioMixerAsset::load_state_from_ron(&path, bytes).for_runtime();
        assert_eq!(packed_fallback, fallback);
        for error in [diagnostic.unwrap(), packed_diagnostic.unwrap(), read_mixer_ron(project).unwrap_err(), mixer.save(project).unwrap_err()] {
            assert_eq!(error.code, code);
            assert_eq!(error.path.as_deref(), Some(path.as_path()));
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn processing_schema_round_trip_and_graph_validation() {
    let mut legacy = AudioMixerAsset::builtin_default();
    legacy.groups[1].low_pass = Some(MixerLowPassDef::default());
    legacy.groups[2].compressor = Some(MixerCompressorDef::default());
    let legacy_ron = ron::to_string(&legacy).unwrap().replacen("schema_version:8,", "schema_version:5,", 1);
    assert!(!legacy_ron.contains("processing"));
    assert_eq!(AudioMixerAsset::from_ron(&legacy_ron).unwrap(), legacy);

    let mut asset = legacy;
    let duck = MixerDuckingDef::new(MixerGroupId::MUSIC);
    let mut eq = MixerEqDef::default();
    eq.bands[0].gain_db = 5.5;
    let settings = MixerProcessingDef { high_pass: Some(MixerFilterDef::default()), band_pass: Some(MixerFilterDef::default()), eq: Some(eq), ducking: Some(duck) };
    asset.groups[2].processing = settings;
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    asset.save(stage.path()).unwrap();
    let path = stage.path().join(PROJECT_AUDIO_MIXER_REL_PATH);
    let saved = fs::read_to_string(&path).unwrap();
    assert!(matches!(AudioMixerAsset::load_state(stage.path()), AudioMixerLoadState::Ready(loaded) if loaded == asset));
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), asset);

    let wrong_version = saved.replacen("schema_version: 8", "schema_version: 5", 1);
    assert!(AudioMixerAsset::from_ron(&wrong_version).unwrap_err().message.contains("processing requires audio mixer schema version 6"));
    for source in [MixerGroupId::MASTER, MixerGroupId::SFX, MixerGroupId::default()] {
        asset.groups[2].processing.ducking = Some(MixerDuckingDef { source, ..duck });
        assert_eq!(asset.save(stage.path()).unwrap_err().code, "InvalidMixerDuckingSource");
    }
    asset.groups[2].processing = settings;
    asset.groups[0].processing = settings;
    assert_eq!(asset.save(stage.path()).unwrap_err().code, "InvalidMixerMasterProcessing");
    asset.groups[0].processing = MixerProcessingDef::default();
    asset.groups[2].processing.band_pass.as_mut().unwrap().q = f32::NAN;
    assert_eq!(asset.save(stage.path()).unwrap_err().code, "InvalidMixerProcessing");
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}

#[test]
fn mixer_insert_order_ron_preserves_legacy_and_rejects_invalid_chains() {
    use MixerInsert::*;
    let mut asset = AudioMixerAsset::builtin_default();
    let group = &mut asset.groups[1];
    group.processing.high_pass = Some(MixerFilterDef::default());
    group.echo = Some(MixerEchoDef { bypass: true, ..Default::default() });
    group.compressor = Some(MixerCompressorDef::default());
    let old = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:6,", 1);
    assert!(!old.contains("insert_order"));
    let legacy = AudioMixerAsset::from_ron(&old).unwrap();
    assert_eq!(legacy, asset);
    assert_eq!(legacy.groups[1].ordered_inserts(), [HighPass, Echo, Compressor]);

    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    asset.groups[1].insert_order = Some(vec![Compressor, Echo, HighPass]);
    asset.save(stage.path()).unwrap();
    let archived = fs::read_to_string(stage.path().join(PROJECT_AUDIO_MIXER_REL_PATH)).unwrap();
    assert_eq!(AudioMixerAsset::from_ron(&archived).unwrap(), asset);
    assert!(AudioMixerAsset::from_ron(&archived.replacen("schema_version: 8", "schema_version: 6", 1)).unwrap_err().message.contains("insert_order requires"));

    for order in [vec![], vec![HighPass, Echo], vec![HighPass, Echo, Echo], vec![HighPass, Echo, Reverb], vec![HighPass, Echo, Compressor, Eq]] {
        asset.groups[1].insert_order = Some(order);
        assert_eq!(asset.save(stage.path()).unwrap_err().code, "InvalidMixerInsertOrder");
        assert_eq!(AudioMixerAsset::from_ron(&ron::to_string(&asset).unwrap()).unwrap_err().code, "InvalidMixerInsertOrder");
    }
    assert_eq!(fs::read_to_string(stage.path().join(PROJECT_AUDIO_MIXER_REL_PATH)).unwrap(), archived);
}

#[test]
fn mixer_sends_schema_v8_round_trip_and_cycle_validation() {
    let mut asset = AudioMixerAsset::builtin_default();
    let v7 = ron::to_string(&asset).unwrap().replacen("schema_version:8,", "schema_version:7,", 1);
    assert!(!v7.contains("sends"));
    let legacy = AudioMixerAsset::from_ron(&v7).unwrap();
    assert_eq!(legacy, asset);
    assert!(legacy.groups.iter().all(|g| g.sends.is_empty()));

    let reverb_bus = custom_id(50);
    let delay_bus = custom_id(51);
    let sfx_child = custom_id(52);
    asset.groups.push(group(reverb_bus, "ReverbReturn", MixerGroupId::MASTER));
    asset.groups.push(group(delay_bus, "DelayReturn", MixerGroupId::MASTER));
    asset.groups.push(group(sfx_child, "Footsteps", MixerGroupId::SFX));
    asset.groups[2].sends.push(MixerSendDef { target: reverb_bus, level: 0.75, pre_fader: false });
    asset.groups[2].sends.push(MixerSendDef { target: delay_bus, level: 0.25, pre_fader: true });
    asset.groups[4].reverb = Some(MixerReverbDef::default());

    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    asset.save(stage.path()).unwrap();
    let saved = fs::read_to_string(stage.path().join(PROJECT_AUDIO_MIXER_REL_PATH)).unwrap();
    assert!(saved.contains("schema_version: 8") && saved.contains("sends:"));
    assert_eq!(AudioMixerAsset::from_ron(&saved).unwrap(), asset);

    // Reject v7 or earlier assets carrying sends (even empty vec).
    let v7_with_sends = saved.replacen("schema_version: 8", "schema_version: 7", 1);
    assert!(AudioMixerAsset::from_ron(&v7_with_sends).unwrap_err().message.contains("sends requires audio mixer schema version 8"));
    let v7_empty_sends = v7.replacen("name:\"Music\",", "name:\"Music\",sends:[],", 1);
    assert!(AudioMixerAsset::from_ron(&v7_empty_sends).unwrap_err().message.contains("sends requires audio mixer schema version 8"));

    // Master cannot have sends.
    let mut bad = asset.clone();
    bad.groups[0].sends.push(MixerSendDef::new(reverb_bus));
    assert_eq!(validate_mixer_graph(&bad).unwrap_err().code, "InvalidMixerMasterSends");

    // Self, Master, and dangling targets rejected.
    for target in [MixerGroupId::SFX, MixerGroupId::MASTER, custom_id(99)] {
        let mut bad = asset.clone();
        bad.groups[2].sends = vec![MixerSendDef::new(target)];
        assert_eq!(validate_mixer_graph(&bad).unwrap_err().code, "InvalidMixerSendTarget");
    }

    // Invalid levels rejected.
    for level in [-0.01, 2.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut bad = asset.clone();
        bad.groups[2].sends = vec![MixerSendDef { target: reverb_bus, level, pre_fader: false }];
        assert_eq!(validate_mixer_graph(&bad).unwrap_err().code, "InvalidMixerSendLevel");
    }

    // Duplicate target rejected.
    let mut bad = asset.clone();
    bad.groups[2].sends = vec![MixerSendDef::new(reverb_bus), MixerSendDef::new(reverb_bus)];
    assert_eq!(validate_mixer_graph(&bad).unwrap_err().code, "DuplicateMixerSendTarget");

    // Max 8 sends per group enforced.
    let mut many = AudioMixerAsset::builtin_default();
    for idx in 0..=MAX_MIXER_SENDS_PER_GROUP {
        let target = custom_id(100 + idx as u8);
        many.groups.push(group(target, &format!("Bus{idx}"), MixerGroupId::MASTER));
        many.groups[2].sends.push(MixerSendDef::new(target));
    }
    assert_eq!(validate_mixer_graph(&many).unwrap_err().code, "InvalidMixerSendCount");
    many.groups[2].sends.pop();
    validate_mixer_graph(&many).unwrap();

    // Direct send cycle (ReverbReturn -> Sfx -> ReverbReturn) rejected.
    let mut cycle = asset.clone();
    cycle.groups[4].sends.push(MixerSendDef::new(MixerGroupId::SFX));
    assert_eq!(validate_mixer_graph(&cycle).unwrap_err().code, "MixerSendCycle");

    // Combined output + send cycle (Sfx -> Footsteps via send, Footsteps -> Sfx via output) rejected.
    let mut combined = asset.clone();
    combined.groups[2].sends = vec![MixerSendDef::new(sfx_child)];
    assert_eq!(validate_mixer_graph(&combined).unwrap_err().code, "MixerSendCycle");

    // Indirect 3-node send cycle (Sfx -> ReverbReturn -> DelayReturn -> Sfx) rejected.
    let mut tri = asset;
    tri.groups[2].sends = vec![MixerSendDef::new(reverb_bus)];
    tri.groups[4].sends = vec![MixerSendDef::new(delay_bus)];
    tri.groups[5].sends = vec![MixerSendDef::new(MixerGroupId::SFX)];
    assert_eq!(validate_mixer_graph(&tri).unwrap_err().code, "MixerSendCycle");
}
