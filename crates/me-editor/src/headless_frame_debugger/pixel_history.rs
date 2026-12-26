//! Pixel history acceptance through the offscreen editor and its normal input routes.

use super::*;
use crate::tool_state::{frame_debugger_actions::Target, frame_debugger_graph_actions::RgView, frame_debugger_pixel_history::PixelPickGeometry};
use me_render::frame_debugger::{PixelHistoryResult, PixelHistoryStatus, PixelHistoryValue, verify_pixel_history_fixtures};
use serde::Serialize;
use std::time::{Duration, Instant};

const KEYS: ModifiersState = ModifiersState::empty();

pub(super) fn verify_only(output: &Path, no_timestamps: bool) -> Result {
    let output = std::path::absolute(output)?;
    let project = fixture_project(&output)?;
    let mut editor = fixture_editor(project.path(), no_timestamps, &[CANVAS])?;
    verify(&mut editor, &output)
}

pub(super) fn verify(editor: &mut Editor, output: &Path) -> Result {
    fs::create_dir_all(output)?;
    verify_coordinates(output)?;
    let reports = verify_pixel_history_fixtures(&editor.gpu)?;
    write_ron(&output.join("gpu_fixtures.ron"), &reports)?;
    editor.state.close_frame_debugger(None);
    editor.set_workspace(FULL, None);
    editor.load(CANVAS)?;
    editor.state.tools.frame_dbg.target = Target::Game;
    editor.state.tools.frame_dbg.graph.view = RgView::Preview;
    editor.state.tools.frame_dbg.details = false;
    editor.click("Btn_FdEmptyCapture")?;
    editor.frozen()?;
    editor.click("Btn_FdStepFirst")?;
    editor.frame()?;
    editor.click("Tab_FdPixelHistory")?;
    require(label_contains(&editor.tree(), "Pick a pixel in Color0 to view its Pass history"), "FPH-U02 missing empty history prompt")?;
    editor.click("Btn_FdPickPixel")?;
    editor.frame()?;
    let viewport = editor.slot("FdAttachmentViewport")?;
    let cursor = center(viewport);
    let geometry = editor.state.tools.frame_dbg.pixel_geometry().ok_or("missing presented Color0 geometry")?;
    let expected_pixel = geometry.pixel_at(cursor).ok_or("center pointer outside the presented Color0 image")?;
    write_ron(&output.join("canvas_pixel_pick.ron"), &(bounds(viewport), geometry.image, geometry.clip, cursor, expected_pixel))?;
    drag(editor, MouseButton::Left, cursor, [cursor[0] + 48.0, cursor[1]])?;
    drag(editor, MouseButton::Middle, cursor, [cursor[0] + 48.0, cursor[1]])?;
    require(editor.state.tools.frame_dbg.pixel_history.selected.is_none(), "FPH-U01 a drag submitted a pixel request")?;
    editor.click_at(cursor);
    require(editor.state.tools.frame_dbg.pixel_history.page && !editor.state.tools.frame_dbg.pixel_history.picking,
        "FPH-U01 click did not finish the one-shot pick and open history")?;

    let result = await_history(editor)?;
    require(result.rows.iter().map(|row| row.pass_name.as_str()).eq(["clear_2d_target", "world_sprites_2d", "canvas_overlay_2d"]),
        "FPH-01 Canvas query at the first step did not return the full target history in Pass order")?;
    let clear = &result.rows[0];
    require_color(&clear.status, [20, 26, 38, 255])?;
    require(result.query.pixel == expected_pixel && clear.pixel == Some(expected_pixel) && clear.last_event == Some(0) && result.stats.replays == 1
        && result.stats.copies == 3 && result.stats.maps == 1 && result.stats.readback_bytes <= 32 * 1024,
        "FPH-02/05 Canvas report has incorrect coordinates, event or readback counters")?;
    write_ron(&output.join("canvas_pixel_history.ron"), result)?;
    let capture = result.query.capture_id;
    let request = result.query.request_id;
    let pixel = result.query.pixel;
    let world_step = result.rows[1].last_event.ok_or("world Pass missing a final Draw")? as usize;
    let stale = result.clone();

    verify_jump_and_reuse(editor, world_step, request)?;
    let layouts = verify_layouts(editor, request)?;
    write_ron(&output.join("pixel_history_layouts.ron"), &layouts)?;
    verify_injected_rows(editor, &reports, output)?;
    editor.set_workspace(FULL, None);
    let camera = crate::lighting_panel::find_main_camera(&editor.app).ok_or("Canvas fixture missing an active camera")?;
    editor.app.world.get_mut::<me_render::Camera3D>(camera).ok_or("Canvas camera disappeared")?.clear_color = [0.0, 1.0, 0.0, 1.0];
    editor.click("Btn_FdRecapture")?;
    let fd = &editor.state.tools.frame_dbg;
    require(fd.status == Status::Armed && fd.pixel_history.selected.is_none() && fd.pixel_history.result.is_none() && !fd.pixel_history.page,
        "FPH-U02 Recapture did not clear the history in the input event")?;
    editor.frozen()?;
    editor.click("Btn_FdStepFirst")?;
    editor.frame()?;
    editor.click("Btn_FdPickPixel")?;
    editor.frame()?;
    let cursor = center(editor.slot("FdAttachmentViewport")?);
    editor.click_at(cursor);
    editor.state.tools.frame_dbg.accept_pixel_result(stale.clone());
    require(editor.state.tools.frame_dbg.pixel_history.result.is_none(), "FPH-04 old callback flashed while the new capture was queued")?;
    let recaptured = await_history(editor)?;
    require(recaptured.query.capture_id != capture && recaptured.rows.len() == 3,
        "FPH-04 Recapture did not publish a new capture identity")?;
    require_color(&recaptured.rows[0].status, [0, 255, 0, 255])?;
    write_ron(&output.join("recaptured_pixel_history.ron"), recaptured)?;
    let live_query = recaptured.query;
    editor.state.tools.frame_dbg.accept_pixel_result(stale);
    require(editor.state.tools.frame_dbg.pixel_history.result.as_ref().is_some_and(|result| result.query.capture_id == live_query.capture_id
        && result.query.request_id == live_query.request_id), "FPH-04 old callback replaced the accepted new result")?;
    println!("Pixel history GPU reports={} Canvas capture={capture} request={request} pixel={pixel:?} rows=3 layouts={} recapture=pass", reports.len(), layouts.len());
    Ok(())
}

