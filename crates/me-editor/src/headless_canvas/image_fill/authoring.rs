//! Inspector IDs, pointer transactions, keyboard flow and authoring layout.

use super::{FULL, Verification, VerifyResult, history, image, node, open, select};
use crate::{
    controls_ctx::{find_named_rect, hover_name},
    headless_canvas::auto_layout::{key, redo, undo},
    inspector_image_fill_actions as actions,
    menu_engine::MenuEntry,
    state::FocusedInput,
    theme_ext::pk,
};
use me_base::{ImageFillGeometry, ImageFillMethod, SpriteDrawMode};
use me_ecs::{Entity, LocalTransform};
use me_scene::SceneName;
use me_ui::UiRect;
use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport};
use std::path::Path;
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    let owner = select(editor, FULL);
    modes_and_origins(editor, owner);
    slider(editor, owner);
    amount_keys(editor, owner);
    super::layout::verify(editor, owner)?;
    let before = image(editor, owner).clone();
    let path = output.join("image-fill-round-trip.mscene.ron");
    editor.state.active_scene_path = Some(path.clone());
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty && path.is_file(), "CIFU-11 Save");
    open(editor, &path)?;
    let owner = editor.entity(FULL);
    assert_eq!(*image(editor, owner), before, "CIFU-11 complete Image round trip");
    for (name, mode) in [("Btn_LegacySimple", SpriteDrawMode::Simple), ("Btn_LegacySliced", SpriteDrawMode::Sliced)] {
        let entity = editor.entity(name);
        let image = image(editor, entity);
        assert_eq!(image.draw_mode, mode);
        assert!(!ron::ser::to_string(image)?.contains("fill:"), "CIFU-11 {name} acquired a serialized default fill");
    }
    println!("CIFU-11 PASS Save/reopen preserved source, slice and custom fill; default-fill legacy Images emitted no fill key");
    Ok(())
}

fn modes_and_origins(editor: &mut Verification, owner: Entity) {
    let original = image(editor, owner).fill;
    for (index, mode) in [(0, SpriteDrawMode::Simple), (1, SpriteDrawMode::Sliced), (2, SpriteDrawMode::Tiled), (3, SpriteDrawMode::Filled)] {
        pick(editor, actions::DRAW_MODE, index);
        assert_eq!(image(editor, owner).draw_mode, mode, "CIFU-02 Draw Mode {mode:?}");
        let tree = editor.tree();
        for id in [actions::METHOD, actions::ORIGIN, actions::SLIDER, actions::NUMBER, actions::CLOCKWISE] {
            assert_eq!(find_named_rect(&tree, id).is_some(), mode == SpriteDrawMode::Filled, "CIFU-02 {mode:?} {id}");
        }
        assert_eq!(find_named_rect(&tree, "CanvasEdit_UiImageRadius").is_some(), mode == SpriteDrawMode::Simple);
        assert_eq!(find_named_rect(&tree, "UiImgPreserveAspectToggle").is_some(), matches!(mode, SpriteDrawMode::Simple | SpriteDrawMode::Filled));
        assert_eq!(image(editor, owner).fill, original, "CIFU-02 mode switch changed hidden fill");
    }
    let sprite = editor.app.world.spawn((SceneName("World Sprite Menu Probe".into()), LocalTransform::IDENTITY, me_render::SpriteRenderer::default())).id();
    select(editor, "World Sprite Menu Probe");
    editor.state.canvas_picker = Some("SpriteDrawModePickBtn".into());
    assert_eq!(menu_labels(crate::inspector_2d_actions::picker_entries(&editor.state, &editor.app)), ["Simple", "Sliced", "Tiled"]);
    editor.state.canvas_picker = None;
    editor.app.world.despawn(sprite);
    select(editor, FULL);

    for (method, expected) in [
        &["Left", "Right"][..], &["Bottom", "Top"], &["Bottom Left", "Top Left", "Top Right", "Bottom Right"],
        &["Bottom", "Left", "Top", "Right"], &["Bottom", "Right", "Top", "Left"],
    ].into_iter().enumerate() {
        pick(editor, actions::METHOD, method);
        let entries = actions::picker_entries(&editor.state, &editor.app, actions::ORIGIN).expect("CIFU-03 origin menu");
        assert_eq!(menu_labels(entries), expected, "CIFU-03 origin order of method {method}");
    }
    pick(editor, actions::ORIGIN, 3);
    click(editor, actions::CLOCKWISE);
    let radial = image(editor, owner).fill;
    assert_eq!((radial.method, radial.origin, radial.clockwise), (ImageFillMethod::Radial360, 3, false));
    let before = history(editor)[0];
    pick(editor, actions::METHOD, 0);
    let bar = image(editor, owner).fill;
    assert_eq!((bar.method, bar.origin, bar.clockwise), (ImageFillMethod::Horizontal, 1, false));
    assert!(find_named_rect(&editor.tree(), actions::CLOCKWISE).is_none());
    assert_eq!(history(editor)[0], before + 1, "CIFU-03 one transaction");
    undo(editor);
    assert_eq!(image(editor, owner).fill, radial, "CIFU-03 one undo restores method, origin and flag");
    redo(editor);
    assert_eq!(image(editor, owner).fill, bar);
    pick(editor, actions::METHOD, 3);
    assert!(!image(editor, owner).fill.clockwise, "CIFU-02 hidden Clockwise value was lost");
    pick(editor, actions::METHOD, 4);
    pick(editor, actions::ORIGIN, 2);
    click(editor, actions::CLOCKWISE);
    assert_eq!(image(editor, owner).fill, original);
    println!("CIFU-02 PASS 4 Image modes, 3 World Sprite modes, conditional rows, hidden values preserved");
    println!("CIFU-03 PASS 5 ordered origin lists and one-transaction radial-to-bar clamp, undo and redo");
}

