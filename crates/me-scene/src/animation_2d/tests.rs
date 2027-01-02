use super::*;
use crate::{RectTransform, SceneActive, SceneName, SceneOp, SCENE_SCHEMA_VERSION, SiblingIndex, TransactionBatch, TransactionLog, UiCanvas, UiImage, capture_scene_snapshot, capture_scene_subtree, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin, save_scene_ron};
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, ClipRef, ControllerRef, SpriteFrameRef, Track2D, TrackProperty2D, TrackValue2D, WrapMode2D}, controller::{AnimatorController, AnimatorTransition}};
use me_app::{App, Time};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::{LocalTransform, ParentEntity};
use me_render::SpriteRenderer;
use std::{fs, path::PathBuf, sync::atomic::{AtomicUsize, Ordering}};

#[path = "event_tests.rs"]
mod event_tests;

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("mengine-anim2d-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn asset(&self, file: &str, contents: &str, importer: ImporterKind) -> AssetGuid {
        let name = format!("assets/{file}");
        let path = self.0.join(&name);
        fs::write(&path, contents).unwrap();
        let meta = AssetMeta::for_path(&name, importer);
        meta.write(&path).unwrap();
        meta.guid
    }

    fn clip(&self, file: &str, clip: &AnimationClip2D) -> ClipRef {
        let guid = self.asset(file, &clip.to_ron().unwrap(), ImporterKind::Animation2DClip);
        ClipRef { guid, path: format!("assets/{file}") }
    }
}

impl Drop for Project {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

fn track(slot: u32, property: TrackProperty2D, keys: impl IntoIterator<Item = (u32, TrackValue2D)>) -> Track2D {
    let mut kind = property.empty_kind();
    for (tick, value) in keys { assert!(kind.upsert_key(tick, value)); }
    Track2D::new(slot, kind)
}

fn sprite(id: u32) -> TrackValue2D {
    TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: AssetGuid::from_hash(b"frames"), sprite_path: "assets/Frames.png".into(), sprite_slice_id: id })
}

fn clip(wrap_mode: WrapMode2D) -> AnimationClip2D {
    use TrackProperty2D::*;
    use TrackValue2D::{AnchoredPosition as Position, Opacity, Rgb};
    AnimationClip2D { wrap_mode, tracks: vec![
        track(0, SpriteFrame, [(0, sprite(3)), (15, sprite(7)), (30, sprite(11)), (45, sprite(19)), (60, sprite(23))]),
        track(1, ImageRgb, [(0, Rgb([1.0, 0.0, 0.0])), (30, Rgb([0.0, 1.0, 0.0])), (60, Rgb([0.0, 0.0, 1.0]))]),
        track(1, ImageOpacity, [(0, Opacity(0.25)), (30, Opacity(0.75)), (60, Opacity(0.0))]),
        track(1, AnchoredPosition, [(0, Position([0.0, 0.0])), (60, Position([120.0, 60.0]))]),
    ], ..AnimationClip2D::default() }
}

fn set_driver(world: &mut World, owner: Entity, target: Entity, driver: AnimationDriver2D) {
    let mut player = AnimationPlayer2D::default();
    player.driver = driver;
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(target)));
    world.entity_mut(owner).insert(player);
}

fn setup() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let canvas = app.world.spawn(UiCanvas::default()).id();
    let image = app.world.spawn((ParentEntity(canvas), UiImage::default())).id();
    let player = app.world.spawn((LocalTransform::IDENTITY, SpriteRenderer::default())).id();
    (app, player, image)
}

fn steps(app: &mut App, count: u32) {
    let dt = app.world.resource::<Time>().fixed_dt;
    for _ in 0..count { app.tick(dt); }
}

fn assert_pose(app: &App, player: Entity, image: Entity, tick: f64, id: u32, color: [f32; 4], pos: [f32; 2]) {
    let world = &app.world;
    assert_eq!(world.resource::<AnimationRuntime2D>().frame(player).unwrap().tick, Some(tick));
    assert_eq!(world.get::<SpriteRenderer>(player).unwrap().sprite_slice_id, id);
    let image_component = world.get::<UiImage>(image).unwrap();
    assert!(image_component.raycast_target);
    assert_eq!(image_component.color, color);
    assert_eq!(world.get::<RectTransform>(image).unwrap().anchored_position, pos);
}

