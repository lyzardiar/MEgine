use super::*;
use me_anim::{anim2d::{ClipRef, ControllerRef}, controller::{AnimatorController, AnimatorTransition}};
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasEntry};
use me_base::AssetGuid;
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, animation_2d::{AnimationDriver2D, SerializedAnimationPlayer2D}};
use serde::Deserialize;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const NEXT: &str = "assets/scenes/Next.mscene.ron";
const DISABLED: &str = "assets/scenes/Disabled.mscene.ron";
const DIRECT: &str = "assets/motions/Direct.anim2d.ron";
const REACHED: &str = "assets/motions/Reached.anim2d.ron";
const DORMANT: &str = "assets/motions/Dormant.anim2d.ron";
const CONTROLLER: &str = "assets/motions/Main.controller.ron";
const SPRITE: &str = "assets/sprites/Frame.png";
const NEIGHBOR: &str = "assets/sprites/Neighbor.png";
const PARTICLE: &str = "assets/sprites/Particle.png";
const NORMAL: &str = "assets/sprites/Particle_normal.png";
const ATLAS: &str = "assets/sprites/Page.spriteatlas.ron";
const ENTRY: &str = "scripts/main.js";
const SCRIPT: &str = "scripts/events/receive.mjs";
const DEP: &str = "scripts/helpers/shared.mjs";
const UNUSED: &str = "scripts/unused.js";
const DECLARATION: &str = "scripts/api.d.ts";