fn menu_labels(entries: Vec<MenuEntry>) -> Vec<String> {
    entries.into_iter().filter_map(|entry| if let MenuEntry::Item { label, .. } = entry { Some(label) } else { None }).collect()
}

fn slider(editor: &mut Verification, owner: Entity) {
    let before = image(editor, owner).clone();
    let transactions = history(editor);
    let dirty = editor.state.scene_dirty;
    let track = reveal(editor, actions::SLIDER);
    let point = |t| [track.x + 6.0 + (track.width - 12.0) * t, track.y + track.height * 0.5];
    let viewport = CanvasViewport::from_target(1280, 720, 1.0);
    let mut views = [0, 2].map(|id| {
        let mut runtime = CanvasRuntime::default();
        runtime.layout_frame(&mut editor.app.world, CanvasView::new(id, viewport, None));
        runtime
    });
    editor.pointer(point(1.0), ElementState::Pressed);
    for t in [0.5_f32, 0.25] {
        editor.move_cursor(point(t));
        let fill = image(editor, owner).fill;
        assert!((fill.amount - t).abs() < 1e-5, "CIFU-04 drag quantity {}", fill.amount);
        assert_eq!(history(editor), transactions, "CIFU-04 drag created history before mouseup");
        assert_eq!(editor.state.scene_dirty, dirty, "CIFU-04 drag dirtied authored scene");
        for view in &mut views {
            let commands = view.draw_commands(&editor.app.world, |_, _, _| None);
            let sectors = commands.iter().find(|command| command.entity == owner).unwrap().sectors.unwrap();
            assert_eq!(fill.build_geometry(), ImageFillGeometry::Radial(sectors), "CIFU-04 viewport has stale geometry");
        }
    }
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer(point(0.25), ElementState::Released);
    assert_eq!(*image(editor, owner), before, "CIFU-04 Escape");
    assert_eq!(history(editor), transactions);
    assert_eq!(editor.state.scene_dirty, dirty);

    editor.pointer(point(0.5), ElementState::Pressed);
    editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    editor.pointer(point(0.5), ElementState::Released);
    assert_eq!(*image(editor, owner), before, "CIFU-04 host focus lost");
    assert_eq!(history(editor), transactions);
    editor.pointer(point(1.0), ElementState::Pressed);
    editor.move_cursor(point(0.25));
    editor.pointer(point(0.25), ElementState::Released);
    let after = image(editor, owner).clone();
    assert!((after.fill.amount - 0.25).abs() < 1e-5);
    assert_eq!(history(editor)[0], transactions[0] + 1, "CIFU-04 mouseup count");
    undo(editor);
    assert_eq!(*image(editor, owner), before);
    redo(editor);
    assert_eq!(*image(editor, owner), after);
    println!("CIFU-04 PASS 1.00/0.50/0.25 same-frame Scene/Game extraction, Escape, focus handler and one mouseup undo/redo");
}

