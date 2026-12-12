//! Offscreen Physics 2D acceptance through the editor's real input and Play controls.

mod author;
mod runtime;

use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::physics_2d::{SAMPLE, SENSOR, SOLID};
use crate::state::{EditorLayout, FocusPanel};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity};
use me_physics::{Collider2D, ColliderShape2D, RigidBody2D};
use me_ui::{UiRect, UiTree};
use std::path::Path;
use winit::event::MouseScrollDelta;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn run_if_requested(args: &[String]) -> bool {
    if let Some(index) = args.iter().position(|arg| arg == "--verify-physics-2d-joints") { return super::physics_joints::run(args, index); }
    let Some(index) = args.iter().position(|arg| arg == "--verify-physics-2d") else { return false; };
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-physics-2d requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-physics-2d requires an output directory");
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("physics-2d-verification".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || verify(Path::new(output)).expect("Physics 2D editor verification")).expect("spawn Physics 2D editor verification");
        if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
    });
    true
}

fn verify(output: &Path) -> VerifyResult {
    std::fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let root = std::env::current_dir()?;
    let project = output.join("project");
    let sample = Path::new("assets/physics-2d-mvp");
    copy_fixture(&root.join(sample), &project.join(sample))?;
    let mut editor = Verification::with_dimensions(&project, [1600, 900])?;
    let gpu = editor.gpu.adapter.get_info();
    println!("Physics 2D Editor: {} / {:?}; 1600x900; scale 1.0", gpu.name, gpu.backend);
    open_sample(&mut editor);
    editor.state.apply_layout(EditorLayout::TwoByThree);
    author::verify(&mut editor, &output)?;
    open_sample(&mut editor);
    verify_wireframes(&mut editor, &output)?;
    open_sample(&mut editor);
    runtime::verify(&mut editor, &output)?;
    for (dims, layout) in [([1024, 720], EditorLayout::Default), ([880, 640], EditorLayout::TwoByThree)] {
        let mut narrow = Verification::with_dimensions(&project, dims)?;
        open_sample(&mut narrow);
        narrow.state.apply_layout(layout);
        author::verify_narrow(&mut narrow, &output)?;
    }
    println!("Physics 2D Editor verification passed");
    Ok(())
}

fn open_sample(editor: &mut Verification) {
    editor.click("Menu_File");
    editor.click("MenuSub_file-samples");
    let dirty = editor.state.scene_dirty;
    editor.click("LoadPhysics2DMvpBtn");
    if dirty { editor.click("SceneLeaveDiscard"); }
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(editor.state.project_root.join(SAMPLE).as_path()));
    assert!(editor.state.scene_is_2d);
    assert_eq!(editor.state.focus_panel, FocusPanel::Scene);
}

// Escape first returns to the parent. Leaving it open would switch top menus
// on hover or route the next Undo to the Inspector component search.
pub(super) fn dismiss_submenu(
    editor: &mut Verification,
    parent: crate::state::OpenMenu,
    branch: &str,
    key: fn(&mut Verification, KeyCode, ModifiersState),
) {
    assert_eq!(editor.state.open_menu, parent);
    assert_eq!(editor.state.submenu_id.as_deref(), Some(branch));
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, parent);
    assert!(editor.state.submenu_id.is_none());
    assert!(find_named_rect(&editor.tree(), &format!("MenuSub_{branch}")).is_some());
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::None);
    assert!(editor.state.submenu_id.is_none());
    assert!(find_named_rect(&editor.tree(), &format!("MenuSub_{branch}")).is_none());
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    }
    editor.controls.modifiers = ModifiersState::empty();
}

fn region(tree: &UiTree, id: &str) -> UiRect {
    find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"))
}

fn midpoint(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn scroll(editor: &mut Verification, center: [f32; 2], lines: f32) {
    editor.move_cursor(center);
    let tree = editor.tree();
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut editor.state, &mut editor.app);
}

fn reveal(editor: &mut Verification, id: &str) -> UiRect {
    let tree = editor.tree();
    let control = region(&tree, id);
    let pane_id = if editor.state.active_modal == crate::state::ActiveModal::ProjectSettings { "SettingsPane" } else { "InspectorBody" };
    let body = region(&tree, pane_id);
    let offset = if control.y < body.y { control.y - body.y - 4.0 } else { (control.y + control.height + 4.0 - body.y - body.height).max(0.0) };
    if offset != 0.0 {
        let speed = if pane_id == "SettingsPane" { 22.0 } else { 66.0 };
        scroll(editor, midpoint(body), -offset / speed);
    }
    let tree = editor.tree();
    let control = region(&tree, id);
    let [x, y] = midpoint(control);
    assert_eq!(hover_name(&tree, x, y), id, "control must be hit-testable: {id} at {x:.1},{y:.1}");
    control
}

fn control(editor: &mut Verification, id: &str) {
    let rect = reveal(editor, id);
    editor.click_position(midpoint(rect));
}

fn field(editor: &mut Verification, name: &str, value: &str) {
    control(editor, &format!("CanvasEdit_P2_{name}"));
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn select(editor: &mut Verification, name: &str) -> me_ecs::Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    entity
}

fn outlines(tree: &UiTree) -> Vec<(UiRect, [f32; 4])> {
    tree.iter().filter(|(_, node)| node.name == "scene_view::physics_outline").map(|(_, node)| (node.computed_rect, node.style.fill_color)).collect()
}

