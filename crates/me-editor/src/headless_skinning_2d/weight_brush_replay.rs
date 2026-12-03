use super::*;
use crate::scene_skin2d_overlay::weight_brush_probe;
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_render::{SpriteRenderer, SpriteSkin2D};
use me_ui::WidgetKind;

const START: [f32; 2] = [0., 0.];
const END: [f32; 2] = [8., 0.];
const NO_HIT: [f32; 2] = [32., 32.];
const BRUSH_FIELDS: [(&str, &str, &str); 2] = [("Input_Skin2dBrushRadius", "12", "8"), ("Input_Skin2dBrushStrength", "35", "50")];
const BRUSH_ORDER: [&str; 6] = ["Btn_Skin2dPaintWeights", "Pick_Skin2dBrushJoint", "Btn_Skin2dBrushAdd", "Btn_Skin2dBrushSubtract", BRUSH_FIELDS[0].0, BRUSH_FIELDS[1].0];

fn editor(project: &Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>) -> Result<Verification, Box<dyn std::error::Error>> {
    let mut editor = Verification::with_gpu(project, DEVICE, gpu.clone());
    layout(&mut editor, 230., false, "timeline");
    open(&mut editor, project, "Bend")?;
    editor.state.scene_is_2d = true;
    select(&mut editor, ARM);
    Ok(editor)
}

fn control(editor: &mut Verification, id: &str) {
    reveal(editor, id);
    click(editor, id);
}

fn activate(editor: &mut Verification, joint: u32) {
    control(editor, "Btn_Skin2dPaintWeights");
    choose_joint(editor, joint);
}

fn choose_joint(editor: &mut Verification, joint: u32) {
    control(editor, "Pick_Skin2dBrushJoint");
    click(editor, &format!("Skin2dBrushJoint_{joint}"));
    assert!(label(editor, "Pick_Skin2dBrushJoint").contains(&format!("#{joint}")));
}

fn label(editor: &mut Verification, id: &str) -> String {
    let tree = editor.tree();
    tree.iter().filter(|(_, node)| node.name == id || node.name.starts_with(&format!("{id}::"))).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

// The scene fixture has no parent transform, a top-left source origin at world (0, .5),
// and 8 source pixels per world unit. Drive pixels from that independent mapping.
fn setup_projection(editor: &mut Verification, pixels_per_source: f32) -> UiRect {
    let view = rect(&editor.tree(), "scene_view");
    let pixels_per_world = 8. * pixels_per_source;
    editor.state.cam_distance = view.height / (0.9 * pixels_per_world);
    editor.state.cam_target = Vec3::new((view.width * 0.5 - 160.) / pixels_per_world, 0.5 + (80. - view.height * 0.5) / pixels_per_world, 0.);
    view
}

fn screen(view: UiRect, [x, y]: [f32; 2], scale: f32, flipped: bool) -> [f32; 2] {
    [view.x + 160. + x * if flipped { -scale } else { scale }, view.y + 80. + y * scale]
}

fn down(editor: &mut Verification, point: [f32; 2]) { editor.pointer(point, ElementState::Pressed); }
fn up(editor: &mut Verification, point: [f32; 2]) { editor.pointer(point, ElementState::Released); }

fn ctrl(editor: &mut Verification, code: KeyCode) { key(editor, code, ModifiersState::CONTROL); }

fn observe(editor: &mut Verification) -> Value {
    let tree = editor.tree();
    weight_brush_probe(&editor.state, &editor.app, rect(&tree, "scene_view"))
}

fn state(editor: &mut Verification) -> Value {
    let observed = observe(editor);
    let weights: Vec<_> = observed["vertices"].as_array().into_iter().flatten().map(|vertex| &vertex["before"]).collect();
    json!({"weights": weights, "undo": observed["undo_len"], "redo": observed["redo_len"], "dirty": observed["dirty"],
        "scene_dirty": editor.state.scene_dirty, "scene_undo": undo_len(editor), "scene_redo": editor.app.world.resource::<TransactionLog>().redo_len()})
}

fn numbers(value: &Value) -> Vec<Slots> { serde_json::from_value(value.clone()).expect("probe omitted observed four-slot weights") }

fn expected_state(value: &Value, slots: &[Slots], undo: u64, redo: u64, dirty: bool) {
    assert_slots(&numbers(&value["weights"]), slots);
    assert_eq!((&value["undo"], &value["redo"], &value["dirty"]), (&json!(undo), &json!(redo), &json!(dirty)));
    assert_eq!((&value["scene_undo"], &value["scene_redo"], &value["scene_dirty"]), (&json!(0), &json!(0), &json!(false)));
}

fn float(value: &Value) -> f32 { value.as_f64().expect("probe omitted a finite float") as f32 }

fn preview(value: &Value, drag: bool) {
    let vertices = value["vertices"].as_array().expect("probe omitted preview vertices");
    let distances = if drag { [0., 0., 8., 8., 8., 128_f32.sqrt()] } else { [0., 8., 16., 8., 128_f32.sqrt(), 320_f32.sqrt()] };
    assert_eq!(vertices.len(), POSITIONS.len());
    for (index, vertex) in vertices.iter().enumerate() {
        let changed = index == 0 || drag && index == 1;
        assert_eq!(vertex["index"], index);
        assert_eq!(vertex["pos_px"], json!(POSITIONS[index]));
        near(float(&vertex["distance"]), distances[index]);
        near(float(&vertex["alpha"]), if changed { 0.5 } else { 0. });
        assert_eq!(vertex["changed"], changed);
        let before: Slots = serde_json::from_value(vertex["before"].clone()).unwrap();
        let after: Slots = serde_json::from_value(vertex["after"].clone()).unwrap();
        assert_slots(&[before], &[BEFORE[index]]);
        assert_slots(&[after], &[if changed { AFTER[index] } else { BEFORE[index] }]);
        if !changed { assert_eq!(before, after); }
    }
}

fn bounds(r: UiRect) -> Value { json!([r.x, r.y, r.width, r.height]) }

fn visible(body: UiRect, control: UiRect) -> bool {
    body.contains(control.x, control.y) && body.contains(control.x + control.width, control.y + control.height)
}

fn capture(editor: &mut Verification, output: &Path, report: &mut Value, label: &str, observation: &Value) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let file = format!("scene/{label}.png");
    let image = editor.capture(&output.join(&file))?;
    assert_eq!(image.dimensions(), (DEVICE[0], DEVICE[1]));
    let tree = editor.tree();
    let inspector = rect(&tree, "InspectorBody");
    let view = rect(&tree, "scene_view");
    report["scene"][label] = json!({"path": file, "state": label, "device_size": DEVICE, "inspector_width": inspector.width,
        "viewport": [view.x, view.y, view.width, view.height], "observation": observation});
    Ok(image)
}

