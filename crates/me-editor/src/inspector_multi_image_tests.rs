use super::*;
use crate::inspector_image_fill_actions::{self as fill, alpha, AMOUNT, CLOCKWISE, METHOD, NUMBER, ORIGIN, SLIDER};
use me_base::{ImageFillConfig, ImageFillMethod::*, SpriteDrawMode};
use me_scene::UiImage;

fn images(width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [p.entity, p.object("Other")];
    for (e, method, origin, clockwise, amount) in [(pair[0], Radial360, 3, true, 0.25), (pair[1], Radial90, 0, false, 0.75)] {
        p.app.world.entity_mut(e).insert(UiImage { draw_mode: SpriteDrawMode::Filled, fill: ImageFillConfig { method, origin, clockwise, amount }, clip_children: clockwise, ..Default::default() });
    }
    select(&mut p, &pair);
    p.state.scene_dirty = false;
    (p, pair)
}

fn read(p: &Probe, pair: [Entity; 2]) -> [UiImage; 2] { pair.map(|e| p.app.world.get::<UiImage>(e).unwrap().clone()) }
fn amounts(p: &Probe, pair: [Entity; 2]) -> [f32; 2] { read(p, pair).map(|i| i.fill.amount) }

#[test]
fn mixed_fill_controls_preserve_distinct_origins_and_roundtrip_at_three_widths() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, pair) = images(width);
        let before = read(&p, pair);
        let tree = p.tree();
        assert!(visible(&tree, METHOD));
        assert!(!visible(&tree, ORIGIN));
        assert!(visible(&tree, "UiImgFillClockwiseToggle::mixed"));
        assert_eq!(text(&tree, "CanvasEdit_UiImgFillAmount::Value"), "—");
        assert!(!visible(&tree, "UiImgFillAmountSlider::Handle"));
        p.command("CanvasPick_UiImgFillOriginPickBtn_1");
        p.command("CanvasPick_UiImgFillMethodPickBtn_5");
        p.click(NUMBER);
        p.tap(KeyCode::Enter);
        p.click(NUMBER);
        p.click(CLOCKWISE);
        assert!(read(&p, pair).iter().all(|i| i.fill.clockwise));
        assert_eq!(p.history(), (1, 0));
        p.menu(METHOD, "CanvasPick_UiImgFillMethodPickBtn_0");
        assert_eq!(read(&p, pair).map(|i| i.fill.origin), [1, 0]);
        assert!(!visible(&p.tree(), CLOCKWISE));
        p.menu(ORIGIN, "CanvasPick_UiImgFillOriginPickBtn_1");
        assert_eq!(read(&p, pair).map(|i| i.fill.origin), [1, 1]);
        p.command("CanvasPick_UiImgFillOriginPickBtn_2");
        enter(&mut p, NUMBER, "0.375");
        let after = read(&p, pair);
        assert_eq!(after.clone().map(|i| i.fill), [ImageFillConfig { method: Horizontal, origin: 1, clockwise: true, amount: 0.375 }; 2]);
        assert_eq!(after.clone().map(|i| i.clip_children), [true, false]);
        assert_eq!(p.history(), (4, 0));
        for _ in 0..4 { p.undo(); }
        assert_eq!(read(&p, pair), before);
        for _ in 0..4 { p.redo(); }
        assert_eq!(read(&p, pair), after);
        p.save_reload("Other");
        assert_eq!(p.app.world.get::<UiImage>(p.entity), Some(&after[1]));
    }
}

#[test]
fn group_slider_cancels_all_amounts_on_escape_lock_lost_focus_changed_member_and_undo() {
    for reason in 0..6 {
        let (mut p, pair) = images(320.0);
        let before = read(&p, pair);
        let start = p.press(SLIDER);
        p.drag(start, 4.0);
        let [a, b] = amounts(&p, pair);
        assert_eq!(a, b);
        assert_ne!(a, 0.25);
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
        match reason {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => select(&mut p, &pair[1..]),
            4 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            _ => { p.app.world.entity_mut(pair[0]).remove::<UiImage>(); }
        }
        p.release();
        if reason == 5 {
            assert!(p.app.world.get::<UiImage>(pair[0]).is_none());
            assert_eq!(p.app.world.get::<UiImage>(pair[1]), Some(&before[1]));
        } else { assert_eq!(read(&p, pair), before, "reason {reason}"); }
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
    }
}