#[test]
fn sprite_ik_k2_local_translation_uses_archived_target_at_fixed_steps() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scene = crate::format::load_fixture_ron_as_current(&root.join("assets/sprite-ik-2d/scenes/K2_OverReach.mscene.ron")).unwrap();
    let mut app = App::new();
    app.add_plugin(me_app::CorePlugin);
    app.add_plugin(AnimationPlugin2D);
    let entities = restore_scene_snapshot(&mut app.world, &scene);
    let (owner, target) = (entities[&2], entities[&4]);
    let player = app.world.get::<AnimationPlayer2D>(owner).unwrap();
    assert_eq!(player.bindings()[&1].target(&app.world), Some(target));
    assert_eq!(app.world.get::<SceneName>(target).unwrap().0, "IkTarget");

    let baseline = [1.0, 2.0, 3.0];
    app.world.get_mut::<LocalTransform>(target).unwrap().translation = baseline;
    let assets = AnimationAssets2D::load(&mut app.world, &root).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    app.tick_edit_only();
    let ik = app.world.get::<me_render::SpriteIk2D>(entities[&3]).unwrap();
    assert_eq!(ik.solvers[0].target.resolve_target(&app.world), Some(target));
    let mut previous = 0_u32;
    for (frame, expected) in [(0, [0.0, 3.0, 0.0]), (14, [0.0, 3.0, 0.0]), (15, [3.0, 0.0, 0.0]), (29, [3.0, 0.0, 0.0]), (30, [0.2, 0.0, 0.0]), (60, [0.2, 0.0, 0.0])] {
        for _ in previous..frame { app.tick_fixed_once(); }
        previous = frame;
        let runtime = app.world.resource::<AnimationRuntime2D>();
        assert_eq!(runtime.steps(), u64::from(frame));
        assert_eq!(runtime.frame(owner).unwrap().tick, Some(f64::from(frame)));
        let local = app.world.get::<LocalTransform>(target).unwrap().translation;
        let world = app.world.get::<me_ecs::WorldTransform>(target).unwrap().translation().to_array();
        assert_eq!(local, expected, "local translation at F{frame}");
        assert_eq!(world, expected, "world translation at F{frame}");
        println!("slot 1 -> IkTarget, F{frame}: {local:?}");
    }
    AnimationRuntime2D::stop(&mut app.world);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().translation, baseline);
}

#[test]
fn fixed_steps_publish_f0_keep_clip_frozen_and_distinguish_loop_and_once() {
    let project = Project::new();
    let (mut app, player, image) = setup();
    let looping = project.clip("Loop.anim2d.ron", &clip(WrapMode2D::Loop));
    let once = project.clip("Once.anim2d.ron", &clip(WrapMode2D::Once));
    set_driver(&mut app.world, player, image, AnimationDriver2D::Timeline(looping.clone()));
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    fs::write(project.0.join(&looping.path), "edited after load").unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_pose(&app, player, image, 0.0, 3, [1.0, 0.0, 0.0, 0.25], [0.0, 0.0]);
    steps(&mut app, 14);
    assert_eq!(app.world.get::<SpriteRenderer>(player).unwrap().sprite_slice_id, 3);
    steps(&mut app, 1);
    assert_pose(&app, player, image, 15.0, 7, [0.5, 0.5, 0.0, 0.5], [30.0, 15.0]);
    app.tick_edit_only();
    assert_eq!(app.world.resource::<AnimationRuntime2D>().steps(), 15);
    steps(&mut app, 45);
    assert_pose(&app, player, image, 0.0, 3, [1.0, 0.0, 0.0, 0.25], [0.0, 0.0]);
    steps(&mut app, 15);
    assert_pose(&app, player, image, 15.0, 7, [0.5, 0.5, 0.0, 0.5], [30.0, 15.0]);

    AnimationRuntime2D::stop(&mut app.world);
    set_driver(&mut app.world, player, image, AnimationDriver2D::Timeline(once));
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    steps(&mut app, 60);
    assert_pose(&app, player, image, 60.0, 23, [0.0, 0.0, 1.0, 0.0], [120.0, 60.0]);
    steps(&mut app, 15);
    assert_pose(&app, player, image, 60.0, 23, [0.0, 0.0, 1.0, 0.0], [120.0, 60.0]);
    AnimationRuntime2D::stop(&mut app.world);
    assert_eq!(app.world.get::<UiImage>(image).unwrap().color, [1.0; 4]);
    assert_eq!(app.world.get::<RectTransform>(image).unwrap().anchored_position, [0.0; 2]);
}

