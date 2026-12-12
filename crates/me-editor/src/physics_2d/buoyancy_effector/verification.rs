//! Headless Inspector replay using the same workspace and input routing as the Editor.

use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusedInput};
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_physics::{BodyKind, Collider2D, RigidBody2D};
use me_scene::{SceneName, TransactionLog};
use me_ui::UiRect;
use serde_json::{Value, json};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

const OFFSET: &str = "CanvasEdit_P2_BuoyancyOffset_0";
const DENSITY: &str = "CanvasEdit_P2_BuoyancyDensity_0";
const LINEAR: &str = "CanvasEdit_P2_BuoyancyLinearDrag_0";
const ANGULAR: &str = "CanvasEdit_P2_BuoyancyAngularDrag_0";
const ADD_COMPONENT: &str = area_force::ADD_COMPONENT;
const WINDOW: [f32; 2] = [1600.0, 570.0];

pub(crate) fn verify_authoring() -> Vec<Value> {
    let cases: [(&str, fn() -> Result<Value, String>); 3] = [("BE2-U01", layout_and_keyboard), ("BE2-U02", add_and_feedback), ("BE2-U04", author_transactions)];
    cases.into_iter().map(|(case, run)| match run() {
        Ok(evidence) => json!({"case": case, "passed": true, "evidence": evidence}),
        Err(error) => json!({"case": case, "passed": false, "error": error}),
    }).collect()
}

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    entity: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.show_activity_bar = false;
        let entity = app.world.spawn((SceneName("Liquid".into()), LocalTransform::default())).id();
        app.tick_edit_only();
        state.select_entity(Some(entity), &app);
        Self { app, state, input: EditorInputController::default(), entity }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, WINDOW[0], WINDOW[1])
    }

    fn width(&mut self, width: f32) {
        let span = WINDOW[0] - crate::dock_host::DOCK_SPLIT_PX;
        self.state.dock.set_split_ratio("r", (span - width + 0.5) / span);
    }

    fn click(&mut self, control: &str) -> Result<(), String> {
        let tree = self.tree();
        let r = rect(&tree, control)?;
        let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        let hit = hover_name(&tree, x, y);
        ensure(hit == control, format!("{control} is not clickable at its center; hit {hit}"))?;
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, None);
        }
        Ok(())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn tap(&mut self, code: KeyCode) { self.key(code, ModifiersState::empty()); }

    fn focus(&mut self, control: &str) -> Result<(), String> {
        area_force::focus(&mut self.state, control);
        self.focused(control)
    }

    fn focused(&mut self, control: &str) -> Result<(), String> {
        let target = self.state.physics_ui.keyboard_target.as_deref();
        ensure(target == Some(control), format!("expected focus on {control}, found {target:?}"))?;
        let tree = self.tree();
        let node = rect(&tree, control)?;
        ensure(contains(rect(&tree, "InspectorBody")?, node), format!("focused control {control} is outside the Inspector"))?;
        ensure(tree.iter().any(|(_, n)| n.name == control && n.style.border_color == pk::PINK), format!("focused control {control} lacks a focus ring"))
    }

    fn draft(&mut self, control: &str, value: &str) -> Result<(), String> {
        self.focus(control)?;
        self.tap(KeyCode::Enter);
        ensure(self.state.focused_input == FocusedInput::InspectorCanvas, format!("{control} did not open a numeric draft"))?;
        if value.is_empty() { self.tap(KeyCode::Backspace); }
        else { self.input.handle_ime_commit(value, &mut self.state); }
        Ok(())
    }

    fn set_number(&mut self, control: &str, value: &str) -> Result<(), String> {
        self.draft(control, value)?;
        self.tap(KeyCode::Enter);
        Ok(())
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn value(&self) -> Option<BuoyancyEffector2D> { get(&self.app.world, self.entity) }
    fn seed(&mut self, value: BuoyancyEffector2D) { self.app.world.entity_mut(self.entity).insert(value); }
    fn select_layer_31(&mut self) {
        self.tap(KeyCode::Tab);
        self.tap(KeyCode::Space); // Nothing.
        self.tap(KeyCode::ArrowUp); // From the mask shortcuts directly to Layer 31.
        self.tap(KeyCode::Space);
    }
}

fn ensure(value: bool, message: impl Into<String>) -> Result<(), String> { if value { Ok(()) } else { Err(message.into()) } }

fn rect(tree: &UiTree, id: &str) -> Result<UiRect, String> { find_rect(tree, id).ok_or_else(|| format!("missing {id}")) }

fn contains(a: UiRect, b: UiRect) -> bool {
    b.width > 0.0 && b.height > 0.0 && b.x >= a.x - 0.1 && b.y >= a.y - 0.1 && b.x + b.width <= a.x + a.width + 0.1 && b.y + b.height <= a.y + a.height + 0.1
}