fn inspector_layout(editor: &mut Verification, output: &Path, report: &mut Value) -> VerifyResult {
    let DockNode::Split { second: work, .. } = &mut editor.state.dock.main else { unreachable!() };
    let DockNode::Split { second: inspector, .. } = work.as_mut() else { unreachable!() };
    *inspector = split(SplitAxis::Vertical, 0.18, tabs(&["inspector"]), tabs(&["console"]));
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let entry = rect(&tree, BRUSH_ORDER[0]);
    editor.state.insp_scroll = (editor.state.insp_scroll + entry.y + entry.height - body.y - body.height - 4.0).max(0.0);
    let mut steps = Vec::new();
    let mut scrolled_back = false;
    for (reverse, index) in [(false, 0), (false, 1), (false, 2), (false, 3), (false, 4), (false, 5), (true, 4), (true, 3), (true, 2), (true, 1), (true, 0)] {
        let id = BRUSH_ORDER[index];
        let tree = editor.tree();
        let was_visible = visible(rect(&tree, "InspectorBody"), rect(&tree, id));
        let scroll_before = editor.state.insp_scroll;
        key(editor, KeyCode::Tab, if reverse { ModifiersState::SHIFT } else { ModifiersState::empty() });
        let tree = editor.tree();
        let body = rect(&tree, "InspectorBody");
        let control = rect(&tree, id);
        let observation = observe(editor);
        assert_eq!(observation["inspector_focus"], id, "{} focus", if reverse { "Shift+Tab" } else { "Tab" });
        assert!(visible(body, control), "focused {id} is clipped: {control:?}, {body:?}");
        assert_eq!(hover_name(&tree, control.x + control.width / 2.0, control.y + control.height / 2.0), id);
        let scroll_after = editor.state.insp_scroll;
        if index == 0 && !reverse { assert!(!was_visible && scroll_after > scroll_before); }
        let moved_back = reverse && !was_visible && scroll_after < scroll_before;
        steps.push(json!({"key": if reverse { "Shift+Tab" } else { "Tab" }, "focus": id, "control": bounds(control), "clip": bounds(body),
            "was_visible": was_visible, "scroll_before": scroll_before, "scroll_after": scroll_after}));
        if index == 5 || moved_back && !scrolled_back {
            capture(editor, output, report, if reverse { "narrow-shift-tab" } else { "narrow-tab" }, &observation)?;
        }
        scrolled_back |= moved_back;
    }
    assert!(scrolled_back, "Shift+Tab did not reveal an offscreen brush control");
    report["inspector"]["keyboard"] = json!({"width": 220, "steps": steps});
    for (width, frame) in [(239., "width-239"), (240., "width-240")] {
        layout(editor, width, false, "timeline");
        reveal(editor, BRUSH_FIELDS[1].0);
        let tree = editor.tree();
        let body = rect(&tree, "InspectorBody");
        let radius = rect(&tree, BRUSH_FIELDS[0].0);
        let strength = rect(&tree, BRUSH_FIELDS[1].0);
        near(body.width, width);
        assert!(visible(body, radius) && visible(body, strength));
        if width < 240.0 { assert!(strength.y >= radius.y + radius.height); }
        else { assert_eq!(radius.y, strength.y); assert!(strength.x >= radius.x + radius.width); }
        let observation = observe(editor);
        capture(editor, output, report, frame, &observation)?;
        report["inspector"]["breakpoints"][frame] = json!({"width": body.width, "radius": bounds(radius), "strength": bounds(strength)});
    }
    layout(editor, 220., false, "timeline");
    Ok(())
}

