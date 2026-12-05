use super::*;
use me_anim::controller::{AnimatorParamValue, BlendTree1D, BlendTreeChild1D};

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
    fixture.set(|graph| graph.set_bool("MoveX", true));
    fixture.tick();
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
