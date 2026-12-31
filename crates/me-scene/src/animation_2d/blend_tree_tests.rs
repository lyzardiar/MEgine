use super::*;
use me_anim::controller::{AnimatorParamValue, BlendTree1D, BlendTreeChild1D};

#[path = "blend_tree_tests/cartesian.rs"]
mod cartesian;

struct Fixture {
    _project: Project,
    app: App,
    player: Entity,
    image: Entity,
}

fn child(project: &Project, name: &str, duration: u32, base: f32, opacity: f32, slice: u32, events: &[(u32, &str)], missing_image_tracks: bool) -> ClipRef {
    use TrackProperty2D::*;
    let constant = |slot, property, value| track(slot, property, [(0, value)]);
    let end = if name == "D" { base } else { base + duration as f32 };
    let mut tracks = vec![
        constant(1, SpriteFrame, sprite(slice)),
        constant(1, SpriteOpacity, TrackValue2D::Opacity(opacity)),
        track(2, AnchoredPosition, [(0, TrackValue2D::AnchoredPosition([base, 0.0])), (duration, TrackValue2D::AnchoredPosition([end, 0.0]))]),
    ];
    if !missing_image_tracks {
        tracks.extend([constant(2, ImageFrame, sprite(slice)), constant(2, ImageOpacity, TrackValue2D::Opacity(opacity))]);
    }
    project.clip(&format!("{name}.anim2d.ron"), &AnimationClip2D { name: name.into(), duration_ticks: duration,
        tracks, events: events.iter().map(|&(tick, label)| marker(tick, 2, "mark", label)).collect(), ..Default::default() })
}

impl Fixture {
    fn new(missing_tracks: bool, return_duration: Option<f32>, edit: impl FnOnce(&mut AnimatorController)) -> Self {
        let project = Project::new();
        let a = child(&project, "A", 8, 0.0, 0.25, 1, &[(0, "A0"), (2, "A2"), (8, "A8")], false);
        let b = child(&project, "B", 4, 20.0, 0.5, 2, &[(0, "B0"), (2, "B2"), (4, "B4")], false);
        let c = child(&project, "C", 6, 80.0, 0.75, 3, &[(0, "C0"), (4, "C4"), (6, "C6")], missing_tracks);
        let d = child(&project, "D", 24, 100.0, 1.0, 4, &[(0, "D0"), (1, "D1")], false);
        let mut graph = AnimatorController::default();
        graph.states.truncate(2);
        graph.parameters[0].name = "MoveX".into();
        graph.parameters[1].name = "Go".into();
        graph.parameters[2].name = "Return".into();
        graph.default_state = "Move".into();
        graph.states[0].name = "Move".into();
        graph.states[0].looping = true;
        graph.states[0].blend_tree_1d = Some(BlendTree1D { parameter: "MoveX".into(),
            children: [(-2.0, a), (0.0, b), (6.0, c)].into_iter().map(|(threshold, clip)| BlendTreeChild1D { threshold, clip }).collect() });
        graph.states[1].name = "StopClip".into();
        graph.states[1].looping = false;
        graph.states[1].motion_2d = Some(d);
        graph.transitions.clear();
        if let Some(duration) = return_duration {
            for (from, to, param, exit, duration) in [("Move", "StopClip", "Go", true, 0.0625), ("StopClip", "Move", "Return", false, duration)] {
                graph.transitions.push(AnimatorTransition { from_state: from.into(), to_state: to.into(), duration: 0.0,
                    blend_2d: TransitionBlend2D { duration_sec: duration, interruptible: true, ..Default::default() },
                    has_exit_time: exit, exit_time: 1.0, condition: Some(ParamCondition { param: param.into(), op: ConditionOp::IfTrue, threshold: 0.0 }) });
            }
        }
        edit(&mut graph);
        Self::from_graph(project, graph, |_, _, _| {})
    }

