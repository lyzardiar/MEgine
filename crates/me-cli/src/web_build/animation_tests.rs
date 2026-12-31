use super::{WebBuildError, run_with_bindings};
use crate::toolchain_check::{BINDINGS_JS, BINDINGS_WASM};
use me_anim::{anim2d::{ClipRef, ControllerRef}, controller::{AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorTransition, BlendTree1D, BlendTreeChild1D, OverrideLayer2D}};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_platform::{MemoryMount, Vfs};
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D}, save_scene_ron};
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}, sync::Arc};
mod cartesian;

const STARTUP: &str = "assets/scenes/Main.mscene.ron";
const CONTROLLER: &str = "assets/motions/Main.controller.ron";
const DIRECT: &str = "assets/scenes/Direct.anim2d.ron";
const ENTRY: &str = "assets/motions/Entry.anim2d.ron";
const INDIRECT: &str = "assets/motions/Indirect.anim2d.ron";
const GLOBAL: &str = "assets/motions/Any.anim2d.ron";
const DORMANT: &str = "assets/scenes/Dormant.anim2d.ron";
const UNUSED_CONTROLLER: &str = "assets/scenes/Unused.controller.ron";
const DIRECT_SPRITE: &str = "assets/frames/Direct.png";
const INDIRECT_SPRITE: &str = "assets/frames/Indirect.png";
const DORMANT_SPRITE: &str = "assets/scenes/Dormant.png";
const RECEIVER: &str = "assets/scripting/Receiver.mjs";
const REQUIRED: [&str; 8] = [CONTROLLER, DIRECT, ENTRY, INDIRECT, GLOBAL, DIRECT_SPRITE, INDIRECT_SPRITE, RECEIVER];