fn drag_readout(editor: &mut Verification, image: &image::RgbaImage, view: UiRect, report: &mut Value) {
    let tree = editor.tree();
    let readouts: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "scene_view::weight_brush_readout" => Some((text.as_str(), node.computed_rect)),
        _ => None,
    }).collect();
    for expected in ["v0 0 → 0.5", "v1 0.5 → 0.75"] {
        let (_, control) = readouts.iter().find(|(text, _)| *text == expected).expect("changed vertex text missing from drag frame");
        assert!(visible(view, *control), "{expected} outside Scene");
    }
    let [x, y] = screen(view, START, 2.5, false).map(|v| v.round() as u32);
    let cyan = |x, y| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        g > 150 && b > 175 && r.abs_diff(102) < 35
    };
    let mut sectors = Vec::new();
    for (name, right, origin) in [("left_arc", false, x), ("right_arc", true, x + 20)] {
        let hits = (1..12).filter(|index| {
            let angle = std::f32::consts::PI * *index as f32 / 12.0;
            let sx = (origin as f32 + (if right { 20.0 } else { -20.0 }) * angle.sin()).round() as u32;
            let sy = (y as f32 + 20.0 * angle.cos()).round() as u32;
            (sx - 2..=sx + 2).any(|px| (sy - 2..=sy + 2).any(|py| cyan(px, py)))
        }).count();
        assert_eq!(hits, 11, "drag {name} has occluded samples");
        sectors.push((name, hits));
    }
    for (name, sy) in [("upper_tangent", y - 20), ("lower_tangent", y + 20)] {
        let hits = (x + 1..x + 20).filter(|&px| (sy - 2..=sy + 2).any(|py| cyan(px, py))).count();
        assert_eq!(hits, 19, "drag {name} has occluded samples");
        sectors.push((name, hits));
    }
    report["scene"]["drag"]["outline_samples"] = json!(sectors);
    report["scene"]["drag"]["readouts"] = json!(readouts.into_iter().map(|(text, rect)| json!({"text": text, "bounds": bounds(rect)})).collect::<Vec<_>>());
}

