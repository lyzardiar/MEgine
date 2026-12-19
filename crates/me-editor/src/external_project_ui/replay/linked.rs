use super::*;

// Exercise the popup hit targets on the same tree that the user sees. Stop
// before the next poll so this test cannot run any scripts in the project.
#[test]
#[ignore = "requires a project with the matching Creator Link extension, a start scene and a GPU"]
fn creator_link_confirmation_requires_a_second_click_and_an_explicit_scene() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let root = PathBuf::from(std::env::var_os("ME_EXTERNAL_TEST_PROJECT").unwrap());
    let engine = PathBuf::from(std::env::var_os("ME_EXTERNAL_TEST_ENGINE").unwrap());
    let entry = std::env::var("ME_EXTERNAL_LINK_ENTRY").unwrap();
    let mut state = EditorState::default();
    let document = std::env::var("ME_EXTERNAL_LINK_DOCUMENT").unwrap_or_else(|_| entry.clone());
    open_cli(&mut state, &root, Some(&document), Some(&engine)).unwrap();
    let mut replay = Replay {
        app: crate::build_editor_app(true),
        state,
        controls: EditorInputController::default(),
        size: [1600., 900.],
    };
    assert!(!replay.ui().opening_creator());
    assert!(crate::workspace::find_rect(&replay.layout(), "LinkQueuePlay").is_none());
    replay.key(KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(replay.ui().link.is_none());
    let start = Instant::now();
    while replay.ui().registry.busy() || replay.ui().preview.receiver.is_some() {
        let _ = poll_effect(&mut replay.state, None);
        assert!(start.elapsed() < Duration::from_secs(240));
        std::thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(replay.ui().scene().unwrap().path, document);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 1600, 900);
    let mut renderer = crate::EditorCompositor::new(gpu.clone(), output.format);
    for pass in 0..2 {
        replay.click("ExternalCreatorLink").unwrap();
        if document != entry {
            assert!(matches!(
                replay.ui().dialog,
                Some(Dialog::CreatorScenes { .. })
            ));
            assert_eq!(replay.ui().focus, "ExternalCancel");
            let (index, page) = replay
                .ui()
                .start_scenes()
                .enumerate()
                .find_map(|(row, (i, path))| {
                    (path == entry).then_some((i, row / read_only_link::PAGE_SIZE))
                })
                .unwrap();
            for _ in 0..page {
                replay.click("ExternalCreatorNext").unwrap();
            }
            replay
                .click(&format!("ExternalCreatorEntry_{index}"))
                .unwrap();
            assert_eq!(replay.ui().scene().unwrap().path, document);
        }
        let ui = replay.ui();
        assert!(ui.link.is_none());
        assert_eq!(ui.focus, "ExternalCancel");
        if let Some(Dialog::CreatorLink(Err(message))) = &ui.dialog {
            panic!("Could not enter Creator Link: {message}");
        }
        let tree = replay.layout();
        let button = crate::workspace::find_rect(&tree, "ExternalCreatorLinkConfirm").unwrap();
        println!(
            "Confirmation button: {} x {} at {}, {}",
            button.width, button.height, button.x, button.y
        );
        if pass == 0 {
            let paint = renderer.collect_ui_paint(&tree);
            renderer.set_external_frame(replay.ui().frame().map(|(_, frame)| frame));
            renderer.render_frame(
                &[],
                Default::default(),
                false,
                &paint,
                &output.view,
                [1600, 900],
            );
            let pixels = output.readback_rgba8(&gpu).unwrap();
            let evidence = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tmp/docs-artifacts/E471/confirm-ui");
            std::fs::create_dir_all(&evidence).unwrap();
            image::RgbaImage::from_raw(1600, 900, pixels)
                .unwrap()
                .save(evidence.join(if document == entry {
                    "confirmation.png"
                } else {
                    "confirmation-prefab.png"
                }))
                .unwrap();
            replay.click("ExternalCancel").unwrap();
            assert!(replay.ui().dialog.is_none() && replay.ui().link.is_none());
        } else {
            replay.click("ExternalCreatorLinkConfirm").unwrap();
            assert!(replay.ui().dialog.is_none());
            assert_eq!(replay.ui().link.as_ref().unwrap().entry, entry);
            assert_eq!(replay.ui().scene().unwrap().path, document);
            assert!(!replay.ui().link_busy());
        }
    }
}