struct Fixture {
    stage: StagingDir,
    project: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/animation-clip-events");
        fs::create_dir_all(&base).unwrap();
        let stage = StagingDir::new(&base).unwrap();
        let project = stage.path().join("event project");
        for folder in ["assets/scenes", "assets/frames", "assets/motions", "assets/scripting"] {
            fs::create_dir_all(project.join(folder)).unwrap();
        }
        let fixture = Self { stage, project };
        let direct = fixture.clip(DIRECT, Some(DIRECT_SPRITE), r#", events: [(tick: 0, slot: 41, function: "onUnbound", param: Bool(true)), (tick: 61, function: "")]"#);
        let entry = fixture.clip(ENTRY, None, "");
        let mut indirect = fixture.clip(INDIRECT, Some(INDIRECT_SPRITE), r#", events: [(tick: 0, function: "onIndirect", param: String("原字节"))]"#);
        indirect.path = "assets/motions/OldIndirect.anim2d.ron".into();
        let global = fixture.clip(GLOBAL, None, r#", events: [(tick: 0, function: "onGlobal", param: Float(0.75))]"#);
        let dormant = fixture.clip(DORMANT, Some(DORMANT_SPRITE), "");
        fixture.asset(UNUSED_CONTROLLER, "unreachable controller intentionally malformed", ImporterKind::AnimatorController);
        let mut controller = AnimatorController::default();
        let prototype = controller.states[0].clone();
        controller.default_state = "Entry".into();
        controller.current_state = "Entry".into();
        let missing = ClipRef { guid: AssetGuid::from_hash(b"missing, unreachable clip"), path: "assets/motions/UnusedMissing.anim2d.ron".into() };
        controller.states = [("Entry", entry), ("Indirect", indirect), ("Global", global), ("Dormant", dormant), ("UnusedMissing", missing)]
            .into_iter().map(|(name, clip)| {
                let mut state = prototype.clone();
                state.name = name.into();
                state.motion_2d = Some(clip);
                state
            }).collect();
        controller.transitions = [("Entry", "Indirect"), ("Any State", "Global")].into_iter().map(|(from_state, to_state)| {
            ron::from_str::<AnimatorTransition>(&format!(
                r#"(from_state: "{from_state}", to_state: "{to_state}", duration: 0.0, has_exit_time: false, exit_time: 0.0, condition: None)"#,
            )).unwrap()
        }).collect();
        let controller = fixture.asset(CONTROLLER, &ron::to_string(&controller).unwrap(), ImporterKind::AnimatorController);
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version: 12, name: "Payload", entities: [(
            stable_id: 1, name: "Timeline", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        let mut animator = scene.entities[0].clone();
        animator.stable_id = 2;
        animator.name = "Animator".into();
        animator.animation_player_2d = Some(SerializedAnimationPlayer2D {
            driver: AnimationDriver2D::Animator(ControllerRef { guid: controller, path: CONTROLLER.into() }), ..Default::default()
        });
        scene.entities[0].animation_player_2d = Some(SerializedAnimationPlayer2D { driver: AnimationDriver2D::Timeline(direct), ..Default::default() });
        let receiver = fixture.asset(RECEIVER, "export default { onIndirect() {} };", ImporterKind::Script);
        animator.scripts.push(me_script::ScriptSlot { slot_id: 1, script_guid: Some(receiver), script_path: RECEIVER.into(), ..Default::default() });
        animator.animation_player_2d.as_mut().unwrap().bindings.push(SerializedAnimationBinding2D { slot: 0, target: AnimationTarget2D::Entity(2) });
        scene.entities.push(animator);
        let scene_file = fixture.project.join(STARTUP);
        save_scene_ron(&scene_file, &scene).unwrap();
        let guid = fixture.sidecar(STARTUP, ImporterKind::Scene);
        let guid = ron::to_string(&guid).unwrap();
        let disabled_guid = ron::to_string(&AssetGuid::from_hash(b"disabled scene missing from the fixture")).unwrap();
        fs::write(fixture.project.join(me_project::PROJECT_FILE), format!(
            r#"(name: "Anim2D payload", engine_version: "2.0.0-alpha.0", startup_scene: "{STARTUP}",
                scenes: Some([(guid: {guid}, path: "{STARTUP}"), (guid: {disabled_guid}, path: "assets/scenes/not-installed.mscene.ron", enabled: false)]))"#,
        )).unwrap();
        fixture
    }

    fn sidecar(&self, path: &str, importer: ImporterKind) -> AssetGuid {
        let source = self.project.join(path);
        let meta = AssetMeta::for_path(path, importer);
        meta.write(&source).unwrap();
        let sidecar = AssetMeta::sidecar_path(&source);
        let original = fs::read_to_string(&sidecar).unwrap();
        fs::write(sidecar, format!("{original}\n// preserve author sidecar\n")).unwrap();
        meta.guid
    }

    fn asset(&self, path: &str, contents: &str, importer: ImporterKind) -> AssetGuid {
        fs::write(self.project.join(path), format!("// preserve author formatting\n{contents}\n")).unwrap();
        self.sidecar(path, importer)
    }

    fn clip(&self, path: &str, frame: Option<&str>, events: &str) -> ClipRef {
        let track = frame.map(|frame| {
            image::RgbaImage::from_pixel(4, 4, image::Rgba([80, 120, 220, 255])).save(self.project.join(frame)).unwrap();
            let guid = ron::to_string(&self.sidecar(frame, ImporterKind::Sprite)).unwrap();
            format!(r#"(slot: 1, kind: SpriteFrame(keys: [(tick: 0, value: (sprite_guid: {guid}, sprite_path: "{frame}"))]))"#)
        }).unwrap_or_default();
        let guid = self.asset(path, &format!(r#"(version: 1, tracks: [{track}]{events})"#), ImporterKind::Animation2DClip);
        ClipRef { guid, path: path.into() }
    }

}

#[derive(Deserialize)]
struct IndexedFiles { files: Vec<IndexedFile>, startup_scene: String, sprite_payload: BTreeMap<String, String> }

#[derive(Deserialize)]
struct IndexedFile { path: String, bytes: u64, blake3: String, required: bool, vfs: bool }

fn files(assets: impl IntoIterator<Item = &'static str>) -> BTreeSet<String> {
    assets.into_iter().flat_map(|path| [path.to_owned(), format!("{path}.meta")]).collect()
}

fn staged_bindings(stage: &Path) -> Result<(), WebBuildError> {
    fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
    fs::write(stage.join(BINDINGS_WASM), b"\\0asm\\x01\\0\\0\\0").map_err(WebBuildError::io)?;
    fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)?;
    Ok(())
}

fn args(fixture: &Fixture, output: &Path) -> Vec<String> {
    vec![fixture.project.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(),
        "--out".into(), output.to_string_lossy().into_owned(), "--debug".into()]
}

#[cfg(feature = "ktx2")]
#[test]
#[ignore = "requires ME_BASISU_BIN pointing to a Basis Universal encoder"]
fn basisu_stages_web_and_android_sprite_payloads() {
    use crate::android_payload::AndroidPayload;
    use me_asset::{KTX2_IDENTIFIER, Ktx2Target, transcode_ktx2};
    assert!(std::env::var_os("ME_BASISU_BIN").is_some());
    let fixture = Fixture::new();
    let project = fixture.project.canonicalize().unwrap();
    let normal = "assets/frames/Direct_normal.png";
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 255, 255])).save(project.join(normal)).unwrap();
    let mut normal_meta = AssetMeta::for_path(normal, ImporterKind::Sprite);
    normal_meta.sprite.srgb = false;
    normal_meta.write(&project.join(normal)).unwrap();
    let direct = project.join(DIRECT_SPRITE);
    let mut direct_meta = AssetMeta::read(&direct, DIRECT_SPRITE, ImporterKind::Sprite).unwrap();
    direct_meta.sprite.normal_map_guid = Some(normal_meta.guid);
    direct_meta.sprite.normal_map_path = normal.into();
    direct_meta.write(&direct).unwrap();

    let web = fixture.stage.path().join("ktx2-web");
    super::run_with_features(&args(&fixture, &web), |_, features| {
        assert!(features.iter().any(|feature| feature == "ktx2"));
        Ok(staged_bindings)
    }).unwrap();
    let android = fixture.stage.path().join("ktx2-android");
    fs::create_dir(&android).unwrap();
    let cache = crate::web_cook::raw_cache_root(&project, "AndroidCache").unwrap();
    AndroidPayload::preflight(&project, Some(Path::new(STARTUP)), None).unwrap().stage(&project, &android, cache).unwrap();

    let web_manifest: IndexedFiles = serde_json::from_slice(&fs::read(web.join("mengine-web-manifest.json")).unwrap()).unwrap();
    #[derive(Deserialize)]
    struct AndroidManifest { texture_payload: BTreeMap<String, String> }
    let android_manifest: AndroidManifest = ron::from_str(&fs::read_to_string(android.join("build-manifest.ron")).unwrap()).unwrap();
    let expected = &web_manifest.sprite_payload[DIRECT_SPRITE];
    assert_eq!(expected, &android_manifest.texture_payload[DIRECT_SPRITE]);
    let indexed = web_manifest.files.iter().find(|file| file.path == *expected).unwrap();
    assert!(indexed.vfs && indexed.required);
    for (output, payload) in [(&web, &web_manifest.sprite_payload), (&android, &android_manifest.texture_payload)] {
        assert!(payload[DIRECT_SPRITE].ends_with(".ktx2"));
        let bytes = fs::read(output.join(&payload[DIRECT_SPRITE])).unwrap();
        assert!(bytes.starts_with(KTX2_IDENTIFIER));
        assert_eq!(blake3::hash(&bytes).to_hex().as_str(), indexed.blake3);
        let texture = transcode_ktx2(&bytes, Ktx2Target::Rgba8, 4).unwrap();
        assert_eq!((texture.width, texture.height, texture.mips.len()), (4, 4, 1));
        assert_eq!(fs::read(output.join(DIRECT_SPRITE)).unwrap(), fs::read(&direct).unwrap());
        assert!(payload[normal].ends_with(".mcook"));
    }
}

#[path = "single_tests.rs"]
mod single_tests;

#[test]
fn web_audio_mixer_is_required_vfs_content_from_preflight() {
    use me_project::audio_mixer::AudioMixerAsset;

    let fixture = Fixture::new();
    let relative = "ProjectSettings/AudioMixer.ron";
    let source = fixture.project.join(relative);
    let original = format!("// original mixer\n{}\n", ron::to_string(&AudioMixerAsset::builtin_default()).unwrap());
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, &original).unwrap();
    let output = fixture.stage.path().join("mixer-output");
    run_with_bindings(&args(&fixture, &output), |_| {
        fs::write(&source, "(").unwrap();
        Ok(staged_bindings)
    }).unwrap();
    let index: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let file = index.files.iter().find(|file| file.path == relative).unwrap();
    assert!(file.required && file.vfs);
    assert_eq!(file.blake3, blake3::hash(original.as_bytes()).to_hex().as_str());
    assert_eq!(fs::read(output.join(relative)).unwrap(), original.as_bytes());
}

#[test]
fn web_audio_packages_guid_resolved_wav_and_mixer_snapshot() {
    use me_audio::AudioClipRef;
    use me_project::{audio_mixer::{AudioMixerAsset, MixerGroupId, MixerGroupOverride}, web_bundle::audio::{WEB_AUDIO_PACK, WebAudioPack}};
    let fixture = Fixture::new();
    let source = "assets/motions/Track.wav";
    let wave = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\xff\x3f";
    fs::write(fixture.project.join(source), wave).unwrap();
    let guid = fixture.sidecar(source, ImporterKind::Audio);
    let unused = "assets/motions/Unreferenced.wav";
    fs::write(fixture.project.join(unused), b"intentionally invalid and unused").unwrap();
    let unused_guid = fixture.sidecar(unused, ImporterKind::Audio);
    let scene_path = fixture.project.join(STARTUP);
    let mut scene: SceneAsset = ron::from_str(&fs::read_to_string(&scene_path).unwrap()).unwrap();
    scene.entities[0].audio_source = Some(me_scene::SerializedAudioSource { clip: AudioClipRef::Asset { guid, path: "assets/motions/OldName.wav".into() }, ..Default::default() });
    save_scene_ron(&scene_path, &scene).unwrap();
    let mut mixer = AudioMixerAsset::builtin_default();
    mixer.snapshots[0].overrides.insert(MixerGroupId::SFX, MixerGroupOverride { volume: 0.25, muted: Some(true) });
    mixer.save(&fixture.project).unwrap();
    let output = fixture.stage.path().join("audio-output");
    super::run_with_features(&args(&fixture, &output), |_, features| {
        assert!(features.iter().any(|feature| feature == "audio"));
        Ok(staged_bindings)
    }).unwrap();
    let pack_path = output.join(WEB_AUDIO_PACK);
    let original_index = fs::read(&pack_path).unwrap();
    let index: WebAudioPack = serde_json::from_slice(&original_index).unwrap();
    index.validate().unwrap();
    assert_eq!(index.mixer, mixer);
    assert!(!index.clips.contains_key(&unused_guid));
    let clip = index.clips[&guid];
    assert_eq!((clip.sample_rate, clip.frames), (8000, 2));
    let clip_path = clip.path(guid);
    assert_eq!(fs::read(output.join(&clip_path)).unwrap(), wave);
    let manifest: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    assert!(manifest.files.iter().any(|file| file.path == clip_path && file.required && file.vfs));
    fs::write(fixture.project.join(source), b"broken audio").unwrap();
    let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&args(&fixture, &output), |_| panic!("invalid audio must fail before bindings")).unwrap_err();
    assert_eq!(error.code, "WebAudioPreflightFailed");
    assert_eq!(fs::read(pack_path).unwrap(), original_index);
}