fn invalid_frame(editor: &mut Verification, output: &Path, report: &mut Value, observation: &Value) -> VerifyResult {
    let diagnostic = observation["diagnostic"].as_str().expect("disabled Scene reason");
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let reason_bottom = tree.iter().filter(|(_, node)| node.name.starts_with("Skin2d::brushDisabled"))
        .map(|(_, node)| node.computed_rect.y + node.computed_rect.height).fold(0.0, f32::max);
    editor.state.insp_scroll = (editor.state.insp_scroll + reason_bottom - body.y - body.height + 4.0).max(0.0);
    let tree = editor.tree();
    let entry = rect(&tree, BRUSH_ORDER[0]);
    let inspector = rect(&tree, "InspectorBody");
    let scene = rect(&tree, "scene_view");
    let center = [entry.x + entry.width / 2.0, entry.y + entry.height / 2.0];
    assert!(visible(inspector, entry));
    assert_eq!(label(editor, BRUSH_ORDER[0]), "Paint Weights");
    assert_ne!(hover_name(&tree, center[0], center[1]), BRUSH_ORDER[0]);
    assert!(!tree.iter().any(|(_, node)| matches!(node.name.as_str(), "scene_view::weight_brush_boundary" | "scene_view::weight_brush_changed_outline" | "scene_view::weight_brush_readout")));
    let mut evidence = Vec::new();
    for (prefix, clip) in [("scene_view::weight_brush_reason", scene), ("Skin2d::brushDisabled", inspector)] {
        let mut lines: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, font_size } if node.name.starts_with(prefix) => Some((text.as_str(), *font_size, node.computed_rect)),
            _ => None,
        }).collect();
        lines.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));
        assert!(lines.len() > 1, "{prefix} did not wrap");
        assert_eq!(lines.iter().map(|line| line.0).collect::<Vec<_>>().join(" "), diagnostic);
        for (text, size, rect) in &lines {
            assert!(visible(clip, *rect), "{prefix} clipped {text:?}: {rect:?}, {clip:?}");
            assert!(crate::kit::measure(text, *size, me_ui::FontKind::Sans) <= rect.width);
        }
        evidence.push(json!({"node": prefix, "clip": bounds(clip), "lines": lines.into_iter().map(|(text, _, rect)| json!({"text": text, "bounds": bounds(rect)})).collect::<Vec<_>>() }));
    }
    editor.click_position(center);
    assert_eq!(observe(editor)["status"], "disabled");
    capture(editor, output, report, "invalid", observation)?;
    report["scene"]["invalid"]["diagnostics"] = json!(evidence);
    report["scene"]["invalid"]["disabled_entry"] = bounds(entry);
    Ok(())
}