    fn from_graph(project: Project, graph: AnimatorController, prepare: impl FnOnce(&Project, &mut World, Entity)) -> Self {
        let file = "Tree.controller.ron";
        let guid = project.asset(file, &ron::to_string(&graph).unwrap(), ImporterKind::AnimatorController);
        let mut app = App::new();
        app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
        let player = owner(&mut app, 801, "Tree");
        app.world.entity_mut(player).insert(SpriteRenderer { sprite_slice_id: 4, ..Default::default() });
        let image = owner(&mut app, 802, "Receiver");
        let canvas = app.world.spawn(UiCanvas::default()).id();
        app.world.entity_mut(image).remove::<UiCanvas>().insert((ParentEntity(canvas), UiImage { sprite_slice_id: 4, ..Default::default() }, RectTransform::default()));
        let mut component = AnimationPlayer2D::default();
        component.driver = AnimationDriver2D::Animator(ControllerRef { guid, path: format!("assets/{file}") });
        component.set_binding(1, Some(RuntimeAnimationTarget2D::bind(player)));
        component.set_binding(2, Some(RuntimeAnimationTarget2D::bind(image)));
        app.world.entity_mut(player).insert(component);
        prepare(&project, &mut app.world, player);
        host(&project, &mut app, false);
        start(&project, &mut app);
        Self { _project: project, app, player, image }
    }

    fn set(&mut self, action: impl FnOnce(&mut AnimatorController)) {
        action(self.app.world.resource_mut::<AnimationRuntime2D>().animator_mut(self.player).unwrap());
    }
    fn input(&mut self, value: f32) { self.set(|graph| graph.set_float("MoveX", value)); }
    fn tick(&mut self) { self.app.tick_fixed_once(); }
    fn initial(&mut self) { AnimationRuntime2D::dispatch_initial_events(&mut self.app.world); }
    fn runtime(&self) -> &AnimationRuntime2D { self.app.world.resource::<AnimationRuntime2D>() }
    fn frame(&self) -> &AnimatorFixedFrame2D { self.runtime().animator_fixed_frame(self.player).unwrap() }
    fn events(&self, expected: &[&str]) {
        let events = self.runtime().delivered_events();
        assert_eq!(events.iter().map(|event| match &event.marker.param {
            AnimationEventParam2D::String(value) => value.as_str(),
            _ => panic!("unexpected marker payload"),
        }).collect::<Vec<_>>(), expected);
        assert!(events.iter().all(|event| event.step == self.runtime().steps() && event.marker.slot == 2 && event.target_id == 802));
        assert!(events.windows(2).all(|pair| pair[1].sequence == pair[0].sequence + 1));
    }
    fn pose(&self, x: f64, opacity: f64, slice: u32) { self.split_pose(x, opacity, slice, opacity, slice); }
    fn split_pose(&self, x: f64, sprite_alpha: f64, sprite_slice: u32, image_alpha: f64, image_slice: u32) {
        let sprite = self.app.world.get::<SpriteRenderer>(self.player).unwrap();
        let image = self.app.world.get::<UiImage>(self.image).unwrap();
        near(f64::from(self.app.world.get::<RectTransform>(self.image).unwrap().anchored_position[0]), x);
        near(f64::from(sprite.color[3]), sprite_alpha);
        near(f64::from(image.color[3]), image_alpha);
        assert_eq!((sprite.sprite_slice_id, image.sprite_slice_id), (sprite_slice, image_slice));
    }
}

fn near(actual: f64, expected: f64) { assert!((actual - expected).abs() <= 1e-5, "{actual} != {expected}"); }

