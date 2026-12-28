use super::*;
use me_anim::controller::{AnimatorParam, AnimatorParamValue, AnimatorStateNode, OverrideLayer2D};

const FIXTURE: &str = "assets/sprite-canvas-animation";

fn repo() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..") }

fn atlas(project: &Project) -> AssetGuid {
    let source = repo().join(FIXTURE).join("Textures/AnimationFrames.png");
    let path = "assets/Atlas.png";
    let mut meta = AssetMeta::read(&source, path, ImporterKind::Sprite).unwrap();
    for (slice, id) in meta.sprite.slices.iter_mut().zip([1, 2, 3, 4, 6]) { slice.id = id; }
    fs::copy(source, project.0.join(path)).unwrap();
    meta.write(&project.0.join(path)).unwrap();
    meta.guid
}

fn frame(atlas: AssetGuid, slice: u32) -> TrackValue2D {
    TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: atlas, sprite_path: "assets/Atlas.png".into(), sprite_slice_id: slice })
}

fn state(name: &str, clip: Option<ClipRef>) -> AnimatorStateNode {
    AnimatorStateNode { name: name.into(), motion: String::new(), motion_2d: clip, blend_tree_1d: None, blend_tree_2d_directional: None,
        speed: 1.0, duration: 1.0, looping: true, position: [0.0; 2], bob_amp: 0.0, spin_deg: 0.0 }
}

fn graph(base: Vec<AnimatorStateNode>, overlay: Vec<AnimatorStateNode>, weight: f32) -> AnimatorController {
    AnimatorController { default_state: base[0].name.clone(), states: base, transitions: Vec::new(),
        parameters: vec![AnimatorParam { name: "Go".into(), value: AnimatorParamValue::Trigger(false) }],
        override_layer_2d: Some(OverrideLayer2D { weight, default_state: overlay[0].name.clone(), states: overlay, transitions: Vec::new() }),
        ..Default::default() }
}

fn assign(project: &Project, app: &mut App, player: Entity, image: Entity, graph: &AnimatorController) {
    let file = "Override.controller.ron";
    let guid = project.asset(file, &ron::to_string(graph).unwrap(), ImporterKind::AnimatorController);
    set_driver(&mut app.world, player, image, AnimationDriver2D::Animator(ControllerRef { guid, path: format!("assets/{file}") }));
    app.world.get_mut::<AnimationPlayer2D>(player).unwrap().set_binding(2, Some(RuntimeAnimationTarget2D::bind(image)));
}

fn runtime(app: &App) -> &AnimationRuntime2D { app.world.resource() }

fn weight(app: &mut App, player: Entity, weight: f32) -> bool {
    app.world.resource_mut::<AnimationRuntime2D>().set_override_weight(player, weight)
}

fn close(actual: f32, expected: f32) { assert!((actual - expected).abs() < 1e-5, "expected {expected}, got {actual}"); }