fn bounds(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

fn text(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter(|(_, node)| node.name.starts_with(prefix)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn layout_and_keyboard() -> Result<Value, String> {
    let mut editor = Editor::new();
    let initial = BuoyancyEffector2D { enabled: false, ..Default::default() };
    editor.seed(initial);
    let mut layouts = Vec::new();
    for (width, dpi_scale) in [(300.0, 1.0), (280.0, 1.0), (200.0, 1.0), (200.0, 1.5)] {
        editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: 4096, dpi_scale });
        editor.width(width);
        let tree = editor.tree();
        let body = rect(&tree, "InspectorBody")?;
        ensure(body.width == width, format!("expected {width} logical px; got {}", body.width))?;
        let header = [rect(&tree, FOLD)?, rect(&tree, ENABLE)?, rect(&tree, MENU)?];
        ensure(header.windows(2).all(|pair| pair[0].x + pair[0].width <= pair[1].x && pair[0].width >= 24.0), "header hit boxes overlap")?;
        let mut fields = Vec::new();
        for (row, field) in [("P2BuoyancyOffsetRow", OFFSET), ("P2BuoyancyDensityRow", DENSITY), ("P2BuoyancyLinearDragRow", LINEAR), ("P2BuoyancyAngularDragRow", ANGULAR), ("P2BuoyancyMaskRow", MASK)] {
            let caption = rect(&tree, &format!("{row}::title"))?;
            let input = rect(&tree, field)?;
            let stacked = width < 260.0 || width < 300.0 && field == MASK;
            ensure(input.x >= body.x && input.x + input.width <= body.x + body.width && input.width > 90.0, format!("{field} clipped at {width} px"))?;
            ensure(if stacked { caption.y + caption.height <= input.y } else { caption.x + caption.width <= input.x && caption.y < input.y + input.height }, format!("{field} uses the wrong row layout at {width} px"))?;
            fields.push(json!({"id": field, "caption": bounds(caption), "control": bounds(input)}));
        }
        layouts.push(json!({"inspector": bounds(body), "viewport_dpi_scale": dpi_scale, "header": header.map(bounds), "fields": fields}));
    }
    editor.app.world.entity_mut(editor.entity).insert((Collider2D::default(), RigidBody2D::default()));
    editor.focus(FOLD)?;
    let focus_order = [FOLD, ENABLE, OFFSET, DENSITY, LINEAR, ANGULAR, MASK, MENU, ADD_COMPONENT];
    for expected in &focus_order[1..] { editor.tap(KeyCode::Tab); editor.focused(expected)?; }
    for expected in focus_order[..focus_order.len() - 1].iter().rev() { editor.key(KeyCode::Tab, ModifiersState::SHIFT); editor.focused(expected)?; }
    editor.tap(KeyCode::Space);
    ensure(find_rect(&editor.tree(), MASK).is_none(), "collapsed card still shows its fields")?;
    editor.tap(KeyCode::Tab);
    editor.focused(ENABLE)?;
    editor.tap(KeyCode::Tab);
    editor.focused(MENU)?;
    editor.focus(FOLD)?;
    editor.tap(KeyCode::Enter);
    editor.focus(MASK)?;
    editor.tap(KeyCode::Enter);
    editor.select_layer_31();
    let tree = editor.tree();
    let popup = rect(&tree, "P2LayerPopup")?;
    let list = rect(&tree, "P2LayerList")?;
    let layer = rect(&tree, "P2PopupLayer_31")?;
    ensure(contains(rect(&tree, "EditorRoot")?, popup) && contains(list, layer), "Layer 31 or its popup is clipped")?;
    for id in ["P2PopupCancel", "P2PopupApply"] { ensure(contains(popup, rect(&tree, id)?), "popup footer is clipped")?; }
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Enter);
    editor.focused(MASK)?;
    ensure(editor.history() == 0 && editor.value() == Some(initial), "Cancel committed layer changes")?;
    editor.tap(KeyCode::Enter);
    editor.select_layer_31();
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Enter);
    editor.focused(MASK)?;
    let applied = editor.value().ok_or("Apply removed the buoyancy component")?;
    ensure(editor.history() == 1 && applied == (BuoyancyEffector2D { affected_layers: 1 << 31, ..initial }),
        format!("Apply committed mask {:#010x} in {} transactions or changed another field", applied.affected_layers, editor.history()))?;
    let label = text(&editor.tree(), &format!("{MASK}::lbl"));
    ensure(label == "Layer 31", format!("expected Layer 31 in the mask picker, found {label:?}"))?;
    Ok(json!({"layouts": layouts, "focus_order": focus_order, "popup": bounds(popup), "layer_31": bounds(layer),
        "transactions": editor.history(), "affected_layers": applied.affected_layers, "mask_label": label}))
}

