use super::*;
use me_anim::{CurveInterpMode, TimelinePlayer};
use me_base::{Quat, Vec3};

#[path = "inspector_animation_asset_tests.rs"]
mod assets;
#[path = "inspector_timeline_tests/group_selection.rs"]
mod group_selection;

fn timeline() -> Probe {
    let mut p = Probe::empty(320.0);
    p.app.world.entity_mut(p.entity).insert(TimelinePlayer {
        duration: 4.0, time: 1.0, curve_mode: CurveInterpMode::Linear,
        translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::splat(4.0)), (2.0, Vec3::splat(6.0)), (4.0, Vec3::splat(8.0))],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (4.0, Quat::from_rotation_y(1.0))],
        scale_keys: vec![(0.0, Vec3::ONE), (4.0, Vec3::splat(3.0))],
        ..Default::default()
    });
    p.click("TlOpenWindow");
    assert_eq!(p.state.focus_panel, FocusPanel::Timeline);
    assert!(!crate::timeline_2d_actions::uses_panel(&p.state, &p.app));
    p
}

impl Probe {
    fn tl(&self) -> &TimelinePlayer { self.app.world.get(self.entity).unwrap() }

    fn timeline_click(&mut self, id: &str) {
        let tree = self.tree();
        self.click_point(&tree, center(rect(&tree, id)), id);
    }

    fn tangent_handles(&mut self) -> Vec<String> {
        self.tree().iter().filter(|(_, node)| node.name.starts_with(crate::timeline_curves::TANGENT_HANDLE) && !node.name.contains("::"))
            .map(|(_, node)| node.name.clone()).collect()
    }

    fn timeline_press(&mut self, id: &str) -> [f32; 2] {
        let tree = self.tree();
        let [x, y] = center(rect(&tree, id));
        assert_eq!(hover_name(&tree, x, y), id);
        self.input.cursor_px = [x, y];
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        [x, y]
    }
}

#[test]
fn retime_preserves_all_keys_and_batches_crossings_in_both_views() {
    for curves in [false, true] {
        let mut p = timeline();
        if curves { p.timeline_click("TlView_Curves"); }
        let lane = rect(&p.tree(), "TlLane_0").width;
        if !curves { p.timeline_click("TlExpandPosBtn"); }
        let tree = p.tree();
        let [x, y] = center(rect(&tree, if curves { "TlKey_0_1::y" } else { "TlKey_0_1::Position.x" }));
        assert_eq!(hover_name(&tree, x, y), if curves { "TlKey_0_1::y" } else { "TlKey_0_1" });
        let initial = p.tl().clone();
        let h = p.history();
        let start = p.timeline_press("TlKey_0_1");
        p.drag(start, lane * 0.5);
        p.tap(KeyCode::Delete);
        let draft = crate::legacy_animation::timeline(&p.state, &p.app, p.entity).unwrap();
        assert_eq!(draft.translation_keys[2], (3.0, Vec3::splat(4.0)));
        assert_eq!(p.tl(), &initial);
        p.drag(start, lane * 0.25);
        assert_eq!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial));
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.release();
        assert_eq!(p.history(), h);
        let start = p.timeline_press("TlKey_0_1");
        for fraction in [0.41, 0.12, 0.5] { p.drag(start, lane * fraction); }
        assert_eq!(p.history(), h);
        p.release();
        let moved = p.tl().clone();
        assert_eq!(moved.translation_keys, [initial.translation_keys[0], initial.translation_keys[2], (3.0, Vec3::splat(4.0)), initial.translation_keys[3]]);
        assert_eq!(p.state.tools.tl_selected_keys.last().unwrap().index, 2);
        crate::legacy_animation::with_preview_pose(&p.state, &mut p.app, |app| {
            let pose = app.world.get::<LocalTransform>(p.entity).unwrap();
            assert_eq!(pose.translation, [4.0; 3]);
            assert_eq!(pose.scale, [2.5; 3]);
        });
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        assert_eq!(p.history(), (h.0 + 1, 0));
        p.tap(KeyCode::Delete);
        assert_eq!(p.tl().translation_keys.len(), 3);
        crate::legacy_animation::with_preview_pose(&p.state, &mut p.app, |app| {
            assert_eq!(app.world.get::<LocalTransform>(p.entity).unwrap().translation, [7.0; 3]);
        });
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.undo();
        assert_eq!(p.tl(), &moved);
        p.undo();
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.redo();
        assert_eq!(p.tl(), &moved);
    }
}

