use super::*;
use me_anim::anim2d::{AnimationClip2D, ClipRef, Track2D, TrackProperty2D, TrackValue2D};
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::{Collider3D, ColliderShape3D, PhysicsSettings3D, PhysicsWorld3D, RigidBody3D, SceneLayer, set_physics_settings_3d};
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
    let clip = AnimationClip2D { name: "Boot".into(), duration_ticks: 1, tracks: vec![Track2D::new(1, kind)], ..Default::default() };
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
fn private_storage_survives_a_fresh_vfs_world_and_vm() {
    let home = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let other = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let launch = |directory: &std::path::Path| {
        let (vfs, paths) = fixture(r#"
            export default {
                onEnable(ctx) {
                    if (ctx.scene.load("Missing")) throw Error("single-scene host accepted a switch");
                    const previous = ctx.storage.getItem("chapter");
                    if (previous === null) {
                        if (ctx.storage.slots.list().length || !ctx.storage.slots.save("hero", { hp: 83 }).ok ||
                            !ctx.storage.setItem("chapter", "雪原")) throw Error("private save failed");
                        ctx.setText("created");
                    } else {
                        const slot = ctx.storage.slots.load("hero");
                        if (!slot.ok) throw Error("missing slot");
                        ctx.setText(previous + ":" + slot.data.hp);
                    }
                }
            };
        "#, false);
        let mut app = App::new();
        add_plugins(&mut app);
        restore(&mut app.world, &vfs, SCENE).unwrap();
        install_storage(&mut app.world, SCENE, Some(directory));
        begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
        let text = app.world.query::<&UiText>().single(&app.world).unwrap().text.clone();
        me_script::end_play_session(&mut app.world);
        text
    };
    assert_eq!(launch(home.path()), "created");
    assert_eq!(launch(home.path()), "雪原:83");
    assert_eq!(launch(other.path()), "created");
}

#[test]
fn awake_reads_2d_colliders_and_applies_an_impulse_before_the_first_step() {
    use me_physics::{Collider2D, PhysicsWorld2D, RigidBody2D};
    let (vfs, paths) = fixture(r#"
        export default {
            onAwake(ctx) {
                const hit = ctx.raycast2D([-2, 0], [1, 0], 4);
                if (!hit || hit.toi !== 1.5) throw Error("missing F0 collider");
                ctx.addImpulse2D([2, 0]);
                ctx.setText("awake");
            }
        };
    "#, false);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    let actor = app.world.query_filtered::<me_ecs::Entity, me_ecs::With<ScriptComponents>>().single(&app.world).unwrap();
    app.world.entity_mut(actor).insert((Collider2D::default(), RigidBody2D::default()));
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "awake");
    assert_eq!(app.world.resource::<PhysicsWorld2D>().body_velocity(actor).unwrap().x, 2.0);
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
fn packaged_data_preload_settles_through_quickjs() {
    const JSON: &str = "assets/Data/Boot.json";
    const TEXT: &str = "assets/Data/ReadMe.txt";
    const HIDDEN: &str = "assets/Data/OutsideIndex.json";
    let text_meta = AssetMeta::for_path(TEXT, ImporterKind::Raw);
    let script = r#"
        export default {
            onStart(ctx) {
                const request = ctx.assets.preload(["assets/Data/Boot.json", "__TEXT_GUID__"]);
                request.promise.then(result => {
                    me.log.info("preload:" + request.status + ":" + result.loaded + ":" + result.items.map(item => item.bytes).join(","));
                }).catch(error => me.log.error("preload failed: " + error.code));
                const hidden = ctx.assets.preload(["assets/Data/OutsideIndex.json"]);
                hidden.promise.then(() => me.log.error("preload accepted an unindexed asset"))
                    .catch(error => me.log.info("hidden:" + hidden.status + ":" + error.code));
            }
        };
    "#.replace("__TEXT_GUID__", &text_meta.guid.to_string());
    let (mut vfs, mut paths) = fixture(&script, false);
    let mount = Arc::new(MemoryMount::new());
    for (path, data, meta) in [(JSON, r#"{"count":7}"#, AssetMeta::for_path(JSON, ImporterKind::Raw)),
        (TEXT, "工具文本\r\n", text_meta), (HIDDEN, "{}", AssetMeta::for_path(HIDDEN, ImporterKind::Raw))] {
        let sidecar = format!("{path}.meta");
        mount.insert(path, data.as_bytes().to_vec()).unwrap();
        mount.insert(&sidecar, meta.encode_bin().unwrap()).unwrap();
        if path != HIDDEN { paths.extend([path.to_owned(), sidecar]); }
    }
    paths.sort();
    Arc::get_mut(&mut vfs).unwrap().mount(0, mount);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut messages = Vec::new();
    while std::time::Instant::now() < deadline && messages.len() < 2 {
        app.tick(1.0 / 60.0);
        messages.extend(app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|log| log.message));
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    messages.sort();
    assert_eq!(messages, ["hidden:failed:unregistered", "preload:complete:2:11,14"]);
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

#[test]
fn packaged_ragdoll_assembles_at_startup_and_drives_skin_on_fixed_steps() {
    use me_anim::{Skeleton, SkinMatrices};
    use me_asset::gltf_skin::{CookedGltfModel, CookedJoint, CookedJointPose, CookedSkin, PrecompiledGltfModel, SkinVertexData};
    use me_base::{CookedMesh, CookedVertex, Mat4};
    use me_physics::RagdollMode;
    use me_scene::{Ragdoll3D, RagdollRuntime3D, SerializedSkinnedMesh3D};

    let model_path = "assets/Actor.glb";
    let joints = [("pelvis", None, Vec3::ZERO), ("spine", Some(0), Vec3::Y)].into_iter().map(|(name, parent, offset)| CookedJoint {
        name: name.into(), parent, inverse_bind_matrix: Mat4::from_translation(-offset).to_cols_array_2d(),
        rest_pose: CookedJointPose { translation: offset.to_array(), rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] },
    }).collect();
    let vertices = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].into_iter().map(|position| CookedVertex {
        position, normal: [0.0, 0.0, 1.0], uv: [0.0; 2], tangent: [1.0, 0.0, 0.0, 1.0],
    }).collect();
    let mesh = CookedMesh { vertices, indices: vec![0, 1, 2], aabb_min: [0.0; 3], aabb_max: [1.0, 1.0, 0.0],
        sphere_center: [0.5, 0.5, 0.0], sphere_radius: 0.71 };
    let skin = CookedSkin { joints, clips: Vec::new(), vertices: vec![SkinVertexData { joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }; 3] };
    let model = CookedGltfModel { material: Default::default(), materials: Vec::new(), sections: Vec::new(), mesh, skin: Some(Ok(skin)), warnings: Vec::new(), morph_targets: Vec::new(), morph_default_weights: Vec::new() };
    let mut authored = World::new();
    authored.spawn((SceneName("Actor".into()), LocalTransform::from_translation(Vec3::Y * 2.0),
        Ragdoll3D { start_as_ragdoll: true, ..Default::default() }));
    let mut snapshot = me_scene::capture_scene_snapshot(&mut authored, "Ragdoll");
    snapshot.entities[0].skinned_mesh_3d = Some(SerializedSkinnedMesh3D { model_path: model_path.into(), ..Default::default() });
    let mount = Arc::new(MemoryMount::new());
    mount.insert(SCENE, me_scene::format::encode_scene_bin(&snapshot).unwrap()).unwrap();
    mount.insert(model_path, PrecompiledGltfModel::encode_bin(model).unwrap()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let paths = vfs.list_paths().unwrap();

    let mut app = App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(me_anim::AnimPlugin);
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, Arc::new(vfs), &paths, SCENE, None).unwrap();
    let actor = app.world.query_filtered::<me_ecs::Entity, me_ecs::With<Ragdoll3D>>().single(&app.world).unwrap();
    assert_eq!(app.world.get::<Skeleton>(actor).unwrap().joints.len(), 2);
    let pelvis_y = |app: &App| app.world.get::<SkinMatrices>(actor).unwrap().model_space[0].w_axis.y;
    let initial = pelvis_y(&app);
    app.tick_edit_only();
    assert!(app.world.get::<RagdollRuntime3D>(actor).is_none());
    assert_eq!(pelvis_y(&app), initial);
    for _ in 0..20 { app.tick_fixed_once(); }
    let runtime = app.world.get::<RagdollRuntime3D>(actor).unwrap();
    assert_eq!((runtime.mode, runtime.body_count), (RagdollMode::Ragdoll, 2));
    assert!(pelvis_y(&app) < initial - 0.1);
}

#[test]
fn packaged_3d_physics_restores_f0_and_dispatches_collision_in_android_session() {
    use me_physics::{CharacterController3D, ColliderGeometry3D, CompoundColliderPart3D};

    let mut authored = World::new();
    let settings = PhysicsSettings3D { gravity: [0.0, -12.0, 0.0] };
    set_physics_settings_3d(&mut authored, settings);
    authored.spawn((SceneName("Floor".into()), SceneLayer(31), LocalTransform::from_translation(Vec3::NEG_Y * 0.5),
        Collider3D { restitution: 0.0, ..Default::default() }, ColliderGeometry3D::Compound { parts: vec![CompoundColliderPart3D {
            shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(3.0, 0.5, 3.0) }, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0],
        }] }));
    let script_asset = AssetMeta::for_path(SCRIPT, ImporterKind::Script);
    let controller = CharacterController3D { slope_limit_degrees: 63.0, ..Default::default() };
    authored.spawn((SceneName("Actor".into()), LocalTransform::from_translation(Vec3::Y * 3.0), UiText::default(),
        RigidBody3D::default(), Collider3D { restitution: 0.0, ..Default::default() }, controller,
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_guid: Some(script_asset.guid), script_path: SCRIPT.into(), ..Default::default() }], 2)));
    let snapshot = me_scene::capture_scene_snapshot(&mut authored, "Physics3D");
    let mount = Arc::new(MemoryMount::new());
    mount.insert(SCENE, me_scene::format::encode_scene_bin(&snapshot).unwrap()).unwrap();
    mount.insert(&format!("{SCRIPT}.meta"), ron::to_string(&script_asset).unwrap().into_bytes()).unwrap();
    mount.insert(SCRIPT, br#"
        let contacts: number = 0;
        export default {
            onEnable(ctx) {
                const hit = ctx.raycast3D([1,4,0], [0,-2,0], 10, {layerMask: 0x80000000});
                if (hit === null || hit.toi !== 4) throw Error("missing F0 floor");
                ctx.setText("F0:" + hit.toi);
                ctx.setPosition([0,2,0]);
                ctx.setCollisionMask3D(0x80000000);
            },
            onCollisionEnter3D(ctx) {
                ctx.setText("F0:4|enter:" + (++contacts));
            },
        };
    "#.to_vec()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let paths = vfs.list_paths().unwrap();
    let vfs = Arc::new(vfs);

    let mut app = App::new();
    app.add_plugin(me_app::CorePlugin);
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    let actor = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Actor").unwrap().0;
    assert_eq!(app.world.get::<CharacterController3D>(actor), Some(&controller));
    let height = |app: &App| app.world.get::<LocalTransform>(actor).unwrap().translation[1];
    let label = |app: &App| app.world.get::<UiText>(actor).unwrap().text.clone();
    let physics = app.world.resource::<PhysicsWorld3D>();
    assert_eq!(physics.gravity, settings.effective_gravity());
    assert_eq!((physics.rigid_body_count(), physics.collider_count()), (1, 2));
    let hit = physics.raycast(Vec3::Y * 4.0, Vec3::NEG_Y, 4.0).unwrap();
    assert_eq!(hit.entity, Some(actor));
    assert!((hit.toi - 1.5).abs() < 1e-5);
    assert_eq!(label(&app), "F0:4");
    app.tick_edit_only();
    assert_eq!(height(&app), 2.0);

    let dt = app.world.resource::<me_app::Time>().fixed_dt.next_up();
    app.tick(dt);
    assert!(height(&app) < 2.0);
    for _ in 1..75 { app.tick(dt); }
    assert!((0.47..0.53).contains(&height(&app)));
    assert_eq!(label(&app), "F0:4|enter:1");
}