#[test]
fn animator_f30_releases_missing_channels_and_ignores_unreachable_motion() {
    let project = Project::new();
    let (mut app, player, image) = setup();
    let mut idle = project.clip("Idle.anim2d.ron", &clip(WrapMode2D::Loop));
    let mut alert = clip(WrapMode2D::Once);
    alert.tracks = vec![track(0, TrackProperty2D::SpriteFrame, [(0, sprite(19))])];
    let alert = project.clip("Alert.anim2d.ron", &alert);
    let mut controller = AnimatorController::default();
    controller.states[0].motion_2d = Some(idle.clone());
    controller.states[1].motion_2d = Some(alert.clone());
    controller.states[2].motion_2d = Some(ClipRef { guid: AssetGuid::from_hash(b"unreachable"), path: String::new() });
    controller.transitions = vec![AnimatorTransition {
        from_state: "Idle".into(), to_state: controller.states[1].name.clone(), duration: 9.0,
        blend_2d: Default::default(),
        has_exit_time: true, exit_time: 0.5, condition: None,
    }];
    let guid = project.asset("Machine.controller.ron", &ron::to_string(&controller).unwrap(), ImporterKind::AnimatorController);
    let path = "assets/Machine.controller.ron".to_owned();
    set_driver(&mut app.world, player, image, AnimationDriver2D::Animator(ControllerRef { guid, path }));
    // Move the Asset+sidecar and occupy its old path. The controller keeps the stale hint.
    let source = project.0.join(&idle.path);
    let moved = project.0.join("assets/Moved.anim2d.ron");
    fs::rename(&source, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    fs::write(&source, "not our Clip").unwrap();
    AssetMeta::for_path("assets/Replacement.anim2d.ron", ImporterKind::Animation2DClip).write(&source).unwrap();
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    assert!(assets.clip(&idle).is_ok());
    assert!(assets.clip(controller.states[2].motion_2d.as_ref().unwrap()).is_err());
    idle.guid = AssetGuid::from_hash(b"wrong identity");
    let index = me_asset::AnimationAssetIndex::scan(&project.0).unwrap();
    assert!(index.resolve(idle.guid, &idle.path, ImporterKind::Animation2DClip).unwrap_err().contains("identity conflict"));

    AnimationRuntime2D::begin(&mut app.world, assets);
    steps(&mut app, 29);
    assert_eq!(app.world.resource::<AnimationRuntime2D>().frame(player).unwrap().state.as_deref(), Some("Idle"));
    assert_eq!(app.world.get::<SpriteRenderer>(player).unwrap().sprite_slice_id, 7);
    steps(&mut app, 1);
    assert_pose(&app, player, image, 0.0, 19, [1.0; 4], [0.0; 2]);
    assert_eq!(app.world.resource::<AnimationRuntime2D>().frame(player).unwrap().clip, Some(alert.guid));
}

#[test]
fn hierarchy_conflict_isolates_faults_and_releases_only_unowned_channels() {
    use TrackProperty2D::*;
    let project = Project::new();
    let (mut app, later, target) = setup();
    app.world.entity_mut(later).insert(SiblingIndex(1));
    let parent = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(0))).id();
    let earlier = app.world.spawn((ParentEntity(parent), SiblingIndex(99))).id();
    let make_clip = |alpha, tracks: Vec<Track2D>| {
        let mut tracks = tracks;
        tracks.push(track(1, ImageOpacity, [(0, TrackValue2D::Opacity(alpha))]));
        AnimationClip2D { tracks, ..Default::default() }
    };
    let later_clip = project.clip("later.anim2d.ron", &make_clip(0.75, vec![]));
    let earlier_clip = project.clip("earlier.anim2d.ron", &make_clip(0.25, vec![
        track(1, ImageRgb, [(0, TrackValue2D::Rgb([0.5; 3]))]),
        track(2, ImageRgb, [(0, TrackValue2D::Rgb([0.0; 3]))]),
        track(1, TextOpacity, [(0, TrackValue2D::Opacity(0.0))]),
    ]));
    set_driver(&mut app.world, later, target, AnimationDriver2D::Timeline(later_clip));
    set_driver(&mut app.world, earlier, target, AnimationDriver2D::Timeline(earlier_clip));
    app.world.get_mut::<AnimationPlayer2D>(earlier).unwrap().set_binding(2, Some(RuntimeAnimationTarget2D::Missing(9999)));

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    let world = &mut app.world;
    assert_eq!(world.get::<UiImage>(target).unwrap().color, [0.5, 0.5, 0.5, 0.25]);
    let diags = world.resource_mut::<AnimationRuntime2D>().take_diagnostics();
    assert_eq!(diags.len(), 3);
    assert!(diags.iter().any(|diag| diag.key.kind == AnimationFaultKind2D::Overridden && diag.winner == Some(earlier)));
    assert!(diags.iter().any(|diag| diag.key.kind == AnimationFaultKind2D::ComponentMissing && diag.key.property == Some(TextOpacity)));
    assert!(diags.iter().any(|diag| diag.key.kind == AnimationFaultKind2D::TargetMissing && diag.key.target_id == Some(9999)));
    AnimationRuntime2D::refresh(world);
    assert!(world.resource_mut::<AnimationRuntime2D>().take_diagnostics().is_empty());
    world.entity_mut(parent).insert(SceneActive(false));
    AnimationRuntime2D::refresh(world);
    assert_eq!(world.get::<UiImage>(target).unwrap().color, [1.0, 1.0, 1.0, 0.75]);
    world.entity_mut(parent).insert(SceneActive(true));
    AnimationRuntime2D::refresh(world);
    assert_eq!(world.get::<UiImage>(target).unwrap().color, [0.5, 0.5, 0.5, 0.25]);
    assert_eq!(world.resource_mut::<AnimationRuntime2D>().take_diagnostics().len(), 3);
}

