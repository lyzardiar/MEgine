use super::*;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue};
use me_ui::{UiNodeId, WidgetKind};
use std::sync::Arc;

const MEDIUM: [u32; 2] = [1024, 720];
const NARROW: [u32; 2] = [880, 640];
const COUNTER: &str = "assets/script-lifecycle-mvp/Scripts/CounterMover.js";
const FAULT: &str = "assets/script-lifecycle-mvp/Scripts/FaultyThrower.js";

pub(super) fn verify(output: &Path) -> VerifyResult {
    let project = prepare_project(output)?;
    let mut editor = Replay::open(&project)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;

    show_console(&mut editor);
    let tree = editor.tree();
    for id in ["Fold_Script_1", "Fold_Script_2", "ScriptField_2_stepPerFrame", "ScriptField_Entity_2_statusLabel", "ConsoleBody"] { rect(&tree, id); }
    assert!(tree.iter().any(|(id, node)| descendant(&tree, id, "InspectorBody") && node.style.fill_color == crate::theme_ext::pk::PINK
        && (node.computed_rect.width - 3.0).abs() < 0.2), "Inspector override marker must be a 3px pink bar");
    check_layout(&tree, false, WIDE);
    capture(&mut editor, tree, &gpu, output, "01_edit_multislot_1600x900.png")?;

    let mut drift = open_drift(&output.join("drift"), true)?;
    drift.size = MEDIUM;
    drift.state.apply_layout(EditorLayout::Default);
    reveal_orphans(&mut drift);
    let tree = drift.tree();
    has_text(&tree, "InspectorBody", "Missing");
    has_text(&tree, "InspectorBody", "FaultyThrower.js");
    rect(&tree, "ScriptTypeMismatch::card");
    has_text(&tree, "ScriptTypeMismatch::card", "Declared:");
    has_text(&tree, "InspectorBody", "legacyKeep");
    check_layout(&tree, false, MEDIUM);
    capture(&mut drift, tree, &gpu, output, "02_drift_missing_orphan_type_1024x720.png")?;

    editor.state.apply_layout(EditorLayout::Default);
    show_console(&mut editor);
    assert!(!editor.state.console_error_pause);
    editor.click("ConsoleErrorPauseBtn");
    assert!(editor.state.console_error_pause);
    editor.command("PlayButton");
    editor.command("StepButton");
    lifecycle::first_frame(&mut editor);
    editor.command("PauseButton");
    assert!(!editor.state.is_paused);
    let dt = editor.app.world.resource::<me_app::Time>().fixed_dt;
    editor.app.tick(dt);
    crate::script_ui::consume_diagnostics(&mut editor.state, &mut editor.app);
    lifecycle::fault_frame(&mut editor);
    assert!(editor.state.is_paused, "Error Pause must stop automatic stepping at F2");
    editor.click("ConsoleSearchInput");
    editor.input.handle_ime_commit("BoomFrame2", &mut editor.state);
    editor.click("ConsoleRow_0");
    let tree = editor.tree();
    has_text(&tree, "InspectorBody", "FAULTED");
    has_text(&tree, "InspectorBody", "ACTIVE");
    assert_eq!(style(&tree, "TitleBar").fill_color, crate::theme_ext::pk::TITLE_PLAY);
    has_text(&tree, "ConsoleDetailPane", "BoomFrame2");
    has_text(&tree, "ConsoleDetailPane", "FaultyThrower.js");
    rect(&tree, "ConsoleSelectOriginBtn");
    let stack = texts(&tree, "ConsoleDetailPane").join(" ");
    assert!(stack.split_whitespace().any(|word| word.contains(".js:") && word.matches(':').count() >= 2), "Console stack lacks a script line and column: {stack}");
    check_layout(&tree, false, WIDE);
    capture(&mut editor, tree, &gpu, output, "03_play_fault_and_console_stack_1600x900.png")?;
    editor.state.select_by_name(&mut editor.app, "Legacy_Host");
    editor.click("ConsoleSelectOriginBtn");
    let mover = editor.entity(MOVER);
    assert_eq!(editor.state.selected, Some(mover));

    editor.command("PlayButton");
    editor.size = MEDIUM;
    editor.state.apply_layout(EditorLayout::Default);
    assert!(!editor.state.is_playing && !editor.state.scene_dirty);
    editor.mover_position(-3.0);
    for (entity, text) in [(SCRIPT_TEXT, "Edit:Idle"), (FAULT_TEXT, "Fault:Init"), (LEGACY_TEXT, "Legacy:0")] { assert_eq!(editor.text(entity), text); }
    let tree = editor.tree();
    assert_eq!(style(&tree, "TitleBar").fill_color, crate::theme_ext::pk::TITLE);
    assert!(!texts(&tree, "InspectorBody").iter().any(|text| text.contains("FAULTED")));
    check_layout(&tree, false, MEDIUM);
    capture(&mut editor, tree, &gpu, output, "04_after_stop_restored_1024x720.png")?;

    let mut narrow = open_drift(&output.join("narrow"), false)?;
    narrow.size = NARROW;
    narrow.state.apply_layout(EditorLayout::Default);
    show_console(&mut narrow);
    set_inspector_width(&mut narrow, 200.0);
    let tree = narrow.tree();
    rect(&tree, "ScriptTypeMismatch::card");
    has_text(&tree, "ScriptTypeMismatch::card", "Declared:");
    assert!(find_named_rect(&tree, "ScriptMoveUp_2").is_none() && find_named_rect(&tree, "ScriptMoveDown_2").is_none(), "narrow Inspector must hide slot reorder arrows");
    let axes = ["X", "Y", "Z"].map(|axis| rect(&tree, &format!("ScriptField_2_offsetProbe_{axis}")));
    assert!(axes[0].y + axes[0].height <= axes[1].y + 0.1 && axes[1].y + axes[1].height <= axes[2].y + 0.1, "vec3 axes are not vertically stacked: {axes:?}");
    let label = rect(&tree, "ScriptProperty_2_offsetProbe::lbl");
    assert!(label.y + label.height <= axes[0].y + 0.1, "narrow field label must sit above the inputs");
    let warning = rect(&tree, "ScriptTypeMismatch::card");
    assert!(warning.height > 75.0, "narrow drift card did not wrap its content");
    check_layout(&tree, true, NARROW);
    capture(&mut narrow, tree, &gpu, output, "05_narrow_200px_inspector_880x640.png")?;
    println!("Script lifecycle UI PASS layouts=1600x900,1024x720,880x640 project={}", project.display());
    Ok(())
}