/// Optional, explicit integration smoke test. Uses an already running development
/// copy with the project extension. Never applies a draft or saves an asset.
#[test]
#[ignore = "requires Creator Link, an isolated local project, a Label node and a GPU"]
fn creator_link_inspects_edits_a_draft_and_syncs_the_native_selection() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let env_path = |key: &str| PathBuf::from(std::env::var_os(key).unwrap());
    let root = env_path("ME_EXTERNAL_TEST_PROJECT");
    let engine = env_path("ME_EXTERNAL_TEST_ENGINE");
    let entry = std::env::var("ME_EXTERNAL_LINK_ENTRY").unwrap();
    let document = std::env::var("ME_EXTERNAL_LINK_DOCUMENT").unwrap();
    let indices = std::env::var("ME_EXTERNAL_LINK_INDICES").unwrap();
    let mut state = EditorState::default();
    open_cli(&mut state, &root, Some(&document), Some(&engine)).unwrap();
    state
        .external_projects
        .enable_creator_link(root, engine, entry, false)
        .unwrap();
    let mut replay = Replay {
        app: crate::build_editor_app(true),
        state,
        controls: EditorInputController::default(),
        size: [1600., 900.],
    };
    // No poll can dispatch a queued launch before the cancellation below.
    assert!(replay.ui().opening_creator());
    let queued = |replay: &Replay| replay.ui().link.as_ref().unwrap().play_queued();
    let opening = replay.layout();
    assert!(crate::workspace::find_rect(&opening, "ExternalPendingEdit").is_some());
    assert!(crate::workspace::find_rect(&opening, "ExternalPendingEntry").is_some());
    replay.click("LinkQueuePlay").unwrap();
    replay.click("LinkQueuePlay").unwrap();
    assert!(queued(&replay));
    let pending = replay.layout();
    replay.click("LinkCancelQueuedPlay").unwrap();
    assert!(!queued(&replay));
    replay.key(KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(queued(&replay));
    replay.click("LinkCancelQueuedPlay").unwrap();
    assert!(!queued(&replay));
    assert!(replay.ui().opening_creator());
    let settle = |replay: &mut Replay| {
        let start = Instant::now();
        loop {
            let _ = poll_effect(&mut replay.state, None);
            let ui = replay.ui();
            assert!(ui.blocked.is_none());
            if !ui.registry.busy() && !ui.link_busy() && ui.preview.receiver.is_none() {
                let link = ui.link.as_ref().unwrap();
                assert!(!link.error, "{}", link.status);
                assert!(link.connected && !link.remote_dirty);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(240));
            std::thread::sleep(Duration::from_millis(8));
        }
    };
    settle(&mut replay);
    let scene = replay.ui().scene().unwrap();
    assert_eq!(scene.path, document);
    let mut object = scene.root;
    for step in indices.split(',') {
        object = scene.node(object).unwrap().children[step.parse::<usize>().unwrap()];
    }
    let row = view::node_rows(replay.ui())
        .iter()
        .position(|(node, _)| node.object_index == object)
        .unwrap();
    replay.ui_mut().pages.nodes = row.saturating_sub(4);
    replay.click(&format!("ExternalNode_{object}")).unwrap();
    settle(&mut replay);
    let text = |replay: &Replay| {
        replay
            .ui()
            .link
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap()
            .value("text")
            .unwrap()
            .to_owned()
    };
    let initial = text(&replay);
    let id = match &replay.ui().selected {
        Some(Selection::Node(id)) => id.clone(),
        _ => panic!("Expected a hierarchy selection"),
    };
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 1600, 900);
    let mut renderer = crate::EditorCompositor::new(gpu.clone(), output.format);
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E471/linked-ui");
    std::fs::create_dir_all(&evidence).unwrap();
    for (tree, filename) in [(opening, "opening.png"), (pending, "queued.png")] {
        let paint = renderer.collect_ui_paint(&tree);
        renderer.render_frame(
            &[],
            Default::default(),
            false,
            &paint,
            &output.view,
            [1600, 900],
        );
        let pixels = output.readback_rgba8(&gpu).unwrap();
        image::RgbaImage::from_raw(1600, 900, pixels)
            .unwrap()
            .save(evidence.join(filename))
            .unwrap();
    }
    let mut capture = |replay: &mut Replay, filename: &str| {
        let tree = replay.layout();
        let paint = renderer.collect_ui_paint(&tree);
        renderer.prepare_color_wheel(&replay.app, &replay.state, &paint);
        let frame = replay.ui().frame().unwrap().1;
        renderer.set_external_frame(Some(frame));
        renderer.render_frame(
            &[],
            Default::default(),
            false,
            &paint,
            &output.view,
            [1600, 900],
        );
        let pixels = output.readback_rgba8(&gpu).unwrap();
        let image = image::RgbaImage::from_raw(1600, 900, pixels).unwrap();
        image.save(evidence.join(filename)).unwrap();
        if filename == "color.png" {
            let disc = crate::workspace::find_rect(&tree, "LinkColorWheel").unwrap();
            let mut primaries = [0usize; 3];
            for y in disc.y.ceil() as u32..(disc.y + disc.height).floor() as u32 {
                for x in disc.x.ceil() as u32..(disc.x + disc.width).floor() as u32 {
                    let pixel = image.get_pixel(x, y).0;
                    for i in 0..3 {
                        if pixel[i] > 215 && pixel[(i + 1) % 3] < 82 && pixel[(i + 2) % 3] < 82 {
                            primaries[i] += 1;
                        }
                    }
                }
            }
            assert!(
                primaries.iter().all(|&count| count > 80),
                "Missing hue ring pixels {primaries:?}"
            );
        }
        // A correctly positioned panel can still be hidden by the later viewport blit.
        // Check the actual blue pixels along the selected Label's top edge.
        if filename == "synced.png" || filename == "picked.png" {
            let rect = crate::workspace::find_rect(&tree, "ExternalSelectionOutline").unwrap();
            let x0 = (rect.x + 2.).ceil() as u32;
            let x1 = (rect.x + rect.width - 2.).floor() as u32;
            let y0 = rect.y.floor() as u32;
            assert!(x1 > x0 && x1 <= image.width() && y0 + 3 <= image.height());
            let painted = (x0..x1)
                .filter(|&x| {
                    (y0..y0 + 3).any(|y| {
                        let [r, g, b, _] = image.get_pixel(x, y).0;
                        b > 180 && b.saturating_sub(r) >= 50 && g.saturating_sub(r) >= 20
                    })
                })
                .count();
            assert!(
                painted * 4 >= (x1 - x0) as usize * 3,
                "Selection covered by viewport in {filename}, {painted} blue pixels for {} columns",
                x1 - x0
            );
        }
    };
    capture(&mut replay, "inspector.png");
    for (key, value) in [
        ("rot_z", "15"),
        ("anchor_y", "0.25"),
        ("color", "#11223344"),
    ] {
        replay.click(&format!("LinkField_{key}")).unwrap();
        replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
        crate::keyboard::handle_ime_commit(&mut replay.state, value);
    }
    let form = replay.ui().link.as_ref().unwrap().form.as_ref().unwrap();
    assert_eq!(
        form.patch().unwrap(),
        serde_json::json!({
            "rotation": {"z": 15.0}, "anchor": {"y": 0.25}, "color": "11223344"
        })
    );
    assert_eq!(form.color_preview(), Some(0x11223344));
    assert!(crate::workspace::find_rect(&replay.layout(), "LinkColor").is_some());
    let color = |replay: &Replay| {
        replay
            .ui()
            .link
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap()
            .color_preview()
    };
    replay.click("LinkPickColor").unwrap();
    assert_eq!(replay.ui().focus, "ExternalCancel");
    replay.click("LinkColorWheel").unwrap();
    capture(&mut replay, "color.png");
    assert_eq!(color(&replay), Some(0x11223344));
    replay.key(KeyCode::Escape, ModifiersState::empty());
    assert!(replay.ui().dialog.is_none());
    assert_eq!(color(&replay), Some(0x11223344));
    replay.click("LinkPickColor").unwrap();
    replay.click("LinkColorA").unwrap();
    replay.click("ExternalColorConfirm").unwrap();
    assert_eq!(color(&replay), Some(0x11223380));
    assert_eq!(
        replay
            .ui()
            .link
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap()
            .patch()
            .unwrap(),
        serde_json::json!({"rotation":{"z":15.0},"anchor":{"y":0.25},"color":"11223380"})
    );
    replay.click("LinkRevert").unwrap();
    assert!(!replay.ui_mut().block_link_exit());
    replay.ui_mut().link.as_mut().unwrap().remote_dirty = true;
    let entry = replay.ui().link.as_ref().unwrap().entry.clone();
    replay.ui_mut().open_scene_path(entry);
    assert_eq!(replay.ui().scene().unwrap().path, document);
    assert!(!replay.ui().link_busy());
    assert!(replay.ui_mut().link_navigation_blocked("ExternalRefresh"));
    replay.ui_mut().link.as_mut().unwrap().remote_dirty = false;
    replay.click("LinkField_text").unwrap();
    replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
    crate::keyboard::handle_ime_commit(&mut replay.state, "正在联动编辑");
    assert_eq!(text(&replay), "正在联动编辑");
    assert!(replay.ui_mut().block_link_exit());
    replay.click("ExternalClosePreview").unwrap();
    assert!(replay.ui().active());
    replay.click("ExternalRefresh").unwrap();
    assert!(!replay.ui().registry.busy());
    replay.click("LinkPlay").unwrap();
    assert!(!replay.ui().link_busy());
    capture(&mut replay, "unsaved.png");
    replay.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(text(&replay), initial);
    assert!(!replay.ui_mut().block_link_exit());
    replay.ui_mut().selected = None;
    let root_id = replay
        .ui()
        .scene()
        .unwrap()
        .node(replay.ui().scene().unwrap().root)
        .unwrap()
        .id
        .clone();
    replay.ui_mut().hierarchy_closed.insert(root_id.clone());
    replay.click("LinkSync").unwrap();
    settle(&mut replay);
    assert_eq!(text(&replay), initial);
    assert!(matches!(&replay.ui().selected, Some(Selection::Node(selected)) if selected == &id));
    assert!(!replay.ui().hierarchy_closed.contains(&root_id));
    capture(&mut replay, "synced.png");
    let outline = replay.ui().selection_bounds().expect("outlined Label");
    let pixel = {
        let ui = replay.ui();
        let prepared = ui.scene().unwrap().preview.as_ref().unwrap();
        let image = ui.frame().unwrap().1;
        let dimensions = [image.width(), image.height()];
        let [x, y, w, h] = outline.map(|v| v as u32);
        (y..y + h)
            .flat_map(|row| (x..x + w).map(move |col| [col as f32 + 0.5, row as f32 + 0.5]))
            .find(|p| prepared.pick(dimensions, *p, &ui.preview.suppressed) == Some(object))
            .expect("visible Label pixel")
    };
    assert!(crate::workspace::find_rect(&replay.layout(), "ExternalSelectionOutline").is_some());
    replay.ui_mut().selected = None;
    replay.ui_mut().preview.zoom = Some(0.8);
    replay.ui_mut().preview.pan = [19., 36.];
    let tree = replay.layout();
    let frame = crate::workspace::find_rect(&tree, "ExternalFrame").unwrap();
    let image = replay.ui().frame().unwrap().1;
    let x = frame.x + pixel[0] * frame.width / image.width() as f32;
    let y = frame.y + pixel[1] * frame.height / image.height() as f32;
    replay
        .controls
        .handle_cursor_moved(x, y, Some(&tree), &mut replay.state, &mut replay.app);
    for phase in [ElementState::Pressed, ElementState::Released] {
        replay.controls.handle_mouse_button(
            MouseButton::Left,
            phase,
            &tree,
            &mut replay.state,
            &mut replay.app,
            None,
        );
    }
    assert!(replay.ui().link_busy());
    settle(&mut replay);
    assert_eq!(text(&replay), initial);
    assert!(matches!(&replay.ui().selected,Some(Selection::Node(selected)) if selected==&id));
    capture(&mut replay, "picked.png");
    let original = replay.ui().frame().unwrap().1.clone();
    for cancel in [true, false] {
        let tree = replay.layout();
        replay
            .controls
            .handle_cursor_moved(x, y, Some(&tree), &mut replay.state, &mut replay.app);
        replay.controls.handle_mouse_button(
            MouseButton::Left,
            ElementState::Pressed,
            &tree,
            &mut replay.state,
            &mut replay.app,
            None,
        );
        replay.controls.handle_cursor_moved(
            x + 80.,
            y + 32.,
            Some(&tree),
            &mut replay.state,
            &mut replay.app,
        );
        assert!(
            replay.ui().preview.moving.is_some(),
            "Selected artwork should move instead of panning"
        );
        assert!(!replay.ui().link.as_ref().unwrap().dirty());
        if cancel {
            replay.key(KeyCode::Escape, ModifiersState::empty());
        }
        replay.controls.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            &tree,
            &mut replay.state,
            &mut replay.app,
            None,
        );
        assert_eq!(replay.ui().preview.pan, [19., 36.]);
        assert!(replay.ui().preview.moving.is_none());
        assert!(!replay.ui().link_busy());
        if cancel {
            assert!(!replay.ui().link.as_ref().unwrap().dirty());
            assert!(replay.ui().preview.moved.is_none());
            continue;
        }
        assert!(replay.ui().preview.moved.is_some());
        settle(&mut replay);
        let patch = replay
            .ui()
            .link
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap()
            .patch()
            .unwrap();
        assert_eq!(patch.as_object().unwrap().len(), 1);
        assert!(patch["position"]["x"].is_number() && patch["position"]["y"].is_number());
        assert!(patch["position"].get("z").is_none());
        let moved = replay
            .ui()
            .selection_bounds()
            .expect("moved artwork bounds");
        assert!(
            (moved[0] - outline[0] - 100.).abs() <= 1. && (moved[1] - outline[1] - 40.).abs() <= 1.,
            "displacement: {outline:?} -> {moved:?}"
        );
        let updated = replay.layout();
        assert_eq!(
            replay.ui().layout_hit(&updated, [x + 80., y + 32.]),
            Some(object)
        );
        assert!(original.as_raw() != replay.ui().frame().unwrap().1.as_raw());
        capture(&mut replay, "moved.png");
        replay.click("LinkRevert").unwrap();
        settle(&mut replay);
        assert!(replay.ui().preview.moved.is_none());
        assert!(
            original.as_raw() == replay.ui().frame().unwrap().1.as_raw(),
            "Revert did not restore the original pixels"
        );
    }
    replay.click("ExternalFit").unwrap();
    replay.size = [950., 690.];
    replay.click("LinkEditTab").unwrap();
    replay.click("LinkField_text").unwrap();
    replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
    replay.key(KeyCode::Backspace, ModifiersState::empty());
    assert!(text(&replay).is_empty());
    replay.click("LinkRevert").unwrap();
    assert_eq!(text(&replay), initial);
}