fn submit(world: &mut World, log: &mut TransactionLog, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Bind animation test".into(), ops }).unwrap().1
}

#[test]
fn stable_bindings_roundtrip_copy_and_survive_delete_undo_with_new_generation() {
    let project = Project::new();
    let (mut app, owner, target) = setup();
    let world = &mut app.world;
    let external = world.spawn(LocalTransform::IDENTITY).id();
    let root = world.spawn(LocalTransform::IDENTITY).id();
    let clip = project.clip("Clip.anim2d.ron", &clip(WrapMode2D::Loop));
    set_driver(world, owner, target, AnimationDriver2D::Timeline(clip));
    let mut component = world.get_mut::<AnimationPlayer2D>(owner).unwrap();
    component.set_binding(0, Some(RuntimeAnimationTarget2D::bind(external)));
    component.set_binding(2, Some(RuntimeAnimationTarget2D::bind(external)));
    component.set_binding(3, Some(RuntimeAnimationTarget2D::Missing(external.to_bits())));
    world.entity_mut(owner).insert(ParentEntity(root));
    world.entity_mut(target).insert(ParentEntity(root));
    let mut log = TransactionLog::new(32);
    submit(world, &mut log, vec![
        SceneOp::SetName { entity_bits: target.to_bits(), name: "Renamed target".into() },
        SceneOp::SetParent { entity_bits: target.to_bits(), parent_bits: Some(owner.to_bits()) },
    ]);
    let snapshot = capture_scene_snapshot(world, "stable slots");
    assert_eq!(snapshot.schema_version, SCENE_SCHEMA_VERSION);
    let ron = project.0.join("Scene.mscene.ron");
    let bin = project.0.join("Scene.mscene.bin");
    save_scene_ron(&ron, &snapshot).unwrap();
    save_scene_bin(&bin, &snapshot).unwrap();
    assert_eq!(load_scene_ron(&ron).unwrap(), snapshot);
    let reopened = load_scene_bin(&bin).unwrap();
    assert_eq!(reopened, snapshot);
    let restored = restore_scene_snapshot(world, &reopened);
    let [root, owner, target, external] = [root, owner, target, external].map(|entity| restored[&entity.to_bits()]);
    let player = world.get::<AnimationPlayer2D>(owner).unwrap();
    assert_eq!(player.bindings()[&1].target(world), Some(target));
    assert_eq!(world.get::<SceneName>(target).unwrap().0, "Renamed target");
    assert_eq!(world.get::<ParentEntity>(target).unwrap().0, owner);
    assert!(!player.bindings().contains_key(&0));

    let subtree = capture_scene_subtree(world, root).unwrap();
    let paste = || SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] };
    let copy = submit(world, &mut log, vec![paste()]);
    let copied_player = copy.iter().find_map(|&entity| world.get::<AnimationPlayer2D>(entity)).unwrap();
    let copied_target = copied_player.bindings()[&1].target(world).unwrap();
    assert!(copy.contains(&copied_target) && copied_target != target);
    assert_eq!(copied_player.bindings()[&2].target(world), Some(external));
    let mut cross_scene = World::new();
    let cross = submit(&mut cross_scene, &mut TransactionLog::new(16), vec![paste()]);
    let cross_player = cross.iter().find_map(|&entity| cross_scene.get::<AnimationPlayer2D>(entity)).unwrap();
    let external_id = crate::scene_record_id(world, external).unwrap();
    assert_eq!(copied_player.bindings()[&2], RuntimeAnimationTarget2D::Entity { entity: external, stable_id: external_id });
    assert_eq!(cross_player.bindings()[&2], RuntimeAnimationTarget2D::Missing(external_id));

    let original_id = player_id(world, owner);
    submit(world, &mut log, vec![SceneOp::Despawn { entity_bits: target.to_bits() }]);
    assert_eq!(world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1], RuntimeAnimationTarget2D::Missing(original_id));
    let deleted = capture_scene_snapshot(world, "deleted");
    let missing = &deleted.entities.iter().find(|record| record.stable_id == owner.to_bits()).unwrap().animation_player_2d.as_ref().unwrap().bindings[0];
    assert_eq!(missing.target, AnimationTarget2D::Missing(original_id));
    log.undo(world).unwrap();
    let resurrected = world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1].target(world).unwrap();
    assert_ne!(resurrected, target);
    assert_eq!(world.get::<SceneName>(resurrected).unwrap().0, "Renamed target");
    log.redo(world).unwrap();
    assert_eq!(world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1], RuntimeAnimationTarget2D::Missing(original_id));
    log.undo(world).unwrap();
    let resurrected = world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1].target(world).unwrap();
    let recycled = world.despawn_no_free(resurrected).unwrap();
    world.spawn_at(recycled, LocalTransform::IDENTITY).unwrap();
    assert_eq!(recycled.index_u32(), resurrected.index_u32());
    assert_eq!(world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1].target(world), None);
}