#[test]
fn override_layer_weight_truth_and_channel_release() {
    use TrackProperty2D::*;
    use TrackValue2D::{AnchoredPosition as Position, ImageFillAmount as Amount, Opacity};
    let project = Project::new();
    let atlas = atlas(&project);
    let base = project.clip("Base.anim2d.ron", &AnimationClip2D { tracks: vec![
        track(1, AnchoredPosition, [(0, Position([10.0, 0.0]))]), track(1, ImageOpacity, [(0, Opacity(0.25))]),
        track(0, SpriteFrame, [(0, frame(atlas, 1))]), track(1, ImageFillAmount, [(0, Amount(0.25))]),
    ], ..Default::default() });
    let overlay = project.clip("Override.anim2d.ron", &AnimationClip2D { tracks: vec![
        track(2, AnchoredPosition, [(0, Position([30.0, 0.0]))]), track(2, ImageOpacity, [(0, Opacity(0.75))]),
        track(0, SpriteFrame, [(0, frame(atlas, 3))]), track(0, SpriteOpacity, [(0, Opacity(0.25))]),
        track(2, ImageFrame, [(0, frame(atlas, 6))]), track(3, ImageOpacity, [(0, Opacity(0.125))]),
    ], ..Default::default() });
    let assert_pose = |app: &App, player, image, expected: [f32; 4], frames: [u32; 2]| {
        let spr = app.world.get::<SpriteRenderer>(player).unwrap();
        let img = app.world.get::<UiImage>(image).unwrap();
        close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], expected[0]);
        close(img.color[3], expected[1]);
        close(spr.color[3], expected[2]);
        close(img.fill.amount, 0.25);
        assert_eq!([spr.sprite_slice_id, img.sprite_slice_id], frames);
        assert_eq!(spr.color[..3], [1.0; 3]);
        assert!(!runtime(app).pose().writes().iter().any(|write| write.channel.property == SpriteRgb));
        assert!(runtime(app).pose().diagnostics().iter().any(|fault| fault.key.slot == Some(3) && fault.detail.contains("override_layer_2d")));
        assert_eq!(runtime(app).override_fixed_frame(player).unwrap().weight, expected[3]);
    };
    let below_half = f32::from_bits(0.5_f32.to_bits() - 1);
    for (w, expected, frames) in [
        (0.0, [10.0, 0.25, 0.75, 0.0], [1, 4]), (0.25, [15.0, 0.375, 0.625, 0.25], [1, 4]),
        (below_half, [20.0, 0.5, 0.5, below_half], [1, 4]),
        (0.5, [20.0, 0.5, 0.5, 0.5], [3, 6]), (1.0, [30.0, 0.75, 0.25, 1.0], [3, 6]),
    ] {
        let (mut app, player, image) = setup();
        app.world.get_mut::<SpriteRenderer>(player).unwrap().color[3] = 0.75;
        app.world.get_mut::<UiImage>(image).unwrap().sprite_slice_id = 4;
        assign(&project, &mut app, player, image, &graph(vec![state("Idle", Some(base.clone()))], vec![state("Idle", Some(overlay.clone()))], w));
        start(&project, &mut app);
        assert_pose(&app, player, image, expected, frames);

        if w == 1.0 {
            let second = app.world.spawn((LocalTransform::IDENTITY, SpriteRenderer::default())).id();
            let driver = app.world.get::<AnimationPlayer2D>(player).unwrap().driver.clone();
            set_driver(&mut app.world, second, image, driver);
            AnimationRuntime2D::refresh(&mut app.world);
            for (input, accepted, expected, frames) in [
                (0.5, true, [20.0, 0.5, 0.5, 0.5], [3, 6]), (2.0, true, [30.0, 0.75, 0.25, 1.0], [3, 6]),
                (f32::NAN, false, [30.0, 0.75, 0.25, 1.0], [3, 6]), (-1.0, true, [10.0, 0.25, 0.75, 0.0], [1, 4]),
            ] {
                assert_eq!(weight(&mut app, player, input), accepted);
                app.tick_fixed_once();
                assert_pose(&app, player, image, expected, frames);
                assert_eq!(runtime(&app).override_fixed_frame(second).unwrap().weight, 1.0);
            }
            let writes = runtime(&app).pose().writes();
            assert!(!writes.iter().any(|write| write.player == player && matches!(write.channel.property, SpriteOpacity | ImageFrame)));

            app.world.entity_mut(player).insert(SiblingIndex(1));
            app.world.entity_mut(second).insert(SiblingIndex(2));
            let earlier = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(0))).id();
            let earlier_clip = project.clip("Earlier.anim2d.ron", &AnimationClip2D { tracks: vec![track(1, SpriteOpacity, [(0, Opacity(0.9))])], ..Default::default() });
            set_driver(&mut app.world, earlier, player, AnimationDriver2D::Timeline(earlier_clip));
            start(&project, &mut app);
            close(app.world.get::<SpriteRenderer>(player).unwrap().color[3], 0.9);
            assert!(runtime(&app).pose().writes().iter().any(|write| write.player == earlier && write.channel.property == SpriteOpacity));
        }
    }
}

fn edge(from: &str, to: &str, exit: bool) -> AnimatorTransition {
    AnimatorTransition { from_state: from.into(), to_state: to.into(), duration: 0.0,
        blend_2d: TransitionBlend2D { duration_sec: 0.0625, ..Default::default() }, has_exit_time: exit, exit_time: 0.25,
        condition: Some(ParamCondition { param: "Go".into(), op: ConditionOp::IfTrue, threshold: 0.0 }) }
}