fn verify_coordinates(output: &Path) -> Result {
    let image = [100.0, 50.0, 80.0, 60.0];
    let fit = PixelPickGeometry::new(image, [80.0, 35.0, 120.0, 90.0], [8, 6]).ok_or("invalid Fit fixture")?;
    let dpi = 1.5;
    let physical = PixelPickGeometry::new(image.map(|v| v * dpi), fit.clip.map(|v| v * dpi), [8, 6]).ok_or("invalid DPI fixture")?;
    let panned = PixelPickGeometry::new([96.0, 49.0, 8.0, 6.0], [99.0, 50.0, 6.0, 5.0], [8, 6]).ok_or("invalid 1:1 fixture")?;
    let picked = fit.pixel_at([155.0, 65.0]);
    require(picked == Some([5, 1]) && fit.pixel_at([180.0, 65.0]).is_none() && fit.pixel_at([155.0, 110.0]).is_none()
        && fit.pixel_at([99.9, 65.0]).is_none() && physical.pixel_at([155.0 * dpi, 65.0 * dpi]) == picked
        && panned.pixel_at([101.5, 50.5]) == picked && panned.pixel_at([98.5, 50.5]).is_none(), "FPH-U01 Fit, DPI or 1:1 clip boundary picked the wrong texel")?;
    write_ron(&output.join("pixel_history_coordinates.ron"), &(image, physical.image, panned.image, panned.clip, picked))
}

fn require_color(status: &PixelHistoryStatus, expected: [u8; 4]) -> Result {
    require(matches!(status, PixelHistoryStatus::Value(PixelHistoryValue::Unorm { rgba, .. })
        if rgba.iter().zip(expected).all(|(code, expected)| code.abs_diff(expected) <= 1)),
        format!("FPH-06 Canvas source clear expected {expected:?}; got {status:?}"))
}

