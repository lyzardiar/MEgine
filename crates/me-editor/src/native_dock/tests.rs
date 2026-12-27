use super::*;
use crate::{controls_ctx::hover_name, state::{EditorState, OpenMenu}, workspace};
use me_ui::{DockNode, DockTab};

#[test]
fn live_workspace_renders_two_distinct_detached_panels_and_the_scene() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("hierarchy", "Hierarchy", true),
            DockTab::new("project", "Project", true),
        ],
        active: 0,
    };
    state.dock.maximized = None;
    state.dock.floating.clear();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let main = OffscreenCaptureTarget::new(&gpu, 960, 540);
    let mut comp = crate::EditorCompositor::new(gpu.clone(), main.format);
    let mut panels = Vec::new();
    for (i, name, w, h) in [(1, "hierarchy", 340, 480), (2, "project", 640, 360)] {
        let size = [w as f32, h as f32];
        let id = state
            .dock
            .float_existing_tab("r", 1, [10., 40.], size)
            .unwrap()
            .0;
        let region = UiRect {
            x: i as f32 * LANE_WIDTH,
            y: 0.,
            width: size[0],
            height: size[1],
        };
        state.native_docks.test_region(id, region);
        panels.push((name, region, OffscreenCaptureTarget::new(&gpu, w, h)));
    }
    let (_, paint) =
        state.build_live_viewport_tree(&mut app, [960, 540], |tree| comp.collect_ui_paint(tree));
    for (_, region, _) in &panels {
        assert!(
            paint
                .text_quads
                .iter()
                .filter(|q| region.contains(q.bounds[0], q.bounds[1]))
                .count()
                > 10
        );
    }
    let (s0, s1, s2) = comp.prepare_views(&mut app, &mut state, &paint);
    let views: Vec<_> = [s0.as_ref(), s1.as_ref(), s2.as_ref()]
        .into_iter()
        .enumerate()
        .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h)))
        .collect();
    comp.set_dock_outputs(
        panels
            .iter()
            .map(|(_, r, target)| (*r, target.view.clone()))
            .collect(),
    );
    comp.render_frame(
        &views,
        crate::overlay_cfg(&app, &state),
        false,
        &paint,
        &main.view,
        [960, 540],
    );
    panels.push((
        "main",
        UiRect {
            width: 960.,
            height: 540.,
            ..Default::default()
        },
        main,
    ));
    for (label, region, target) in panels {
        let pixels = target.readback_rgba8(&gpu).unwrap();
        assert!(
            pixels
                .chunks_exact(4)
                .filter(|p| p[0] > 140 && p[1] > 140 && p[2] > 140)
                .count()
                > 60,
            "{label} has no visible text"
        );
        if std::env::var_os("ME_CAPTURE_DOCK_TEST").is_some() {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tmp/docs-artifacts/E458");
            std::fs::create_dir_all(&dir).unwrap();
            image::RgbaImage::from_raw(region.width as u32, region.height as u32, pixels)
                .unwrap()
                .save(dir.join(format!("{label}.png")))
                .unwrap();
        }
    }
}

#[test]
fn signed_position_is_saved_separately_from_hit_regions() {
    let mut layout = Layout::default();
    layout.test_region(
        8,
        UiRect {
            x: LANE_WIDTH,
            y: 0.0,
            width: 450.0,
            height: 310.0,
        },
    );
    layout.cursor = Some([-120.0, -420.0]);
    assert_eq!(
        layout.detach_position([LANE_WIDTH + 300.0, 25.0]),
        [-156.0, -432.0]
    );
    let monitors = [
        UiRect {
            x: -1920.0,
            y: -600.0,
            width: 1920.0,
            height: 1080.0,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1600.0,
            height: 900.0,
        },
    ];
    assert_eq!(
        reachable_position([-900.0, -432.0], [450, 310], &monitors, [32.0, 55.0]),
        [-900, -432]
    );
    assert_eq!(
        reachable_position([-900.0, -432.0], [450, 310], &monitors[1..], [32.0, 55.0]),
        [0, 0]
    );
    assert_eq!(
        reachable_position([4096.0, 380.0], [450, 310], &monitors, [32.0, 55.0]),
        [1150, 380]
    );
}

#[test]
fn primary_scale_change_keeps_tint_draft_and_apply_button_in_the_inspector_window() {
    use crate::inspector_raw_image as raw;
    use me_scene::{RectTransform, UiRawImage};

    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((RectTransform::default(), UiRawImage::default())).id();
    state.select_entity(Some(entity), &app);
    state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("inspector", "Inspector", true)], active: 0 };
    let wid = state.dock.float_existing_tab("r", 1, [-900., 160.], [600., 900.]).unwrap().0;
    state.native_docks.test_region(wid, UiRect { x: physical_lane(1, 1.0), y: 0.0, width: 600.0, height: 900.0 });
    assert!(raw::tint_command("OpenColor_UiRawImage", &mut state, &mut app));
    let tint = [0.2, 0.4, 0.6, 1.0];
    assert!(raw::stage_tint(&mut state, tint, [true; 4]));

    events::update_primary_scale(&mut state, 1.5);
    assert_eq!(state.open_menu, OpenMenu::ColorPicker);
    assert_eq!(state.native_docks.popup_owner, Some(wid));
    state.native_docks.regions[0].1.x = physical_lane(1, state.ui_scale_factor);
    let host = state.native_docks.popup_rect(state.ui_scale_factor).unwrap();
    let tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
    let apply = workspace::find_rect(&tree, "RawImageApplyTint").unwrap();
    let (x, y) = (apply.x + apply.width / 2.0, apply.y + apply.height / 2.0);
    assert!(host.contains(x, y));
    assert_eq!(hover_name(&tree, x, y), "RawImageApplyTint");
    assert_eq!(app.world.get::<UiRawImage>(entity).unwrap().tint, UiRawImage::default().tint);
    assert!(raw::tint_command("RawImageApplyTint", &mut state, &mut app));
    assert_eq!(app.world.get::<UiRawImage>(entity).unwrap().tint, tint);
}