fn verify_wireframes(editor: &mut Verification, output: &Path) -> VerifyResult {
    if !editor.state.show_gizmos { editor.click("ToggleGizmosBtn"); }
    select(editor, "MainCamera2D");
    let tree = editor.tree();
    let view = region(&tree, "scene_view");
    let scene_lines = outlines(&tree);
    assert!(scene_lines.iter().any(|(_, color)| *color == SOLID));
    assert!(scene_lines.iter().any(|(_, color)| *color == SENSOR));
    for (r, _) in &scene_lines {
        assert!(r.x >= view.x - 0.1 && r.y >= view.y - 0.1 && r.x + r.width <= view.x + view.width + 0.1 && r.y + r.height <= view.y + view.height + 0.1);
    }
    let image = editor.capture(&output.join("01-scene-wireframes.png"))?;
    let count_color = |color: [f32; 4]| -> usize {
        image.enumerate_pixels().filter(|(x, y, p)| view.contains(*x as f32, *y as f32)
            && p.0[..3].iter().zip(color).all(|(&c, expected)| (c as f32 - expected * 255.0).abs() <= 28.0)).count()
    };
    let (solid, sensor) = (count_color(SOLID), count_color(SENSOR));
    assert!(solid >= 10 && sensor >= 10, "missing solid/sensor pixels {solid}/{sensor}");

    editor.click("ToggleGizmosBtn");
    assert!(outlines(&editor.tree()).is_empty());
    select(editor, "Sensor_DropGate");
    let selected = outlines(&editor.tree());
    assert!(selected.iter().all(|(_, color)| *color == SENSOR));
    assert!(selected.iter().any(|(rect, _)| rect.width > 3.0 && (rect.height - 2.0).abs() < 0.01));
    let node = selected.iter().find(|(rect, _)| rect.width > 3.0).unwrap().0;
    let [x, y] = midpoint(node);
    assert_eq!(hover_name(&editor.tree(), x, y), "scene_view");
    editor.capture(&output.join("02-scene-selected-sensor.png"))?;
    editor.click("Scene2DBtn");
    assert!(!editor.state.scene_is_2d && outlines(&editor.tree()).is_empty());
    editor.click("Scene2DBtn");
    verify_effective_geometry(editor, output)?;
    editor.click("ToggleGizmosBtn");
    println!("Scene wireframes: {solid} solid pixels, {sensor} sensor pixels; selected-only, clipping, pointer transparency and 3D suppression passed");
    Ok(())
}

fn verify_effective_geometry(editor: &mut Verification, output: &Path) -> VerifyResult {
    let parent = editor.app.world.spawn(LocalTransform::from_trs(
        Vec3::new(2.0, 1.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE,
    )).id();
    let pose = LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-2.0, 3.0, 1.0));
    let shape = ColliderShape2D::Cuboid { half_extents: [0.75, 0.25] };
    let entity = editor.app.world.spawn((pose, ParentEntity(parent), RigidBody2D::default(), Collider2D {
        shape, offset: [0.25, -0.5], ..Default::default()
    })).id();
    editor.state.select_entity(Some(entity), &editor.app);
    editor.app.tick_edit_only();
    let tree = editor.tree();
    let slot = region(&tree, "scene_view");
    let [rw, rh] = crate::viewport_dimensions(&editor.app.world, [slot.width, slot.height]);
    let cam = editor.state.build_scene_camera(rw as f32 / rh as f32);
    let project = |x, y| {
        let p = cam.proj * cam.view * Vec3::new(x, y, 0.0).extend(1.0);
        [slot.x + (1.0 + p.x / p.w) * slot.width * 0.5, slot.y + (1.0 - p.y / p.w) * slot.height * 0.5]
    };
    let min = project(-0.25, 3.0);
    let max = project(1.25, 0.0);
    let segments = outlines(&tree);
    let bounds = segments.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, (r, _)| {
        [b[0].min(r.x), b[1].min(r.y), b[2].max(r.x + r.width), b[3].max(r.y + r.height)]
    });
    for (value, expected) in bounds.into_iter().zip([min[0], min[1], max[0], max[1]]) {
        assert!((value - expected).abs() <= 2.0, "effective collider wireframe {value} vs {expected}");
    }
    editor.capture(&output.join("10-mirrored-collider.png"))?;
    editor.app.world.get_mut::<Collider2D>(entity).unwrap().shape = ColliderShape2D::Ball { radius: 0.0 };
    for _ in 0..10 { crate::physics_2d::report_diagnostics(&mut editor.state, &mut editor.app); }
    assert_eq!(editor.state.console_logs.iter().filter(|entry| entry.message.ends_with("InvalidColliderShape2D")).count(), 1);
    assert!(outlines(&editor.tree()).is_empty());
    field(editor, "Radius_0", "0.5");
    assert!(!outlines(&editor.tree()).is_empty());
    editor.app.world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
    editor.app.tick_edit_only();
    for _ in 0..10 { crate::physics_2d::report_diagnostics(&mut editor.state, &mut editor.app); }
    assert_eq!(editor.state.console_logs.iter().filter(|entry| entry.message.ends_with("DegenerateColliderScale")).count(), 1);
    assert!(outlines(&editor.tree()).is_empty());
    *editor.app.world.get_mut::<LocalTransform>(entity).unwrap() = pose;
    editor.app.tick_edit_only();
    editor.app.world.get_mut::<RigidBody2D>(entity).unwrap().enabled = false;
    assert!(!outlines(&editor.tree()).is_empty());
    editor.app.world.entity_mut(parent).insert(me_scene::SceneActive(false));
    assert!(outlines(&editor.tree()).is_empty());
    println!("Mirrored parent/child box projection within 2px; invalid shape and degenerate scale reported once; inactive ancestor hides outline");
    Ok(())
}