#[test]
fn windows_animation_closure_preserves_authored_files_and_manifest() {
    #[derive(Deserialize)]
    struct WindowsManifest { animation_assets: Vec<String> }

    let fixture = Fixture::new();
    let output = fixture.stage.path().join("windows");
    let motions = files([CONTROLLER, DIRECT, ENTRY, INDIRECT, GLOBAL]);
    let originals: BTreeMap<_, _> = files(REQUIRED).into_iter().map(|path| (path.clone(), fs::read(fixture.project.join(&path)).unwrap())).collect();
    let mixer = crate::audio_mixer_pack::AudioMixerPack::preflight(&fixture.project).unwrap();
    crate::build_cmd::build_project(&fixture.project, &output, mixer).unwrap();
    let manifest: WindowsManifest = ron::from_str(&fs::read_to_string(output.join("build-manifest.ron")).unwrap()).unwrap();
    assert_eq!(manifest.animation_assets.into_iter().collect::<BTreeSet<_>>(), motions);
    for (path, bytes) in originals {
        assert_eq!(fs::read(output.join(&path)).unwrap(), bytes, "{path}");
        assert_eq!(fs::read(fixture.project.join(&path)).unwrap(), bytes, "{path}");
    }
    for path in files([DORMANT, DORMANT_SPRITE, UNUSED_CONTROLLER, "assets/motions/UnusedMissing.anim2d.ron"]) {
        assert!(!output.join(&path).exists(), "packaged unreachable {path}");
    }
}