fn fired(app: &mut App, player: Entity) { app.world.resource_mut::<AnimationRuntime2D>().animator_mut(player).unwrap().fire_trigger("Go"); }

#[test]
fn override_layer_transition_event_order_and_pause_step() {
    use AnimationEventLayer2D::{Base, Override};
    let project = Project::new();
    let atlas = atlas(&project);
    let clip = |name: &str, x, slice, ticks: &[u32]| {
        let events = ticks.iter().map(|tick| marker(*tick, 0, "mark", &format!("{name}{tick}"))).collect();
        let clip = AnimationClip2D { name: name.into(), duration_ticks: 4, wrap_mode: WrapMode2D::Loop, events, tracks: vec![
            track(1, TrackProperty2D::AnchoredPosition, [(0, TrackValue2D::AnchoredPosition([x, 0.0]))]),
            track(0, TrackProperty2D::SpriteFrame, [(0, frame(atlas, slice))]),
        ], ..Default::default() };
        state(name, Some(project.clip(&format!("{name}.anim2d.ron"), &clip)))
    };
    let mut graph = graph(vec![clip("A", 10.0, 1, &[0, 1]), clip("B", 30.0, 2, &[0, 1, 4])],
        vec![clip("U", 50.0, 3, &[0, 1]), clip("V", 90.0, 4, &[0, 1, 4])], 0.5);
    graph.transitions.push(edge("A", "B", true));
    graph.override_layer_2d.as_mut().unwrap().transitions.push(edge("U", "V", true));
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let player = owner(&mut app, 901, "Layered");
    app.world.entity_mut(player).insert(SpriteRenderer::default());
    let image = app.world.spawn((ParentEntity(player), RectTransform::default(), UiImage::default())).id();
    assign(&project, &mut app, player, image, &graph);
    host(&project, &mut app, false);
    start(&project, &mut app);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);

    let assert_fixed = |app: &App, step, x, slice, events: &[(AnimationEventLayer2D, &str)]| {
        let runtime = runtime(app);
        let overlay = runtime.override_fixed_frame(player).unwrap();
        assert_eq!(overlay.step, step);
        close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], x);
        assert_eq!(app.world.get::<SpriteRenderer>(player).unwrap().sprite_slice_id, slice);
        let deliveries = runtime.delivered_events().iter().map(|event| {
            let AnimationEventParam2D::String(value) = &event.marker.param else { panic!("missing marker label") };
            (event.layer, value.as_str())
        }).collect::<Vec<_>>();
        assert_eq!(deliveries, events);
    };
    assert_fixed(&app, 0, 30.0, 3, &[(Base, "A0"), (Override, "U0")]);
    fired(&mut app, player);
    app.tick_fixed_once();
    assert_fixed(&app, 1, 38.0, 3, &[(Base, "A1"), (Base, "B0"), (Override, "U1"), (Override, "V0")]);
    assert_eq!(runtime(&app).animator_fixed_frame(player).unwrap().state, "B");
    let layer = runtime(&app).override_fixed_frame(player).unwrap();
    assert_eq!(layer.frame.state, "V");
    assert_eq!(layer.frame.raw_tick, Some(0.0));
    close(layer.frame.transition.weight().unwrap() as f32, 4.0 / 15.0);
    assert_eq!(app.world.resource_mut::<AnimationRuntime2D>().animator_mut(player).unwrap().parameters[0].value, AnimatorParamValue::Trigger(false));
    app.tick_fixed_once();
    assert_fixed(&app, 2, 46.0, 4, &[(Base, "B1"), (Override, "V1")]);
    app.world.resource_mut::<AnimationRuntime2D>().pause_player(player);
    assert!(weight(&mut app, player, 1.0));
    AnimationRuntime2D::refresh(&mut app.world);
    AnimationRuntime2D::refresh(&mut app.world);
    app.tick_fixed_once();
    assert_fixed(&app, 2, 46.0, 4, &[]);
    assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().weight, 0.5);
    app.world.resource_mut::<AnimationRuntime2D>().step_player(player);
    app.tick_fixed_once();
    assert_fixed(&app, 4, 82.0, 4, &[]);
    assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().weight, 1.0);
    app.tick_fixed_once();
    assert_fixed(&app, 4, 82.0, 4, &[]);
    app.world.resource_mut::<AnimationRuntime2D>().resume_player(player);
    assert!(weight(&mut app, player, 0.5));
    app.tick_fixed_once();
    assert_fixed(&app, 6, 60.0, 4, &[]);
    assert!(weight(&mut app, player, 0.0));
    app.tick_fixed_once();
    assert_fixed(&app, 7, 30.0, 2, &[(Base, "B4"), (Base, "B0")]);
    assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().frame.raw_tick, Some(4.0));
    assert!(weight(&mut app, player, 0.5));
    app.tick_fixed_once();
    assert_fixed(&app, 8, 60.0, 4, &[(Base, "B1"), (Override, "V1")]);
    assert!(text(&app, player).contains("|A1@1:1.00|B0@0:1.00|U1@1:1.00|V0@0:1.00"));
    assert!(!text(&app, player).contains("|V4@"));
    AnimationRuntime2D::restart_player(&mut app.world, player);
    fired(&mut app, player);
    assert!(weight(&mut app, player, 1.0));
    AnimationRuntime2D::refresh(&mut app.world);
    assert_fixed(&app, 8, 60.0, 4, &[(Base, "B1"), (Override, "V1")]);
    app.tick_fixed_once();
    assert_fixed(&app, 9, 30.0, 3, &[(Base, "A0"), (Override, "U0")]);
    app.tick_fixed_once();
    assert_fixed(&app, 10, 182.0 / 3.0, 3, &[(Base, "A1"), (Base, "B0"), (Override, "U1"), (Override, "V0")]);
    AnimationRuntime2D::stop_player(&mut app.world, player);
    assert!(runtime(&app).override_fixed_frame(player).is_none());
    close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], 0.0);
    AnimationRuntime2D::play(&mut app.world, player);
    close(runtime(&app).override_fixed_frame(player).unwrap().weight, 0.5);
    assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().frame.state, "U");
}