#[test]
fn blend_tree_fixed_steps_sample_three_thresholds_and_deliver_dominant_tail_then_head() {
    let mut fixture = Fixture::new(false, None, |_| {});
    assert_eq!(fixture.runtime().assets().sprite_references().iter().map(|reference| reference.slice_id).collect::<Vec<_>>(), [1, 2, 3]);
    let rows: [(f32, [f64; 3], usize, f64, f64, f64, u32, &[&str]); 10] = [
        (-4.0, [1.0, 0.0, 0.0], 0, 0.0, 0.0, 0.25, 1, &["A0"]),
        (-2.0, [1.0, 0.0, 0.0], 0, 1.0, 1.0, 0.25, 1, &[]),
        (-1.0, [0.5, 0.5, 0.0], 1, 2.0, 12.0, 0.375, 2, &["B2"]),
        (0.0, [0.0, 1.0, 0.0], 1, 3.0, 23.0, 0.5, 2, &[]),
        (3.0, [0.0, 0.5, 0.5], 2, 4.0, 52.0, 0.625, 3, &["C4"]),
        (6.0, [0.0, 0.0, 1.0], 2, 5.0, 85.0, 0.75, 3, &[]),
        (9.0, [0.0, 0.0, 1.0], 2, 0.0, 80.0, 0.75, 3, &["C6", "C0"]),
        (0.0, [0.0, 1.0, 0.0], 1, 3.0, 23.0, 0.5, 2, &[]),
        (0.0, [0.0, 1.0, 0.0], 1, 0.0, 20.0, 0.5, 2, &["B4", "B0"]),
        (f32::NAN, [0.0, 1.0, 0.0], 1, 1.0, 21.0, 0.5, 2, &[]),
    ];
    for (step, (input, weights, dominant, tick, x, opacity, slice, events)) in rows.into_iter().enumerate() {
        fixture.input(input);
        if step == 0 { fixture.initial(); } else { fixture.tick(); }
        let frame = fixture.frame();
        near(frame.state_time, step as f64 / 60.0);
        near(f64::from(frame.normalized_time), (step % 8) as f64 / 8.0);
        let tree = &frame.trees[0];
        near(f64::from(tree.parameter_effective), f64::from(if input.is_nan() { 0.0 } else { input }));
        for (index, child) in tree.children.iter().enumerate() {
            assert_eq!(child.index, index);
            near(child.weight, weights[index]);
            near(child.raw_tick, step as f64);
            assert_eq!(child.dominant, index == dominant);
        }
        near(tree.children[dominant].local_tick, tick);
        fixture.pose(x, opacity, slice);
        fixture.events(events);
    }
    assert!(matches!(fixture.frame().trees[0].parameter_input, Some(AnimatorParamValue::Float(value)) if value.is_nan()));
    fixture.set(|graph| {
        graph.set_bool("MoveX", true);
        assert!(matches!(graph.parameters[0].value, AnimatorParamValue::Float(value) if value.is_nan()));
        // Simulate a malformed graph directly. A typed API write cannot change the declared type.
        graph.parameters[0].value = AnimatorParamValue::Bool(true);
    });
    fixture.tick();
    assert_eq!(fixture.frame().trees[0].parameter_input, Some(AnimatorParamValue::Bool(true)));
    fixture.set(|graph| graph.parameters.retain(|param| param.name != "MoveX"));
    fixture.tick();
    assert_eq!(fixture.runtime().blend_tree_diagnostics().len(), 1);
    assert_eq!(fixture.frame().trees[0].parameter_effective, 0.0);
}

#[test]
fn blend_tree_fast_exit_truncates_the_step_and_once_tail_fires_only_once() {
    let mut fixture = Fixture::new(false, Some(0.0), |graph| graph.transitions[0].exit_time = 0.5);
    fixture.input(6.0);
    fixture.initial();
    fixture.events(&["C0"]);
    fixture.set(|graph| graph.set_bool("Go", true));
    fixture.app.world.get_mut::<AnimationPlayer2D>(fixture.player).unwrap().speed = 6.0;
    fixture.tick();
    fixture.events(&["C4", "D0"]);
    assert_eq!(fixture.frame().transition.completed, Some(0));
    fixture.pose(100.0, 1.0, 4);

    let mut once = Fixture::new(false, None, |graph| graph.states[0].looping = false);
    once.input(6.0);
    once.initial();
    for step in 1..=8 {
        once.tick();
        once.events(match step { 4 => &["C4"], 6 => &["C6"], _ => &[] });
    }
    once.pose(86.0, 0.75, 3);
}