#[test]
fn web_animation_closure_preflight_and_manifest() {
    let fixture = Fixture::new();
    let required = files(REQUIRED);
    let excluded = files([DORMANT, DORMANT_SPRITE, UNUSED_CONTROLLER, "assets/motions/UnusedMissing.anim2d.ron"]);
    let originals: BTreeMap<_, _> = required.iter().map(|path| (path.clone(), fs::read(fixture.project.join(path)).unwrap())).collect();
    let output = fixture.stage.path().join("valid-output");
    // Replace only the WASM compiler and binding generation, exercising the production transaction and manifest.
    run_with_bindings(&args(&fixture, &output), |_| Ok(staged_bindings)).unwrap();
    let indexed: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let actual: BTreeSet<_> = indexed.files.iter().map(|file| file.path.clone()).collect();
    assert!(required.is_subset(&actual) && excluded.is_disjoint(&actual));
    assert_eq!(indexed.files.len(), actual.len());
    for file in indexed.files.iter().filter(|file| required.contains(&file.path)) {
        let bytes = &originals[&file.path];
        assert!(file.required && file.vfs, "{}", file.path);
        assert_eq!(&fs::read(output.join(&file.path)).unwrap(), bytes);
        assert_eq!(&fs::read(fixture.project.join(&file.path)).unwrap(), bytes);
        assert_eq!(file.bytes, bytes.len() as u64);
        assert_eq!(file.blake3, blake3::hash(bytes).to_hex().as_str());
    }
    println!("valid closure: 0, {} original files indexed with byte counts and BLAKE3", required.len());

    let png = fs::read(fixture.project.join(INDIRECT_SPRITE)).unwrap();
    let idat = png.windows(4).position(|bytes| bytes == b"IDAT").unwrap();
    let header_only = &png[..idat + 6];
    for (case, relative, replacement, message) in [
        ("missing-direct", DIRECT, None, "missing 2D motion"),
        ("missing-reachable", INDIRECT, None, "missing 2D motion"),
        ("missing-controller", CONTROLLER, None, "missing 2D motion"),
        ("missing-controller-meta", "assets/motions/Main.controller.ron.meta", None, "missing 2D motion"),
        ("missing-sprite", INDIRECT_SPRITE, None, "2D animation Sprite"),
        ("missing-sprite-meta", "assets/frames/Indirect.png.meta", None, "2D animation Sprite"),
        ("bad-sprite", INDIRECT_SPRITE, Some(b"invalid image".as_slice()), "2D animation Sprite"),
        ("truncated-sprite", INDIRECT_SPRITE, Some(header_only), "2D animation Sprite"),
        ("bad-header", DIRECT, Some(b"(version: 999)".as_slice()), "unsupported 2D clip version"),
        ("bad-clip-ron", INDIRECT, Some(b"(version: 1,".as_slice()), "invalid 2D clip RON"),
        ("bad-event-type", DIRECT, Some(b"(version:1, events:[(tick:0,function:4)])".as_slice()), "Direct.anim2d.ron"),
        ("bad-controller", CONTROLLER, Some(b"(controller_name: 3".as_slice()), "2D animation controller"),
    ] {
        let path = fixture.project.join(relative);
        let original = fs::read(&path).unwrap();
        match replacement {
            Some(bytes) => fs::write(&path, bytes).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        if case == "truncated-sprite" { assert_eq!(image::image_dimensions(&path).unwrap(), (4, 4)); }
        let rejected = fixture.stage.path().join(case);
        let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&args(&fixture, &rejected), |_| panic!("compiler ran for {case}")).unwrap_err();
        assert_eq!(error.exit, 3, "{case}: {error}");
        assert!(error.to_string().contains(message) && !rejected.exists(), "{case}: {error}");
        assert!(output.join("mengine-web-manifest.json").is_file());
        fs::write(path, original).unwrap();
        println!("{case}: {} before staging", error.exit);
    }
}

