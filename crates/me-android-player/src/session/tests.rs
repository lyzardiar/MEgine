use super::*;
use me_anim::anim2d::{AnimationClip2D, ClipRef, Track2D, TrackProperty2D, TrackValue2D};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::LocalTransform;
use me_platform::MemoryMount;
use me_scene::{SceneName, UiCanvas, UiImage, UiText, animation_2d::{AnimationDriver2D, AnimationPlayer2D, RuntimeAnimationTarget2D}};
use me_script::{ScriptComponents, ScriptSlot};

const SCENE: &str = "assets/scenes/Boot.mscene.bin";
const CLIP: &str = "assets/Boot.anim2d.ron";
const SCRIPT: &str = "scripts/receiver.ts";
const DEP: &str = "scripts/value.ts";

fn fixture(script: &str, with_markers: bool) -> (Arc<Vfs>, Vec<String>) {
    let mount = Arc::new(MemoryMount::new());
    let motion = AssetMeta::for_path(CLIP, ImporterKind::Animation2DClip);
    let receiver = AssetMeta::for_path(SCRIPT, ImporterKind::Script);
    let mut kind = TrackProperty2D::ImageFillAmount.empty_kind();
    assert!(kind.upsert_key(0, TrackValue2D::ImageFillAmount(0.25)));
    assert!(kind.upsert_key(1, TrackValue2D::ImageFillAmount(0.75)));
    let clip = AnimationClip2D { name: "Boot".into(), duration_ticks: 1, tracks: vec![Track2D { slot: 1, kind }], ..Default::default() };
    let mut world = World::new();
    let entity = world.spawn((SceneName("Receiver".into()), LocalTransform::IDENTITY, UiCanvas::default(), UiText::default(), UiImage::default(),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_guid: Some(receiver.guid), script_path: "scripts/old.ts".into(), ..Default::default() }], 2))).id();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(ClipRef { guid: motion.guid, path: "assets/Old.anim2d.ron".into() });
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(entity)));
    world.entity_mut(entity).insert(player);
    let snapshot = me_scene::capture_scene_snapshot(&mut world, "Boot");
    mount.insert(SCENE, me_scene::format::encode_scene_bin(&snapshot).unwrap()).unwrap();
    let mut clip = clip.to_ron().unwrap();
    if with_markers {
        let close = clip.rfind(')').unwrap();
        clip.insert_str(close, r#"events: [(tick: 0, slot: 1, function: "mark", param: String("head")),
            (tick: 1, slot: 1, function: "mark", param: String("body"))],"#);
    }
    for (path, bytes) in [(CLIP, clip), (SCRIPT, script.into()), (DEP, "export const initial: number = 7;".into())] {
        mount.insert(path, bytes.into_bytes()).unwrap();
    }
    for (path, meta) in [(CLIP, motion), (SCRIPT, receiver)] {
        mount.insert(&format!("{path}.meta"), ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let paths = vfs.list_paths().unwrap();
    (Arc::new(vfs), paths)
}

#[test]
fn vfs_motion_and_quickjs_share_f0_and_first_fixed_update() {
    let (vfs, paths) = fixture(r#"
        import {initial} from "./value.ts";
        let count: number = initial;
        export default {
            onEnable(ctx) { ctx.setText("F0:" + count); },
            onFixedUpdate(ctx) { ctx.setText("fixed:" + (++count)); }
        };
    "#, false);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    let entity = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Receiver").unwrap().0;
    let read = |app: &App| (app.world.get::<UiText>(entity).unwrap().text.clone(), app.world.resource::<AnimationRuntime2D>().steps());
    assert_eq!(read(&app), ("F0:7".into(), 0));
    app.tick_edit_only();
    assert_eq!(read(&app), ("F0:7".into(), 0));
    app.tick_fixed_once();
    assert_eq!(read(&app), ("fixed:8".into(), 1));
    app.tick_edit_only();
    app.tick_fixed_once();
    assert_eq!(read(&app), ("fixed:9".into(), 2));
}

#[test]
fn startup_reports_quickjs_initialization_failure() {
    let (vfs, paths) = fixture("export default { onEnable() { throw Error('boot probe'); } };", false);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    let error = begin(&mut app.world, vfs, &paths, SCENE, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::ScriptInitFailed);
    assert!(error.message.contains("boot probe"));
}

#[test]
#[ignore = "run with the integrated 58cc7e0 animation event pipeline"]
fn packaged_clip_dispatches_f0_once_and_f1_through_quickjs() {
    let (vfs, paths) = fixture(r#"
        export default {
            onEnable(ctx) { ctx.setText("enabled"); },
            mark(label, event, ctx) { ctx.setText(ctx.getText() + "|" + label + "@" + event.tick); }
        };
    "#, true);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    let entity = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Receiver").unwrap().0;
    let text = |app: &App| app.world.get::<UiText>(entity).unwrap().text.clone();
    assert_eq!(text(&app), "enabled|head@0");
    app.tick_edit_only();
    assert_eq!(text(&app), "enabled|head@0");
    app.tick_fixed_once();
    assert_eq!(text(&app), "enabled|head@0|body@1");
}