pub(super) fn math(source: &Path, output: &Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>, report: &mut Value) -> VerifyResult {
    let project = project_copy(source, &output.join("input"))?;
    let path = project.join(PACK).join(RIG);
    let mut edit = editor(&project, gpu)?;
    layout(&mut edit, 220., false, "timeline");
    let clean_game = game(&mut edit, SIZE)?;
    let view = setup_projection(&mut edit, 2.5);
    control(&mut edit, "Btn_Skin2dPaintWeights");
    let ready = observe(&mut edit);
    capture(&mut edit, output, report, "enter", &ready)?;
    assert_eq!(ready["status"], "ready");
    assert_eq!(ready["captured"], false);
    near(float(&report["scene"]["enter"]["inspector_width"]), 220.);
    choose_joint(&mut edit, 2);
    assert!(label(&mut edit, "Pick_Skin2dBrushJoint").contains("Forearm"));
    control(&mut edit, "Btn_Skin2dBrushSubtract");
    assert!(label(&mut edit, "Btn_Skin2dBrushSubtract").contains("✓ Subtract"));
    for (id, changed, _) in BRUSH_FIELDS {
        reveal(&mut edit, id);
        field(&mut edit, id, changed);
        assert_eq!(label(&mut edit, &format!("{id}::value")), changed);
    }
    let narrow = observe(&mut edit);
    capture(&mut edit, output, report, "narrow", &narrow)?;
    inspector_layout(&mut edit, output, report)?;
    control(&mut edit, "Btn_Skin2dBrushAdd");
    for (id, _, original) in BRUSH_FIELDS {
        reveal(&mut edit, id);
        field(&mut edit, id, original);
        assert_eq!(label(&mut edit, &format!("{id}::value")), original);
    }
    let start = screen(view, START, 2.5, false);
    let end = screen(view, END, 2.5, false);
    edit.move_cursor(start);
    let hover = observe(&mut edit);
    capture(&mut edit, output, report, "hover", &hover)?;
    down(&mut edit, start);
    edit.move_cursor(end);
    let drag = observe(&mut edit);
    report["vertices"] = drag["vertices"].clone();
    let drag_frame = capture(&mut edit, output, report, "drag", &drag)?;
    drag_readout(&mut edit, &drag_frame, view, report);
    preview(&hover, false);
    preview(&drag, true);
    assert_projection(&drag, view, [160., 80.], [180., 80.], 20.);
    assert_boundary(&mut edit, 2);
    assert_eq!(drag["captured"], true);
    let game_clean = game(&mut edit, SIZE)? == clean_game;
    report["math"]["game_overlay_absent"] = json!(game_clean);
    assert!(game_clean, "Scene brush affected Editor Game RGBA during drag");
    up(&mut edit, end);
    let direct = state(&mut edit);
    report["math"]["direct"] = direct.clone();
    expected_state(&direct, &AFTER, 1, 0, true);
    assert_eq!(numbers(&direct["weights"])[2..], BEFORE[2..]);

    ctrl(&mut edit, KeyCode::KeyZ);
    down(&mut edit, start);
    for x in [2., 4., 4., 6., 8., 4., 8.] { edit.move_cursor(screen(view, [x, 0.], 2.5, false)); }
    up(&mut edit, end);
    let sampled = state(&mut edit);
    report["math"]["resampled"] = sampled.clone();
    assert_eq!(sampled, direct);

    ctrl(&mut edit, KeyCode::KeyZ);
    let arm = edit.entity(ARM);
    edit.app.world.get_mut::<SpriteRenderer>(arm).unwrap().flip_x = true;
    let view = setup_projection(&mut edit, 5.);
    let start = screen(view, START, 5., true);
    let end = screen(view, END, 5., true);
    down(&mut edit, start);
    edit.move_cursor(end);
    let flipped = observe(&mut edit);
    report["math"]["zoom_flip"] = flipped.clone();
    preview(&flipped, true);
    assert_projection(&flipped, view, [160., 80.], [120., 80.], 40.);
    up(&mut edit, end);
    assert_eq!(state(&mut edit), direct);

    ctrl(&mut edit, KeyCode::KeyZ);
    control(&mut edit, "Btn_Skin2dBrushSubtract");
    let mid = screen(view, END, 5., true);
    edit.click_position(mid);
    let reduced = [ROOT, [(1, 0.75), (2, 0.25), EMPTY, EMPTY], FOREARM, ROOT, HALF, FOREARM];
    let reduction = state(&mut edit);
    report["math"]["reduce"] = reduction.clone();
    expected_state(&reduction, &reduced, 1, 0, true);
    edit.click_position(screen(view, [16., 0.], 5., true));
    assert_eq!(state(&mut edit), reduction, "reducing the only influence changed the rig");

    let mut rig = SpriteRig2DAsset::read_draft(&path)?;
    for id in 3..=5 { assert_eq!(rig.skeleton.add_joint(format!("Extra {id}"), Some(1), Default::default())?, id); }
    set_weights(&mut rig, 0, [(1, 0.4), (2, 0.3), (3, 0.15), (4, 0.15)]);
    fs::write(&path, ron::ser::to_string_pretty(&rig, Default::default())?)?;
    let mut edit = editor(&project, gpu)?;
    activate(&mut edit, 5);
    let view = setup_projection(&mut edit, 2.5);
    edit.click_position(screen(view, START, 2.5, false));
    let mut expected = BEFORE;
    expected[0] = [(1, 4. / 17.), (2, 3. / 17.), (3, 1.5 / 17.), (5, 0.5)];
    let evicted = state(&mut edit);
    report["math"]["eviction"] = evicted.clone();
    expected_state(&evicted, &expected, 1, 0, true);
    Ok(())
}

fn assert_projection(probe: &Value, view: UiRect, start: [f32; 2], end: [f32; 2], radius: f32) {
    let mapping = &probe["source_to_device"];
    for (axis, offset) in [view.x, view.y].into_iter().enumerate() {
        let origin = float(&mapping["origin"][axis]) - offset;
        let slope = float(&mapping["x_axis"][axis]);
        assert!((origin - start[axis]).abs() <= 1e-3);
        assert!((origin + slope * 8. - end[axis]).abs() <= 1e-3);
    }
    let source_radius = float(&probe["radius_px"]);
    near(source_radius, 8.);
    for key in ["x_axis", "y_axis"] {
        let length = float(&mapping[key][0]).hypot(float(&mapping[key][1]));
        assert!((source_radius * length - radius).abs() <= 1e-3);
    }
}

fn assert_boundary(editor: &mut Verification, changed: usize) {
    let tree = editor.tree();
    let count = |suffix: &str| tree.iter().filter(|(_, node)| node.name == format!("scene_view::weight_brush_{suffix}")).count();
    assert_eq!(count("vertex"), POSITIONS.len() - changed);
    assert_eq!(count("changed_outline"), changed);
    assert!(count("boundary") >= 50, "drag outline is missing capsule segments");
}