#[test]
fn native_host_keeps_primary_size_and_real_tab_hit_targets() {
    let mut state = EditorState::default();
    state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("hierarchy", "Hierarchy", true),
        ],
        active: 0,
    };
    state.dock.floating.clear();
    state.dock.maximized = None;
    let wid = state
        .dock
        .float_existing_tab("r", 1, [-900., 160.], [510., 630.])
        .unwrap()
        .0;
    let mut app = crate::build_editor_app(true);
    for scale in [1.0, 1.5, 2.0] {
        let r = UiRect { x: physical_lane(1, scale), y: 0.0, width: 511.0, height: 631.0 };
        assert!(r.x >= LANE_WIDTH && physical_lane(2, scale) - r.x >= LANE_WIDTH);
        state.ui_scale_factor = scale;
        state.open_menu = OpenMenu::None;
        state.native_docks.regions.clear();
        state.native_docks.test_region(wid, r);
        let mut tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
        tree.set_scale_factor(scale);
        assert_eq!(workspace::find_rect(&tree, "EditorRoot").unwrap().width, 1200.0);
        let host = workspace::find_rect(&tree, &format!("FloatWin_{wid}")).unwrap();
        assert!((host.x * scale - r.x).abs() < 0.01);
        assert_eq!(workspace::find_rect(&tree, &format!("FloatBar_{wid}")), None);
        let paint = me_ui::UiPainter::collect(&tree);
        assert!(paint.sdf_rects.iter().any(|item| {
            let [x, y, w, h] = item.bounds;
            (x - r.x).abs() < 0.01 && y == 0.0 && w >= r.width && h >= r.height
        }), "missing detached surface background at {scale}x");
        let base = [-900.0, 160.0];
        let pointer = |local: [f32; 2]| {
            let physical = events::in_client([base[0] + local[0], base[1] + local[1]], base, r).unwrap();
            logical_point(physical.map(f64::from), scale)
        };
        let tab = format!("DockTab_f{wid}_r_0");
        let rect = workspace::find_rect(&tree, &tab).unwrap();
        let [x, y] = pointer([(rect.x + 10.0 - host.x) * scale, (rect.y + 11.0) * scale]);
        assert_eq!(hover_name(&tree, x, y), tab);
        let primary_tab = workspace::find_rect(&tree, "DockTab_r_0").unwrap();
        assert_eq!(hover_name(&tree, primary_tab.x + 10., primary_tab.y + 11.), "DockTab_r_0");
        assert!(tree.hit_test(12000., 100.).is_none());
        let [x, y] = pointer([100.0, 120.0]);
        let (target, float_drop) = crate::controls_ctx::compute_dock_drop(&state, x, y);
        assert_eq!(target.unwrap().0, format!("f{wid}_r"));
        assert!(!float_drop);

        state.context_pos = pointer([r.width - 15.0, r.height - 15.0]);
        state.open_menu = OpenMenu::HierContext;
        let mut tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
        tree.set_scale_factor(scale);
        let popup = workspace::find_rect(&tree, "ActivePopoverMenu").unwrap();
        let [x, y] = pointer([(popup.x + 10.0 - host.x) * scale, (popup.y + 10.0) * scale]);
        assert!(crate::controls_ctx::region_at(&tree, x, y, &["ActivePopoverMenu"]).is_some());
        let paint = me_ui::UiPainter::collect(&tree);
        assert!(paint.popup_sdf_rects.iter().any(|item| {
            let [x, y, w, h] = item.bounds;
            (x - popup.x * scale).abs() < 0.01 && (y - popup.y * scale).abs() < 0.01
                && (w - popup.width * scale).abs() < 0.01 && (h - popup.height * scale).abs() < 0.01
                && x >= r.x && x + w <= r.x + r.width && y >= r.y && y + h <= r.y + r.height
        }), "detached popup exceeded its physical surface at {scale}x");
        assert_eq!(state.dock.floating[0].position, base);
    }

    state.open_menu = OpenMenu::None;
    let host = state.native_docks.logical_region(wid, state.ui_scale_factor).unwrap();
    assert!(state.dock.redock_native_window(wid));
    let tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
    assert!(tree.hit_test(host.x + 18., 18.).is_none());
    assert_eq!(state.dock.tab_location("hierarchy"), Some(("r".into(), 1)));
}