fn open_drift(output: &Path, missing: bool) -> Result<Replay, Box<dyn std::error::Error>> {
    let project = prepare_project(output)?;
    if missing {
        let script = project.join(FAULT);
        fs::remove_file(me_asset::AssetMeta::sidecar_path(&script))?;
        fs::remove_file(script)?;
    }
    let counter = project.join(COUNTER);
    let source = fs::read_to_string(&counter)?;
    let altered = source.replace("stepPerFrame: { type: \"f32\", default: 0.02 },", "stepPerFrame: { type: \"bool\", default: false },\n    offsetProbe: { type: \"vec3\", default: [0, 0, 0] },");
    assert_ne!(source, altered, "CounterMover drift fixture substitution did not match");
    fs::write(counter, altered)?;
    let mut editor = Replay::open(&project)?;
    let mover = editor.entity(MOVER);
    editor.app.world.get_mut::<ScriptComponents>(mover).unwrap().slots[1].fields.push(ScriptFieldEntry {
        name: "legacyKeep".into(), value: ScriptFieldValue::I32(42),
    });
    Ok(editor)
}

fn reveal_orphans(editor: &mut Replay) {
    let tree = editor.tree();
    if texts(&tree, "InspectorBody").iter().any(|text| text.contains("legacyKeep")) { return; }
    editor.click("Fold_ScriptOrphans_2");
}

fn show_console(editor: &mut Replay) {
    if !editor.state.dock.is_tab_active("console") { editor.state.open_dock_panel("console", "Console", &["project", "timeline"]); }
}

fn set_inspector_width(editor: &mut Replay, width: f32) {
    let body = rect(&editor.tree(), "InspectorBody");
    let (path, split_width) = editor.state.dock_split_rects.borrow().iter()
        .filter(|(_, axis, rect)| *axis == me_ui::dock::SplitAxis::Horizontal && rect.x < body.x && rect.x + rect.width >= body.x + body.width - 1.0)
        .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, rect)| (path.clone(), rect.width)).expect("Inspector horizontal split");
    let ratio = editor.state.dock.get_split_ratio(&path).unwrap();
    editor.state.dock.set_split_ratio(&path, ratio + (body.width - width) / split_width);
    let actual = rect(&editor.tree(), "InspectorBody").width;
    assert!((actual - width).abs() <= 1.0, "expected {width}px Inspector, got {actual:.1}px");
}