fn verify_jump_and_reuse(editor: &mut Editor, step: usize, request: u64) -> Result {
    let hidden = "filter-that-hides-every-pass";
    editor.click("Input_FdSearch")?;
    editor.key(KeyCode::Escape, KEYS);
    editor.click("Input_FdSearch")?;
    editor.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(hidden) },
        &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.key(KeyCode::Enter, KEYS);
    editor.click("FdPixelHistoryRow_1")?;
    let fd = &editor.state.tools.frame_dbg;
    require(fd.search == hidden && fd.selected == step && fd.pixel_history.reveal_pass == Some(1)
        && fd.pixel_history.result.as_ref().is_some_and(|result| result.query.request_id == request),
        format!("FPH-U04 history jump expected filter {hidden:?}, Pass 1, step {step}, request {request}; got {:?}, {:?}, {}, {:?}",
            fd.search, fd.pixel_history.reveal_pass, fd.selected, fd.pixel_history.result.as_ref().map(|result| result.query.request_id)))?;
    require(crate::workspace::find_rect(&editor.tree(), &format!("FdEventRow_{step}")).is_some(),
        "FPH-U04 history jump did not reveal the filtered last Draw")?;

    editor.click("Btn_FdStepFirst")?;
    editor.click("Btn_FdPickPixel")?;
    editor.frame()?;
    let cursor = center(editor.slot("FdAttachmentViewport")?);
    editor.click_at(cursor);
    require(editor.state.tools.frame_dbg.pixel_history.result.as_ref().is_some_and(|result| result.query.request_id == request),
        "FPH-U06 a repeat pick started a new request")?;
    editor.click("Tab_FdImage")?;
    editor.frame()?;
    editor.key(KeyCode::Tab, KEYS);
    editor.key(KeyCode::Enter, KEYS);
    require(editor.state.tools.frame_dbg.pixel_history.picking, "FPH-U05 Tab and Enter did not focus and activate Pick Pixel")?;
    editor.key(KeyCode::ArrowRight, KEYS);
    editor.key(KeyCode::ArrowLeft, KEYS);
    editor.key(KeyCode::Enter, KEYS);
    require(editor.state.tools.frame_dbg.pixel_history.result.as_ref().is_some_and(|result| result.query.request_id == request),
        "FPH-U01 keyboard confirmation of the same pixel did not reuse the request")?;
    Ok(())
}

#[derive(Serialize)]
struct Layout {
    panel_width: f32,
    history: [f32; 4],
    tree: [f32; 4],
    last_row: [f32; 4],
    stacked: bool,
}

fn verify_layouts(editor: &mut Editor, request: u64) -> Result<Vec<Layout>> {
    let mut layouts = Vec::new();
    for width in [860.0, 620.0, 619.0, 560.0, 559.0, 300.0] {
        set_panel_width(editor, width)?;
        let tree = editor.tree();
        let panel = rect(&tree, "FrameDebuggerBody")?;
        let history = rect(&tree, "FdPixelHistory")?;
        let events = rect(&tree, "FdTreePane")?;
        let stacked = width < 560.0;
        require(history.width > 0.0 && history.height > 0.0 && if stacked { events.y + events.height <= history.y + 1.0 }
            else { events.x + events.width <= history.x + 1.0 }, format!("FPH-U05 history and tree overlap at {width} px"))?;
        if width == 300.0 {
            editor.click("Tab_FdGraph")?;
            editor.click("Tab_FdState")?;
            editor.click("Tab_FdPreview")?;
        }
        require(editor.state.tools.frame_dbg.pixel_history.result.as_ref().is_some_and(|result| result.query.request_id == request),
            format!("FPH-U05 layout or tab switch discarded history at {width} px"))?;
        editor.click("FdPixelHistoryRow_0")?;
        editor.key(KeyCode::End, KEYS);
        let last = rect(&editor.tree(), "FdPixelHistoryRow_2")?;
        require(last.width > 0.0 && last.x >= history.x - 1.0 && last.x + last.width <= history.x + history.width + 1.0,
            format!("FPH-U05 last row exceeded the history width at {width} px"))?;
        layouts.push(Layout { panel_width: panel.width, history: bounds(history), tree: bounds(events), last_row: bounds(last), stacked });
    }
    Ok(layouts)
}