#[test]
fn timeline_curve_axes_and_tangents_commit_through_pointer_and_keyboard() {
    let mut p = timeline();
    p.timeline_click("TlView_Curves");
    let initial = p.tl().clone();
    let h = p.history().0;
    let start = p.timeline_press("TlKey_0_1::y");
    let tree = p.tree();
    assert_eq!(p.state.tools.tl_curve_axis, Some(1));
    let lane = rect(&tree, "TlLane_0").width;
    p.input.handle_cursor_moved(start[0] + lane * 0.25, start[1] - 12.0, Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial));
    p.input.handle_cursor_moved(start[0], start[1] - 12.0, Some(&tree), &mut p.state, &mut p.app);
    let draft = crate::legacy_animation::timeline(&p.state, &p.app, p.entity).unwrap().translation_keys[1];
    assert_eq!((draft.0, draft.1.x, draft.1.z), (1.0, 4.0, 4.0));
    assert!(draft.1.y > 4.0);
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.history(), (h, 0));
    p.release();
    assert_eq!(p.tl().translation_keys[1], draft);
    assert_eq!(p.history(), (h + 1, 0));
    p.undo();
    assert_eq!(p.tl(), &initial);

    p.timeline_click("TlKey_0_1::z");
    assert_eq!(p.state.tools.tl_curve_axis, Some(2));
    p.timeline_click("Scrub_TlCurveValue");
    assert_eq!(p.state.numeric_field.as_deref(), Some("TlCurveValue"));
    p.replace_number("2.5");
    assert_eq!(p.state.numeric_draft, "2.5");
    p.tap(KeyCode::Enter);
    assert_eq!(p.tl().translation_keys[1].1, Vec3::new(4.0, 4.0, 2.5));
    p.timeline_click("Scrub_TlCurveInTangent");
    p.replace_number("-1.5");
    p.tap(KeyCode::Enter);
    assert_eq!(p.tl().key_curve(0, 1).unwrap().in_tangent, [None, None, Some(-1.5)]);
    p.timeline_click("Scrub_TlCurveOutTangent");
    p.replace_number("4");
    p.tap(KeyCode::Enter);
    assert_eq!(p.tl().key_curve(0, 1).unwrap().out_tangent, [None, None, Some(4.0)]);
    p.timeline_click("TlCurveKeyMode_Constant");
    assert_eq!(p.tl().key_curve(0, 1).unwrap().mode, Some(CurveInterpMode::Stepped));
    p.timeline_click("Scrub_TlCurveInTangent");
    p.replace_number("Auto");
    p.tap(KeyCode::Enter);
    assert_eq!(p.tl().key_curve(0, 1).unwrap().in_tangent, [None; 3]);
    assert_eq!(p.history(), (h + 5, 0));
    for _ in 0..5 { p.undo(); }
    assert_eq!(p.tl(), &initial);
}

#[test]
fn timeline_visual_tangent_handles_drag_one_axis_and_commit_once() {
    for (track, side, key, dy) in [(0, "In", "TlKey_0_1::y", 12.0), (0, "Out", "TlKey_0_1::y", -12.0), (2, "Out", "TlKey_2_0::y", -12.0)] {
        let mut p = timeline();
        p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap().curve_mode = CurveInterpMode::Smooth;
        p.timeline_click("TlView_Curves");
        if track == 2 { p.timeline_click("TlCurveTrack_2"); }
        assert!(p.tangent_handles().is_empty());
        p.timeline_click(key);
        let index = usize::from(track == 0);
        let id = p.tangent_handles().into_iter().find(|id| id.ends_with(side)).unwrap();
        let initial = p.tl().clone();
        let clock = crate::legacy_animation::preview_clock(&p.state, p.entity, &initial);
        let history = p.history();
        let start = p.timeline_press(&id);
        let tree = p.tree();
        for offset in [dy * 0.5, dy] {
            p.input.handle_cursor_moved(start[0], start[1] + offset, Some(&tree), &mut p.state, &mut p.app);
            assert_eq!(p.tl(), &initial);
            assert_eq!(p.history(), history);
        }
        let draft = crate::legacy_animation::timeline(&p.state, &p.app, p.entity).unwrap().clone();
        let mut expected = initial.clone();
        let mut curve = expected.key_curve(track, index).unwrap();
        let changed = draft.key_curve(track, index).unwrap();
        let slope = if side == "In" { changed.in_tangent[1] } else { changed.out_tangent[1] };
        assert!(slope.is_some_and(|slope| slope.is_finite() && slope > 0.0));
        if side == "In" { curve.in_tangent[1] = slope; } else { curve.out_tangent[1] = slope; }
        assert!(expected.set_key_curve(track, index, curve));
        assert_eq!(draft, expected);
        p.release();
        assert_eq!(p.tl(), &expected);
        assert_eq!(crate::legacy_animation::preview_clock(&p.state, p.entity, p.tl()), clock);
        assert_eq!(p.history(), (history.0 + 1, 0));
        p.undo();
        assert_eq!(p.tl(), &initial);
        p.redo();
        assert_eq!(p.tl(), &expected);
    }
}