fn rect(tree: &UiTree, id: &str) -> UiRect {
    find_named_rect(tree, id).unwrap_or_else(|| panic!("missing UI node {id}"))
}

fn style(tree: &UiTree, id: &str) -> me_ui::UiStyle {
    tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing UI node {id}")).1.style
}

fn texts<'a>(tree: &'a UiTree, area: &str) -> Vec<&'a str> {
    tree.iter().filter(|(id, _)| descendant(tree, *id, area)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        WidgetKind::Button { label, .. } | WidgetKind::Toggle { label, .. } => Some(label.as_str()),
        WidgetKind::TextInput { value, .. } => Some(value.as_str()),
        _ => None,
    }).collect()
}

fn has_text(tree: &UiTree, area: &str, expected: &str) {
    assert!(texts(tree, area).iter().any(|text| text.contains(expected)), "{area} lacks {expected:?}");
}

fn check_layout(tree: &UiTree, narrow: bool, [width, height]: [u32; 2]) {
    let inspector = rect(tree, "InspectorBody");
    let script_count = check_controls(tree, "InspectorBody", inspector, |name| name.starts_with("Script") || name.starts_with("Fold_Script"), narrow);
    assert!(script_count >= 5, "only {script_count} script Inspector controls were laid out");
    let console_count = if let Some(toolbar) = find_named_rect(tree, "ConsoleToolbar") {
        check_controls(tree, "ConsoleToolbar", toolbar, |_| true, narrow)
    } else { 0 };
    if narrow { assert!(console_count >= 5, "compact Console toolbar incomplete"); }
    println!("Script UI {width}x{height} Inspector={:.1}px controls={script_count} Console={console_count}", inspector.width);
}

fn check_controls(tree: &UiTree, area: &str, bounds: UiRect, included: impl Fn(&str) -> bool, narrow: bool) -> usize {
    let mut controls = Vec::new();
    for (id, node) in tree.iter() {
        if !included(&node.name) || !descendant(tree, id, area) { continue; }
        let r = node.computed_rect;
        assert!(r.x >= bounds.x - 0.1 && r.x + r.width <= bounds.x + bounds.width + 0.1, "{} {r:?} overflows {area} {bounds:?}", node.name);
        if node.name.contains("::") || !matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::Toggle { .. } | WidgetKind::TextInput { .. } | WidgetKind::Slider { .. }) { continue; }
        assert!(r.width >= if narrow { 20.0 } else { 1.0 } && r.height > 0.0, "{} has unusable size {r:?}", node.name);
        controls.push((id, node.name.as_str(), r));
    }
    for (i, &(id, name, a)) in controls.iter().enumerate() {
        for &(other_id, other, b) in &controls[i + 1..] {
            if inside(tree, id, other_id) || inside(tree, other_id, id) { continue; }
            let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
            let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
            assert!(width <= 0.1 || height <= 0.1, "{area}: {name} and {other} overlap {width:.1}×{height:.1}px");
        }
    }
    controls.len()
}

fn inside(tree: &UiTree, mut node: UiNodeId, ancestor: UiNodeId) -> bool {
    while let Some(parent) = tree.get(node).and_then(|node| node.parent) {
        if parent == ancestor { return true; }
        node = parent;
    }
    false
}

fn capture(editor: &mut Replay, tree: UiTree, gpu: &Arc<GpuDevice>, output: &Path, file: &str) -> VerifyResult {
    let [width, height] = editor.size;
    let target = OffscreenCaptureTarget::new(gpu, width, height);
    let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), target.format);
    let paint = compositor.collect_ui_paint(&tree);
    let (scene, preview, game) = compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
        .filter_map(|(id, view)| view.map(|(scene, width, height)| (id as u32, scene, *width, *height))).collect();
    compositor.render_frame(&views, crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, editor.size);
    let rgba = target.readback_rgba8(gpu)?;
    image::save_buffer(output.join(file), &rgba, width, height, image::ColorType::Rgba8)?;
    Ok(())
}