#[test]
fn ssm_group_blend_trees_keep_reference_phase_and_dominant_events() {
    use me_anim::controller::{AnimatorParam, BlendTree2DDirectional, BlendTreeDirection2D, GraphEntry2D, GraphScope2D, GraphTarget2D};
    for directional in [false, true] {
        let mut fixture = Fixture::new(false, Some(0.0625), |controller| {
            controller.transitions[0].exit_time = 0.5;
            if directional {
                let tree = controller.states[0].blend_tree_1d.take().unwrap();
                controller.parameters.push(AnimatorParam { name: "MoveY".into(), value: AnimatorParamValue::Float(0.0) });
                controller.states[0].blend_tree_2d_directional = Some(BlendTree2DDirectional {
                    parameter_x: tree.parameter, parameter_y: "MoveY".into(), center: Some(tree.children[1].clip.clone()),
                    directions: vec![BlendTreeDirection2D { x: 1.0, y: 0.0, clip: tree.children[0].clip.clone() },
                        BlendTreeDirection2D { x: -1.0, y: 0.0, clip: tree.children[2].clip.clone() }],
                });
            }
            let group = controller.add_graph_group_2d("Motion Group".into(), [100.0; 2], 1).unwrap();
            let graph = controller.sub_state_machine_2d.as_mut().unwrap();
            let (motion, stop) = (graph.leaves[0].id, graph.leaves[1].id);
            graph.leaves[0].scope = GraphScope2D::Group(group);
            graph.groups[0].default_leaf = Some(motion);
            graph.root_entry = Some(GraphEntry2D::GroupEntry(group));
            graph.edges[0].target = GraphTarget2D::ViaExit(GraphEntry2D::Leaf(stop));
            graph.edges[1].target = GraphTarget2D::GroupEntry(group);
            controller.sub_state_machine_2d.as_ref().unwrap().validate(controller).unwrap();
        });
        fixture.input(0.0);
        fixture.initial();
        assert!(fixture.frame().group_id.is_some());
        fixture.events(&["B0"]);
        fixture.set(|controller| controller.set_bool("Go", true));
        for phase in 1..=3 {
            fixture.tick();
            near(f64::from(fixture.frame().normalized_time), f64::from(phase) / 8.0);
            fixture.events(if phase == 2 { &["B2"] } else { &[] });
        }
        fixture.tick();
        assert_eq!(fixture.frame().state, "StopClip");
        assert_eq!(fixture.frame().group_id, None);
        assert_eq!(fixture.frame().transition.active.unwrap().transition_index, 0);
        fixture.events(&["B4", "D0"]);
        fixture.set(|controller| { controller.set_bool("Go", false); controller.fire_trigger("Return"); });
        fixture.tick();
        assert_eq!(fixture.frame().state, "Move");
        assert!(fixture.frame().group_id.is_some());
        near(fixture.frame().raw_tick.unwrap(), 0.0);
        assert!(fixture.frame().transition.active.unwrap().source_is_frozen);
        fixture.events(&["B0"]);
    }
}