const PREFAB: &str = "assets/Prefabs/Drone.prefab.ron";
const PREFAB_CLIP: &str = "assets/Prefabs/Drone.anim2d.ron";

fn mounted_prefab_asset(clip: &AssetMeta) -> me_scene::PrefabAsset {
    let mut world = World::new();
    let root = world.spawn((SceneName("Drone".into()), LocalTransform::from_translation(Vec3::X), UiImage::default())).id();
    world.spawn((SceneName("Drone Child".into()), LocalTransform::IDENTITY, me_ecs::ParentEntity(root), Collider3D::default()));
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(ClipRef { guid: clip.guid, path: PREFAB_CLIP.into() });
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(root)));
    world.entity_mut(root).insert(player);
    let scene = me_scene::capture_scene_snapshot(&mut world, "Drone");
    me_scene::PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities }
}

#[test]
fn mounted_prefab_spawns_from_awake_and_returns_its_linked_animated_tree() {
    let script = r#"
        let pending;
        export default {
            onAwake(ctx) {
                pending = ctx.instantiatePrefab("assets/Prefabs/Drone.prefab.ron", { parent: ctx.entity, offset: [4, 5, 6] });
                if (!pending.ok || ctx.getPrefabSpawnResult(pending.requestId) !== null) throw Error("expected pending Prefab spawn");
                ctx.setText("queued");
            },
            onFixedUpdate(ctx) {
                const result = ctx.getPrefabSpawnResult(pending.requestId);
                if (!result?.ok || ctx.getNodeInfo(result.entity).children.length !== 1) throw Error("expected spawned Prefab tree");
                ctx.setText("spawned");
            }
        };
    "#;
    let (mut vfs, _) = fixture(script, false);
    let mount = Arc::new(MemoryMount::new());
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
    let clip_meta = AssetMeta::for_path(PREFAB_CLIP, ImporterKind::Animation2DClip);
    let mut kind = TrackProperty2D::ImageFillAmount.empty_kind();
    assert!(kind.upsert_key(0, TrackValue2D::ImageFillAmount(0.375)));
    let clip = AnimationClip2D { name: "Drone".into(), duration_ticks: 1, tracks: vec![Track2D::new(1, kind)], ..Default::default() };
    mount.insert(PREFAB, ron::to_string(&mounted_prefab_asset(&clip_meta)).unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{PREFAB}.meta"), ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    mount.insert(PREFAB_CLIP, clip.to_ron().unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{PREFAB_CLIP}.meta"), clip_meta.encode_bin().unwrap()).unwrap();
    Arc::get_mut(&mut vfs).unwrap().mount(0, mount);
    let paths = vfs.list_paths().unwrap();
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    app.world.init_resource::<me_scene::scene_switch::RuntimePrefabRenderChanges>();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    let receiver = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Receiver").unwrap().0;
    assert_eq!(app.world.get::<UiText>(receiver).unwrap().text, "queued");
    assert_eq!(app.world.query::<&me_scene::PrefabInstanceNode>().iter(&app.world).count(), 0);

    me_script::sync_play_session(&mut app.world);
    let render_changes = &app.world.resource::<me_scene::scene_switch::RuntimePrefabRenderChanges>().0;
    assert_eq!(render_changes.len(), 1);
    let [root, child] = render_changes[0].0.as_slice() else { panic!("expected Prefab root and child"); };
    assert_eq!(app.world.get::<me_ecs::ParentEntity>(*root).unwrap().0, receiver);
    assert_eq!(app.world.get::<me_ecs::ParentEntity>(*child).unwrap().0, *root);
    assert_eq!(app.world.get::<LocalTransform>(*root).unwrap().translation, [5.0, 5.0, 6.0]);
    assert_eq!(app.world.get::<UiImage>(*root).unwrap().fill.amount, 0.375);
    assert!(app.world.get::<Collider3D>(*child).is_some());
    for &entity in [root, child] {
        let link = app.world.get::<me_scene::PrefabInstanceNode>(entity).unwrap();
        assert_eq!(link.instance_root, *root);
        assert_eq!(link.source.guid, Some(meta.guid));
        assert_eq!(link.source.path, PREFAB);
    }
    app.tick_fixed_once();
    assert_eq!(app.world.get::<UiText>(receiver).unwrap().text, "spawned");
}