pub(super) fn history(project: &Path, output: &Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>, report: &mut Value) -> VerifyResult {
    let path = project.join(PACK).join(RIG);
    let baseline = SpriteRig2DAsset::read_draft(&path)?;
    let before = asset_evidence(&path, &baseline)?;
    let scene_path = project.join(PACK).join("scenes/Bend.mscene.ron");
    let scene_hash = hash(&scene_path)?;
    report["assets"]["scene_before_hash"] = json!(scene_hash);
    report["assets"]["before"] = before.clone();
    let mut edit = editor(project, gpu)?;
    activate(&mut edit, 2);
    let view = setup_projection(&mut edit, 2.5);
    let start = screen(view, START, 2.5, false);
    let end = screen(view, END, 2.5, false);
    let initial = state(&mut edit);
    down(&mut edit, start);
    edit.move_cursor(end);
    let transient = state(&mut edit);
    let transient_preview = observe(&mut edit);
    key(&mut edit, KeyCode::Escape, ModifiersState::empty());
    let cancelled = observe(&mut edit);
    capture(&mut edit, output, report, "cancel", &cancelled)?;
    up(&mut edit, end);
    let after_cancel = state(&mut edit);
    report["history"]["initial"] = initial.clone();
    report["history"]["transient"] = transient.clone();
    report["history"]["cancel"] = after_cancel.clone();
    preview(&transient_preview, true);
    expected_state(&initial, &BEFORE, 0, 0, false);
    assert_eq!(transient, initial);
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["captured"], false);
    assert_eq!(after_cancel, initial);

    down(&mut edit, start);
    up(&mut edit, end);
    let committed = state(&mut edit);
    report["history"]["commit"] = committed.clone();
    expected_state(&committed, &AFTER, 1, 0, true);
    assert_eq!(json!(hash(&path)?), before["rig_hash"]);

    ctrl(&mut edit, KeyCode::KeyZ);
    let undone = state(&mut edit);
    report["history"]["undo"] = undone.clone();
    expected_state(&undone, &BEFORE, 0, 1, false);
    down(&mut edit, start);
    edit.move_cursor(end);
    key(&mut edit, KeyCode::Escape, ModifiersState::empty());
    up(&mut edit, end);
    let redo_after_cancel = state(&mut edit);
    edit.click_position(screen(view, NO_HIT, 2.5, false));
    let redo_after_empty = state(&mut edit);
    report["history"]["redo_after_cancel"] = redo_after_cancel.clone();
    report["history"]["redo_after_empty"] = redo_after_empty.clone();
    assert_eq!(redo_after_cancel, undone);
    assert_eq!(redo_after_empty, undone);

    // Add a second reference in the verification world only. Bend on disk stays byte-identical.
    let arm = edit.entity(ARM);
    let sprite = edit.app.world.get::<SpriteRenderer>(arm).unwrap().clone();
    let skin = edit.app.world.get::<SpriteSkin2D>(arm).unwrap().clone();
    let other = edit.app.world.spawn((me_scene::SceneName("Brush Second Reference".into()), LocalTransform::IDENTITY, sprite, skin)).id();
    edit.state.select_entity(Some(other), &edit.app);
    edit.state.focus_panel = FocusPanel::Scene;
    let shared_undo = state(&mut edit);
    ctrl(&mut edit, KeyCode::KeyY);
    let shared_redo = state(&mut edit);
    report["history"]["shared_undo"] = shared_undo.clone();
    report["history"]["shared_redo"] = shared_redo.clone();
    assert_eq!(shared_undo, undone);
    assert_eq!(shared_redo, committed);

    crate::control_actions::inspect_asset(&mut edit.state, path.clone());
    edit.state.focus_panel = FocusPanel::Inspector;
    ctrl(&mut edit, KeyCode::KeyZ);
    let inspector_undo = state(&mut edit);
    assert_eq!(inspector_undo, undone);
    ctrl(&mut edit, KeyCode::KeyY);
    assert_eq!(state(&mut edit), committed);
    edit.state.select_entity(Some(arm), &edit.app);
    edit.state.focus_panel = FocusPanel::Scene;
    ctrl(&mut edit, KeyCode::KeyS);
    let saved = SpriteRig2DAsset::read_draft(&path)?;
    assert_slots(&weights(&saved), &AFTER);
    assert_eq!(weights(&saved)[2..], weights(&baseline)[2..]);
    let after = asset_evidence(&path, &saved)?;
    report["assets"]["after"] = after.clone();
    let saved_scene_hash = hash(&scene_path)?;
    report["assets"]["scene_after_hash"] = json!(saved_scene_hash);
    assert_eq!(scene_hash, saved_scene_hash);
    report["history"]["saved"] = state(&mut edit);
    expected_state(&report["history"]["saved"], &AFTER, 1, 0, false);
    assert_ne!(before["rig_hash"], after["rig_hash"]);
    for name in ["meta_hash", "guid", "skeleton", "indices", "positions", "uv"] { assert_eq!(before[name], after[name], "changed {name}"); }
    let mut nonweight = saved.clone();
    for (vertex, original) in nonweight.mesh.vertices.iter_mut().zip(&baseline.mesh.vertices) { vertex.influences = original.influences; }
    assert_eq!(nonweight, baseline);
    let mut fresh = editor(project, gpu)?;
    activate(&mut fresh, 2);
    let reopened = state(&mut fresh);
    report["history"]["reopened"] = reopened.clone();
    expected_state(&reopened, &AFTER, 0, 0, false);
    Ok(())
}