fn player_id(world: &World, owner: Entity) -> u64 {
    world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1].stable_id()
}

#[test]
fn isolated_preview_supports_end_tick_and_reports_only_invalid_sprite_track() {
    let (mut app, owner, image) = setup();
    let clip = clip(WrapMode2D::Loop);
    let guid = AssetGuid::from_hash(b"preview");
    set_driver(&mut app.world, owner, image, AnimationDriver2D::Unassigned);
    let authored = capture_scene_snapshot(&mut app.world, "Author");
    let TrackValue2D::SpriteFrame(missing) = sprite(23) else { unreachable!() };
    let faults = SpriteFaults2D::from([(sprite_reference_2d(&missing), "slice #23 is missing".into())]);
    let pose = sample_animation_preview_2d(&app.world, owner, guid, &clip, 60.0, &faults);
    assert_eq!(pose.diagnostics().len(), 1);
    assert_eq!(pose.diagnostics()[0].key.kind, AnimationFaultKind2D::MissingSpriteSlice);
    assert_eq!(pose.writes().len(), 3);
    let mut preview = World::new();
    let entities = restore_scene_snapshot(&mut preview, &authored);
    pose.apply_to_preview(&mut preview, &entities);
    let preview_image = entities[&image.to_bits()];
    assert_eq!(preview.get::<UiImage>(preview_image).unwrap().color, [0.0, 0.0, 1.0, 0.0]);
    assert_eq!(preview.get::<RectTransform>(preview_image).unwrap().anchored_position, [120.0, 60.0]);
    assert_eq!(capture_scene_snapshot(&mut app.world, "Author"), authored);
}