fn add_and_feedback() -> Result<Value, String> {
    let mut editor = Editor::new();
    for menu in ["Menu_Component", ADD_COMPONENT] {
        if menu == ADD_COMPONENT { let _ = editor.focus(ADD_COMPONENT); }
        editor.click(menu)?;
        editor.click("MenuSub_comp-physics-2d")?;
        editor.click(ADD)?;
        editor.focused(FOLD)?;
        ensure(editor.history() == 1 && editor.value() == Some(BuoyancyEffector2D::default()), "adding a liquid did not produce the six defaults in one transaction")?;
        ensure(editor.app.world.get::<Collider2D>(editor.entity).is_none() && editor.app.world.get::<RigidBody2D>(editor.entity).is_none(), "adding a liquid also added physics components")?;
        ensure(text(&editor.tree(), "P2BuoyancyStatus") == "Liquid configured", "default liquid is not configured")?;
        editor.click("Menu_Component")?;
        editor.click("MenuSub_comp-physics-2d")?;
        ensure(find_rect(&editor.tree(), ADD).is_none(), "duplicate Add menu entry still clickable")?;
        editor.tap(KeyCode::Escape);
        if menu == "Menu_Component" { ensure(editor.state.undo(&mut editor.app).is_some(), "Add was not undoable")?; }
    }
    let entity = editor.entity;
    let mut messages = Vec::new();
    let mut check = |editor: &mut Editor, expected: &str, height: &str| -> Result<(), String> {
        let tree = editor.tree();
        let shown = text(&tree, "P2BuoyancyStatus");
        let found_height = text(&tree, "P2BuoyancyHeight");
        ensure(shown == expected && found_height == format!("Surface Y: {height}"), format!("expected {expected} / {height}; got {shown} / {found_height}"))?;
        messages.push(json!({"status": shown, "height": found_height}));
        Ok(())
    };
    editor.app.world.entity_mut(entity).remove::<WorldTransform>();
    check(&mut editor, "Liquid transform is unavailable", "—")?;
    editor.app.world.entity_mut(entity).insert((WorldTransform::default(), ParentEntity(Entity::PLACEHOLDER)));
    check(&mut editor, "Liquid transform is unavailable", "—")?;
    let parent = editor.app.world.spawn((LocalTransform::default(), SceneActive(false))).id();
    editor.app.world.entity_mut(entity).insert(ParentEntity(parent));
    editor.seed(BuoyancyEffector2D { enabled: false, ..Default::default() });
    check(&mut editor, "Object or parent is inactive", "0 m")?;
    editor.app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    editor.app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = f32::INFINITY;
    check(&mut editor, "Liquid height is invalid", "—")?;
    editor.app.world.get_mut::<LocalTransform>(entity).unwrap().translation = [0.0, f32::MAX, 0.0];
    editor.seed(BuoyancyEffector2D { surface_offset: f32::MAX, ..Default::default() });
    check(&mut editor, "Liquid height is invalid", "—")?;
    editor.app.world.get_mut::<LocalTransform>(entity).unwrap().translation = [0.0; 3];
    editor.seed(BuoyancyEffector2D::default());
    for (kind, enabled) in [(BodyKind::Dynamic, true), (BodyKind::KinematicPosition, true), (BodyKind::Fixed, false), (BodyKind::Fixed, true)] {
        editor.app.world.entity_mut(entity).insert(RigidBody2D { kind, enabled, ..Default::default() });
        check(&mut editor, if kind == BodyKind::Fixed && enabled { "Liquid configured" } else { "Liquid requires an enabled Fixed body or no body" }, "0 m")?;
    }
    editor.app.world.entity_mut(entity).remove::<RigidBody2D>();
    editor.seed(BuoyancyEffector2D { enabled: false, ..Default::default() });
    check(&mut editor, "Buoyancy effector is disabled", "0 m")?;
    editor.seed(BuoyancyEffector2D { affected_layers: 0, ..Default::default() });
    check(&mut editor, "No affected layers selected", "0 m")?;
    let no_effect = BuoyancyEffector2D { density: 0.0, linear_drag: 0.0, angular_drag: 0.0, ..Default::default() };
    editor.seed(no_effect);
    check(&mut editor, "Density and both drag rates are 0", "0 m")?;
    editor.seed(BuoyancyEffector2D { linear_drag: 1.0, ..no_effect });
    for enabled in [true, false] {
        editor.app.world.entity_mut(entity).insert(Collider2D { enabled, ..Default::default() });
        check(&mut editor, "Liquid configured", "0 m")?;
    }
    Ok(json!({"entry_points": ["Component", "Add Component"], "statuses": messages}))
}