#[test]
fn timeline_visual_tangent_handles_respect_segment_modes_and_cancel() {
    let mut p = timeline();
    p.timeline_click("TlView_Curves");
    p.timeline_click("TlKey_0_1::y");
    assert!(p.tangent_handles().is_empty());
    p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap().curve_mode = CurveInterpMode::Smooth;
    p.timeline_click("TlCurveKeyMode_Constant");
    let handles = p.tangent_handles();
    assert_eq!(handles.len(), 1);
    assert!(handles[0].ends_with("In"));

    p.timeline_click("TlCurveKeyMode_Linear");
    assert_eq!(p.tangent_handles(), handles);
    let initial = p.tl().clone();
    let history = p.history();
    for escape in [true, false] {
        let start = p.timeline_press(&handles[0]);
        let tree = p.tree();
        p.input.handle_cursor_moved(start[0], start[1] + 12.0, Some(&tree), &mut p.state, &mut p.app);
        assert_ne!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial));
        if escape { p.tap(KeyCode::Escape); }
        else { p.input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut p.state, &mut p.app); }
        assert_eq!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial));
        p.release();
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.history(), history);
    }

    p.timeline_click("TlCurveTrack_1");
    p.timeline_click("TlKey_1_0");
    assert!(p.tangent_handles().is_empty());
    p.timeline_click("TlCurveTrack_2");
    p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap().duration = 3.0;
    p.timeline_click("TlKey_2_0::y");
    assert!(p.tangent_handles().is_empty());
}

#[test]
fn retime_click_and_return_to_origin_preserve_the_playhead_and_history() {
    let mut p = timeline();
    let initial = p.tl().clone();
    let history = p.history();
    let lane = rect(&p.tree(), "TlLane_0").width;
    for dx in [1.0, lane * 0.25] {
        let start = p.timeline_press("TlKey_0_2");
        p.drag(start, dx);
        if dx > 1.0 {
            assert_eq!(crate::legacy_animation::preview_clock(&p.state, p.entity, p.tl()), (3.0, false));
            let tree = p.tree();
            for button in [MouseButton::Right, MouseButton::Middle] {
                for action in [ElementState::Pressed, ElementState::Released] {
                    p.input.handle_mouse_button(button, action, &tree, &mut p.state, &mut p.app, None);
                }
            }
            assert!(crate::legacy_animation::is_dragging(&p.state));
            p.drag(start, 0.0);
        }
        assert_eq!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial));
        p.release();
        assert_eq!(p.tl(), &initial);
        assert_eq!(crate::legacy_animation::preview_clock(&p.state, p.entity, p.tl()), (1.0, false));
        assert_eq!(p.history(), history);
    }
}