#[test]
fn explicit_play_pause_and_delete_undo_keep_current_tick_and_channel_baselines() {
    let project = Project::new();
    let (mut app, owner, target) = setup();
    let reference = project.clip("manual.anim2d.ron", &clip(WrapMode2D::Loop));
    set_driver(&mut app.world, owner, target, AnimationDriver2D::Timeline(reference));
    app.world.get_mut::<AnimationPlayer2D>(owner).unwrap().play_on_awake = false;
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    steps(&mut app, 2);
    assert_eq!(app.world.get::<UiImage>(target).unwrap().color, [1.0; 4]);
    AnimationRuntime2D::play(&mut app.world, owner);
    assert_pose(&app, owner, target, 0.0, 3, [1.0, 0.0, 0.0, 0.25], [0.0; 2]);
    steps(&mut app, 15);
    app.world.resource_mut::<AnimationRuntime2D>().pause_player(owner);
    steps(&mut app, 1);
    assert_pose(&app, owner, target, 15.0, 7, [0.5, 0.5, 0.0, 0.5], [30.0, 15.0]);

    let world = &mut app.world;
    let mut log = TransactionLog::default();
    submit(world, &mut log, vec![SceneOp::Despawn { entity_bits: target.to_bits() }]);
    AnimationRuntime2D::refresh(world);
    assert_eq!(world.get::<SpriteRenderer>(owner).unwrap().sprite_slice_id, 7);
    assert_eq!(world.resource_mut::<AnimationRuntime2D>().take_diagnostics().len(), 3);
    log.undo(world).unwrap();
    let restored = world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&1].target(world).unwrap();
    AnimationRuntime2D::refresh(world);
    assert_pose(&app, owner, restored, 15.0, 7, [0.5, 0.5, 0.0, 0.5], [30.0, 15.0]);

    AnimationRuntime2D::stop_player(&mut app.world, owner);
    assert_eq!(app.world.get::<UiImage>(restored).unwrap().color, [1.0; 4]);
    assert_eq!(app.world.get::<RectTransform>(restored).unwrap().anchored_position, [0.0; 2]);
}