#[test]
fn mounted_prefabs_reject_missing_and_corrupt_indexed_payloads() {
    let meta_path = format!("{PREFAB}.meta");
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab).encode_bin().unwrap();
    let empty_prefab = ron::to_string(&me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Empty".into(), entities: Vec::new() }).unwrap();
    for (include_meta, payload, expected) in [
        (false, None, "metadata is absent from the package index"),
        (true, None, "not found"),
        (true, Some(b"invalid Prefab".as_slice()), "Expected"),
        (true, Some(empty_prefab.as_bytes()), "expected one root"),
    ] {
        let (mut vfs, mut paths) = fixture("export default {};", false);
        let mount = Arc::new(MemoryMount::new());
        mount.insert(&meta_path, meta.clone()).unwrap();
        if let Some(payload) = payload { mount.insert(PREFAB, payload.to_vec()).unwrap(); }
        paths.push(PREFAB.into());
        if include_meta { paths.push(meta_path.clone()); }
        Arc::get_mut(&mut vfs).unwrap().mount(0, mount);
        let mut app = App::new();
        add_plugins(&mut app);
        restore(&mut app.world, &vfs, SCENE).unwrap();
        let error = begin(&mut app.world, vfs, &paths, SCENE, None).unwrap_err();
        assert_eq!(error.code, ErrorCode::SceneLoadFailed);
        assert!(error.message.contains(PREFAB) && error.message.to_lowercase().contains(&expected.to_lowercase()), "{error:?}");
        assert_eq!(app.world.query::<&me_scene::PrefabInstanceNode>().iter(&app.world).count(), 0);
    }
}

