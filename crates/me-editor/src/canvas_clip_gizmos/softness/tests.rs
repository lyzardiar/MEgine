use super::*;
use me_base::{Vec3, Vec4};
use me_ecs::ParentEntity;
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas, UiImage};
use me_ui::WidgetKind;
use me_ui_bridge::{CanvasView, CanvasViewport, layout_frame};

const VIEWPORT: UiRect = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };

#[test]
fn zero_axis_and_half_width_have_distinct_endpoint_counts() {
    let rect = CanvasRect { min: [40.0, -80.0], max: [104.0, -32.0] };
    assert!(soft_axis(rect, 1, 0).is_none());
    assert_eq!(endpoints(soft_axis(rect, 0, 9).unwrap()).collect::<Vec<_>>(), [49.0, 95.0]);
    let half = soft_axis(rect, 0, 1024).unwrap();
    assert_eq!(half.width, 32.0);
    assert_eq!(endpoints(half).collect::<Vec<_>>(), [72.0]);
    let large = CanvasRect { max: [4040.0, -32.0], ..rect };
    assert_eq!(soft_axis(large, 0, u32::MAX).unwrap().width, 1024.0);
}

#[test]
fn nested_guides_use_own_production_aabbs_and_pass_pointer_through() {
    let mut world = World::new();
    let canvas = world.spawn((UiCanvas { pixel_perfect: false, ..Default::default() }, CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let outer = world.spawn((ParentEntity(canvas), SceneName("Outer".into()), UiImage { clip_children: true, ..Default::default() },
        RectTransform { size_delta: [64.0, 48.0], ..Default::default() }, RectMask2D { padding: [-8.0, 0.0, 4.0, 0.0], softness: [11, 0], ..Default::default() })).id();
    let inner = world.spawn((ParentEntity(outer), SceneName("Inner".into()),
        RectTransform { size_delta: [20.0, 10.0], anchored_position: [-28.0, 0.0], rotation_degrees: 0.6_f32.asin().to_degrees(), ..Default::default() },
        RectMask2D { softness: [1024, 0], ..Default::default() })).id();
    let child = world.spawn((ParentEntity(inner), RectTransform::default())).id();
    let view = CanvasView::from(CanvasViewport { window_slot: VIEWPORT, target_size: [320, 180], dpi_scale: 1.0 });
    let mut state = EditorState::default();
    state.selected = Some(child);
    state.scene_is_2d = true;
    state.show_gizmos = true;
    let frame = layout_frame(&mut world, view);
    let rect = |entity| own_rect(&frame, frame.node(entity).unwrap(), world.get::<RectMask2D>(entity).unwrap()).unwrap();
    let (outer_rect, inner_rect) = (rect(outer), rect(inner));
    assert_eq!(outer_rect.size(), Vec2::new(60.0, 48.0));
    assert!(inner_rect.size().abs_diff_eq(Vec2::new(22.0, 20.0), 0.001));
    assert!(inner_rect.min[0] < outer_rect.min[0]);
    assert!((soft_axis(inner_rect, 0, 1024).unwrap().width - 11.0).abs() < 0.001);

    let mut bands = Vec::new();
    append_bands(&frame, &world, &state, &mut bands);
    assert_eq!(bands.len(), (4 * BAND_STEPS) as usize);
    let mut tree = UiTree::new();
    let parent = tree.spawn("scene_view", WidgetKind::Panel, UiStyle { width: Some(VIEWPORT.width), height: Some(VIEWPORT.height), ..Default::default() });
    tree.set_root(parent);
    super::super::draw(&mut tree, parent, &frame, &world, &state, VIEWPORT);
    tree.compute_layout(VIEWPORT.width, VIEWPORT.height);
    crate::rect_tool_layout::finalize_strokes(&mut tree);
    let mut lines = Vec::new();
    let mut legends = Vec::new();
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::mask_clip")) {
        assert!(node.style.hit_test_transparent);
        let r = node.computed_rect;
        assert_eq!(tree.hit_test(r.x + r.width * 0.5, r.y + r.height * 0.5), Some(parent));
        if node.name.ends_with("::end") {
            assert_eq!(r.width, 1.0);
            assert!(r.height <= 1.01);
            lines.push((r.x + 0.5).round() as i32);
        }
        if let WidgetKind::Label { text, .. } = &node.kind { legends.push(text.as_str()); }
    }
    lines.sort_unstable();
    lines.dedup();
    let x = |plane| frame.project_plane(canvas, [plane, inner_rect.min[1]]).unwrap()[0].round() as i32;
    assert_eq!(lines, [x((inner_rect.min[0] + inner_rect.max[0]) * 0.5), x(outer_rect.min[0] + 11.0), x(outer_rect.max[0] - 11.0)]);
    assert!(legends.iter().any(|text| text.starts_with("Outer · Host · Hard edge · X Left/Right 11.0 px")));
    assert!(legends.iter().any(|text| text.starts_with("Inner · Host · Hard edge · X Left/Right 11.0 px")));
    assert!(legends.iter().all(|text| !text.contains("Y Top/Bottom")));
}

#[test]
fn perspective_band_edges_converge_and_host_yields_where_they_coincide() {
    let camera = me_render::ExtractedCamera::from_pose_perspective(Vec3::new(1.0, 0.0, 8.0), -Vec3::Z, Vec3::Y, 0.9_f32.to_degrees(), 1.0, 0.1, 100.0);
    let projection = camera.proj * camera.view * Mat4::from_rotation_y(0.7);
    let rect = CanvasRect { min: [0.0, -1.0], max: [4.0, 1.0] };
    let project = |x, y| {
        let p = projection * Vec4::new(x, y, 0.0, 1.0);
        Vec2::new(p.x, p.y) / p.w
    };
    let [a, b, c, d] = [project(0.0, -1.0), project(0.0, 1.0), project(1.0, -1.0), project(1.0, 1.0)];
    assert!(a.distance(b) > c.distance(d));
    let mut strips = Vec::new();
    append_band(&mut strips, rect, 0, 0.0, 1.0, projection, None);
    assert_eq!(strips.len(), BAND_STEPS as usize);
    assert_eq!(uncovered([a, b], [Some([b, a]), None, None, None]), [None; 2]);
    assert_eq!(uncovered([Vec2::ZERO, Vec2::new(4.0, 0.0)], [Some([Vec2::X, Vec2::new(3.0, 0.0)]), None, None, None]),
        [Some([Vec2::ZERO, Vec2::X]), Some([Vec2::new(3.0, 0.0), Vec2::new(4.0, 0.0)])]);
}

#[test]
fn perspective_scene_draws_guides_for_mask_and_descendant_without_rect() {
    let mut app = crate::build_editor_app(true);
    let canvas = app.world.spawn((UiCanvas { render_mode: me_scene::CanvasRenderMode::WorldSpace, world_pixels_per_unit: 1.0, ..Default::default() },
        RectTransform { size_delta: [4.0, 2.0], ..Default::default() }, me_ecs::WorldTransform { matrix: Mat4::from_rotation_y(0.7).to_cols_array() })).id();
    let mask = app.world.spawn((ParentEntity(canvas), SceneName("Mask".into()), RectTransform { size_delta: [4.0, 2.0], ..Default::default() },
        RectMask2D { softness: [1, 0], ..Default::default() })).id();
    let child = app.world.spawn(ParentEntity(mask)).id();
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.rect_tool = false;
    state.show_gizmos = true;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 8.0;
    state.cam_yaw = 0.0;
    state.cam_pitch = 0.0;
    for entity in [mask, child] {
        state.selected = Some(entity);
        let frame = crate::rect_tool::viewport_frame(&mut app, VIEWPORT, &state);
        assert!(frame.node(child).is_none());
        let mut bands = Vec::new();
        append_bands(&frame, &app.world, &state, &mut bands);
        assert_eq!(bands.len(), (2 * BAND_STEPS) as usize);

        let mut tree = UiTree::new();
        let parent = tree.spawn("scene_view", WidgetKind::Panel, UiStyle { width: Some(VIEWPORT.width), height: Some(VIEWPORT.height), ..Default::default() });
        tree.set_root(parent);
        crate::rect_tool::draw(&mut tree, parent, &mut app, &state, [VIEWPORT.width, VIEWPORT.height]);
        for stroke in ["scene_view::mask_clip::hard", "scene_view::mask_clip::end"] {
            assert!(tree.iter().any(|(_, node)| node.name == stroke), "{stroke} missing for {entity:?}");
        }
        assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Mask · Hard edge · X Left/Right 1.0 px")));
        assert!(tree.iter().all(|(_, node)| !node.name.starts_with("scene_view::MaskPad")));
    }
}