fn author_transactions() -> Result<Value, String> {
    let mut editor = Editor::new();
    ensure(super::command(ADD, &mut editor.state, &mut editor.app), "Add command did not route")?;
    let defaults = BuoyancyEffector2D::default();
    let mut expected = vec![None, Some(defaults)];
    editor.draft(OFFSET, "-0.5")?;
    ensure(text(&editor.tree(), "P2BuoyancyHeight") == "Surface Y: 0 m", "draft moved the liquid height")?;
    editor.tap(KeyCode::Enter);
    ensure(text(&editor.tree(), "P2BuoyancyHeight") == "Surface Y: -0.5 m", "commit did not update the liquid height")?;
    let offset = BuoyancyEffector2D { surface_offset: -0.5, ..defaults };
    expected.push(Some(offset));
    let density = BuoyancyEffector2D { density: 2.0, ..offset };
    let linear = BuoyancyEffector2D { linear_drag: 4.0, ..density };
    let angular = BuoyancyEffector2D { angular_drag: 8.0, ..linear };
    for (control, value, after) in [(DENSITY, "2", density), (LINEAR, "4", linear), (ANGULAR, "8", angular)] {
        editor.set_number(control, value)?;
        ensure(editor.value() == Some(after), format!("{control} did not commit"))?;
        expected.push(Some(after));
    }
    editor.focus(MASK)?;
    editor.tap(KeyCode::Enter);
    editor.select_layer_31();
    for _ in 0..2 { editor.tap(KeyCode::Tab); }
    editor.tap(KeyCode::Enter);
    let layers = BuoyancyEffector2D { affected_layers: 1 << 31, ..angular };
    expected.push(Some(layers));
    editor.focus(ENABLE)?;
    editor.tap(KeyCode::Space);
    expected.push(Some(BuoyancyEffector2D { enabled: false, ..layers }));
    editor.focus(MENU)?;
    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::ArrowDown);
    editor.tap(KeyCode::Enter);
    editor.focused(ADD_COMPONENT)?;
    expected.push(None);
    ensure(editor.value().is_none() && editor.history() == 8, "the authoring sequence did not make eight edits")?;
    for value in expected[..expected.len() - 1].iter().rev() {
        ensure(editor.state.undo(&mut editor.app).is_some() && editor.value() == *value, "Undo restored the wrong buoyancy author data")?;
    }
    for value in expected.iter().skip(1) {
        ensure(editor.state.redo(&mut editor.app).is_some() && editor.value() == *value, "Redo restored the wrong buoyancy author data")?;
    }
    ensure(editor.state.undo(&mut editor.app).is_some(), "Undo Remove failed")?;
    let before = editor.history();
    editor.draft(OFFSET, "1.25")?;
    editor.tap(KeyCode::Escape);
    ensure(editor.value() == expected[expected.len() - 2] && editor.history() == before
        && text(&editor.tree(), "P2BuoyancyHeight") == "Surface Y: -0.5 m", "Escape committed the offset draft")?;
    for value in ["", "NaN", "inf", "1e100", "1e-100"] {
        editor.set_number(OFFSET, value)?;
        ensure(editor.state.focused_input == FocusedInput::InspectorCanvas && text(&editor.tree(), "P2BuoyancyOffsetRowError") == "Enter a finite number", format!("invalid value {value:?} escaped validation"))?;
        editor.tap(KeyCode::Escape);
    }
    editor.set_number(OFFSET, "NaN")?;
    editor.tap(KeyCode::Tab);
    ensure(editor.value().is_some_and(|value| value.surface_offset == -0.5) && editor.state.numeric_field.as_deref() == Some("P2_BuoyancyDensity_0"), "invalid blur did not restore the offset and advance focus")?;
    editor.tap(KeyCode::Escape);
    editor.focus(MASK)?;
    editor.tap(KeyCode::Enter);
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    editor.tap(KeyCode::Enter);
    ensure(editor.history() == before, "invalid or unchanged values created history")?;
    for control in [DENSITY, LINEAR, ANGULAR] {
        let before = editor.history();
        editor.set_number(control, "-2")?;
        ensure(text(&editor.tree(), &format!("P2{}RowFeedback", control.trim_start_matches("CanvasEdit_P2_").trim_end_matches("_0"))) == "Value set to 0", format!("{control} did not show clamp feedback"))?;
        ensure(editor.history() == before + 1, format!("{control} did not clamp in one transaction"))?;
        editor.set_number(control, "-2")?;
        editor.set_number(control, "-0")?;
        ensure(editor.history() == before + 1, format!("{control} created a transaction with no change"))?;
    }
    let after = editor.value().ok_or("liquid is missing after validation")?;
    ensure([after.density.to_bits(), after.linear_drag.to_bits(), after.angular_drag.to_bits()] == [0; 3], "normalization did not store positive zero")?;
    Ok(json!({"undo_redo_states": expected, "committed_sequence": 8, "validation_history": editor.history(), "final_value": after}))
}
