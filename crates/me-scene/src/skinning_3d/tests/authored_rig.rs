use super::*;
use crate::rig_3d::{RigAvatarMask3D, RigJointRef3D, RigLayer3D, RigRootMotion3D, RigTwoBoneIk3D, SerializedRig3D};
use me_anim::{AuthoredRigPlayback3D, RootMotionDelta};

fn joint_ref(path: &[&str]) -> RigJointRef3D {
    RigJointRef3D { path: path.iter().map(|part| (*part).into()).collect() }
}

fn runtime(world: &World, entity: Entity) -> &AuthoredRigPlayback3D { world.get::<AuthoredRigPlayback3D>(entity).unwrap() }

#[test]
fn aim_3d_deforms_an_imported_skin_and_clears_when_paused_or_rebound() {
    let fixture = Fixture::new();
    let source = fixture.model("Aim", 1.0);
    let other = fixture.model("AimOtherSkin", 1.0);
    let skin = SkinnedMesh3D { playing: false, ..binding(&source, 0.5) };
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    let plain = app.world.spawn((LocalTransform::IDENTITY, skin.clone())).id();
    let joint = joint_ref(&["Root"]);
    let config = SerializedRig3D { root_motion: Some(RigRootMotion3D { enabled: true, joint: joint.clone(), apply_to_transform: false }), ..Default::default() };
    let authored = app.world.spawn((LocalTransform::IDENTITY, skin, config.clone())).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let vertex = |world: &World, entity| Mat4::from_cols_array_2d(&world.get::<SkinMatrices>(entity).unwrap().palette[0].cols).transform_point3(Vec3::X);
    let at = |actual: Vec3, expected: Vec3| assert!(actual.abs_diff_eq(expected, 1e-5), "{actual:?} != {expected:?}");
    let origin = Vec3::X * 0.5;
    at(vertex(&app.world, plain), origin + Vec3::X);
    at(vertex(&app.world, authored), Vec3::X);
    let mut aim = RigAim3D { joint, target: origin + Vec3::Y, local_axis: Vec3::X, weight: 0.5 };
    set_runtime_aim_3d(&mut app.world, plain, Some(&aim)).unwrap();
    at(vertex(&app.world, plain), origin + (Vec3::X + Vec3::Y).normalize());
    aim.target = Vec3::Y;
    aim.weight = 1.0;
    set_runtime_aim_3d(&mut app.world, authored, Some(&aim)).unwrap();
    app.tick_fixed_once();
    at(vertex(&app.world, authored), Vec3::Y);
    let mut cache = RigPreviewCache3D::default();
    let preview = cache.sample_with_aim(&app.world, authored, &config, Some(&aim), 0.0).unwrap();
    let actual = Mat4::from_cols_array_2d(&preview.matrices.palette[0].cols).transform_point3(Vec3::X);
    at(actual, vertex(&app.world, authored));

    aim.target = Vec3::ZERO;
    let degenerate = cache.sample_with_aim(&app.world, authored, &config, Some(&aim), 0.0).unwrap();
    at(Mat4::from_cols_array_2d(&degenerate.matrices.palette[0].cols).transform_point3(Vec3::X), Vec3::X);
    aim.joint = joint_ref(&["Missing"]);
    assert!(set_runtime_aim_3d(&mut app.world, authored, Some(&aim)).is_err());
    at(vertex(&app.world, authored), Vec3::Y);
    app.world.entity_mut(plain).remove::<AimConstraint3D>();
    app.tick_fixed_once();
    at(vertex(&app.world, plain), origin + Vec3::X);
    app.world.entity_mut(authored).insert(binding(&other, 0.5));
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert!(app.world.get::<AimConstraint3D>(authored).is_none());
    at(vertex(&app.world, authored), Vec3::X);
}