pub(super) fn faults(source: &Path, output: &Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>, report: &mut Value) -> VerifyResult {
    let project = project_copy(source, &output.join("faults"))?;
    let path = project.join(PACK).join(RIG);
    let baseline = SpriteRig2DAsset::read_draft(&path)?;
    let clean = fs::read(&path)?;
    let meta = hash(&AssetMeta::sidecar_path(&path))?;
    let mut failures = Vec::new();
    for (case, slots, joint, reason) in [
        ("nan", [(1, f32::NAN), EMPTY, EMPTY, EMPTY], Some(1), "slot 0 must have a finite nonnegative weight"),
        ("negative", [(1, -0.1), (2, 1.1), EMPTY, EMPTY], Some(1), "slot 0 must have a finite nonnegative weight"),
        ("unknown_joint", [(99, 1.), EMPTY, EMPTY, EMPTY], Some(99), "slot 0 references an unknown or repeated joint #99"),
        ("duplicate_joint", [(1, 0.5), (1, 0.5), EMPTY, EMPTY], Some(1), "slot 1 references an unknown or repeated joint #1"),
        ("all_zero", [EMPTY; 4], None, "weight sum is 0.000000"),
        ("sum_1_6", [(1, 0.8), (2, 0.8), EMPTY, EMPTY], None, "weight sum is 1.600000"),
    ] {
        let result = guarded(|| {
            fs::write(&path, &clean)?;
            let mut edit = editor(&project, gpu)?;
            activate(&mut edit, 2);
            let mut invalid = baseline.clone();
            set_weights(&mut invalid, 0, slots);
            fs::write(&path, ron::ser::to_string_pretty(&invalid, Default::default())?)?;
            let before = hash(&path)?;
            crate::control_actions::inspect_asset(&mut edit.state, path.clone());
            select(&mut edit, ARM);
            let invalid_state = observe(&mut edit);
            if case == "negative" {
                layout(&mut edit, 220., false, "timeline");
                invalid_frame(&mut edit, output, report, &invalid_state)?;
            }
            let view = setup_projection(&mut edit, 2.5);
            let point = screen(view, START, 2.5, false);
            down(&mut edit, point);
            assert_eq!(observe(&mut edit)["captured"], false);
            up(&mut edit, point);
            ctrl(&mut edit, KeyCode::KeyS);
            let scene_save = observe(&mut edit);
            let scene_hash = hash(&path)?;
            crate::control_actions::inspect_asset(&mut edit.state, path.clone());
            edit.state.focus_panel = FocusPanel::Project;
            control(&mut edit, "Btn_RigSave");
            let inspector_result = label(&mut edit, "RigAssetToolbar::diagnostic");
            let after = hash(&path)?;
            let after_meta = hash(&AssetMeta::sidecar_path(&path))?;
            report["faults"][case] = json!({"initial": invalid_state, "scene": scene_save, "inspector_diagnostic": inspector_result,
                "before_hash": before, "scene_save_hash": scene_hash, "after_hash": after, "meta_hash": after_meta});
            assert_eq!(invalid_state["status"], "disabled");
            assert_eq!(scene_save["captured"], false);
            assert_eq!(scene_save["status"], "disabled");
            assert_eq!(scene_save["undo_len"], 0);
            assert_eq!(scene_save["redo_len"], 0);
            assert_eq!(invalid_state["dirty"], false);
            assert_eq!(scene_save["dirty"], false);
            for message in [invalid_state["diagnostic"].as_str().unwrap_or_default(), &inspector_result] {
                assert!(message.contains("InvalidWeights") && message.contains("vertex 0"), "{case} diagnostic: {message}");
                let joint = joint.map_or_else(|| "joint None".into(), |joint| format!("joint Some({joint})"));
                assert!(message.contains(&joint), "{case} diagnostic: {message}");
                assert!(message.contains(reason), "{case} diagnostic: {message}");
            }
            assert_eq!(before, scene_hash);
            assert_eq!(before, after);
            assert_eq!(meta, after_meta);
            Ok(())
        });
        if let Err(error) = result { failures.push(format!("{case}: {error}")); }
    }

    for (name, verify) in [("play", play as FaultReplay), ("external_disk", conflict as FaultReplay)] {
        fs::write(&path, &clean)?;
        if let Err(error) = guarded(|| verify(&project, &path, &clean, gpu, report)) { failures.push(format!("{name}: {error}")); }
    }
    if !failures.is_empty() { return Err(failures.join(" | ").into()); }
    Ok(())
}