#[test]
fn override_layer_missing_motion_blends_against_current_lower_pose() {
    use TrackProperty2D::*;
    use TrackValue2D::AnchoredPosition as Position;
    let project = Project::new();
    let atlas = atlas(&project);
    let base = project.clip("Lower.anim2d.ron", &AnimationClip2D { tracks: vec![
        track(1, AnchoredPosition, [(0, Position([10.0, 0.0])), (4, Position([50.0, 0.0]))]),
        track(0, SpriteFrame, [(0, frame(atlas, 1))]),
    ], ..Default::default() });
    let overlay = project.clip("Upper.anim2d.ron", &AnimationClip2D { tracks: vec![
        track(2, AnchoredPosition, [(0, Position([70.0, 0.0]))]), track(0, SpriteFrame, [(0, frame(atlas, 3))]),
    ], ..Default::default() });
    let mut graph = graph(vec![state("Lower", Some(base))], vec![state("Upper", Some(overlay)), state("Empty", None)], 0.5);
    graph.override_layer_2d.as_mut().unwrap().transitions.push(edge("Upper", "Empty", false));
    let (mut app, player, image) = setup();
    assign(&project, &mut app, player, image, &graph);
    start(&project, &mut app);
    fired(&mut app, player);
    for (x, slice) in [(115.0 / 3.0, 3), (118.0 / 3.0, 1), (43.0, 1), (50.0, 1)] {
        app.tick_fixed_once();
        close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], x);
        assert_eq!(app.world.get::<SpriteRenderer>(player).unwrap().sprite_slice_id, slice);
    }
}