#[test]
fn pinned_fill_drag_step_and_numeric_input_share_one_undo_per_gesture() {
    let (mut p, pair) = images(200.0);
    let other = p.object("Not inspected");
    p.app.world.entity_mut(other).insert(UiImage::default());
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    let start = p.press(SLIDER);
    let travel = rect(&p.tree(), SLIDER).width - 12.0;
    p.input.modifiers = ModifiersState::SHIFT;
    p.drag(start, travel * 0.119);
    p.release();
    assert_eq!(amounts(&p, pair), [0.6; 2]);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(amounts(&p, pair), [0.25, 0.75]);
    p.state.focus_panel = crate::state::FocusPanel::Inspector;
    p.state.canvas_controls.focus = Some(SLIDER.into());
    p.key(KeyCode::ArrowRight, ModifiersState::SHIFT, None);
    assert_eq!(amounts(&p, pair), [0.35, 0.85]);
    p.tap(KeyCode::ArrowLeft);
    assert_eq!(amounts(&p, pair), [0.35 - 0.01, 0.85 - 0.01]);
    p.tap(KeyCode::Home);
    assert_eq!(amounts(&p, pair), [0.0; 2]);
    p.tap(KeyCode::End);
    assert_eq!(amounts(&p, pair), [1.0; 2]);
    enter(&mut p, NUMBER, "Inf");
    assert!(visible(&p.tree(), "UiImgFillAmountError"));
    p.tap(KeyCode::Escape);
    enter(&mut p, NUMBER, "-0.1");
    assert_eq!(amounts(&p, pair), [0.0; 2]);
    assert_eq!(p.history(), (5, 0));
    assert_eq!(p.app.world.get::<UiImage>(other), Some(&UiImage::default()));
}

#[test]
fn alpha_hit_keeps_existing_threshold_and_requires_enter_and_every_raycast_target() {
    let (mut p, pair) = images(200.0);
    for e in pair { p.app.world.get_mut::<UiImage>(e).unwrap().draw_mode = SpriteDrawMode::Simple; }
    p.app.world.get_mut::<UiImage>(pair[0]).unwrap().alpha_hit_threshold = Some(0.7);
    let original = read(&p, pair);
    assert!(!visible(&p.tree(), alpha::NUMBER));
    p.menu(alpha::PICK, "CanvasPick_UiImgHitShapePickBtn_1");
    assert_eq!(read(&p, pair).map(|i| i.alpha_hit_threshold), [Some(0.7), Some(alpha::DEFAULT_THRESHOLD)]);
    assert_eq!(text(&p.tree(), "CanvasEdit_UiImgAlphaThreshold::Value"), "—");
    p.click(alpha::NUMBER);
    p.tap(KeyCode::Enter);
    p.click(alpha::NUMBER);
    p.replace_number("0.2");
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    enter(&mut p, alpha::NUMBER, "1.2");
    assert!(visible(&p.tree(), crate::inspector_image_fill::alpha::RANGE_ERROR));
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (1, 0));
    enter(&mut p, alpha::NUMBER, "0.45");
    assert_eq!(read(&p, pair).map(|i| i.alpha_hit_threshold), [Some(0.45); 2]);
    p.menu(alpha::PICK, "CanvasPick_UiImgHitShapePickBtn_0");
    assert_eq!(read(&p, pair).map(|i| i.alpha_hit_threshold), [None; 2]);
    for _ in 0..3 { p.undo(); }
    assert_eq!(read(&p, pair), original);
    p.app.world.get_mut::<UiImage>(pair[0]).unwrap().raycast_target = false;
    assert!(!visible(&p.tree(), alpha::PICK));
    assert_eq!(text(&p.tree(), crate::inspector_image_fill::alpha::LOCK_REASON), "Enable Raycast Target for all.");
    p.command("CanvasPick_UiImgHitShapePickBtn_1");
    p.app.world.get_mut::<UiImage>(pair[0]).unwrap().raycast_target = true;
    p.app.world.get_mut::<UiImage>(pair[1]).unwrap().draw_mode = SpriteDrawMode::Filled;
    assert_eq!(text(&p.tree(), crate::inspector_image_fill::alpha::LOCK_REASON), "Some images use Filled mode.");
    assert!(!visible(&p.tree(), alpha::PICK));
    assert_eq!(p.history(), (0, 3));
}