#[test]
fn blend_tree_exit_uses_reference_cycle_and_interrupt_freezes_advanced_pose() {
    for duration in [0.0, 0.0625] {
        let mut fixture = Fixture::new(false, Some(duration), |_| {});
        fixture.initial();
        fixture.events(&["B0"]);
        fixture.set(|graph| graph.set_bool("Go", true));
        for step in 1..8 {
            fixture.tick();
            fixture.pose(20.0 + (step % 4) as f64, 0.5, 2);
            fixture.events(match step { 2 | 6 => &["B2"], 4 => &["B4", "B0"], _ => &[] });
        }
        fixture.tick();
        fixture.pose(124.0 / 3.0, 19.0 / 30.0, 2);
        fixture.events(&["B4", "D0"]);
        assert_eq!(fixture.frame().state_time, 0.0);
        assert_eq!(fixture.frame().transition.started, Some(0));
        assert_eq!(fixture.frame().trees[0].role, BlendTreeRole2D::Source);
        fixture.input(3.0);
        if duration > 0.0 {
            fixture.set(|graph| graph.fire_trigger("Return"));
            fixture.tick();
            fixture.pose(70.24, 463.0 / 600.0, 4);
            fixture.events(&["C0"]);
            assert!(fixture.frame().transition.active.unwrap().source_is_frozen);
            assert_eq!(fixture.frame().transition.interrupted.unwrap().transition_index, 0);
            assert_eq!(fixture.frame().trees.len(), 1);
            fixture.input(-2.0);
            fixture.tick();
            fixture.pose(2756.0 / 75.0, 311.0 / 600.0, 1);
            fixture.events(&[]);
        } else {
            fixture.tick();
            fixture.pose(77.6, 33.0 / 40.0, 4);
            fixture.events(&["D1"]);
            fixture.input(-2.0);
            fixture.tick();
            fixture.pose(80.4, 0.85, 4);
            fixture.tick();
            fixture.pose(100.0, 1.0, 4);
            assert_eq!(fixture.frame().transition.completed, Some(0));
            assert!(fixture.frame().transition.active.is_none());
            fixture.set(|graph| graph.fire_trigger("Return"));
            fixture.tick();
            fixture.pose(0.0, 0.25, 1);
            fixture.events(&["A0"]);
            assert_eq!(fixture.frame().transition.started, Some(1));
            assert_eq!(fixture.frame().transition.completed, Some(1));
        }
    }
}

#[test]
fn blend_tree_missing_tracks_pause_zero_speed_and_stop_restore_authored_values() {
    let mut fixture = Fixture::new(true, Some(0.0), |graph| graph.transitions[0].exit_time = 0.25);
    fixture.input(1.0);
    fixture.initial();
    fixture.split_pose(30.0, 13.0 / 24.0, 2, 7.0 / 12.0, 2);
    fixture.input(3.0);
    for _ in 0..4 { fixture.tick(); }
    fixture.split_pose(52.0, 0.625, 3, 0.75, 4);
    fixture.events(&["C4"]);
    let player = fixture.player;
    fixture.app.world.get_mut::<AnimationPlayer2D>(player).unwrap().speed = 0.0;
    fixture.set(|graph| graph.set_bool("Go", true));
    fixture.input(-2.0);
    fixture.tick();
    fixture.pose(4.0, 0.25, 1);
    fixture.events(&[]);
    assert_eq!(fixture.frame().state, "Move");
    near(fixture.frame().state_time, 4.0 / 60.0);
    fixture.app.world.resource_mut::<AnimationRuntime2D>().pause_player(player);
    fixture.app.world.get_mut::<AnimationPlayer2D>(player).unwrap().speed = 1.0;
    fixture.input(6.0);
    fixture.tick();
    fixture.pose(4.0, 0.25, 1);
    fixture.events(&[]);
    AnimationRuntime2D::stop_player(&mut fixture.app.world, player);
    fixture.pose(0.0, 1.0, 4);

    let mut fixture = Fixture::new(false, None, |graph| graph.states[0].speed = 0.0);
    fixture.initial();
    fixture.input(6.0);
    fixture.tick();
    fixture.pose(80.0, 0.75, 3);
    fixture.events(&[]);
    assert_eq!(fixture.frame().state_time, 0.0);
}

