use me_anim::{anim2d::{ClipRef, ControllerRef}, controller::{AnimatorController, AnimatorTransition}};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, animation_2d::{AnimationDriver2D, SerializedAnimationPlayer2D}, save_scene_ron};
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}, process::Command};

const TARGETS: [&str; 3] = ["windows", "web-wasm", "android"];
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
const REQUIRED: [&str; 7] = [CONTROLLER, DIRECT, ENTRY, INDIRECT, GLOBAL, DIRECT_SPRITE, INDIRECT_SPRITE];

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
        for folder in ["assets/scenes", "assets/frames", "assets/motions"] {
            fs::create_dir_all(project.join(folder)).unwrap();
        }
        fs::write(project.join(me_project::PROJECT_FILE),
            format!(r#"(name: "Anim2D payload", engine_version: "2.0.0-alpha.0", startup_scene: "{STARTUP}")"#)).unwrap();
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
        controller.transitions = [("Entry", "Indirect"), ("Any State", "Global")].into_iter().map(|(from_state, to_state)| AnimatorTransition {
            from_state: from_state.into(), to_state: to_state.into(), duration: 0.0, has_exit_time: false, exit_time: 0.0, condition: None, blend_2d: Default::default(),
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
        scene.entities.push(animator);
        let scene_file = fixture.project.join(STARTUP);
        save_scene_ron(&scene_file, &scene).unwrap();
        fixture.sidecar(STARTUP, ImporterKind::Scene);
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

    fn build(&self, target: &str, output: &Path, expected: i32) -> String {
        let cli = std::env::var_os("MENGINE_QA_CLI").unwrap_or_else(|| env!("CARGO_BIN_EXE_me-cli").into());
        let result = Command::new(cli).arg("build").arg(&self.project).args(["--target", target, "--out"]).arg(output).output().unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(expected), "{target}: {stderr}");
        stderr.into_owned()
    }
}

#[derive(Deserialize)]
struct WindowsManifest { animation_assets: Vec<String> }

#[derive(Deserialize)]
struct IndexedFiles { files: Vec<IndexedFile> }

#[derive(Deserialize)]
struct IndexedFile { path: String, bytes: u64, blake3: String }

fn files(assets: impl IntoIterator<Item = &'static str>) -> BTreeSet<String> {
    assets.into_iter().flat_map(|path| [path.to_owned(), format!("{path}.meta")]).collect()
}

#[test]
fn animation_payload_preserves_reachable_authored_bytes_and_three_target_indexes() {
    let fixture = Fixture::new();
    let required = files(REQUIRED);
    let excluded = files([DORMANT, DORMANT_SPRITE, UNUSED_CONTROLLER, "assets/motions/UnusedMissing.anim2d.ron"]);
    let originals: BTreeMap<_, _> = required.iter().map(|path| (path.clone(), fs::read(fixture.project.join(path)).unwrap())).collect();
    for target in TARGETS {
        let output = fixture.stage.path().join(target);
        fixture.build(target, &output, 0);
        let payload = if target == "android" { output.join("app/src/main/assets/mengine") } else { output.clone() };
        for path in &required {
            assert_eq!(fs::read(payload.join(path)).unwrap(), originals[path], "{target} {path}");
            assert_eq!(fs::read(fixture.project.join(path)).unwrap(), originals[path], "source changed after {target}: {path}");
        }
        for path in &excluded { assert!(!payload.join(path).exists(), "{target} packaged unreachable {path}"); }
        if target == "windows" {
            let manifest: WindowsManifest = ron::from_str(&fs::read_to_string(output.join("build-manifest.ron")).unwrap()).unwrap();
            assert_eq!(manifest.animation_assets.into_iter().collect::<BTreeSet<_>>(), required);
        } else {
            let (index, index_file): (IndexedFiles, &str) = if target == "web-wasm" {
                let name = "mengine-web-manifest.json";
                (serde_json::from_str(&fs::read_to_string(output.join(name)).unwrap()).unwrap(), name)
            } else {
                let name = "asset-index.ron";
                (ron::from_str(&fs::read_to_string(payload.join(name)).unwrap()).unwrap(), name)
            };
            let actual: BTreeSet<_> = index.files.iter().map(|file| file.path.clone()).collect();
            assert!(required.is_subset(&actual) && excluded.is_disjoint(&actual));
            assert!(!actual.contains(index_file));
            assert_eq!(index.files.len(), actual.len());
            for file in index.files.iter().filter(|file| required.contains(&file.path)) {
                let bytes = &originals[&file.path];
                assert_eq!(file.bytes, bytes.len() as u64);
                assert_eq!(file.blake3, blake3::hash(bytes).to_hex().as_str());
            }
        }
        println!("{target}: exit 0, {} original files indexed; unreachable sources absent; recoverable event and unbound slot accepted", required.len());
    }
}

#[test]
fn animation_payload_rejects_missing_and_wholly_invalid_dependencies_before_export() {
    let fixture = Fixture::new();
    let cases: [(&str, &str, Option<&[u8]>, &str); 11] = [
        ("missing-direct", DIRECT, None, "missing 2D motion"),
        ("missing-reachable", INDIRECT, None, "missing 2D motion"),
        ("missing-controller", CONTROLLER, None, "missing 2D motion"),
        ("missing-controller-meta", "assets/motions/Main.controller.ron.meta", None, "missing 2D motion"),
        ("missing-sprite", INDIRECT_SPRITE, None, "2D animation Sprite"),
        ("missing-sprite-meta", "assets/frames/Indirect.png.meta", None, "2D animation Sprite"),
        ("bad-sprite", INDIRECT_SPRITE, Some(b"invalid image"), "2D animation Sprite"),
        ("bad-header", DIRECT, Some(b"(version: 999)"), "unsupported 2D clip version"),
        ("bad-clip-ron", INDIRECT, Some(b"(version: 1,"), "invalid 2D clip RON"),
        ("bad-event-type", DIRECT, Some(b"(version:1, events:[(tick:0,function:4)])"), "Direct.anim2d.ron"),
        ("bad-controller", CONTROLLER, Some(b"(controller_name: 3"), "2D animation controller"),
    ];
    for (case, relative, replacement, message) in cases {
        let path = fixture.project.join(relative);
        let original = fs::read(&path).unwrap();
        match replacement {
            Some(bytes) => fs::write(&path, bytes).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        for target in TARGETS {
            let output = fixture.stage.path().join(format!("{target}-{case}"));
            let stderr = fixture.build(target, &output, 3);
            assert!(stderr.contains(message) && !output.exists(), "{case} {target}: {stderr}");
        }
        fs::write(path, original).unwrap();
        println!("{case}: windows/web-wasm/android exit 3 before staging");
    }
}