#[test]
fn override_layer_bone_pose_uses_shortest_arc_and_releases_on_stop() {
    use me_asset::{JointPose2D, SpriteRig2DAsset};
    use me_render::sprite_skin::{SpriteRigAssets2D, SpriteSkin2D, SpriteSkinPose2D};

    let project = Project::new();
    let (mut app, player, image) = setup();
    let mut rig = SpriteRig2DAsset::default();
    rig.mesh.source_sprite_guid = atlas(&project);
    rig.mesh.source_sprite_slice_id = 1;
    let file = "LayerBone.spriterig.ron";
    let guid = project.asset(file, &ron::to_string(&rig).unwrap(), ImporterKind::SpriteRig2D);
    {
        let mut sprite = app.world.get_mut::<SpriteRenderer>(player).unwrap();
        sprite.sprite_guid = Some(rig.mesh.source_sprite_guid);
        sprite.sprite_slice_id = 1;
    }
    app.world.entity_mut(player).insert(SpriteSkin2D { rig_guid: Some(guid), rig_path: format!("assets/{file}"), ..Default::default() });
    SpriteRigAssets2D::sync(&mut app.world, &project.0);
    let bone = |name: &str, rotation_deg| state(name, Some(project.clip(&format!("{name}.anim2d.ron"), &AnimationClip2D {
        tracks: vec![track(0, TrackProperty2D::BonePose2D(1), [(0, TrackValue2D::BonePose2D(JointPose2D {
            translation: [3.0, -2.0], rotation_deg, scale: [1.2, 0.8],
        }))])], ..Default::default()
    })));
    let mut graph = graph(vec![bone("LowerBone", 170.0)], vec![bone("UpperBone", -170.0)], 0.0);
    for (weight, expected) in [(0.0, 170.0), (0.25, 175.0), (0.5, 180.0), (1.0, -170.0)] {
        graph.override_layer_2d.as_mut().unwrap().weight = weight;
        assign(&project, &mut app, player, image, &graph);
        start(&project, &mut app);
        let pose = app.world.get::<SpriteSkinPose2D>(player).unwrap().overrides[&1];
        close(me_anim::anim2d::shortest_angle_delta_deg(pose.rotation_deg, expected), 0.0);
        assert_eq!(pose.translation, [3.0, -2.0]);
        assert_eq!(pose.scale, [1.2, 0.8]);
        AnimationRuntime2D::stop(&mut app.world);
        assert!(app.world.get::<SpriteSkinPose2D>(player).is_none_or(|pose| pose.overrides.is_empty()));
    }
}

#[test]
fn override_layer_interruption_freezes_only_inner_pose_and_lock_preserves_trigger() {
    let project = Project::new();
    let clip = |name: &str, x| state(name, Some(project.clip(&format!("{name}.anim2d.ron"), &AnimationClip2D {
        duration_ticks: 4, tracks: vec![track(1, TrackProperty2D::AnchoredPosition, [(0, TrackValue2D::AnchoredPosition([x, 0.0]))])],
        ..Default::default()
    })));
    for interruptible in [true, false] {
        let (mut app, player, image) = setup();
        let mut graph = graph(vec![clip("A", 10.0), clip("B", 30.0)], vec![clip("U", 50.0), clip("V", 90.0), clip("W", 110.0)],
            if interruptible { 0.5 } else { 0.0 });
        graph.parameters.push(AnimatorParam { name: "Cut".into(), value: AnimatorParamValue::Trigger(false) });
        graph.transitions.push(edge("A", "B", true));
        let layer = graph.override_layer_2d.as_mut().unwrap();
        let mut first = edge("U", "V", true);
        first.blend_2d.interruptible = interruptible;
        let mut cut = edge("V", "W", false);
        cut.condition.as_mut().unwrap().param = "Cut".into();
        layer.transitions.extend([first, cut]);
        assign(&project, &mut app, player, image, &graph);
        start(&project, &mut app);
        fired(&mut app, player);
        app.tick_fixed_once();
        assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().frame.state, "V");
        app.world.resource_mut::<AnimationRuntime2D>().animator_mut(player).unwrap().fire_trigger("Cut");
        assert!(weight(&mut app, player, 0.5));
        app.tick_fixed_once();
        if interruptible {
            close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], 2302.0 / 45.0);
            let frame = &runtime(&app).override_fixed_frame(player).unwrap().frame;
            assert_eq!(frame.state, "W");
            assert!(frame.transition.active.unwrap().source_is_frozen);
        } else {
            close(app.world.get::<RectTransform>(image).unwrap().anchored_position[0], 46.0);
            steps(&mut app, 2);
            assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().frame.state, "V");
            assert_eq!(app.world.resource_mut::<AnimationRuntime2D>().animator_mut(player).unwrap().parameters[1].value, AnimatorParamValue::Trigger(true));
            app.tick_fixed_once();
            assert_eq!(runtime(&app).override_fixed_frame(player).unwrap().frame.state, "W");
            assert_eq!(app.world.resource_mut::<AnimationRuntime2D>().animator_mut(player).unwrap().parameters[1].value, AnimatorParamValue::Trigger(false));
        }
    }
}

