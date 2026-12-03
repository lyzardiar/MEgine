//! Offscreen acceptance of the authored Canvas layout fixtures through the Editor host.

use super::{DIMENSIONS, Verification, VerifyResult};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::game_input::GameViewportMetrics;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusPanel, FocusedInput, GameAspect};
use me_ecs::Entity;
use me_render::RenderPipelineAsset;
use me_scene::transaction::TransactionLog;
use me_scene::{RectTransform, SceneName, UiLayoutElement, UiLayoutGroup};
use me_ui::{UiRect, UiTree, WidgetKind};
use me_ui_bridge::CanvasRuntime;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

mod authoring;
mod replay;
mod scene_preview;
mod viewport_hints;

const MAIN: &str = "assets/canvas-auto-layout/scenes/Main.mscene.ron";
const OVERLAP: &str = "assets/canvas-auto-layout/scenes/Overlap.mscene.ron";
const WIDE: [u32; 2] = [640, 360];
const REFLOW: [u32; 2] = [400, 300];
const CLIP: [u32; 2] = [400, 210];
const MENU: &str = "CompMenu_LayoutGroup";
const CASE_COUNT: usize = 16;

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let root = std::env::current_dir()?;
    let project = output.join("project");
    for scene in [MAIN, OVERLAP] { copy_scene(&root, &project, scene)?; }
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.game_aspect = GameAspect::Free;
    let mut receipt = File::create(output.join("editor-result.txt"))?;
    let mut failed = 0;
    let mut run = |id: &str, case: fn(&mut Verification, &Path) -> VerifyResult, scene: Option<&str>| -> VerifyResult {
        // Opening a fresh document isolates Undo, selection, input and authored state for every case.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            editor.dimensions = DIMENSIONS;
            if let Some(scene) = scene { editor.state.open_scene_document(Path::new(scene), &mut editor.app)?; }
            case(&mut editor, &output)
        }));
        let detail = match result {
            Ok(Ok(())) => None,
            Ok(Err(err)) => Some(err.to_string()),
            Err(err) => Some(err.downcast_ref::<String>().map(String::as_str).or_else(|| err.downcast_ref::<&str>().copied()).unwrap_or("assertion failed").to_owned()),
        };
        match detail {
            Some(detail) => {
                failed += 1;
                eprintln!("Editor {id} FAIL");
                let detail = detail.lines().map(str::trim).collect::<Vec<_>>().join(" ");
                writeln!(receipt, "{id} FAIL {detail}")?;
            }
            None => writeln!(receipt, "{id} PASS")?,
        }
        Ok(())
    };
    run("L1", authoring::creation, None)?;
    run("L2", authoring::spacing, Some(MAIN))?;
    run("L3", authoring::ignore, Some(MAIN))?;
    run("L4", authoring::grid, Some(MAIN))?;
    run("L5", authoring::driven_axes, Some(MAIN))?;
    run("L6", authoring::values, Some(MAIN))?;
    run("L7", replay::activate, Some(MAIN))?;
    run("L8", replay::clip, Some(MAIN))?;
    run("L9", replay::overlap, Some(OVERLAP))?;
    run("L10", authoring::restore, Some(MAIN))?;
    run("L11", replay::reopen, Some(MAIN))?;
    run("L12", authoring::narrow, Some(MAIN))?;
    run("L13", scene_preview::projection, Some(MAIN))?;
    run("L14", scene_preview::reflow, Some(MAIN))?;
    run("L15", viewport_hints::position, Some(MAIN))?;
    run("L16", viewport_hints::camera, Some(MAIN))?;
    println!("Canvas auto layout Editor: {} passed, {failed} failed (legacy via runner); {}", CASE_COUNT - failed, output.display());
    if failed != 0 { return Err(format!("{failed} Editor cases failed; see editor-result.txt").into()); }
    Ok(())
}

fn copy_scene(source: &Path, project: &Path, scene: &str) -> std::io::Result<()> {
    let from = source.join(scene);
    let to = project.join(scene);
    fs::create_dir_all(to.parent().unwrap())?;
    fs::copy(&from, &to)?;
    let meta = me_asset::AssetMeta::sidecar_path;
    fs::copy(meta(&from), meta(&to))?;
    Ok(())
}

fn slot([width, height]: [u32; 2]) -> UiRect {
    UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }
}

fn sync(editor: &mut Verification, size: [u32; 2]) { editor.state.sync_game_slot(&mut editor.app, slot(size)); }

fn frame(editor: &Verification) -> &me_ui_bridge::CanvasFrame { editor.app.world.resource::<CanvasRuntime>().frame() }

fn geometry(editor: &mut Verification, name: &str) -> [f32; 4] {
    let entity = editor.entity(name);
    let r = frame(editor).node(entity).unwrap_or_else(|| panic!("missing CanvasNode {name}")).target_rect;
    [r.x, r.y, r.width, r.height]
}