struct Fixture { stage: StagingDir, project: PathBuf }

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&base).unwrap();
        let stage = StagingDir::new(&base).unwrap();
        let project = stage.path().join("event project");
        for folder in ["assets/scenes", "assets/motions", "assets/sprites", "scripts/events", "scripts/helpers", "ProjectSettings"] {
            fs::create_dir_all(project.join(folder)).unwrap();
        }
        let project = project.canonicalize().unwrap();
        let fixture = Self { stage, project };
        let receiver = fixture.asset(SCRIPT, "import { value } from '../helpers/shared.mjs'; export default { onCue() { return value; } };", ImporterKind::Script);
        fixture.asset(ENTRY, "export { value } from './helpers/shared.mjs';", ImporterKind::Script);
        fixture.asset(DEP, "export const value = 42;", ImporterKind::Script);
        fixture.asset(UNUSED, "export const unused = true;", ImporterKind::Script);
        fixture.asset(DECLARATION, "export type Cue = number;", ImporterKind::Script);
        let sprite = fixture.sprite(SPRITE, [80, 120, 220, 255]);
        let neighbor = fixture.sprite(NEIGHBOR, [20, 40, 200, 255]);
        let particle = fixture.sprite(PARTICLE, [200, 90, 20, 255]);
        let normal = fixture.sprite(NORMAL, [128, 128, 255, 255]);
        let normal_path = fixture.project.join(NORMAL);
        let mut normal_meta = AssetMeta::read(&normal_path, NORMAL, ImporterKind::Sprite).unwrap();
        normal_meta.sprite.srgb = false;
        normal_meta.write(&normal_path).unwrap();
        let particle_path = fixture.project.join(PARTICLE);
        let mut particle_meta = AssetMeta::read(&particle_path, PARTICLE, ImporterKind::Sprite).unwrap();
        particle_meta.sprite.normal_map_guid = Some(normal);
        particle_meta.sprite.normal_map_path = NORMAL.into();
        particle_meta.write(&particle_path).unwrap();
        SpriteAtlas { entries: [(sprite, SPRITE), (neighbor, NEIGHBOR)].map(|(guid, path)| SpriteAtlasEntry::Sprite { guid, path: path.into(), slice_id: 0 }).to_vec(),
            ..Default::default() }.write(&fixture.project.join(ATLAS)).unwrap();
        fixture.sidecar(ATLAS, ImporterKind::SpriteAtlas);
        let track = format!(r#"(slot: 1, kind: SpriteFrame(keys: [(tick: 0, value: (sprite_guid: {}, sprite_path: "{SPRITE}"))]))"#, ron::to_string(&sprite).unwrap());
        let direct = fixture.clip(DIRECT, &format!(r#"(version: 1, tracks: [{track}], events: [(tick: 0, slot: 41, function: "onUnbound"), (tick: 61, function: "")])"#));
        let reached = fixture.clip(REACHED, r#"(version: 1, events: [(tick: 0, slot: 1, function: "onCue", param: String("原字节"))])"#);
        let dormant = fixture.clip(DORMANT, "(version: 1)");
        let mut controller = AnimatorController::default();
        let prototype = controller.states[0].clone();
        controller.default_state = "Entry".into();
        controller.current_state = "Entry".into();
        controller.states = [("Entry", None), ("Reached", Some(reached)), ("Dormant", Some(dormant))].into_iter()
            .map(|(name, motion_2d)| { let mut state = prototype.clone(); state.name = name.into(); state.motion_2d = motion_2d; state }).collect();
        controller.transitions = vec![AnimatorTransition { from_state: "Any State".into(), to_state: "Reached".into(), duration: 0.0, blend_2d: Default::default(),
            has_exit_time: false, exit_time: 0.0, condition: None }];
        let controller = fixture.asset(CONTROLLER, &ron::to_string(&controller).unwrap(), ImporterKind::AnimatorController);
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version: 12, name: "Payload", entities: [(
            stable_id: 1, name: "Motion", tag: "", parent_id: None, translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        scene.entities[0].animation_player_2d = Some(SerializedAnimationPlayer2D { driver: AnimationDriver2D::Timeline(direct), ..Default::default() });
        let main = fixture.scene(SCENE, &scene);
        scene.entities[0].animation_player_2d = Some(SerializedAnimationPlayer2D {
            driver: AnimationDriver2D::Animator(ControllerRef { guid: controller, path: CONTROLLER.into() }), ..Default::default()
        });
        scene.entities[0].scripts = vec![me_script::ScriptSlot { slot_id: 1, script_guid: Some(receiver), script_path: "scripts/OldReceiver.mjs".into(), ..Default::default() }];
        let particle_settings = scene.entities[0].particle_system_2d.get_or_insert_with(Default::default);
        particle_settings.sprite_guid = Some(particle);
        particle_settings.sprite_path = PARTICLE.into();
        let next = fixture.scene(NEXT, &scene);
        let disabled = fixture.asset(DISABLED, "invalid disabled scene", ImporterKind::Scene);
        fs::write(fixture.project.join(me_project::PROJECT_FILE), format!(r#"(name: "2D 安卓", engine_version: "2.0.0-alpha.0", startup_scene: "{SCENE}",
            script_entry: "{ENTRY}", scenes: Some([(guid: {}, path: "{SCENE}"), (guid: {}, path: "{NEXT}"), (guid: {}, path: "{DISABLED}", enabled: false)]))"#,
            ron::to_string(&main).unwrap(), ron::to_string(&next).unwrap(), ron::to_string(&disabled).unwrap())).unwrap();
        fixture
    }

    fn sidecar(&self, path: &str, importer: ImporterKind) -> AssetGuid {
        let source = self.project.join(path);
        let meta = AssetMeta::for_path(path, importer);
        meta.write(&source).unwrap();
        let sidecar = AssetMeta::sidecar_path(&source);
        let original = fs::read_to_string(&sidecar).unwrap();
        fs::write(sidecar, format!("{original}\n// author sidecar bytes\n")).unwrap();
        meta.guid
    }

    fn asset(&self, path: &str, body: &str, importer: ImporterKind) -> AssetGuid {
        fs::write(self.project.join(path), format!("// original source\n{body}\n")).unwrap();
        self.sidecar(path, importer)
    }

    fn clip(&self, path: &str, ron: &str) -> ClipRef {
        ClipRef { guid: self.asset(path, ron, ImporterKind::Animation2DClip), path: path.into() }
    }

    fn sprite(&self, path: &str, rgba: [u8; 4]) -> AssetGuid {
        image::RgbaImage::from_pixel(4, 4, image::Rgba(rgba)).save(self.project.join(path)).unwrap();
        self.sidecar(path, ImporterKind::Sprite)
    }

    fn scene(&self, path: &str, scene: &SceneAsset) -> AssetGuid {
        me_scene::save_scene_ron(&self.project.join(path), scene).unwrap();
        self.sidecar(path, ImporterKind::Scene)
    }
}

#[derive(Deserialize)]
struct ReadIndex { schema_version: u32, startup_scene: String, files: Vec<ReadEntry> }
#[derive(Deserialize)]
struct ReadEntry { vfs_path: String, bytes: u64, blake3: String }

#[test]
fn android_audio_mixer_is_indexed_from_preflight() {
    use me_project::audio_mixer::AudioMixerAsset;

    let fixture = Fixture::new();
    let project = &fixture.project;
    let relative = "ProjectSettings/AudioMixer.ron";
    let source = project.join(relative);
    let original = format!("// original mixer\n{}\n", ron::to_string(&AudioMixerAsset::builtin_default()).unwrap());
    fs::write(&source, &original).unwrap();
    let plan = AndroidPayload::preflight(project, None, None).unwrap();
    fs::write(&source, "(").unwrap();
    let stage = fixture.stage.path().join("package/assets/mengine");
    fs::create_dir_all(&stage).unwrap();
    let cache = crate::web_cook::raw_cache_root(project, "AndroidCache").unwrap();
    plan.stage(project, &stage, cache).unwrap();
    let index: ReadIndex = ron::from_str(&fs::read_to_string(stage.join(INDEX)).unwrap()).unwrap();
    let file = index.files.iter().find(|file| file.vfs_path == relative).unwrap();
    assert_eq!(file.blake3, blake3::hash(original.as_bytes()).to_hex().as_str());
    assert_eq!(fs::read(stage.join(relative)).unwrap(), original.as_bytes());
}

#[test]
fn android_payload_indexes_only_registered_script_data() {
    let fixture = Fixture::new();
    let project = &fixture.project;
    let data = [("assets/Data/Config.json", b"\xef\xbb\xbf{\"count\":7}\r\n".as_slice()), ("assets/Data/ReadMe.txt", "工具文本\r\n".as_bytes())];
    fs::create_dir_all(project.join("assets/Data")).unwrap();
    let entries = data.map(|(path, bytes)| {
        fs::write(project.join(path), bytes).unwrap();
        (path, bytes, fixture.sidecar(path, ImporterKind::Raw))
    });
    let unmarked = "assets/Data/Unmarked.json";
    let outside = "assets/Private.json";
    fs::write(project.join(unmarked), "{}").unwrap();
    fs::write(project.join(outside), "{}").unwrap();
    fixture.sidecar(outside, ImporterKind::Raw);
    let plan = AndroidPayload::preflight(project, None, None).unwrap();
    let stage = fixture.stage.path().join("package/assets/mengine");
    fs::create_dir_all(&stage).unwrap();
    let cache = crate::web_cook::raw_cache_root(project, "AndroidCache").unwrap();
    plan.stage(project, &stage, cache).unwrap();
    let index: ReadIndex = ron::from_str(&fs::read_to_string(stage.join(INDEX)).unwrap()).unwrap();
    for (path, bytes, guid) in entries {
        let sidecar = format!("{path}.meta");
        let packed_meta = fs::read(stage.join(&sidecar)).unwrap();
        assert_eq!(fs::read(stage.join(path)).unwrap(), bytes);
        assert!(packed_meta.starts_with(me_base::MEBIN_MAGIC));
        assert_eq!(AssetMeta::parse_bytes(&packed_meta).unwrap().guid, guid);
        for (path, bytes) in [(path, bytes), (sidecar.as_str(), packed_meta.as_slice())] {
            let entry = index.files.iter().find(|file| file.vfs_path == path).unwrap();
            assert_eq!(entry.bytes, bytes.len() as u64);
            assert_eq!(entry.blake3, blake3::hash(bytes).to_hex().as_str());
        }
    }
    for path in [unmarked, outside] { assert!(!stage.join(path).exists(), "{path}"); }
}

#[test]
fn android_payload_indexes_original_motion_sprite_and_script_closure() {
    let fixture = Fixture::new();
    let project = &fixture.project;
    let startup = Path::new(NEXT);
    let mut stored = me_scene::load_scene_ron(&project.join(NEXT)).unwrap();
    let base = me_scene::PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Payload Base".into(), entities: stored.entities.clone() };
    let base_path = "assets/scenes/PayloadBase.prefab.ron";
    let variant_path = "assets/scenes/PayloadVariant.prefab.ron";
    let base = me_scene::PrefabSourceRef { guid: Some(fixture.asset(base_path, &ron::to_string(&base).unwrap(), ImporterKind::Prefab)), path: base_path.into() };
    let variant = format!("(schema_version:{SCENE_SCHEMA_VERSION},name:\"Payload Variant\",base:{},patches:[])", ron::to_string(&base).unwrap());
    let variant = me_scene::PrefabSourceRef { guid: Some(fixture.asset(variant_path, &variant, ImporterKind::Prefab)), path: variant_path.into() };
    let row = &mut stored.entities[0];
    row.animation_player_2d = None;
    row.particle_system_2d = None;
    row.scripts.clear();
    row.prefab_link = Some(me_scene::SerializedPrefabLink { source: variant, instance_root_id: row.stable_id, source_entity_id: row.stable_id,
        overridden_fields: Default::default() });
    me_scene::save_scene_ron(&project.join(NEXT), &stored).unwrap();
    let settings = project.join(settings::SETTINGS_PATH);
    fs::write(&settings, r#"(schema_version: 1, package_id: Some("com.config.player"), version_code: 7, screen_orientation: Portrait)"#).unwrap();
    let original_settings = fs::read(&settings).unwrap();
    let plan = AndroidPayload::preflight(project, Some(startup), Some("com.override.player")).unwrap();
    assert_eq!(plan.package_id, "com.override.player");
    assert_eq!(plan.app_slug, "app-2d");
    assert!(!project.join("Library").exists());
    let stage = fixture.stage.path().join("package/assets/mengine");
    fs::create_dir_all(&stage).unwrap();
    let cache = crate::web_cook::raw_cache_root(project, "AndroidCache").unwrap();
    let staged = plan.stage(project, &stage, cache).unwrap();
    assert_eq!(staged.startup, "assets/scenes/Next.mscene.bin");
    assert_eq!(staged.settings.version_code, 7);
    assert_eq!(staged.package_id, "com.override.player");
    assert_eq!(staged.app_slug, "app-2d");
    assert_eq!(staged.scenes.project_name(), "2D 安卓");
    assert_eq!(staged.summary.fonts_packaged, 1);
    assert_eq!(fs::read(settings).unwrap(), original_settings);
    assert!(!project.join("Library/WebCache").exists());
    assert!(!project.join("Library/Cache").exists());
    let index: ReadIndex = ron::from_str(&fs::read_to_string(stage.join(INDEX)).unwrap()).unwrap();
    assert_eq!(index.schema_version, 1);
    assert_eq!(index.startup_scene, staged.startup);
    assert!(index.files.windows(2).all(|pair| pair[0].vfs_path < pair[1].vfs_path));
    let files: BTreeMap<_, _> = index.files.iter().map(|item| (item.vfs_path.as_str(), item)).collect();
    for (relative, entry) in &files {
        let bytes = fs::read(stage.join(relative)).unwrap();
        assert_eq!(entry.bytes, bytes.len() as u64, "{relative}");
        assert_eq!(entry.blake3, blake3::hash(&bytes).to_hex().as_str(), "{relative}");
    }
    for relative in [DIRECT, REACHED, CONTROLLER, SPRITE, NEIGHBOR, ATLAS, PARTICLE, NORMAL, SCRIPT, ENTRY, DEP] {
        assert_eq!(fs::read(stage.join(relative)).unwrap(), fs::read(project.join(relative)).unwrap(), "{relative}");
        let sidecar = format!("{relative}.meta");
        assert_eq!(fs::read(stage.join(&sidecar)).unwrap(), fs::read(project.join(&sidecar)).unwrap(), "{sidecar}");
        assert!(files.contains_key(relative) && files.contains_key(sidecar.as_str()));
    }
    for required in ["meproject.ron", "build-manifest.ron", settings::SETTINGS_PATH, FALLBACK_FONT, "assets/fonts/me-ui-fallback.ttf.meta", "assets/scenes/Main.mscene.bin", "assets/scenes/Next.mscene.bin",
        "assets/scenes/Main.mscene.ron.meta", "assets/scenes/Next.mscene.ron.meta", "Library/Cache/sprite-atlas/catalog.ron"] {
        assert!(files.contains_key(required), "missing {required}");
    }
    for excluded in [INDEX, SCENE, NEXT, DISABLED, DORMANT, UNUSED, DECLARATION, base_path, variant_path] {
        assert!(!files.contains_key(excluded), "unexpected {excluded}");
    }
    let sprites = me_asset::SpriteAssetIndex::scan(&stage).unwrap();
    let catalog = me_asset::SpriteAtlasCatalog::open(&stage, &sprites).unwrap();
    let sprite = sprites.resolve(None, SPRITE).unwrap();
    let (atlas, region) = catalog.lookup(me_asset::SpriteKey { guid: sprite.meta.guid, slice_id: 0 }).unwrap();
    let page = catalog.page_path(atlas, region.page_index).unwrap();
    assert!(fs::read(page).unwrap().starts_with(b"MECOOK2R"));
    let particle = sprites.resolve(None, PARTICLE).unwrap();
    let pair = sprites.resolve_normal_pair(me_asset::SpriteKey { guid: particle.meta.guid, slice_id: 0 }).unwrap().unwrap();
    assert_eq!(pair.source.relative, NORMAL);
    #[derive(Deserialize)]
    struct RuntimeManifest { texture_payload: BTreeMap<String, String> }
    let manifest: RuntimeManifest = ron::from_str(&fs::read_to_string(stage.join("build-manifest.ron")).unwrap()).unwrap();
    let normal = &manifest.texture_payload[NORMAL];
    assert_eq!(me_asset::decode_cooked_texture_bytes(&fs::read(stage.join(normal)).unwrap()).unwrap().format, me_asset::CookedTextureFormat::Rgba8Unorm);
}

#[test]
fn android_payload_preflight_rejects_broken_dependencies_without_writing() {
    for (path, replacement, code) in [
        (REACHED, None, "AnimationAssetPreflightFailed"),
        (CONTROLLER, Some("broken controller"), "AnimationAssetPreflightFailed"),
        (DIRECT, Some("(version:1, events:[(tick:0,function:4)])"), "AnimationAssetPreflightFailed"),
        (SPRITE, Some("corrupt sprite"), "AnimationAssetPreflightFailed"),
        (DEP, None, "ScriptPreflightFailed"),
    ] {
        let fixture = Fixture::new();
        let source = fixture.project.join(path);
        if let Some(body) = replacement { fs::write(source, body).unwrap(); } else { fs::remove_file(source).unwrap(); }
        let output = fixture.stage.path().join("out");
        let args = [fixture.project.to_string_lossy().into_owned(), "--target".into(), "apk".into(), "--out".into(), output.to_string_lossy().into_owned()];
        let error = crate::android_build::run(&args).unwrap_err();
        assert_eq!(error.exit, 3, "{path}: {error}");
        assert!(error.to_string().contains(code), "{path}: {error}");
        assert!(!output.exists());
        assert!(!fixture.project.join("Library").exists());
        assert!(!fixture.project.join(settings::SETTINGS_PATH).exists());
    }
}
