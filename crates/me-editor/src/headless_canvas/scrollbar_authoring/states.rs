//! Narrow Inspector state captions, captured from the same tree used for clip evidence.

use super::{Replay, TARGET, VERTICAL, Verification, VerifyResult, WIDTH, WINDOW, require};
use super::replay::{coords, geometry, rect};
use me_scene::{UiScrollbar, resolve_scrollbar_scroll_rect, scene_record_id};
use me_ui::{FontKind, UiTree, WidgetKind};
use me_ui_bridge::CanvasRuntime;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(in crate::headless_canvas) fn verify(output: &Path, fixtures: &Path) -> VerifyResult {
    let (output, fixtures) = (std::path::absolute(output)?, fixtures.canonicalize()?);
    require(!output.exists(), "Inspector state replay requires a new output directory")?;
    std::thread::Builder::new().name("scrollbar-inspector-states".into()).stack_size(16 * 1024 * 1024)
        .spawn(move || run(&output, &fixtures).map_err(|err| err.to_string()))?
        .join().map_err(|_| "Scrollbar Inspector state worker panicked")??;
    Ok(())
}

fn run(output: &Path, fixtures: &Path) -> VerifyResult {
    let project = output.join("project");
    fs::create_dir_all(&project)?;
    let editor = Verification::with_dimensions(&project, WINDOW)?;
    let mut replay = Replay::new(editor, output);
    for disabled in [true, false] {
        verify_state(&mut replay, output, &project, fixtures, disabled)?;
    }
    let adapter = crate::gpu_label(&replay.editor.gpu);
    let report = json!({"exit_code": 0, "window_px": WINDOW, "inspector_px": WIDTH, "adapter": adapter, "cases": replay.steps});
    fs::write(output.join("inspector-states.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Scrollbar Inspector states: 2 passed, 0 failed");
    Ok(())
}

fn verify_state(replay: &mut Replay<'_>, output: &Path, project: &Path, fixtures: &Path, disabled: bool) -> VerifyResult {
    let (case, id, text, other, overflow, size, size_text, overflow_text) = if disabled {
        ("disabled", "Scrollbar::Disabled", "Disabled · Interactable off", "Scrollbar::NoOverflow", 300.0, 0.25, "Handle Size 25%", "Overflow 300 px")
    } else {
        ("zero-overflow", "Scrollbar::NoOverflow", "No overflow · Content fits", "Scrollbar::Disabled", 0.0, 1.0, "Handle Size 100%", "Overflow 0 px")
    };
    let scene = format!("assets/scenes/{case}.mscene.ron");
    let source = fixtures.join(format!("{case}.mscene.ron"));
    let bytes = fs::read(&source)?;
    let scene_path = project.join(&scene);
    fs::create_dir_all(scene_path.parent().ok_or("fixture output has no parent")?)?;
    fs::write(&scene_path, &bytes)?;
    replay.open(&scene)?;
    replay.select(VERTICAL)?;
    let owner = replay.entity(VERTICAL).ok_or("vertical Scrollbar is absent")?;
    let slot = rect(&replay.editor.tree(), "game_view")?;
    let editor = &mut replay.editor;
    editor.state.sync_game_slot(&mut editor.app, slot);
    let world = &editor.app.world;
    let bar = world.get::<UiScrollbar>(owner).ok_or("fixture lost its Scrollbar component")?;
    let target = resolve_scrollbar_scroll_rect(world, owner).map_err(|issue| format!("fixture ScrollRect binding is invalid: {issue:?}"))?
        .ok_or("fixture Scrollbar is unbound")?;
    let state = world.resource::<CanvasRuntime>().frame().scrollbar_status(owner).ok_or("missing effective Scrollbar geometry")?;
    require(bar.interactable != disabled && scene_record_id(world, target.scroll_rect) == Some(TARGET) && state.issue.is_none()
        && state.size == size && state.overflow == overflow && state.progress == 0.0 && !state.adjustable && state.handle_rect.is_some()
        && (state.handle_rect == Some(state.track_rect)) != disabled, format!("{case} unexpected author/effective state: {state:?}"))?;
    let interactable = bar.interactable;
    let tree = replay.reveal(id)?;
    let body = rect(&tree, "InspectorBody")?;
    require((body.width - WIDTH).abs() <= 0.01, format!("{case} Inspector width was {}", body.width))?;
    require(!tree.iter().any(|(_, node)| node.name == other), format!("{case} unexpectedly contains {other}"))?;
    let nodes = [(id, text), ("Scrollbar::Mode", "Bound"), ("Scrollbar::HandleSize", size_text), ("Scrollbar::Overflow", overflow_text)]
        .into_iter().map(|(id, text)| label(&tree, id, text)).collect::<Result<Vec<_>, _>>()?;
    let frame = format!("{case}.png");
    replay.editor.capture_tree(&tree, None, &output.join(&frame))?;
    replay.step(case, json!({"fixture": source, "fixture_blake3": blake3::hash(&bytes).to_hex().as_str(), "frame": frame,
        "inspector": coords(body), "nodes": nodes, "owner_id": VERTICAL, "target_id": TARGET, "interactable": interactable,
        "adjustable": state.adjustable, "progress": state.progress, "size": state.size, "overflow": state.overflow, "full_track": state.handle_rect == Some(state.track_rect)}));
    Ok(())
}

fn label(tree: &UiTree, id: &str, expected: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("missing caption {id}"))?;
    let WidgetKind::Label { text, font_size } = &node.kind else { return Err(format!("{id} is not a label").into()); };
    let (bounds, visible) = geometry(tree, id)?;
    let measured = text.lines().map(|line| crate::kit::measure(line, *font_size, FontKind::Sans)).fold(0.0, f32::max);
    let unclipped = coords(bounds).into_iter().zip(coords(visible)).all(|(a, b)| (a - b).abs() <= 0.01);
    require(text == expected && !node.style.ellipsis && bounds.height >= 16.0 && bounds.width >= measured && unclipped,
        format!("{id} caption was changed or clipped: {text:?}, measured {measured}, {bounds:?} / {visible:?}"))?;
    Ok(json!({"id": id, "text": text, "rect": coords(bounds), "visible_clip": coords(visible), "measured_width": measured, "ellipsis": node.style.ellipsis}))
}