#[test]
fn timeline_cancel_switch_and_lock_never_retarget_keys() {
    let mut p = timeline();
    let other = p.object("Other");
    let original = p.tl().clone();
    p.app.world.entity_mut(other).insert(original.clone());
    let h = p.history();
    for stop in 0..4 {
        let start = p.timeline_press("TlKey_0_1");
        if stop == 3 { p.state.select_entity(Some(other), &p.app); }
        p.drag(start, 150.0);
        match stop {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.state.select_entity(Some(other), &p.app),
            _ => {}
        }
        p.release();
        if stop >= 2 { p.tap(KeyCode::Delete); }
        assert_eq!(p.tl(), &original);
        assert_eq!(p.app.world.get::<TimelinePlayer>(other), Some(&original));
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.state.select_entity(Some(p.entity), &p.app);
    }
    p.state.locked_entities.insert(p.entity.to_bits());
    let start = p.timeline_press("TlKey_0_1");
    p.drag(start, 180.0);
    p.release();
    p.tap(KeyCode::Backspace);
    for id in ["TlStepFwdBtn", "TlAddKeyBtn", "TlInterp_Stepped", "TlClearKeysBtn", "TlTransportLoop"] { p.command(id); }
    assert_eq!(p.tl(), &original);
    assert_eq!(p.history(), h);
}

#[test]
fn timeline_transport_interpolation_and_clear_are_reversible() {
    let mut p = timeline();
    let h = p.history().0;
    let initial = p.tl().clone();
    p.timeline_click("TlStepFwdBtn");
    let (cursor, pose) = preview::pose(&p.state, &p.app).unwrap();
    assert_eq!(cursor.time, 61.0 / 60.0);
    assert!(pose.translation[0] > 4.0);
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.history(), (h, 0));
    p.timeline_click("TlInterp_Stepped");
    assert_eq!(preview::pose(&p.state, &p.app).unwrap().1.translation, [4.0; 3]);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    p.timeline_click("TlAddKeyBtn");
    assert_eq!(p.tl().translation_keys.len(), 5);
    assert_eq!(p.tl().translation_keys[2], (61.0 / 60.0, Vec3::splat(4.0)));
    p.timeline_click("TlClearKeysBtn");
    assert!(p.tl().translation_keys.is_empty() && p.tl().rotation_keys.is_empty() && p.tl().scale_keys.is_empty());
    assert_eq!(p.history().0, h + 3);
    for _ in 0..3 { p.undo(); }
    assert_eq!(p.tl(), &initial);
    let start = p.timeline_press("Slider_TlScrub");
    p.drag(start, 130.0);
    p.drag(start, 80.0);
    p.release();
    assert!(preview::current(&p.state).unwrap().time > 2.0);
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.history(), (h, 3));
    p.timeline_click("Slider_TlClipDur_Val");
    p.replace_number("1.75");
    p.tap(KeyCode::Enter);
    assert_eq!((p.tl().duration, p.tl().time), (1.75, initial.time));
    assert_eq!(p.history(), (h + 1, 0));
    p.undo();
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
}

use crate::timeline_panel::preview;

#[test]
fn isolated_transport_pauses_seeks_and_restores_without_scene_edits() {
    let mut p = timeline();
    let h = p.history();
    let dirty = p.state.scene_dirty;
    let original = p.tl().clone();
    p.timeline_click("TlTransportPlay");
    assert!(preview::current(&p.state).unwrap().running);
    preview::advance(&mut p.state, &p.app, 0.5);
    assert_eq!(preview::current(&p.state).unwrap().time, 1.5);
    p.tap(KeyCode::Space);
    preview::advance(&mut p.state, &p.app, 2.0);
    assert_eq!(preview::current(&p.state).unwrap().time, 1.5);
    p.tap(KeyCode::Period);
    assert_eq!(preview::current(&p.state).unwrap().time, 91.0 / 60.0);
    p.tap(KeyCode::Comma);
    assert_eq!(preview::current(&p.state).unwrap().time, 1.5);
    p.tap(KeyCode::Home);
    assert_eq!(preview::current(&p.state).unwrap().time, 0.0);
    p.tap(KeyCode::End);
    p.tap(KeyCode::Space);
    assert_eq!(preview::current(&p.state).unwrap().time, 0.0);
    preview::advance(&mut p.state, &p.app, 4.2);
    let end = preview::current(&p.state).unwrap();
    assert_eq!((end.time, end.running), (4.0, false));
    let start = p.timeline_press("Slider_TlPreview");
    p.drag(start, 30.0);
    p.release();
    let scrub = preview::current(&p.state).unwrap();
    assert!(scrub.time > 2.0 && scrub.time < 3.0 && !scrub.running);
    p.timeline_click("TlTransportStop");
    assert!(preview::current(&p.state).is_none());
    assert_eq!(p.tl(), &original);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!((p.history(), p.state.scene_dirty), (h, dirty));
    p.timeline_click("TlTransportPlay");
    p.tap(KeyCode::Escape);
    assert!(p.state.tools.tl_preview.is_none());
    let start = p.timeline_press("Slider_TlScrub");
    p.drag(start, 40.0);
    assert!(preview::current(&p.state).is_some());
    p.tap(KeyCode::Escape);
    assert!(p.input.active_drag.is_none());
    p.drag(start, -40.0);
    p.release();
    assert!(preview::current(&p.state).is_none());
    p.timeline_click("TlTransportPlay");
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    assert!(!preview::current(&p.state).unwrap().running);
    let start = p.timeline_press("Slider_TlPreview");
    p.drag(start, 40.0);
    let paused = preview::current(&p.state).unwrap().time;
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    assert!(p.input.active_drag.is_none());
    p.drag(start, -40.0);
    p.release();
    assert_eq!(preview::current(&p.state).unwrap().time, paused);
    let other = p.object("Other");
    p.state.select_entity(Some(other), &p.app);
    assert!(p.state.tools.tl_preview.is_none());
    assert_eq!(p.tl(), &original);
    assert_eq!((p.history(), p.state.scene_dirty), (h, dirty));
}

