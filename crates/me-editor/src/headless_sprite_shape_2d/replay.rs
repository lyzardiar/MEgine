mod archive;
mod inspector;
mod spline;

use super::{CROSSING, Editor, ISLAND, Report, Result, capture, open, require, shape};
use crate::controls_ctx::{find_named_rect, hover_name};
use me_base::{Mat4, Vec3};
use me_ecs::WorldTransform;
use me_ui::{UiRect, UiTree};
use serde_json::{Value, json};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const EDIT: &str = "Btn_SpriteShapeEditSpline";
const SCENE: &str = "scene_view";

pub(super) fn run(editor: &mut Editor, output: &Path, report: &mut Report) {
    report.record(&["SS3-01", "SS2U-02"], inspector::creation(editor));
    report.record(&["SS2U-03"], inspector::layout(editor, output));
    report.record(&["SS3-02", "SS2U-06"], spline::drag(editor));
    report.record(&["SS3-03", "SS2U-04"], spline::tangents(editor));
    report.record(&["SS3-04"], spline::insert(editor));
    report.record(&["SS3-05"], spline::min_three(editor));
    let bounds = spline::max_points(editor).and_then(|detail| related(report, &["SS3-04", "SS3-05"], detail));
    report.record(&["SS2U-05"], bounds);
    report.record(&["SS3-06", "SS2U-07"], inspector::crossing(editor, output));
    report.record(&["SS3-07", "SS2U-08"], archive::references(editor));
    report.record(&["SS3-08"], archive::prefab(editor));
    report.record(&["SS3-09"], archive::legacy(editor));
    report.record(&["SS3-10"], archive::play_stop(editor));
    let restore = related(report, &["SS3-08", "SS3-09", "SS3-10"], json!({"scope": "Editor", "artifacts": "sandbox only"}));
    report.record(&["SS2U-12"], restore);
}

fn related(report: &Report, ids: &[&str], details: Value) -> Result<Value> {
    for &id in ids { require(report.cases.get(id).is_some_and(|case| case["status"] == "passed"), format!("dependent check {id} failed"))?; }
    Ok(details)
}

fn edit(editor: &mut Editor, scene: usize, name: &str) -> Result {
    open(editor, scene)?;
    editor.layout([1600, 900], 360.0);
    editor.select(name)?;
    editor.click(EDIT)?;
    require(editor.state.scene_is_2d && editor.state.show_gizmos, "spline editor did not enable Scene 2D gizmos")
}

fn rect(tree: &UiTree, name: &str) -> Result<UiRect> {
    find_named_rect(tree, name).ok_or_else(|| format!("missing control {name}").into())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn project(editor: &mut Editor, name: &str, local: [f32; 2]) -> Result<[f32; 2]> {
    let entity = editor.entity(name)?;
    let matrix = editor.app.world.get::<WorldTransform>(entity).ok_or("shape has no world transform")?.matrix;
    let world = Mat4::from_cols_array(&matrix).transform_point3(Vec3::new(local[0], local[1], 0.0));
    let viewport = rect(&editor.tree(), SCENE)?;
    let camera = editor.state.build_scene_camera((viewport.width / viewport.height).max(0.25));
    let clip = camera.proj * camera.view * world.extend(1.0);
    require(clip.is_finite() && clip.w > 0.0, "shape point did not project into Scene")?;
    Ok([viewport.x + viewport.width * 0.5 * (1.0 + clip.x / clip.w), viewport.y + viewport.height * 0.5 * (1.0 - clip.y / clip.w)])
}

fn move_to(editor: &mut Editor, [x, y]: [f32; 2]) {
    let tree = editor.tree();
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
}

fn edge(editor: &mut Editor, button: MouseButton, edge: ElementState) {
    let tree = editor.tree();
    editor.controls.handle_mouse_button(button, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.state.flush_game_input(&mut editor.app);
    editor.app.tick_edit_only();
}

fn press(editor: &mut Editor, at: [f32; 2]) {
    move_to(editor, at);
    edge(editor, MouseButton::Left, ElementState::Pressed);
}

fn release(editor: &mut Editor) { edge(editor, MouseButton::Left, ElementState::Released); }

fn right_click(editor: &mut Editor, at: [f32; 2]) {
    move_to(editor, at);
    for state in [ElementState::Pressed, ElementState::Released] { edge(editor, MouseButton::Right, state); }
}

fn shortcut(editor: &mut Editor, code: KeyCode) { editor.key(code, ModifiersState::CONTROL); }

fn number(editor: &mut Editor, id: &str, value: &str) -> Result {
    editor.click(id)?;
    shortcut(editor, KeyCode::KeyA);
    editor.controls.route_key(crate::keyboard::EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut editor.state, &mut editor.app, None);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    Ok(())
}

fn hit(editor: &mut Editor, id: &str) -> Result<[f32; 2]> {
    let tree = editor.reveal_control(id)?;
    let at = center(rect(&tree, id)?);
    let owner = hover_name(&tree, at[0], at[1]);
    require(owner == id, format!("{id} hit {owner:?}"))?;
    Ok(at)
}

fn update(editor: &mut Editor, name: &str, change: impl FnOnce(&mut me_render::SpriteShape2D)) -> Result {
    let entity = editor.entity(name)?;
    let mut value = shape(editor, name)?;
    change(&mut value);
    let op = me_scene::SceneOp::UpdateSpriteShape2D { entity_bits: entity.to_bits(), shape: Box::new(value) };
    editor.state.commit_tx(&mut editor.app, me_scene::TransactionBatch { label: "Sprite Shape verification setup".into(), ops: vec![op] })
        .ok_or("could not set up SpriteShape2D through the Editor transaction path")?;
    Ok(())
}