fn expect_rect(editor: &mut Verification, name: &str, dimensions: [f32; 4]) {
    assert_eq!(geometry(editor, name), dimensions, "{name} pixel rectangle");
}

fn expect_rects(editor: &mut Verification, expected: &[(&str, [f32; 4])]) {
    for &(name, dimensions) in expected { expect_rect(editor, name, dimensions); }
}

pub(crate) fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    let id = format!("EntityRow_{}", entity.to_bits());
    let tree = editor.tree();
    if find_named_rect(&tree, &id).is_some_and(|rect| {
        let [x, y] = center(rect);
        hover_name(&tree, x, y) == id
    }) {
        click(editor, &id);
    } else {
        editor.state.select_entity(Some(entity), &editor.app);
        editor.state.focus_panel = FocusPanel::Hierarchy;
    }
    assert_eq!(editor.state.selected, Some(entity), "selection {name}");
    entity
}

pub(crate) fn node<'a>(tree: &'a UiTree, id: &str) -> &'a me_ui::UiNode {
    tree.iter().find(|(_, n)| n.name == id).unwrap_or_else(|| panic!("missing UiTree node {id}")).1
}

pub(crate) fn label(tree: &UiTree, id: &str) -> String {
    let text = |id: &str| match &node(tree, id).kind {
        WidgetKind::Label { text, .. } => text.clone(),
        _ => panic!("{id} is not a label"),
    };
    let mut value = text(id);
    for index in 1.. {
        let line = format!("{id}::line_{index}");
        if find_named_rect(tree, &line).is_none() { break; }
        value.push(' ');
        value.push_str(&text(&line));
    }
    value
}

pub(super) fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

pub(crate) fn reveal(editor: &mut Verification, id: &str) -> UiTree {
    let mut tree = editor.tree();
    let rect = node(&tree, id).computed_rect;
    let mut ancestor = node(&tree, id).parent;
    while let Some(parent) = ancestor.and_then(|parent| tree.get(parent)) {
        if parent.name == "InspectorContent" {
            let body = node(&tree, "InspectorBody").computed_rect;
            let offset = if rect.y < body.y { rect.y - body.y - 4.0 } else { (rect.y + rect.height + 4.0 - body.y - body.height).max(0.0) };
            if offset != 0.0 {
                editor.move_cursor(center(body));
                editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -f64::from(offset))), Some(&tree), &mut editor.state, &mut editor.app);
                tree = editor.tree();
            }
            break;
        }
        ancestor = parent.parent;
    }
    tree
}

pub(crate) fn click(editor: &mut Verification, id: &str) {
    let tree = reveal(editor, id);
    let [x, y] = center(node(&tree, id).computed_rect);
    assert_eq!(hover_name(&tree, x, y), id, "{id} must receive pointer at {x:.1},{y:.1}");
    editor.click_position([x, y]);
}

// Dispatch against the presented tree and leave the first post-action frame for the assertion.
fn click_presented(editor: &mut Verification, tree: &UiTree, id: &str) {
    let [x, y] = center(node(tree, id).computed_rect);
    assert_eq!(hover_name(tree, x, y), id, "{id} must receive the pointer in the presented frame");
    editor.controls.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.controls.handle_mouse_button(MouseButton::Left, action, tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        editor.state.flush_game_input(&mut editor.app);
        editor.app.tick_edit_only();
    }
}

pub(crate) fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
}

pub(super) fn undo(editor: &mut Verification) { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
pub(super) fn redo(editor: &mut Verification) { key(editor, KeyCode::KeyY, ModifiersState::CONTROL); }

pub(super) fn input(editor: &mut Verification, field: &str, value: &str) {
    click(editor, &format!("CanvasEdit_{field}"));
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

pub(super) fn pick(editor: &mut Verification, field: &str, index: u32) {
    click(editor, field);
    click(editor, &format!("CanvasPick_{field}_{index}"));
}

fn group(editor: &Verification, entity: Entity) -> UiLayoutGroup { *editor.app.world.get(entity).unwrap() }
fn element(editor: &Verification, entity: Entity) -> UiLayoutElement { *editor.app.world.get(entity).unwrap() }
fn rect(editor: &Verification, entity: Entity) -> RectTransform { *editor.app.world.get(entity).unwrap() }
pub(super) fn history(editor: &Verification) -> &TransactionLog { editor.app.world.resource::<TransactionLog>() }

fn authored(editor: &mut Verification) -> BTreeMap<String, RectTransform> {
    editor.app.world.query::<(&SceneName, &RectTransform)>().iter(&editor.app.world).map(|(name, rect)| (name.0.clone(), *rect)).collect()
}

pub(super) fn drag(editor: &mut Verification, start: [f32; 2], end: [f32; 2]) {
    editor.pointer(start, ElementState::Pressed);
    editor.move_cursor(end);
    editor.pointer(end, ElementState::Released);
}