#[cfg(all(feature = "script", feature = "animation", not(target_arch = "wasm32")))]
#[test]
fn aim_3d_scene_script_sets_and_clears_the_imported_skin_in_fixed_update() {
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session};

    struct AimScript;
    impl ScriptSourceLoader for AimScript {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let source = r#"
                export default {
                    onStart(ctx) {
                        ctx.setAimConstraint3D({ jointPath: ["Root"], localAxis: [1, 0, 0], modelTarget: [0.5, 1, 0], weight: 1 });
                    },
                    onFixedUpdate(ctx) {
                        this.steps = (this.steps ?? 0) + 1;
                        if (this.steps === 2) ctx.setAimConstraint3D(null);
                    }
                };
            "#;
            Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: source.into(), source_map_v3: None, content_blake3: *blake3::hash(source.as_bytes()).as_bytes() })
        }
    }

    let fixture = Fixture::new();
    let source = fixture.model("ScriptAim", 1.0);
    let skin = SkinnedMesh3D { playing: false, ..binding(&source, 0.5) };
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.add_plugin(ScriptPlugin);
    crate::skinning_3d::events::install(&mut app);
    let slot = ScriptSlot { slot_id: 1, script_path: "assets/aim.js".into(), ..Default::default() };
    let owner = app.world.spawn((LocalTransform::IDENTITY, skin, ScriptComponents::from_slots(vec![slot], 2))).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let mut options = ScriptSessionOptions::editor(".", None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(AimScript));
    begin_play_session(&mut app.world, options).unwrap();

    let vertex = |world: &World| Mat4::from_cols_array_2d(&world.get::<SkinMatrices>(owner).unwrap().palette[0].cols).transform_point3(Vec3::X);
    app.tick_fixed_once();
    assert!(vertex(&app.world).abs_diff_eq(Vec3::new(0.5, 1.0, 0.0), 1e-5));
    app.tick_fixed_once();
    assert!(vertex(&app.world).abs_diff_eq(Vec3::new(1.5, 0.0, 0.0), 1e-5));
    assert!(app.world.get::<AimConstraint3D>(owner).is_none());
}