#[test]
fn fill_commands_revalidate_full_group_and_close_on_selection_change() {
    let (mut p, pair) = images(320.0);
    p.click(METHOD);
    select(&mut p, &pair[1..]);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    select(&mut p, &pair);
    p.click(NUMBER);
    p.replace_number("0.8");
    p.state.locked_entities.insert(pair[0].to_bits());
    p.tap(KeyCode::Enter);
    p.command("CanvasPick_UiImgFillMethodPickBtn_1");
    p.command(CLOCKWISE);
    assert_eq!(amounts(&p, pair), [0.25, 0.75]);
    p.state.locked_entities.clear();
    p.app.world.get_mut::<UiImage>(pair[0]).unwrap().render_texture_path = "assets/Test.rendertexture".into();
    assert!(!visible(&p.tree(), SLIDER));
    for id in [AMOUNT, CLOCKWISE, METHOD, ORIGIN] { assert!(!fill::available(&p.state, &p.app, id)); }
    p.command("CanvasPick_UiImgFillMethodPickBtn_1");
    assert_eq!(p.history(), (0, 0));
}

#[test]
fn recording_fill_previews_only_in_the_sandbox_and_never_writes_the_scene() {
    use me_anim::anim2d::{AnimationClip2D, ClipRef, TrackValue2D};
    use crate::timeline_2d_actions as timeline;
    let (mut p, pair) = images(320.0);
    let e = pair[0];
    select(&mut p, &[e]);
    p.app.world.entity_mut(e).insert((me_scene::RectTransform::default(), me_scene::animation_2d::AnimationPlayer2D::default()));
    let guid = me_base::AssetGuid::from_hash(b"fill recording");
    p.state.anim2d.documents.insert(guid, timeline::History::new(AnimationClip2D::default(), String::new()));
    p.state.anim2d.owner = Some(e);
    p.state.anim2d.active = Some(ClipRef { guid, path: "Fill.anim2d.ron".into() });
    p.state.anim2d.auto_key = true;
    p.state.anim2d.seek(0);
    assert!(!fill::available(&p.state, &p.app, AMOUNT));
    let canvas = p.object("Fill Canvas");
    p.app.world.entity_mut(canvas).insert(me_scene::UiCanvas::default());
    p.app.world.entity_mut(e).insert(me_ecs::ParentEntity(canvas));
    assert!(fill::available(&p.state, &p.app, AMOUNT));
    for cancel in [true, false] {
        let start = p.press(SLIDER);
        let travel = rect(&p.tree(), SLIDER).width - 12.0;
        p.drag(start, travel * 0.25);
        assert_eq!(timeline::image_fill_amount(&p.state, &p.app, e), Some(0.75));
        assert!(p.state.anim2d.documents[&guid].value.tracks.is_empty());
        assert_eq!(amounts(&p, pair), [0.25, 0.75]);
        let mut sandbox = None;
        assert!(timeline::render_app(&p.state, &mut p.app, &mut sandbox));
        let world = &mut sandbox.as_mut().unwrap().world;
        let mut query = world.query::<(&me_scene::SceneName, &UiImage)>();
        assert_eq!(query.iter(world).find(|(n, _)| n.0 == "Edit Target").unwrap().1.fill.amount, 0.75);
        if cancel { p.tap(KeyCode::Escape); }
        p.release();
        assert_eq!(p.state.anim2d.documents[&guid].value.tracks.len(), usize::from(!cancel));
    }
    assert_eq!(p.state.anim2d.documents[&guid].value.tracks[0].kind.sample_at_tick(0.0), Some(TrackValue2D::ImageFillAmount(0.75)));
    p.click(NUMBER);
    assert_eq!(p.state.numeric_draft, "0.75");
    p.replace_number("0.625");
    p.tap(KeyCode::Enter);
    assert_eq!(timeline::image_fill_amount(&p.state, &p.app, e), Some(0.625));
    assert_eq!(p.state.anim2d.documents[&guid].lengths(), (2, 0));
    p.state.anim2d.auto_key = false;
    assert!(!fill::available(&p.state, &p.app, AMOUNT));
    p.command(NUMBER);
    assert!(!fill::draft_active(&p.state));
    select(&mut p, &pair);
    assert!(visible(&p.tree(), "ReadonlyUiImgFillAmount"));
    assert!(!visible(&p.tree(), SLIDER));
    assert_eq!(amounts(&p, pair), [0.25, 0.75]);
    assert!(!p.state.scene_dirty);
    assert_eq!(p.history(), (0, 0));
}
