use super::*;
use sha2::{Digest, Sha256};

fn tone(frames: u32) -> Vec<u8> {
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(frames * 2 + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend_from_slice(&8000_u32.to_le_bytes());
    wav.extend_from_slice(&16000_u32.to_le_bytes());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend_from_slice(&(frames * 2).to_le_bytes());
    for i in 0..frames {
        wav.extend_from_slice(&(if i % 16 < 8 { 8192_i16 } else { -8192_i16 }).to_le_bytes());
    }
    wav
}

#[test]
fn generated_effects_verify_uuid_before_publishing_and_keep_one_native_clip() {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let digest = Sha256::digest(fs::read(root.join("assets/Menu.prefab")).unwrap());
    let path = "assets/hit.wav";
    let uuid = "40943245-4ad6-4ac2-a5a4-cdbfdd442301";
    let original = tone(400);
    fs::write(root.join(path), &original).unwrap();
    let metadata = json!({"importer":"audio-clip","uuid":uuid}).to_string();
    fs::write(root.join("assets/hit.wav.meta"), &metadata).unwrap();
    let file = temp.path().join("sound.json");
    let mut args = args(&root, &out, "assets/Menu.prefab");
    args.extend(["--import-port".into(), file.clone().into_os_string()]);
    let clip = json!({"path":path,"uuid":uuid,"volume":0.25});
    let write = |second: Value| {
        let data = json!({"document":"assets/Menu.prefab","sourceSha256":format!("{digest:x}"),
        "generatedUi":[{"ownerComponent":3,"nodes":[
            {"key":401,"name":"sound A","rect":{},"audioClip":clip},
            {"key":402,"name":"sound B","rect":{},"audioClip":second}
        ]}]});
        fs::write(&file, data.to_string()).unwrap();
    };
    for (name, value) in [
        ("path", json!("assets/wrong.wav")),
        ("uuid", json!("40943245-4ad6-4ac2-a5a4-cdbfdd442302")),
        ("volume", json!(1.5)),
        ("path", json!("assets/../hit.wav")),
    ] {
        let mut bad = clip.clone();
        bad[name] = value;
        write(bad);
        assert!(import(&args).is_err());
        assert!(!out.exists());
    }
    write(json!({"path":path,"uuid":uuid}));
    import(&args).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let audio = |name: &str| {
        scene
            .entities
            .iter()
            .find(|e| e.name == name)
            .unwrap()
            .audio_source
            .as_ref()
            .unwrap()
    };
    let (first, second) = (audio("sound A"), audio("sound B"));
    assert!(!first.play_on_awake && !first.looping && !first.spatial);
    assert_eq!((first.volume, second.volume), (0.25, 1.0));
    assert_eq!(first.clip, second.clip);
    let me_audio::AudioClipRef::Asset { guid, path: rel } = &first.clip else {
        panic!("Missing audio asset");
    };
    assert_eq!(guid.to_string(), uuid);
    assert_eq!(fs::read(out.join(rel)).unwrap(), original);
    let index = me_asset::AudioAssetIndex::scan(&out).unwrap();
    assert_eq!(index.resolve(*guid, rel).unwrap().relative, *rel);
    assert_eq!(
        index.resolve(*guid, rel).unwrap().settings.load_type,
        me_asset::AudioLoadType::DecompressOnLoad
    );
    assert_eq!(fs::read(root.join(path)).unwrap(), original);
    assert_eq!(
        fs::read_to_string(root.join("assets/hit.wav.meta")).unwrap(),
        metadata
    );
}

#[test]
fn generated_music_keeps_source_identity_and_streams_without_preload() {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let digest = Sha256::digest(fs::read(root.join("assets/Menu.prefab")).unwrap());
    let uuid = "40943245-4ad6-4ac2-a5a4-cdbfdd442304";
    let original = tone(8000 * 60 + 1);
    fs::write(root.join("assets/music.wav"), &original).unwrap();
    let meta = json!({"importer":"audio-clip","uuid":uuid});
    fs::write(root.join("assets/music.wav.meta"), meta.to_string()).unwrap();
    let file = temp.path().join("music.json");
    let port = json!({"document":"assets/Menu.prefab","sourceSha256":format!("{digest:x}"),
    "generatedUi":[{"ownerComponent":3,"nodes":[
        {"key":402,"name":"Music","rect":{},"audioClip":{"path":"assets/music.wav","uuid":uuid}}
    ]}]});
    fs::write(&file, port.to_string()).unwrap();
    let mut args = args(&root, &out, "assets/Menu.prefab");
    args.extend(["--import-port".into(), file.into_os_string()]);
    import(&args).unwrap();
    let index = me_asset::AudioAssetIndex::scan(&out).unwrap();
    let track = index.resolve(uuid.parse().unwrap(), "").unwrap();
    assert_eq!(track.settings.load_type, me_asset::AudioLoadType::Streaming);
    assert!(!track.settings.preload_audio_data);
    assert_eq!(fs::read(&track.path).unwrap(), original);
    assert_eq!(fs::read(root.join("assets/music.wav")).unwrap(), original);
}