#[test]
fn override_layer_legacy_fixture_f30_hard_cut_matches_muted_layer() {
    let project = repo();
    let fixture = project.join(FIXTURE);
    let scene = crate::format::load_fixture_ron_as_current(&fixture.join("scenes/Animator.mscene.ron")).unwrap();
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let entities = restore_scene_snapshot(&mut app.world, &scene);
    let (player, sprite, panel) = (entities[&2], entities[&3], entities[&11]);
    let AnimationDriver2D::Animator(reference) = app.world.get::<AnimationPlayer2D>(player).unwrap().driver.clone() else { panic!("wrong fixture driver") };
    let mut graph: AnimatorController = ron::from_str(&fs::read_to_string(project.join(&reference.path)).unwrap()).unwrap();
    assert!(graph.override_layer_2d.is_none());
    let author_color = app.world.get::<UiImage>(panel).unwrap().color;
    let author_position = app.world.get::<RectTransform>(panel).unwrap().anchored_position;
    let mut poses = Vec::new();
    for layered in [false, true] {
        let assets = if layered {
            graph.override_layer_2d = Some(OverrideLayer2D { default_state: graph.default_state.clone(), states: vec![graph.states[0].clone()], ..Default::default() });
            AnimationAssets2D::load_with_controller_override(&mut app.world, &project, reference.guid, &graph).unwrap()
        } else { AnimationAssets2D::load(&mut app.world, &project).unwrap() };
        AnimationRuntime2D::begin(&mut app.world, assets);
        steps(&mut app, 29);
        assert_eq!(runtime(&app).animator_fixed_frame(player).unwrap().state, "Idle");
        assert_eq!(app.world.get::<SpriteRenderer>(sprite).unwrap().sprite_slice_id, 7);
        let step29 = runtime(&app).pose().writes().to_vec();
        steps(&mut app, 1);
        let frame = runtime(&app).animator_fixed_frame(player).unwrap();
        assert_eq!((frame.state.as_str(), frame.raw_tick, frame.transition.active), ("Alert", Some(0.0), None));
        assert_eq!(app.world.get::<SpriteRenderer>(sprite).unwrap().sprite_slice_id, 19);
        assert_eq!(app.world.get::<UiImage>(panel).unwrap().color, author_color);
        assert_eq!(app.world.get::<RectTransform>(panel).unwrap().anchored_position, author_position);
        assert_eq!(runtime(&app).override_fixed_frame(player).is_some(), layered);
        assert!(runtime(&app).blend_tree_diagnostics().is_empty());
        poses.push((step29, runtime(&app).pose().writes().to_vec()));
        AnimationRuntime2D::stop(&mut app.world);
    }
    assert_eq!(poses[0], poses[1]);
}

#[test]
fn override_layer_shared_budget_keeps_base_before_same_named_overlay() {
    let project = Project::new();
    let clip = motion(&project, "Shared", WrapMode2D::Loop, 0.5, 0.5,
        (0..63).map(|i| marker(0, 0, "mark", &format!("h{i}"))).chain([marker(1, 0, "mark", "next")]).collect());
    let graph = graph(vec![state("Same", Some(clip.clone()))], vec![state("Same", Some(clip))], 0.5);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let player = owner(&mut app, 904, "Budget");
    assign(&project, &mut app, player, player, &graph);
    host(&project, &mut app, true);
    start(&project, &mut app);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    let deliveries = runtime(&app).delivered_events();
    assert_eq!(deliveries.len(), 64);
    assert!(deliveries[..63].iter().all(|event| event.layer == AnimationEventLayer2D::Base));
    let last = deliveries.last().unwrap();
    assert_eq!((last.layer, last.state.as_deref(), last.marker_index, last.clip), (AnimationEventLayer2D::Override, Some("Same"), 0, deliveries[0].clip));
    app.tick_fixed_once();
    let deliveries = runtime(&app).delivered_events();
    assert_eq!(deliveries.len(), 2);
    assert_eq!((deliveries[0].layer, deliveries[1].layer), (AnimationEventLayer2D::Base, AnimationEventLayer2D::Override));
    assert!(deliveries.iter().all(|event| event.marker.tick == 1));
}