#[test]
fn blend_tree_invalid_asset_or_author_rows_fall_back_or_leave_empty_motion() {
    let mut fixture = Fixture::new(false, None, |graph| {
        graph.states[0].motion_2d = graph.states[1].motion_2d.clone();
        graph.states[0].blend_tree_1d.as_mut().unwrap().children[2].clip.guid = AssetGuid::from_hash(b"unresolved");
    });
    fixture.initial();
    fixture.pose(100.0, 1.0, 4);
    fixture.events(&["D0"]);
    assert!(fixture.frame().trees.is_empty());
    let faults = fixture.runtime().blend_tree_diagnostics();
    assert_eq!(faults.len(), 1);
    assert!(faults[0].detail.contains("children[2].clip"));
    assert!(fixture.runtime().assets().validate_packaged_motions().unwrap_err().contains("children[2].clip"));

    let mut fixture = Fixture::new(false, None, |graph| {
        graph.states[0].duration = 2.0;
        graph.states[0].blend_tree_1d.as_mut().unwrap().children.swap(0, 1);
    });
    fixture.initial();
    fixture.tick();
    fixture.pose(0.0, 1.0, 4);
    fixture.events(&[]);
    assert!(fixture.runtime().frame(fixture.player).unwrap().tick.is_none());
    near(f64::from(fixture.frame().normalized_time), 1.0 / 120.0);
    assert!(fixture.runtime().assets().validate_packaged_motions().unwrap_err().contains("out of order"));
}


#[test]
fn directional_runtime_uses_reference_clock_and_dominant_event_boundaries() {
    use me_anim::controller::{AnimatorParam, BlendTree2DDirectional, BlendTreeDirection2D};
    let mut fixture = Fixture::new(true, Some(0.0), |graph| {
        graph.parameters.push(AnimatorParam { name: "MoveY".into(), value: AnimatorParamValue::Float(0.0) });
        let children = graph.states[0].blend_tree_1d.take().unwrap().children;
        graph.states[0].blend_tree_2d_directional = Some(BlendTree2DDirectional {
            parameter_x: "MoveX".into(), parameter_y: "MoveY".into(), center: Some(children[2].clip.clone()),
            directions: vec![BlendTreeDirection2D { x: 2.0, y: 0.0, clip: children[0].clip.clone() },
                BlendTreeDirection2D { x: 0.0, y: 1.0, clip: children[1].clip.clone() }],
        });
        graph.transitions[0].exit_time = 0.75;
    });
    fixture.initial();
    fixture.events(&["C0"]);
    fixture.split_pose(80.0, 0.75, 3, 1.0, 4);
    fixture.set(|graph| { graph.set_bool("Go", true); graph.set_float("MoveX", 0.5); });
    fixture.tick();
    fixture.split_pose(41.0, 0.5, 3, 0.625, 4);
    fixture.events(&[]);
    fixture.set(|graph| { graph.set_float("MoveX", f32::NAN); graph.set_float("MoveY", 1.0); });
    fixture.tick();
    let readout = fixture.frame().trees[0].directional.as_ref().unwrap();
    assert_eq!(readout.effective, [0.0, 1.0]);
    assert_eq!(readout.fallback, [true, false]);
    fixture.events(&["B2"]);
    near(f64::from(fixture.frame().normalized_time), 0.25);
    fixture.set(|graph| { graph.set_float("MoveX", 0.0); graph.set_float("MoveY", 0.0); });
    for _ in 3..=5 { fixture.tick(); }
    fixture.tick();
    fixture.events(&["C6", "D0"]);
    assert!(fixture.frame().transition.started.is_some());
}

#[test]
fn directional_runtime_conflicting_tree_uses_fallback() {
    use me_anim::controller::BlendTree2DDirectional;
    let mut fixture = Fixture::new(false, None, |graph| {
        graph.states[0].motion_2d = graph.states[0].blend_tree_1d.as_ref().map(|tree| tree.children[0].clip.clone());
        graph.states[0].blend_tree_2d_directional = Some(BlendTree2DDirectional {
            parameter_x: "MoveX".into(), parameter_y: "MoveY".into(), directions: vec![], center: None,
        });
    });
    fixture.initial();
    fixture.events(&["A0"]);
    assert!(fixture.frame().trees.is_empty());
    let diagnostic = &fixture.runtime().blend_tree_diagnostics()[0];
    assert!(diagnostic.detail.contains("conflicts"));
    fixture.tick();
    assert_eq!(fixture.runtime().blend_tree_diagnostics().len(), 1);
    assert!(fixture.runtime().assets().validate_packaged_motions().unwrap_err().contains("conflicts"));
}