#[test]
fn web_animation_override_layer_packages_zero_weight_clip_and_sprite() {
    const CLIP: &str = "assets/motions/Overlay.anim2d.ron";
    const SPRITE: &str = "assets/frames/Overlay.png";
    let fixture = Fixture::new();
    let clip = fixture.clip(CLIP, Some(SPRITE), "");
    let controller_file = fixture.project.join(CONTROLLER);
    let mut controller: AnimatorController = ron::from_str(&fs::read_to_string(&controller_file).unwrap()).unwrap();
    let mut state = controller.states[1].clone();
    state.motion_2d = Some(clip.clone());
    controller.override_layer_2d = Some(OverrideLayer2D { default_state: state.name.clone(), states: vec![state], ..Default::default() });
    let save = |controller: &AnimatorController| fs::write(&controller_file, ron::to_string(controller).unwrap()).unwrap();
    save(&controller);

    let output = fixture.stage.path().join("cooked-overlay");
    run_with_bindings(&args(&fixture, &output), |_| Ok(staged_bindings)).unwrap();
    let indexed: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    for path in files([CLIP, SPRITE]) {
        assert!(indexed.files.iter().any(|file| file.required && file.vfs && file.path == path), "missing packaged {path}");
    }
    let paths: Vec<_> = indexed.files.into_iter().filter(|file| file.required && file.vfs).map(|file| file.path).collect();
    let mount = Arc::new(MemoryMount::new());
    for path in &paths { mount.insert(path, fs::read(output.join(path)).unwrap()).unwrap(); }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let mut world = me_ecs::World::new();
    me_scene::restore_scene_from_vfs(&mut world, &vfs, &indexed.startup_scene).unwrap();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assets.validate_packaged_motions().unwrap();
    assert_eq!(assets.clip(&clip).unwrap().sprite_frames().next().unwrap().sprite_path, SPRITE);
    let cooked = me_asset::decode_cooked_texture_bytes(&vfs.read_bytes(&indexed.sprite_payload[SPRITE]).unwrap()).unwrap();
    assert_eq!((cooked.width, cooked.height), (4, 4));
    let incomplete: Vec<_> = paths.into_iter().filter(|path| path != CLIP).collect();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &incomplete).unwrap();
    let error = assets.validate_packaged_motions().unwrap_err();
    assert!(error.contains("override_layer_2d") && error.contains("motion_2d") && error.contains(CLIP), "{error}");

    let rejects = |case: &str, field: &str| {
        let rejected = fixture.stage.path().join(case);
        let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&args(&fixture, &rejected), |_| panic!("compiler ran for {case}")).unwrap_err();
        let detail = error.to_string();
        assert_eq!(error.exit, 3, "{case}: {detail}");
        assert!(!rejected.exists() && detail.contains("override_layer_2d") && detail.contains(field), "{case}: {detail}");
        let legacy = crate::cook::cook_project(&fixture.project, false).unwrap_err();
        assert!(legacy.contains("override_layer_2d") && legacy.contains(field), "{case}: {legacy}");
    };
    controller.override_layer_2d.as_mut().unwrap().weight = 2.0;
    save(&controller);
    rejects("invalid-weight", ".weight");
    controller.override_layer_2d.as_mut().unwrap().weight = 0.0;
    controller.override_layer_2d.as_mut().unwrap().transitions.push(controller.transitions[1].clone());
    save(&controller);
    rejects("invalid-target", "transitions[0].to_state");
    controller.override_layer_2d.as_mut().unwrap().transitions.clear();
    let authored = ron::to_string(&controller).unwrap();
    let malformed = authored.replace("weight:0.0", "weight:false");
    assert_ne!(authored, malformed);
    fs::write(&controller_file, malformed).unwrap();
    rejects("malformed-layer", "Expected float");
    save(&controller);
    fs::remove_file(fixture.project.join(SPRITE)).unwrap();
    rejects("missing-sprite", SPRITE);
}