#[test]
fn auto_key_uses_the_visible_frame_and_preserves_the_runtime_clock() {
    for inspector in [false, true] {
        let mut p = timeline();
        let initial = p.tl().clone();
        let history = p.history().0;
        p.state.tools.tl_auto_key = true;
        preview::seek(&mut p.state, &mut p.app, |_, _| 1.5);
        assert_eq!(crate::legacy_animation::preview_clock(&p.state, p.entity, p.tl()), (1.5, false));
        let pose = LocalTransform { translation: [7.0; 3], ..LocalTransform::IDENTITY };
        if inspector {
            assert!(p.state.commit_transforms(&mut p.app, [(p.entity, pose)], "Inspector move"));
        } else {
            p.state.edit_transform(&mut p.app, p.entity, |tr| *tr = pose, "Move");
        }
        assert_eq!(p.tl().translation_keys[1], initial.translation_keys[1]);
        assert_eq!(p.tl().translation_keys[2], (1.5, Vec3::splat(7.0)));
        assert_eq!(p.tl().time, initial.time);
        assert_eq!(p.history().0, history + 1);
        p.undo();
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    }
}

#[test]
fn preview_renders_sampled_pose_in_sandbox_and_records_visible_frame_only() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let mut p = timeline();
        p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap().looping = true;
        let original = p.tl().clone();
        let h = p.history().0;
        let mut sandbox = None;
        let mut target = None;
        p.timeline_click("TlTransportPlay");
        for dt in [4.25, 0.25] {
            preview::advance(&mut p.state, &p.app, dt);
            assert!(crate::timeline_2d_actions::render_app(&p.state, &mut p.app, &mut sandbox));
            let world = &mut sandbox.as_mut().unwrap().world;
            let (entity, _, pose) = world.query::<(Entity, &me_scene::SceneName, &LocalTransform)>().iter(world).find(|(_, name, _)| name.0 == "Edit Target").unwrap();
            if let Some(first) = target { assert_eq!(entity, first); }
            target = Some(entity);
            assert_eq!(*pose, preview::pose(&p.state, &p.app).unwrap().1);
            assert_eq!(p.tl(), &original);
            assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        }
        p.tap(KeyCode::Space);
        assert_eq!(preview::current(&p.state).unwrap().time, 1.5);
        p.timeline_click("TlAddKeyBtn");
        assert!(p.state.tools.tl_preview.is_none());
        assert_eq!((p.tl().time, p.tl().translation_keys[2]), (original.time, (1.5, Vec3::splat(5.0))));
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        assert_eq!(p.history().0, h + 1);
        assert!(!crate::timeline_2d_actions::render_app(&p.state, &mut p.app, &mut sandbox));
        p.undo();
        assert_eq!(p.tl(), &original);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.timeline_click("TlTransportPlay");
        p.state.enter_play_mode(&mut p.app);
        assert!(p.state.is_playing && p.state.tools.tl_preview.is_none());
        p.state.exit_play_mode(&mut p.app);
        p.state.select_by_name(&mut p.app, "Edit Target");
        p.entity = p.state.selected.unwrap();
        // Scene reload restores authored keys and starts the runtime clock stopped.
        assert_eq!(p.tl(), &TimelinePlayer { time: 0.0, playing: false, ..original });
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    }).unwrap().join().unwrap();
}