const AUTHOR_BONE_ANGLE: f32 = 150.0;

fn directional_sampling_fixture() -> Fixture {
    use me_anim::controller::{AnimatorParam, BlendTree2DDirectional, BlendTreeDirection2D};
    use me_asset::{JointPose2D, SpriteRig2DAsset};
    use me_render::sprite_skin::{SpriteRigAssets2D, SpriteSkin2D, resolved_sprite_rig_2d};

    let project = Project::new();
    let child = |name: &str, ticks_per_second, duration_ticks, angle: Option<f32>| {
        let tracks = angle.map(|rotation_deg| track(1, TrackProperty2D::BonePose2D(1),
            [(0, TrackValue2D::BonePose2D(JointPose2D { rotation_deg, ..Default::default() }))]));
        project.clip(&format!("{name}.anim2d.ron"), &AnimationClip2D { name: name.into(), ticks_per_second, duration_ticks,
            tracks: tracks.into_iter().collect(), ..Default::default() })
    };
    let mut graph = AnimatorController::default();
    graph.states.truncate(1);
    graph.transitions.clear();
    graph.default_state = "Move".into();
    graph.parameters = ["MoveX", "MoveY"].map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).into();
    let state = &mut graph.states[0];
    state.name = "Move".into();
    state.looping = true;
    state.blend_tree_2d_directional = Some(BlendTree2DDirectional {
        parameter_x: "MoveX".into(), parameter_y: "MoveY".into(), center: Some(child("C", 30, 2, None)),
        directions: vec![BlendTreeDirection2D { x: 1.0, y: 0.0, clip: child("E", 60, 8, Some(174.0)) },
            BlendTreeDirection2D { x: 0.0, y: 1.0, clip: child("N", 120, 5, Some(-174.0)) }],
    });

    Fixture::from_graph(project, graph, |project, world, player| {
        let mut rig = SpriteRig2DAsset::default();
        rig.skeleton.joints[0].bind_pose.rotation_deg = AUTHOR_BONE_ANGLE;
        rig.mesh.source_sprite_guid = AssetGuid::from_hash(b"directional-probe-sprite");
        rig.mesh.source_sprite_slice_id = 4;
        let file = "Probe.spriterig.ron";
        let guid = project.asset(file, &ron::to_string(&rig).unwrap(), ImporterKind::SpriteRig2D);
        world.get_mut::<SpriteRenderer>(player).unwrap().sprite_guid = Some(rig.mesh.source_sprite_guid);
        world.entity_mut(player).insert(SpriteSkin2D { rig_guid: Some(guid), rig_path: format!("assets/{file}"), ..Default::default() });
        SpriteRigAssets2D::sync(world, &project.0);
        let rig = resolved_sprite_rig_2d(world, player).expect("probe rig must resolve before F0");
        assert_eq!(rig.asset().skeleton.joints[0].bind_pose.rotation_deg, AUTHOR_BONE_ANGLE);
    })
}

fn directional_input(fixture: &mut Fixture, [x, y]: [f32; 2]) {
    fixture.set(|graph| { graph.set_float("MoveX", x); graph.set_float("MoveY", y); });
}

fn bone_override_angle(fixture: &Fixture) -> Option<f32> {
    use me_render::sprite_skin::SpriteSkinPose2D;
    Some(fixture.app.world.get::<SpriteSkinPose2D>(fixture.player)?.overrides.get(&1)?.rotation_deg)
}