fn set_panel_width(editor: &mut Editor, width: f32) -> Result {
    let mut split = width;
    for _ in 0..4 {
        editor.set_workspace([1280, 760], Some(split));
        let actual = editor.slot("FrameDebuggerBody")?.width;
        if (actual - width).abs() < 0.1 { return Ok(()); }
        split += width - actual;
    }
    Err(format!("FPH-U05 could not set the Dock content width to {width} px").into())
}

fn verify_injected_rows(editor: &mut Editor, reports: &[PixelHistoryResult], output: &Path) -> Result {
    let history = &mut editor.state.tools.frame_dbg.pixel_history;
    let query = history.selected.ok_or("missing selection for history list layout")?;
    let mut states = reports.iter().find(|result| result.rows.iter().any(|row| row.status == PixelHistoryStatus::UnsupportedFormat))
        .ok_or("missing unreadable GPU fixture")?.clone();
    states.query = query;
    states.rows[0].status = PixelHistoryStatus::InvalidAttachment;
    states.rows[0].pass_name = "Long Pass name for the pixel history narrow layout and its expanded details".into();
    history.scroll.set(0.0);
    editor.state.tools.frame_dbg.accept_pixel_result(states);
    let tree = editor.tree();
    require(label_contains(&tree, "Invalid attachment view or size") && label_contains(&tree, "Output discarded at Pass end"),
        "FPH-U03 history did not display invalid and discarded samples")?;

    let mut budget = reports.iter().find(|result| result.rows.len() == 132).ok_or("missing 132-row budget GPU fixture")?.clone();
    budget.query = query;
    editor.state.tools.frame_dbg.accept_pixel_result(budget);
    let tree = editor.tree();
    require(label_contains(&tree, "128 of 132 readable") && label_contains(&tree, "Readback limit reached"),
        "FPH-U06 history did not display its budget and full row count")?;
    editor.key(KeyCode::End, KEYS);
    let tree = editor.tree();
    let last = rect(&tree, "FdPixelHistoryRow_131")?;
    let pane = rect(&tree, "FdPixelHistory")?;
    let history = &editor.state.tools.frame_dbg.pixel_history;
    require(history.focused_row == 131 && history.scroll.get() > 0.0 && last.y < pane.y + pane.height
        && last.y + last.height <= pane.y + pane.height + 1.0 && label_contains(&tree, "Readback limit reached"),
        "FPH-U05/06 End did not scroll the narrow history to its last budget row")?;
    write_ron(&output.join("pixel_history_budget_layout.ron"), &(history.focused_row, history.scroll.get(), bounds(pane), bounds(last)))
}

fn await_history(editor: &mut Editor) -> Result<&PixelHistoryResult> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.state.tools.frame_dbg.pixel_history.result.is_none() && Instant::now() < deadline {
        editor.frame()?;
    }
    editor.state.tools.frame_dbg.pixel_history.result.as_ref().ok_or_else(|| "pixel history callback did not complete".into())
}

fn drag(editor: &mut Editor, button: MouseButton, start: [f32; 2], end: [f32; 2]) -> Result {
    let tree = editor.tree();
    editor.controls.handle_cursor_moved(start[0], start[1], Some(&tree), &mut editor.state, &mut editor.app);
    editor.controls.handle_mouse_button(button, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    let tree = editor.tree();
    editor.controls.handle_cursor_moved(end[0], end[1], Some(&tree), &mut editor.state, &mut editor.app);
    editor.controls.handle_mouse_button(button, ElementState::Released, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.frame()
}

fn rect(tree: &UiTree, name: &str) -> Result<UiRect> {
    crate::workspace::find_rect(tree, name).ok_or_else(|| format!("missing widget {name}").into())
}

fn label_contains(tree: &UiTree, expected: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(expected)))
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }
