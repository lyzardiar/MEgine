use super::*;
use crate::{controls_ctx::hover_name, state::EditorState, workspace};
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
    let r = UiRect {
        x: LANE_WIDTH,
        y: 0.0,
        width: 510.0,
        height: 630.0,
    };
    state.native_docks.test_region(wid, r);
    let mut app = crate::build_editor_app(true);
    for _ in 0..2 {
        let tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
        assert_eq!(
            workspace::find_rect(&tree, "EditorRoot").unwrap().width,
            1200.0
        );
        assert_eq!(
            workspace::find_rect(&tree, &format!("FloatWin_{wid}")),
            Some(r)
        );
        assert_eq!(
            workspace::find_rect(&tree, &format!("FloatBar_{wid}")),
            None
        );
        let tab = format!("DockTab_f{wid}_r_0");
        let rect = workspace::find_rect(&tree, &tab).unwrap();
        assert!(r.contains(rect.x, rect.y));
        assert_eq!(hover_name(&tree, rect.x + 10., rect.y + 11.), tab);
        let primary_tab = workspace::find_rect(&tree, "DockTab_r_0").unwrap();
        assert_eq!(hover_name(&tree, primary_tab.x + 10., primary_tab.y + 11.), "DockTab_r_0");
        assert!(tree.hit_test(12000., 100.).is_none());
        assert_eq!(
            crate::controls_ctx::compute_dock_drop(&state, r.x + 100., 80.)
                .0
                .unwrap()
                .0,
            format!("f{wid}_r")
        );
    }
    assert!(state.dock.redock_native_window(wid));
    let tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 720.0);
    assert!(tree.hit_test(r.x + 18., 18.).is_none());
    assert_eq!(state.dock.tab_location("hierarchy"), Some(("r".into(), 1)));
}