#[test]
fn preview_scrub_never_leaks_to_new_owner_or_closed_panel() {
    let mut p = timeline();
    let other = p.object("Other");
    let original = p.tl().clone();
    p.app.world.entity_mut(other).insert(original.clone());
    p.timeline_click("TlTransportPlay");
    let start = p.timeline_press("Slider_TlPreview");
    p.state.select_entity(Some(other), &p.app);
    p.drag(start, 60.0);
    p.release();
    assert_eq!(p.tl(), &original);
    assert_eq!(p.app.world.get::<TimelinePlayer>(other), Some(&original));
    p.timeline_click("TlTransportPlay");
    p.command("DockClose_r0_1");
    assert!(!p.state.dock.is_tab_present("timeline"));
    preview::advance(&mut p.state, &p.app, 0.5);
    assert!(p.state.tools.tl_preview.is_none());
    assert_eq!(p.app.world.get::<TimelinePlayer>(other), Some(&original));
}

#[test]
fn compact_tracks_scroll_and_curves_share_the_ruler_origin_and_end() {
    for width in [320.0, 440.0, 600.0, 960.0, 1190.0] {
        let mut p = timeline();
        let pane = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        p.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (width + 0.25) / (p.size[0] - crate::dock_host::DOCK_SPLIT_PX),
            first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.72, first: pane("scene_view"), second: pane("timeline") }),
            second: pane("inspector") };
        let tree = p.tree();
        let body = rect(&tree, "TimelineBody");
        near(body.width, width);
        for id in ["TlTransportPlay", "TlRecordToggle", "TlAddKeyBtn", "TlClearKeysBtn", "TlSaveAssetBtn", "TlView_Curves", "TlInterp_Stepped", "Slider_TlClipDur_Val"] {
            let [x, y] = center(rect(&tree, id));
            assert!(body.contains(x, y), "{width}: {id} at {x}, {y} outside {body:?}");
            assert_eq!(hover_name(&tree, x, y), id, "{width}");
        }
        p.timeline_click("TlExpandPosBtn");
        let tree = p.tree();
        p.input.cursor_px = center(rect(&tree, "TlDopesheetBody"));
        p.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -6.0), Some(&tree), &mut p.state, &mut p.app);
        let tree = p.tree();
        near(bottom(rect(&tree, "TlTrack_Scl")), bottom(rect(&tree, "TlDopesheetBody")));
        p.timeline_click("TlKey_2_1");
        p.timeline_click("TlView_Curves");
        let tree = p.tree();
        let lane = rect(&tree, "TlLane_0");
        let ruler = rect(&tree, "Slider_TlScrub");
        near(lane.x, ruler.x);
        near(lane.width, ruler.width);
        near(center(rect(&tree, "Slider_TlScrub::head"))[0], rect(&tree, "TlCurves::ph").x);
        assert!(rect(&tree, "TlKey_0_3").x + 9.0 <= body.x + body.width, "{width}");
        p.timeline_click("TlKey_0_3");
        p.timeline_click("TlCurveTrack_2");
    }
}

#[test]
fn preview_outline_follows_parent_space_and_hides_transform_handles() {
    let mut p = timeline();
    let parent = p.object("Parent");
    p.app.world.entity_mut(parent).insert(LocalTransform::from_translation(Vec3::new(2.0, 0.0, -2.0)));
    p.app.world.entity_mut(p.entity).insert((me_ecs::ParentEntity(parent), MeshRenderer::default()));
    p.app.tick_edit_only();
    let before = crate::overlay_cfg(&p.app, &p.state);
    assert!(before.gizmo_origin.is_some());
    p.timeline_click("TlTransportPlay");
    let overlay = crate::overlay_cfg(&p.app, &p.state);
    assert!(overlay.gizmo_origin.is_none());
    assert_eq!(overlay.selection_model.unwrap().transform_point3(Vec3::ZERO), Vec3::new(6.0, 4.0, 2.0));
    p.timeline_click("TlTransportStop");
    assert_eq!(crate::overlay_cfg(&p.app, &p.state).selection_model, before.selection_model);
}