#[test]
fn web_animation_blend_tree_cooks_zero_weight_clip_and_rejects_invalid_reachable_dependencies() {
    const LOW: &str = "assets/motions/Low.anim2d.ron";
    const ZERO: &str = "assets/motions/ZeroWeight.anim2d.ron";
    const ZERO_SPRITE: &str = "assets/frames/ZeroWeight.png";
    const FALLBACK_SPRITE: &str = "assets/frames/Fallback.png";
    let fixture = Fixture::new();
    let low = fixture.clip(LOW, None, "");
    let zero = fixture.clip(ZERO, Some(ZERO_SPRITE), "");
    let fallback = fixture.clip(ENTRY, Some(FALLBACK_SPRITE), "");
    let controller_file = fixture.project.join(CONTROLLER);
    let mut controller: AnimatorController = ron::from_str(&fs::read_to_string(&controller_file).unwrap()).unwrap();
    controller.controller_name = "Cook tree".into();
    controller.parameters.push(AnimatorParam { name: "Blend".into(), value: AnimatorParamValue::Float(0.0) });
    let tree = BlendTree1D { parameter: "Blend".into(), children: vec![
        BlendTreeChild1D { threshold: 0.0, clip: low.clone() }, BlendTreeChild1D { threshold: 1.0, clip: zero.clone() },
    ] };
    assert_eq!(tree.weights(tree.validate(&controller.parameters).unwrap()).weight(1), 0.0);
    controller.states[0].blend_tree_1d = Some(tree.clone());
    controller.states[3].blend_tree_1d = Some(BlendTree1D { parameter: "Missing".into(), ..tree });
    let save = |controller: &AnimatorController| fs::write(&controller_file, ron::to_string(controller).unwrap()).unwrap();
    save(&controller);

    let output = fixture.stage.path().join("cooked-tree");
    run_with_bindings(&args(&fixture, &output), |_| Ok(staged_bindings)).unwrap();
    let indexed: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    for path in files([LOW, ZERO, ZERO_SPRITE, ENTRY, FALLBACK_SPRITE]) {
        assert!(indexed.files.iter().any(|file| file.required && file.vfs && file.path == path), "missing packaged {path}");
    }
    let paths: Vec<_> = indexed.files.into_iter().filter(|file| file.required && file.vfs).map(|file| file.path).collect();
    assert!(!paths.iter().any(|path| path == DORMANT || path == DORMANT_SPRITE));

    let mount = Arc::new(MemoryMount::new());
    for path in &paths { mount.insert(path, fs::read(output.join(path)).unwrap()).unwrap(); }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let mut world = me_ecs::World::new();
    me_scene::restore_scene_from_vfs(&mut world, &vfs, &indexed.startup_scene).unwrap();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assets.validate_packaged_motions().unwrap();
    for (clip, sprite) in [(&zero, ZERO_SPRITE), (&fallback, FALLBACK_SPRITE)] {
        let frame = assets.clip(clip).unwrap().sprite_frames().next().unwrap();
        assert_eq!(frame.sprite_path, sprite);
        assert!(assets.sprite_references().contains(&me_scene::animation_2d::sprite_reference_2d(frame)));
        assert_eq!(image::load_from_memory(&vfs.read_bytes(sprite).unwrap()).unwrap().width(), 4);
        let cooked = me_asset::decode_cooked_texture_bytes(&vfs.read_bytes(&indexed.sprite_payload[sprite]).unwrap()).unwrap();
        assert_eq!((cooked.width, cooked.height), (4, 4));
    }
    let incomplete: Vec<_> = paths.into_iter().filter(|path| path != ZERO).collect();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &incomplete).unwrap();
    let error = assets.validate_packaged_motions().unwrap_err();
    assert!(error.contains("Cook tree") && error.contains("Entry") && error.contains("children[1].clip"), "{error}");

    let rejects = |case: &str, context: &str, reason: &str| {
        let rejected = fixture.stage.path().join(case);
        let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&args(&fixture, &rejected), |_| panic!("compiler ran for {case}")).unwrap_err();
        let detail = error.to_string();
        assert_eq!(error.exit, 3, "{case}: {detail}");
        assert!(!rejected.exists() && detail.contains("Cook tree") && detail.contains("Entry") && detail.contains(context) && detail.contains(reason), "{case}: {detail}");
        let legacy_error = crate::cook::cook_project(&fixture.project, false).unwrap_err();
        assert!(legacy_error.contains("Cook tree") && legacy_error.contains("Entry") && legacy_error.contains(context) && legacy_error.contains(reason), "{case}: {legacy_error}");
    };
    controller.states[0].blend_tree_1d.as_mut().unwrap().children[1].threshold = 0.0;
    save(&controller);
    rejects("duplicate-threshold", "children[1].threshold", "duplicated");
    controller.states[0].blend_tree_1d.as_mut().unwrap().children[1].threshold = 1.0;
    save(&controller);
    for (case, path, context, reason) in [
        ("missing-zero-weight-clip", ZERO, "children[1].clip", "missing 2D motion"),
        ("missing-zero-weight-sprite", ZERO_SPRITE, "children[1].clip", "2D animation Sprite"),
        ("missing-tree-fallback", ENTRY, "motion_2d", "missing 2D motion"),
    ] {
        let path = fixture.project.join(path);
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        rejects(case, context, reason);
        fs::write(path, bytes).unwrap();
    }
}