fn amount_keys(editor: &mut Verification, owner: Entity) {
    click(editor, actions::NUMBER);
    let original = image(editor, owner).fill;
    let log = history(editor);
    let tool = (editor.state.rect_tool, editor.state.gizmo_mode, editor.state.cam_target, editor.state.cam_distance);
    editor.controls.handle_ime_commit("abc", &mut editor.state);
    assert_eq!(node(&editor.tree(), actions::NUMBER).style.border_color, pk::ERR);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    assert!(find_named_rect(&editor.tree(), "UiImgFillAmountError").is_some());
    for code in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Delete] {
        key(editor, code, ModifiersState::empty());
    }
    assert_eq!((editor.state.rect_tool, editor.state.gizmo_mode, editor.state.cam_target, editor.state.cam_distance), tool, "CIFU-05 text focus leaked Scene shortcut");
    assert_eq!(editor.state.selected, Some(owner));
    assert_eq!(image(editor, owner).fill, original);
    assert_eq!(history(editor), log);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    click(editor, actions::NUMBER);
    editor.controls.handle_ime_commit("-2", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(image(editor, owner).fill.amount.to_bits(), 0.0_f32.to_bits());
    click(editor, actions::ORIGIN);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.state.canvas_controls.focus = Some(actions::ORIGIN.into());
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(actions::SLIDER), "CIFU-05 Tab to slider");
    key(editor, KeyCode::ArrowRight, ModifiersState::empty());
    assert_eq!(image(editor, owner).fill.amount, 0.01);
    key(editor, KeyCode::End, ModifiersState::empty());
    assert_eq!(image(editor, owner).fill.amount, 1.0);
    key(editor, KeyCode::Home, ModifiersState::empty());
    assert_eq!(image(editor, owner).fill.amount, 0.0);
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.numeric_field.as_deref(), Some(actions::AMOUNT));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(actions::SLIDER));
    click(editor, actions::NUMBER);
    editor.controls.handle_ime_commit("0.375", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(image(editor, owner).fill.amount, 0.375);
    println!("CIFU-05 PASS invalid draft, clamped finite text, focused key isolation, Tab, Shift+Tab and slider keys");
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn reveal(editor: &mut Verification, id: &str) -> UiRect {
    let tree = editor.tree();
    let body = node(&tree, "InspectorBody").computed_rect;
    let y = center(node(&tree, id).computed_rect)[1];
    if !(body.y + 4.0..=body.y + body.height - 4.0).contains(&y) {
        editor.state.insp_scroll = (editor.state.insp_scroll + y - (body.y + body.height * 0.5)).max(0.0);
    }
    node(&editor.tree(), id).computed_rect
}

fn click(editor: &mut Verification, id: &str) {
    let [x, y] = center(reveal(editor, id));
    assert_eq!(hover_name(&editor.tree(), x, y), id, "Inspector hit {id}");
    editor.click_position([x, y]);
}

fn pick(editor: &mut Verification, id: &str, index: usize) {
    click(editor, id);
    editor.click(&format!("CanvasPick_{id}_{index}"));
}