#[test]
fn image_fill_preview_and_play_restore_the_author_amount_exactly() {
    use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
    use TrackProperty2D::{ImageFillAmount, ImageOpacity};
    use TrackValue2D::{ImageFillAmount as Amount, Opacity};

    let project = Project::new();
    let (mut app, owner, image) = setup();
    let author = UiImage {
        draw_mode: SpriteDrawMode::Simple,
        fill: ImageFillConfig { method: ImageFillMethod::Radial180, origin: 3, amount: -0.0, clockwise: false },
        color: [0.25, 0.5, 1.0, 0.75],
        ..UiImage::default()
    };
    app.world.entity_mut(image).insert(author.clone());
    let clip = AnimationClip2D { tracks: vec![
        track(1, ImageFillAmount, [(0, Amount(0.25)), (60, Amount(0.75))]),
        track(1, ImageOpacity, [(0, Opacity(0.5))]),
    ], ..Default::default() };
    let reference = project.clip("Fill.anim2d.ron", &clip);
    set_driver(&mut app.world, owner, image, AnimationDriver2D::Timeline(reference.clone()));

    let snapshot = capture_scene_snapshot(&mut app.world, "Author");
    let mut preview = World::new();
    let ids = restore_scene_snapshot(&mut preview, &snapshot);
    let pose = sample_animation_preview_2d(&app.world, owner, reference.guid, &clip, 30.0, &Default::default());
    pose.apply_to_preview(&mut preview, &ids);
    let preview_image = preview.get::<UiImage>(ids[&image.to_bits()]).unwrap();
    assert_eq!(preview_image.fill, ImageFillConfig { amount: 0.5, ..author.fill });
    assert_eq!(preview_image.draw_mode, author.draw_mode);
    assert_eq!(preview_image.color, [0.25, 0.5, 1.0, 0.5]);
    assert_eq!(app.world.get::<UiImage>(image).unwrap().fill.amount.to_bits(), (-0.0_f32).to_bits());

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.get::<UiImage>(image).unwrap().fill.amount, 0.25);
    steps(&mut app, 30);
    let live = app.world.get::<UiImage>(image).unwrap();
    assert_eq!(live.fill, ImageFillConfig { amount: 0.5, ..author.fill });
    assert_eq!(live.draw_mode, author.draw_mode);
    assert_eq!(live.color, preview_image.color);

    let snapshot = capture_scene_snapshot(&mut app.world, "During playback");
    let saved = snapshot.entities.iter().find(|record| record.stable_id == image.to_bits()).unwrap().ui_image.as_ref().unwrap();
    assert_eq!(saved.fill.amount.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(saved.color, author.color);

    // A positive-zero current value must still restore the negative-zero author baseline.
    app.world.get_mut::<UiImage>(image).unwrap().fill.amount = 0.0;
    AnimationRuntime2D::stop(&mut app.world);
    let restored = app.world.get::<UiImage>(image).unwrap();
    assert_eq!(restored.fill.amount.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(restored.fill, author.fill);
    assert_eq!(restored.draw_mode, author.draw_mode);
    assert_eq!(restored.color, author.color);
}

#[test]
fn animation_runtime_tracks_fixed_step_changes_during_play() {
    let project = Project::new();
    let (mut app, player, image) = setup();
    let motion = project.clip("StepChange.anim2d.ron", &clip(WrapMode2D::Once));
    set_driver(&mut app.world, player, image, AnimationDriver2D::Timeline(motion));
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    steps(&mut app, 1);
    let tick = |app: &App| app.world.resource::<AnimationRuntime2D>().frame(player).unwrap().tick.unwrap();
    assert!((tick(&app) - 7.5).abs() < 1e-6);
    app.world.resource_mut::<Time>().fixed_dt = 0.25;
    steps(&mut app, 1);
    assert!((tick(&app) - 22.5).abs() < 1e-6);
    app.world.resource_mut::<Time>().fixed_dt = 0.0625;
    steps(&mut app, 1);
    assert!((tick(&app) - 26.25).abs() < 1e-6);
}

#[test]
fn paused_players_reorder_immediately_without_waiting_for_post_update() {
    use me_ecs::SiblingIndex;
    use TrackProperty2D::ImageOpacity;
    use TrackValue2D::Opacity;

    let project = Project::new();
    let (mut app, player_a, target) = setup();
    let player_b = app.world.spawn((
        me_ecs::LocalTransform::IDENTITY,
        me_ecs::WorldTransform::IDENTITY,
        SiblingIndex(1),
        AnimationPlayer2D::default(),
    )).id();
    app.world.entity_mut(player_a).insert(SiblingIndex(0));

    let clip_a = AnimationClip2D { tracks: vec![track(1, ImageOpacity, [(0, Opacity(0.25))])], ..Default::default() };
    let clip_b = AnimationClip2D { tracks: vec![track(1, ImageOpacity, [(0, Opacity(0.75))])], ..Default::default() };
    let ref_a = project.clip("OpacityA.anim2d.ron", &clip_a);
    let ref_b = project.clip("OpacityB.anim2d.ron", &clip_b);
    set_driver(&mut app.world, player_a, target, AnimationDriver2D::Timeline(ref_a));
    set_driver(&mut app.world, player_b, target, AnimationDriver2D::Timeline(ref_b));

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert!((app.world.get::<UiImage>(target).unwrap().color[3] - 0.25).abs() < 1e-6);

    app.world.resource_mut::<AnimationRuntime2D>().pause_player(player_a);
    app.world.resource_mut::<AnimationRuntime2D>().pause_player(player_b);

    // Swap sibling order directly on World without running PostUpdate.
    app.world.get_mut::<SiblingIndex>(player_a).unwrap().0 = 10;
    app.world.get_mut::<SiblingIndex>(player_b).unwrap().0 = 0;
    AnimationRuntime2D::refresh(&mut app.world);
    assert!((app.world.get::<UiImage>(target).unwrap().color[3] - 0.75).abs() < 1e-6);
}