#[test]
fn authored_rig_layer_keys_use_the_right_clip_and_invalid_masks_do_not_expand() {
    let fixture = Fixture::new();
    let source = fixture.model("Layers", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
    let mut cooked = load_gltf_import(&mut app.world, &fixture.0, &source, 0).unwrap();
    let skin = Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap();
    for (index, name, end) in [(1, "Move", 4.0), (2, "animation#0", 2.0)] {
        let mut clip = skin.clips[0].clone();
        clip.source_animation_index = index;
        clip.name = name.into();
        clip.tracks[0].translation.as_mut().unwrap().values[1][0] = end;
        skin.clips.push(clip);
    }
    stage_gltf_import(&mut app.world, &fixture.0, &source, 0, cooked);
    let layer = RigLayer3D { clip_key: "animation#0".into(), mask: RigAvatarMask3D { inverted: true, ..Default::default() }, ..Default::default() };
    let config = SerializedRig3D { layers: vec![layer], ..Default::default() };
    let binding = SkinnedMesh3D { clip_name: "animation#0".into(), ..binding(&source, 0.0) };
    let entity = app.world.spawn((LocalTransform::IDENTITY, binding, config.clone())).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let choices = rig_choices_3d(&app.world, entity).unwrap();
    assert_eq!(choices.clips.iter().map(|clip| (clip.key.as_str(), clip.label.as_str())).collect::<Vec<_>>(),
        [("animation#0", "Move"), ("animation#1", "Move"), ("animation#2", "animation#0")]);
    app.tick_fixed_once();
    assert_eq!(pose(&app.world, entity), 0.25);

    app.world.get_mut::<SerializedRig3D>(entity).unwrap().layers[0].weight = 0.5;
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(runtime(&app.world, entity).layers.layers[0].time(), 0.25);
    assert_eq!(app.world.get::<AnimatorStateMachine>(entity).unwrap().current_time, 0.25);
    assert_eq!(pose(&app.world, entity), 0.375);

    let mut invalid = config.clone();
    invalid.layers[0].mask.roots.push(joint_ref(&["Missing"]));
    assert!(validate_rig_bindings_3d(&app.world, entity, Some(&config), &invalid).is_err());
    let invalid_preview = preview_rig_3d(&app.world, entity, &invalid, 0.25).unwrap();
    assert_eq!(invalid_preview.matrices.palette[0].cols[3][0], 0.5);
    assert_eq!(invalid_preview.diagnostics[0].field, "rig_3d.layers[0].mask");
    let mut empty = config;
    empty.layers[0].mask.inverted = false;
    let empty_preview = preview_rig_3d(&app.world, entity, &empty, 0.25).unwrap();
    assert_eq!(empty_preview.matrices.palette[0].cols[3][0], 0.5);
    assert!(empty_preview.diagnostics.is_empty());
}

#[test]
fn authored_rig_keeps_distinct_clocks_when_layers_share_an_animation() {
    let fixture = Fixture::new();
    let source = fixture.model("SharedClip", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
    let layer = RigLayer3D { clip_key: "animation#0".into(), ..Default::default() };
    let fast = RigLayer3D { speed: 2.0, ..layer.clone() };
    let config = SerializedRig3D { layers: vec![layer.clone(), fast], ..Default::default() };
    let entity = app.world.spawn((LocalTransform::IDENTITY, binding(&source, 0.0), config)).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    app.tick_fixed_once();
    let times = |world: &World| runtime(world, entity).layers.layers.iter().map(|layer| layer.time()).collect::<Vec<_>>();
    assert_eq!(times(&app.world), [0.25, 0.5]);
    app.world.get_mut::<SerializedRig3D>(entity).unwrap().layers.remove(0);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(times(&app.world), [0.5]);
    app.world.get_mut::<SerializedRig3D>(entity).unwrap().layers.insert(0, layer);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(times(&app.world), [0.0, 0.5]);
    app.world.get_mut::<SerializedRig3D>(entity).unwrap().layers.swap(0, 1);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(times(&app.world), [0.5, 0.0]);
}

#[test]
fn authored_rig_runtime_layer_weights_are_isolated_and_reset_with_bindings() {
    use me_script::{ScriptHostAdapter, ScriptRuntimeCommand};

    let fixture = Fixture::new();
    let source = fixture.model("WeightedLayers", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.125;
    let mut cooked = load_gltf_import(&mut app.world, &fixture.0, &source, 0).unwrap();
    let skin = Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap();
    let mut layer_clip = skin.clips[0].clone();
    layer_clip.source_animation_index = 1;
    layer_clip.name = "LayerMove".into();
    layer_clip.tracks[0].translation.as_mut().unwrap().values[1][0] = 4.0;
    let root = skin.joints[0].clone();
    skin.joints.push(me_asset::gltf_skin::CookedJoint { name: "OutsideMask".into(), parent: None, ..root.clone() });
    skin.joints.push(me_asset::gltf_skin::CookedJoint { name: "UnkeyedChild".into(), parent: Some(0), ..root });
    let track = |joint_index, end| {
        let mut track = skin.clips[0].tracks[0].clone();
        track.joint_index = joint_index;
        track.translation.as_mut().unwrap().values[1] = end;
        track
    };
    let outside_base = track(1, [2.0, 0.0, 0.0]);
    let unkeyed_base = track(2, [0.0, 3.0, 0.0]);
    layer_clip.tracks.push(track(1, [9.0, 0.0, 0.0]));
    skin.clips[0].tracks.extend([outside_base, unkeyed_base]);
    skin.clips.push(layer_clip);
    stage_gltf_import(&mut app.world, &fixture.0, &source, 0, cooked);
    let mask = RigAvatarMask3D { roots: vec![joint_ref(&["Root"])], inverted: false };
    let layer = RigLayer3D { clip_key: "animation#1".into(), mask, weight: 0.25, ..Default::default() };
    let fast = RigLayer3D { speed: 2.0, weight: 0.0, ..layer.clone() };
    let invalid = RigLayer3D { clip_key: "animation#99".into(), ..Default::default() };
    let config = SerializedRig3D { layers: vec![invalid, layer, fast], ..Default::default() };
    let binding = SkinnedMesh3D { looping: false, ..binding(&source, 0.0) };
    let entity = app.world.spawn((LocalTransform::IDENTITY, binding.clone(), config.clone())).id();
    let peer = app.world.spawn((LocalTransform::IDENTITY, binding, config.clone())).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let snapshot = crate::PlayWorldSnapshot::capture(&mut app.world, "LayerPlay");
    let authored_id = crate::record_keys::record_id(&app.world, entity);
    let set = |world: &mut World, layer_index, weight| {
        crate::SceneScriptHost.apply_runtime_command(world, entity, ScriptRuntimeCommand::AnimatorLayerWeight3D { layer_index, weight });
    };
    let weights = |world: &World, entity| runtime(world, entity).layers.layers.iter().map(|layer| layer.weight).collect::<Vec<_>>();
    set(&mut app.world, 0, 1.0);
    set(&mut app.world, u32::MAX, 1.0);
    set(&mut app.world, 2, f64::NAN);
    assert_eq!(weights(&app.world, entity), [0.25, 0.0]);
    for (step, weight) in [0.0, 0.5, 1.0].into_iter().enumerate() {
        let before = pose(&app.world, entity);
        set(&mut app.world, 1, weight);
        assert_eq!(pose(&app.world, entity), before);
        app.tick_fixed_once();
        let time = (step + 1) as f32 * 0.125;
        assert_eq!(pose(&app.world, entity), time * (1.0 + 3.0 * weight as f32));
        assert_eq!(pose(&app.world, peer), time * 1.75);
        let palette = &app.world.get::<SkinMatrices>(entity).unwrap().palette;
        assert_eq!(palette[1].cols[3][0], 2.0 * time);
        assert_eq!(palette[2].cols[3][1], 3.0 * time);
        let layers = &runtime(&app.world, entity).layers.layers;
        assert_eq!([layers[0].time(), layers[1].time()], [time, time * 2.0]);
    }
    assert_eq!(app.world.get::<SerializedRig3D>(entity), Some(&config));
    assert_eq!(weights(&app.world, peer), [0.25, 0.0]);

    app.world.get_mut::<SerializedRig3D>(entity).unwrap().layers.swap(0, 2);
    set(&mut app.world, 2, 1.0);
    assert_eq!(weights(&app.world, entity), [1.0, 0.0]);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(weights(&app.world, entity), [0.0, 0.25]);
    set(&mut app.world, 0, f64::MAX);
    set(&mut app.world, 1, -1.0);
    assert_eq!(weights(&app.world, entity), [1.0, 0.0]);

    app.world.get_mut::<SkinnedMesh3D>(entity).unwrap().initial_time = 0.5;
    set(&mut app.world, 1, 1.0);
    assert_eq!(weights(&app.world, entity), [1.0, 0.0]);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(weights(&app.world, entity), [0.0, 0.25]);
    set(&mut app.world, 1, 1.0);
    let restored = snapshot.restore(&mut app.world)[&authored_id];
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(weights(&app.world, restored), [0.25, 0.0]);
    assert_eq!(app.world.get::<SerializedRig3D>(restored), Some(&config));
}

#[test]
fn authored_rig_cache_follows_model_reimport_fixed_step_and_owner_edits() {
    let fixture = Fixture::new();
    let source = fixture.model("Cached", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
    let mut cooked = load_gltf_import(&mut app.world, &fixture.0, &source, 0).unwrap();
    let mut controller = AnimatorController::default_locomotion();
    controller.transitions.clear();
    controller.states[1].motion = "Move".into();
    controller.current_state = controller.states[1].name.clone();
    let root = RigRootMotion3D { enabled: true, joint: joint_ref(&["Root"]), apply_to_transform: true };
    let config = SerializedRig3D { root_motion: Some(root), ..Default::default() };
    let entity = app.world.spawn((LocalTransform::IDENTITY, binding(&source, 0.0), controller, config.clone())).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let mut cache = RigPreviewCache3D::default();
    let first = cache.sample(&app.world, entity, &config, 0.375).unwrap();
    assert!(Arc::ptr_eq(&first, &cache.sample(&app.world, entity, &config, 0.375).unwrap()));
    app.tick_fixed_once();
    assert_eq!(first.owner_local, app.world.get::<LocalTransform>(entity).copied());
    assert!(first.root_motion.translation.x > 0.0);
    *app.world.get_mut::<LocalTransform>(entity).unwrap() = LocalTransform::IDENTITY;
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.125;
    let second = cache.sample(&app.world, entity, &config, 0.375).unwrap();
    assert!(second.root_motion.translation.x > first.root_motion.translation.x);
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation[1] = 2.0;
    let moved = cache.sample(&app.world, entity, &config, 0.375).unwrap();
    assert_eq!(moved.owner_local.unwrap().translation[1], 2.0);
    assert_eq!(cache.sample(&app.world, entity, &config, 2048.0).unwrap_err(), RigPreviewError3D::StepLimit);
    assert!(Arc::ptr_eq(&moved, &cache.sample(&app.world, entity, &config, 0.375).unwrap()));

    Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap().clips[0].tracks[0].translation.as_mut().unwrap().values[1][0] = 4.0;
    stage_gltf_import(&mut app.world, &fixture.0, &source, 0, cooked);
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    let reloaded = cache.sample(&app.world, entity, &config, 0.375).unwrap();
    assert!(!Arc::ptr_eq(&moved, &reloaded));
    assert!((reloaded.root_motion.translation.x - 4.0 * moved.root_motion.translation.x).abs() < 1e-5);
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [0.0, 2.0, 0.0]);
}

#[test]
fn authored_rig_preview_matches_fixed_root_motion_across_loops_and_activation() {
    let fixture = Fixture::new();
    let source = fixture.model("Motion", 1.0);
    for speed in [1.0, -1.0] {
        let mut app = App::new();
        app.add_plugin(me_anim::AnimPlugin);
        app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
        let parent = app.world.spawn((LocalTransform::IDENTITY, SceneActive(true))).id();
        let root_motion = RigRootMotion3D { enabled: true, joint: joint_ref(&["Root"]), apply_to_transform: true };
        let config = SerializedRig3D { root_motion: Some(root_motion), ..Default::default() };
        let binding = SkinnedMesh3D { speed, looping: true, ..binding(&source, 0.25) };
        let entity = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), binding, config.clone())).id();
        assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
        let preview = preview_rig_3d(&app.world, entity, &config, 2.5).unwrap();
        assert_eq!(preview.root_motion.translation, Vec3::X * (speed * 2.5));
        assert_eq!(preview.matrices.model_space[0], Mat4::IDENTITY);
        assert_eq!(*app.world.get::<LocalTransform>(entity).unwrap(), LocalTransform::IDENTITY);
        assert_eq!(app.world.get::<AnimatorStateMachine>(entity).unwrap().current_time, 0.25);
        for _ in 0..10 { app.tick_fixed_once(); }
        let transform = app.world.get::<LocalTransform>(entity).unwrap().translation_vec();
        assert_eq!(transform, preview.root_motion.translation);
        assert_eq!(preview_rig_3d(&app.world, entity, &config, 2.5).unwrap().root_motion, preview.root_motion);
        app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
        app.tick_fixed_once();
        assert_eq!(runtime(&app.world, entity).root_motion.unwrap().delta, RootMotionDelta::default());
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation_vec(), transform);

        app.world.get_mut::<SerializedRig3D>(entity).unwrap().root_motion.as_mut().unwrap().apply_to_transform = false;
        assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
        app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
        app.tick_fixed_once();
        assert_eq!(runtime(&app.world, entity).root_motion.unwrap().delta.translation, Vec3::X * (speed * 0.25));
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation_vec(), transform);
    }
}

