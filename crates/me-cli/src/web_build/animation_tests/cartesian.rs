use super::*;

#[test]
fn web_animation_cartesian_release_cook_samples_mebin02_controller_from_vfs() {
    use me_anim::controller::{BlendTree2DFreeformCartesian, BlendTreeDirection2D};
    use me_scene::animation_2d::{AnimationPlugin2D, AnimationRuntime2D};

    const SECOND: &str = "assets/motions/CartesianSecond.anim2d.ron";
    const OLD_SECOND: &str = "assets/motions/OldCartesianSecond.anim2d.ron";
    const OLD_CONTROLLER: &str = "assets/motions/OldMain.controller.ron";

    let fixture = Fixture::new();
    let translation_clip = |x: f32| format!(r#"(version: 1, tracks: [(slot: 0, kind: LocalTranslation(keys: [(tick: 0, value: ({x:?}, 0.0, 0.0))]))])"#);
    let first = ClipRef { guid: fixture.asset(ENTRY, &translation_clip(4.0), ImporterKind::Animation2DClip), path: ENTRY.into() };
    let second = ClipRef { guid: fixture.asset(SECOND, &translation_clip(24.0), ImporterKind::Animation2DClip), path: OLD_SECOND.into() };
    let mut controller = AnimatorController::idle();
    controller.parameters = ["CookX", "CookY"].map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).to_vec();
    controller.states[0].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian {
        parameter_x: "CookX".into(), parameter_y: "CookY".into(),
        points: vec![BlendTreeDirection2D { x: 0.0, y: 0.0, clip: first }, BlendTreeDirection2D { x: 1.0, y: 1.0, clip: second }],
    });
    let guid = fixture.asset(CONTROLLER, &ron::to_string(&controller).unwrap(), ImporterKind::AnimatorController);

    let scene_file = fixture.project.join(STARTUP);
    let mut scene = me_scene::load_scene_ron(&scene_file).unwrap();
    scene.entities.remove(0);
    scene.entities[0].scripts.clear();
    scene.entities[0].animation_player_2d.as_mut().unwrap().driver = AnimationDriver2D::Animator(ControllerRef { guid, path: OLD_CONTROLLER.into() });
    save_scene_ron(&scene_file, &scene).unwrap();

    let output = fixture.stage.path().join("cooked-cartesian");
    let mut options = args(&fixture, &output);
    *options.last_mut().unwrap() = "--release".into();
    run_with_bindings(&options, |_| Ok(staged_bindings)).unwrap();
    let indexed: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let paths: Vec<_> = indexed.files.into_iter().filter(|file| file.required && file.vfs).map(|file| file.path).collect();
    for path in files([CONTROLLER, ENTRY, SECOND]) { assert!(paths.contains(&path), "missing packaged {path}"); }
    let mount = Arc::new(MemoryMount::new());
    for path in &paths { mount.insert(path, fs::read(output.join(path)).unwrap()).unwrap(); }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    assert!(vfs.read_bytes(CONTROLLER).unwrap().starts_with(b"MEBIN02\0"));
    assert!(vfs.read_bytes(SECOND).unwrap().starts_with(b"MEBIN02\0"));
    assert!(vfs.read_bytes("assets/motions/CartesianSecond.anim2d.ron.meta").unwrap().starts_with(me_base::MEBIN_MAGIC));
    for path in [OLD_CONTROLLER, OLD_SECOND] { assert!(vfs.read_bytes(path).is_err()); }

    let mut app = me_app::App::new();
    app.add_plugin(AnimationPlugin2D);
    let players = me_scene::restore_scene_from_vfs(&mut app.world, &vfs, &indexed.startup_scene).unwrap();
    let assets = AnimationAssets2D::load_from_vfs(&mut app.world, &vfs, &paths).unwrap();
    assets.validate_packaged_motions().unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    let cartesian = players[&2];
    let pose = |world: &me_ecs::World, entity| world.get::<me_ecs::LocalTransform>(entity).unwrap().translation;
    assert_eq!(pose(&app.world, cartesian), [4.0, 0.0, 0.0]);
    let mut runtime = app.world.resource_mut::<AnimationRuntime2D>();
    let children = &runtime.animator_fixed_frame(cartesian).unwrap().trees[0].children;
    assert_eq!([children[0].weight, children[1].weight], [1.0, 0.0]);
    let graph = runtime.animator_mut(cartesian).unwrap();
    graph.set_float("CookX", 1.0);
    graph.set_float("CookY", 1.0);
    app.tick_fixed_once();
    assert_eq!(pose(&app.world, cartesian), [24.0, 0.0, 0.0]);
}