#[test]
fn web_animation_directional_cook_reads_center_directions_and_fallback_from_isolated_vfs() {
    use me_anim::controller::{BlendTree2DDirectional, BlendTreeDirection2D};
    const ZERO: &str = "assets/motions/ZeroDirection.anim2d.ron";
    const FIRST: &str = "assets/motions/FirstDirection.anim2d.ron";
    const CENTER: &str = "assets/motions/Center.anim2d.ron";
    const ZERO_TEXTURE: &str = "assets/frames/ZeroDirection.png";
    const FIRST_TEXTURE: &str = "assets/frames/FirstDirection.png";
    const CENTER_TEXTURE: &str = "assets/frames/Center.png";
    const FALLBACK_TEXTURE: &str = "assets/frames/Fallback.png";
    let fixture = Fixture::new();
    let first = fixture.clip(FIRST, Some(FIRST_TEXTURE), "");
    let zero = fixture.clip(ZERO, Some(ZERO_TEXTURE), "");
    let center = fixture.clip(CENTER, Some(CENTER_TEXTURE), "");
    let fallback = fixture.clip(ENTRY, Some(FALLBACK_TEXTURE), "");
    let graph = fixture.project.join(CONTROLLER);
    let mut controller: AnimatorController = ron::from_str(&fs::read_to_string(&graph).unwrap()).unwrap();
    controller.controller_name = "Directional Cook".into();
    for name in ["DirectionX", "DirectionY"] {
        controller.parameters.push(AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) });
    }
    let tree = BlendTree2DDirectional { parameter_x: "DirectionX".into(), parameter_y: "DirectionY".into(), center: Some(center.clone()),
        directions: vec![BlendTreeDirection2D { x: 2.0, y: 0.0, clip: first.clone() }, BlendTreeDirection2D { x: 0.0, y: 1.0, clip: zero.clone() }] };
    assert_eq!(tree.weights(tree.validate(&controller.parameters).unwrap()).0, [1.0, 0.0, 0.0]);
    controller.states[0].blend_tree_2d_directional = Some(tree.clone());
    controller.states[3].blend_tree_2d_directional = Some(BlendTree2DDirectional { directions: vec![], ..tree.clone() });
    let save = |controller: &AnimatorController| fs::write(&graph, ron::to_string(controller).unwrap()).unwrap();
    save(&controller);
    let output = fixture.stage.path().join("cooked-directional");
    run_with_bindings(&args(&fixture, &output), |_| Ok(staged_bindings)).unwrap();
    let indexed: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let paths: Vec<_> = indexed.files.into_iter().filter(|file| file.required && file.vfs).map(|file| file.path).collect();
    let mount = Arc::new(MemoryMount::new());
    for path in &paths { mount.insert(path, fs::read(output.join(path)).unwrap()).unwrap(); }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let mut world = me_ecs::World::new();
    me_scene::restore_scene_from_vfs(&mut world, &vfs, &indexed.startup_scene).unwrap();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assets.validate_packaged_motions().unwrap();
    for (clip, texture) in [(first, FIRST_TEXTURE), (zero, ZERO_TEXTURE), (center, CENTER_TEXTURE), (fallback, FALLBACK_TEXTURE)] {
        assert_eq!(assets.clip(&clip).unwrap().sprite_frames().next().unwrap().sprite_path, texture);
        assert_eq!(image::load_from_memory(&vfs.read_bytes(texture).unwrap()).unwrap().width(), 4);
        let payload = me_asset::decode_cooked_texture_bytes(&vfs.read_bytes(&indexed.sprite_payload[texture]).unwrap()).unwrap();
        assert_eq!((payload.width, payload.height), (4, 4));
    }

    let rejects = |case: &str, expected: &str| {
        let output = fixture.stage.path().join(case);
        let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&args(&fixture, &output), |_| panic!("compiler ran for {case}")).unwrap_err();
        assert_eq!(error.exit, 3);
        assert!(error.to_string().contains(expected), "{case}: {error}");
        let legacy_error = crate::cook::cook_project(&fixture.project, false).unwrap_err();
        assert!(legacy_error.contains(expected), "{case}: {legacy_error}");
    };
    for (case, expected, edit) in [
        ("duplicate", "duplicates", (|tree: &mut BlendTree2DDirectional| { tree.directions[1].x = 4.0; tree.directions[1].y = 0.0; }) as fn(&mut BlendTree2DDirectional)),
        ("zero", "zero vector", |tree| { tree.directions[1].y = 0.0; }),
        ("bad-binding", "parameter_y", |tree| { tree.parameter_y = "Missing".into(); }),
        ("missing-clip", "directions[1].clip", |tree| { tree.directions[1].clip = ClipRef { guid: AssetGuid::ZERO, path: "assets/motions/Missing.anim2d.ron".into() }; }),
    ] {
        let mut invalid = tree.clone();
        edit(&mut invalid);
        controller.states[0].blend_tree_2d_directional = Some(invalid);
        save(&controller);
        rejects(case, expected);
    }
    controller.states[0].blend_tree_2d_directional = Some(tree.clone());
    controller.states[0].blend_tree_1d = Some(BlendTree1D { parameter: "DirectionX".into(),
        children: tree.directions.iter().enumerate().map(|(row, direction)| BlendTreeChild1D { threshold: row as f32, clip: direction.clip.clone() }).collect() });
    save(&controller);
    rejects("conflicting-trees", "conflicts");
    controller.states[0].blend_tree_1d = None;
    save(&controller);
    fs::remove_file(fixture.project.join(ZERO_TEXTURE)).unwrap();
    rejects("missing-zero-texture", "directions[1].clip");
}