type FaultReplay = fn(&Path, &Path, &[u8], &std::sync::Arc<me_gpu::GpuDevice>, &mut Value) -> VerifyResult;

fn dirty_stroke(project: &Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>) -> Result<Verification, Box<dyn std::error::Error>> {
    let mut edit = editor(project, gpu)?;
    edit.state.game_maximize_on_play = false;
    activate(&mut edit, 2);
    let view = setup_projection(&mut edit, 2.5);
    let start = screen(view, START, 2.5, false);
    let end = screen(view, END, 2.5, false);
    down(&mut edit, start);
    up(&mut edit, end);
    expected_state(&state(&mut edit), &AFTER, 1, 0, true);
    Ok(edit)
}

fn play(project: &Path, path: &Path, clean: &[u8], gpu: &std::sync::Arc<me_gpu::GpuDevice>, report: &mut Value) -> VerifyResult {
    let mut edit = dirty_stroke(project, gpu)?;
    let dirty = state(&mut edit);
    layout(&mut edit, 230., true, "timeline");
    let view = setup_projection(&mut edit, 2.5);
    let start = screen(view, START, 2.5, false);
    let end = screen(view, END, 2.5, false);
    down(&mut edit, start);
    assert_eq!(observe(&mut edit)["captured"], true);
    click(&mut edit, "PlayButton");
    assert!(edit.state.is_playing);
    down(&mut edit, start);
    up(&mut edit, end);
    ctrl(&mut edit, KeyCode::KeyS);
    let playing = observe(&mut edit);
    let play_hash = hash(path)?;
    click(&mut edit, "PlayButton");
    assert!(!edit.state.is_playing);
    select(&mut edit, ARM);
    if observe(&mut edit)["status"] == "inactive" { activate(&mut edit, 2); }
    let stopped = state(&mut edit);
    report["faults"]["play"] = json!({"playing": playing, "stopped": stopped, "before": dirty, "disk_hash": play_hash});
    assert_eq!(playing["captured"], false);
    assert_eq!(stopped, dirty);
    assert_eq!(play_hash, blake3::hash(clean).to_hex().to_string());
    Ok(())
}

fn conflict(project: &Path, path: &Path, clean: &[u8], gpu: &std::sync::Arc<me_gpu::GpuDevice>, report: &mut Value) -> VerifyResult {
    let mut edit = dirty_stroke(project, gpu)?;
    let dirty = state(&mut edit);
    let view = setup_projection(&mut edit, 2.5);
    let start = screen(view, START, 2.5, false);
    let end = screen(view, END, 2.5, false);
    down(&mut edit, start);
    edit.move_cursor(end);
    assert_eq!(observe(&mut edit)["captured"], true);
    let mut external = clean.to_vec();
    external.extend_from_slice(b"\n// external disk edit\n");
    fs::write(path, external)?;
    let external_hash = hash(path)?;
    up(&mut edit, end);
    let rejected_stroke = observe(&mut edit);
    let after_stroke = state(&mut edit);
    ctrl(&mut edit, KeyCode::KeyS);
    let rejected_save = observe(&mut edit);
    let after_save = state(&mut edit);
    let final_hash = hash(path)?;
    report["faults"]["external_disk"] = json!({"before": dirty, "after_stroke": after_stroke, "after_save": after_save,
        "stroke_diagnostic": rejected_stroke["diagnostic"], "save_diagnostic": rejected_save["diagnostic"],
        "external_hash": external_hash, "after_hash": final_hash});
    for observed in [&rejected_stroke, &rejected_save] {
        assert_eq!(observed["captured"], false);
        assert!(observed["diagnostic"].as_str().unwrap_or_default().to_lowercase().contains("reload"));
    }
    assert_eq!(after_stroke, dirty);
    assert_eq!(after_save, dirty);
    assert_eq!(final_hash, external_hash);
    Ok(())
}