#[test]
fn authored_rig_rebinds_ik_paths_and_preserves_legacy_components_on_cleanup() {
    let fixture = Fixture::new();
    let source = fixture.model("Chain", 1.0);
    let mut world = World::new();
    let mut cooked = load_gltf_import(&mut world, &fixture.0, &source, 0).unwrap();
    let skin = Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap();
    for (name, parent) in [("Mid", Some(0)), ("Tip", Some(1)), ("Other", None), ("Other", None)] {
        let mut joint = skin.joints[0].clone();
        joint.name = name.into();
        joint.parent = parent;
        joint.rest_pose.translation = Vec3::X.to_array();
        skin.joints.push(joint);
    }
    stage_gltf_import(&mut world, &fixture.0, &source, 0, cooked.clone());
    let ik = RigTwoBoneIk3D { enabled: true, root: joint_ref(&["Root"]), mid: joint_ref(&["Root", "Mid"]), tip: joint_ref(&["Root", "Mid", "Tip"]),
        target: Vec3::Y.to_array(), pole: Vec3::Z.to_array(), weight: 1.0 };
    let config = SerializedRig3D { two_bone_ik: Some(ik), ..Default::default() };
    let legacy = RootMotion3D::new(0);
    let entity = world.spawn((LocalTransform::IDENTITY, binding(&source, 0.0), config.clone(), legacy)).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    let choices = rig_choices_3d(&world, entity).unwrap();
    assert_eq!(choices.joints.len(), 3);
    assert_eq!(choices.joints[2].parent, Some(joint_ref(&["Root", "Mid"])));
    let preview = preview_rig_3d(&world, entity, &config, 0.0).unwrap();
    assert!(preview.chain_points.unwrap()[2].abs_diff_eq(Vec3::Y, 1e-5));
    let mut invalid = config.clone();
    invalid.two_bone_ik.as_mut().unwrap().tip = joint_ref(&["Other"]);
    assert!(validate_rig_bindings_3d(&world, entity, Some(&config), &invalid).is_err());

    Arc::make_mut(&mut cooked).skin.as_mut().unwrap().as_mut().unwrap().joints[2].name = "Renamed".into();
    stage_gltf_import(&mut world, &fixture.0, &source, 0, cooked);
    assert!(world.get::<AuthoredRigPlayback3D>(entity).is_none());
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(runtime(&world, entity).two_bone_ik.is_none());
    assert!(skinning_issues(&world, entity).iter().any(|issue| issue.code == "RigBinding:rig_3d.two_bone_ik"));
    let mut edited = config.clone();
    edited.two_bone_ik.as_mut().unwrap().weight = 0.5;
    assert!(validate_rig_bindings_3d(&world, entity, Some(&config), &edited).is_ok());
    edited.two_bone_ik.as_mut().unwrap().tip = joint_ref(&["Root", "Mid", "Renamed"]);
    assert!(validate_rig_bindings_3d(&world, entity, Some(&config), &edited).is_ok());

    world.entity_mut(entity).remove::<SerializedRig3D>();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(world.get::<AuthoredRigPlayback3D>(entity).is_none());
    assert!(skinning_issues(&world, entity).is_empty());
    assert_eq!(world.get::<RootMotion3D>(entity), Some(&legacy));
    world.entity_mut(entity).insert(edited);
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(runtime(&world, entity).two_bone_ik.is_some());
    world.entity_mut(entity).remove::<SkinnedMesh3D>();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(world.get::<AuthoredRigPlayback3D>(entity).is_none());
    assert_eq!(world.get::<RootMotion3D>(entity), Some(&legacy));
}