#[test]
fn tga_sprite_and_linear_normal_package_across_windows_web_and_android() {
    use crate::android_payload::AndroidPayload;
    use me_asset::{CookCache, CookedTextureFormat, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, decode_cooked_texture_bytes};

    const ALBEDO: &str = "assets/frames/Direct.TGA";
    const NORMAL: &str = "assets/frames/Direct_normal.tga";
    const ATLAS: &str = "assets/frames/Direct.spriteatlas.ron";

    let fixture = Fixture::new();
    let project = fixture.project.canonicalize().unwrap();
    let albedo_source = project.join(ALBEDO);
    let old_source = project.join(DIRECT_SPRITE);
    let direct = project.join(DIRECT);
    fs::write(&direct, fs::read_to_string(&direct).unwrap().replace(DIRECT_SPRITE, ALBEDO)).unwrap();
    fs::rename(AssetMeta::sidecar_path(&old_source), AssetMeta::sidecar_path(&albedo_source)).unwrap();
    fs::remove_file(old_source).unwrap();

    let albedo = image::RgbaImage::from_fn(4, 4, |x, y| image::Rgba([40 + x as u8, 110 + y as u8, 220, (x * 20 + y) as u8]));
    let normal = image::RgbaImage::from_fn(4, 4, |x, y| image::Rgba([128 + x as u8, 140 + y as u8, 248, 211]));
    for (relative, pixels) in [(ALBEDO, &albedo), (NORMAL, &normal)] {
        pixels.save_with_format(project.join(relative), image::ImageFormat::Tga).unwrap();
        assert!(image::guess_format(&fs::read(project.join(relative)).unwrap()).is_err());
    }

    let normal_path = project.join(NORMAL);
    let mut normal_meta = AssetMeta::for_path(NORMAL, ImporterKind::Sprite);
    normal_meta.sprite.srgb = false;
    normal_meta.write(&normal_path).unwrap();
    let mut albedo_meta = AssetMeta::read(&albedo_source, ALBEDO, ImporterKind::Sprite).unwrap();
    albedo_meta.sprite.normal_map_guid = Some(normal_meta.guid);
    albedo_meta.sprite.normal_map_path = NORMAL.into();
    albedo_meta.write(&albedo_source).unwrap();
    SpriteAtlas {
        entries: [(ALBEDO, albedo_meta.guid), (NORMAL, normal_meta.guid)]
            .map(|(path, guid)| SpriteAtlasEntry::Sprite { guid, path: path.into(), slice_id: 0 }).to_vec(),
        ..Default::default()
    }.write(&project.join(ATLAS)).unwrap();
    fixture.sidecar(ATLAS, ImporterKind::SpriteAtlas);

    let windows = fixture.stage.path().join("tga-windows");
    let web = fixture.stage.path().join("tga-web");
    let android = fixture.stage.path().join("tga-android");
    let mixer = || crate::audio_mixer_pack::AudioMixerPack::preflight(&project).unwrap();
    let android_preflight = || AndroidPayload::preflight(&project, Some(Path::new(STARTUP)), Some("com.mengine.tga"));
    crate::build_cmd::build_project(&project, &windows, mixer()).unwrap();
    run_with_bindings(&args(&fixture, &web), |_| Ok(staged_bindings)).unwrap();
    fs::create_dir_all(&android).unwrap();
    android_preflight().unwrap().stage(&project, &android, crate::web_cook::raw_cache_root(&project, "AndroidCache").unwrap()).unwrap();

    let web_manifest: IndexedFiles = serde_json::from_slice(&fs::read(web.join("mengine-web-manifest.json")).unwrap()).unwrap();
    #[derive(Deserialize)]
    struct AndroidManifest { texture_payload: BTreeMap<String, String> }
    let android_manifest: AndroidManifest = ron::from_str(&fs::read_to_string(android.join("build-manifest.ron")).unwrap()).unwrap();

    for (output, payload) in [(&windows, None), (&web, Some(&web_manifest.sprite_payload)), (&android, Some(&android_manifest.texture_payload))] {
        let sprites = SpriteAssetIndex::scan(output).unwrap();
        let catalog = SpriteAtlasCatalog::open(output, &sprites).unwrap();
        let pair = sprites.resolve_normal_pair(SpriteKey { guid: albedo_meta.guid, slice_id: 0 }).unwrap().unwrap();
        assert_eq!(pair.key.guid, normal_meta.guid);
        let mut native_cache = None;
        for (relative, meta, original, format) in [
            (ALBEDO, &albedo_meta, &albedo, CookedTextureFormat::Rgba8Srgb),
            (NORMAL, &normal_meta, &normal, CookedTextureFormat::Rgba8Unorm),
        ] {
            let source = output.join(relative);
            assert_eq!(fs::read(&source).unwrap(), fs::read(project.join(relative)).unwrap());
            assert_eq!(fs::read(AssetMeta::sidecar_path(&source)).unwrap(), fs::read(AssetMeta::sidecar_path(&project.join(relative))).unwrap());

            let (manifest, entry) = catalog.lookup(SpriteKey { guid: meta.guid, slice_id: 0 }).unwrap();
            let page = catalog.load_page(manifest, entry.page_index).unwrap();
            assert_eq!(page.format, format);
            let [x, y, w, h] = entry.content_rect_px;
            assert_eq!([w, h], [4, 4]);
            for row in 0..h {
                let offset = ((y + row) * page.width * 4 + x * 4) as usize;
                assert_eq!(&page.data[offset..offset + 16], &original.as_raw()[(row as usize) * 16..(row as usize + 1) * 16]);
            }

            let cooked = if let Some(payload) = payload {
                let bytes = fs::read(output.join(&payload[relative])).unwrap();
                assert!(bytes.starts_with(b"MECOOK2R"));
                decode_cooked_texture_bytes(&bytes).unwrap()
            } else {
                me_render::sprite_assets::cook_source(output, &mut native_cache, &source, &meta.sprite).unwrap()
            };
            assert_eq!(cooked.format, format);
            assert_eq!((cooked.width, cooked.height), (4, 4));
            assert_eq!(&cooked.data, original.as_raw());
        }
    }

    // A warm content-addressed texture cannot make the same bytes valid under another extension.
    let cache = CookCache::new(crate::web_cook::web_cache_root(&project).unwrap(), 4 * 1024 * 1024 * 1024).unwrap();
    let encoded = fs::read(&albedo_source).unwrap();
    let wrong_extension = fixture.stage.path().join("tga-as-png.png");
    fs::write(&wrong_extension, &encoded).unwrap();
    assert!(crate::web_cook::stage_sprite(&cache, &web, &wrong_extension, true).is_err());

    // Retain a valid header and remove the image data after the caches are warm.
    fs::write(&albedo_source, &encoded[..18]).unwrap();
    let desktop_error = String::from(crate::build_cmd::build_project(&project, &windows, mixer()).unwrap_err());
    let web_error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(
        &args(&fixture, &web), |_| panic!("compiler ran for a truncated TGA Sprite"),
    ).unwrap_err();
    let android_error = android_preflight().err().expect("truncated TGA Sprite must fail Android preflight");
    for error in [desktop_error, web_error.to_string(), android_error.to_string()] {
        assert!(error.contains(ALBEDO), "{error}");
    }
    for output in [&windows, &web, &android] {
        assert_eq!(fs::read(output.join(ALBEDO)).unwrap(), encoded);
    }
}