#[test]
fn directional_sampling_uses_each_tick_rate_and_keeps_the_first_direction_period() {
    let mut fixture = directional_sampling_fixture();
    let rows = [
        (0, [0.0, 0.0], 0, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.0),
        (1, [0.0, 0.0], 0, [0.5, 1.0, 2.0], [0.5, 1.0, 2.0], 0.125),
        (3, [0.0, 1.0], 2, [1.5, 3.0, 6.0], [1.5, 3.0, 1.0], 0.375),
        (5, [0.0, 0.0], 0, [2.5, 5.0, 10.0], [0.5, 5.0, 0.0], 0.625),
        (8, [1.0, 0.0], 1, [4.0, 8.0, 16.0], [0.0, 0.0, 1.0], 0.0),
        (9, [1.0, 0.0], 1, [4.5, 9.0, 18.0], [0.5, 1.0, 3.0], 0.125),
    ];
    let period = 8.0 / 60.0;
    let mut previous = 0;
    for (step, input, dominant, raw, local, phase) in rows {
        for _ in previous + 1..step { fixture.tick(); }
        if step != 0 { directional_input(&mut fixture, input); fixture.tick(); }
        previous = step;
        let frame = fixture.frame();
        let [tree] = frame.trees.as_slice() else { panic!("expected one directional tree at F{step}") };
        let [center, east, north] = tree.children.as_slice() else { panic!("expected C/E/N at F{step}") };
        assert_eq!(frame.state, "Move");
        assert_eq!(tree.directional.as_ref().unwrap().effective, input);
        assert_eq!([center.direction, east.direction, north.direction], [None, Some([1.0, 0.0]), Some([0.0, 1.0])]);
        near(frame.state_time, f64::from(step) / 60.0);
        near(tree.state_time, frame.state_time);
        let normalized = f64::from(frame.normalized_time);
        near(normalized, phase);
        near(frame.state_time, (f64::from(step / 8) + normalized) * period);
        for (i, child) in tree.children.iter().enumerate() {
            near(child.raw_tick, raw[i]);
            near(child.local_tick, local[i]);
            assert_eq!(child.dominant, i == dominant, "F{step} child {i}");
        }
        println!("F{step} state={:.9}s phase={normalized} dominant={dominant} C/E/N raw={:?} local={:?}", frame.state_time,
            [center.raw_tick, east.raw_tick, north.raw_tick], [center.local_tick, east.local_tick, north.local_tick]);
    }
}

#[test]
fn directional_sampling_blends_bones_on_the_dominant_shortest_arc() {
    let mut fixture = directional_sampling_fixture();
    let diagonal = std::f32::consts::FRAC_PI_8.tan();
    for (input, dominant, expected) in [([1.0, diagonal], 1, 177.0), ([diagonal, 1.0], 2, -177.0)] {
        directional_input(&mut fixture, input);
        fixture.tick();
        let children = &fixture.frame().trees[0].children;
        assert!(children[dominant].dominant);
        near(children[dominant].weight, 0.75);
        let angle = bone_override_angle(&fixture).expect("weighted joint pose");
        println!("dominant={dominant} weight={:.9} bone={angle}deg", children[dominant].weight);
        near(f64::from(angle), expected);
    }
}

#[test]
fn directional_sampling_uses_the_author_angle_for_a_missing_bone_track() {
    let mut fixture = directional_sampling_fixture();
    directional_input(&mut fixture, [0.0, 1.0]);
    fixture.tick();
    assert_eq!(bone_override_angle(&fixture), Some(-174.0));

    directional_input(&mut fixture, [0.0, 0.25]);
    fixture.tick();
    let children = &fixture.frame().trees[0].children;
    assert!(children[0].dominant);
    near(children[0].weight, 0.75);
    near(children[2].weight, 0.25);
    let mixed = bone_override_angle(&fixture).expect("weighted joint pose");

    directional_input(&mut fixture, [0.0, 0.0]);
    fixture.tick();
    let center = bone_override_angle(&fixture).expect("center pose with the author bind angle");
    println!("author={AUTHOR_BONE_ANGLE}deg C/N=0.75/0.25 bone={mixed}deg C=1 bone={center}deg");
    // From the author's 150°, the shortest delta to -174° is +36°.
    assert_eq!([mixed, center], [159.0, AUTHOR_BONE_ANGLE]);
}