#[test]
fn mounted_prefab_lookup_rejects_payload_outside_an_empty_package_index() {
    let (mut vfs, paths) = fixture(r#"
        export default {
            onAwake(ctx) {
                const result = ctx.instantiatePrefab("assets/Prefabs/Drone.prefab.ron");
                if (result.ok || result.reason !== "PrefabMissing") throw Error("unindexed Prefab accepted: " + result.reason);
                ctx.setText(result.reason);
            }
        };
    "#, false);
    let mount = Arc::new(MemoryMount::new());
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
    let clip = AssetMeta::for_path(PREFAB_CLIP, ImporterKind::Animation2DClip);
    mount.insert(PREFAB, ron::to_string(&mounted_prefab_asset(&clip)).unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{PREFAB}.meta"), meta.encode_bin().unwrap()).unwrap();
    Arc::get_mut(&mut vfs).unwrap().mount(0, mount);
    let mut app = App::new();
    add_plugins(&mut app);
    restore(&mut app.world, &vfs, SCENE).unwrap();
    begin(&mut app.world, vfs, &paths, SCENE, None).unwrap();
    assert!(app.world.query::<&UiText>().iter(&app.world).any(|text| text.text == "PrefabMissing"));
    assert_eq!(app.world.query::<&me_scene::PrefabInstanceNode>().iter(&app.world).count(), 0);
}
