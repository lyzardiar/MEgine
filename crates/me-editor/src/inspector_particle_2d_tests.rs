use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::TransactionLog;
use winit::event::{ElementState, MouseButton};

#[path = "inspector_particle_2d_trails_tests.rs"]
mod trail_tests;
#[cfg(test)]
#[path = "inspector_particle_terminal_tests.rs"]
mod terminal_tests;

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
}

impl Editor {
    fn new() -> Self { Self::with_state(EditorState::default()) }

    fn with_state(mut state: EditorState) -> Self {
        let mut app = crate::build_editor_app(true);
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, controls: EditorInputController::default() }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 900.0)
    }

    fn click(&mut self, name: &str) {
        let mut tree = self.tree();
        let mut rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        if let Some(body) = find_rect(&tree, "InspectorBody")
            && crate::controls_ctx::region_at(&tree, rect.x + rect.width * 0.5, body.y + 2.0, &["InspectorBody"]).is_some()
            && !name.starts_with("CanvasPick_") && !name.starts_with("Particle2DCurve") && !name.starts_with("Particle2DField_key.")
            && (rect.y < body.y || rect.y + rect.height > body.y + body.height) {
            self.state.insp_scroll = (self.state.insp_scroll + rect.y - body.y - body.height * 0.5).max(0.0);
            tree = self.tree();
            rect = find_rect(&tree, name).unwrap();
        }
        let position = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, position[0], position[1]), name, "{name} at {rect:?}");
        self.pointer(&tree, position, ElementState::Pressed);
        self.pointer(&tree, position, ElementState::Released);
    }

    fn pointer(&mut self, tree: &UiTree, [x, y]: [f32; 2], event: ElementState) {
        self.controls.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.controls.handle_mouse_button(MouseButton::Left, event, tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        self.controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }

    fn type_field(&mut self, field: &str, value: &str) {
        self.click(&format!("{}{field}", fields::PREFIX));
        self.controls.handle_ime_commit(value, &mut self.state);
    }

    fn input(&mut self, field: &str, value: &str) {
        self.type_field(field, value);
        self.key(KeyCode::Enter);
    }

    fn attach_fixture(&mut self, value: ParticleSystem2D) -> Entity {
        let entity = self.state.selected.unwrap();
        self.app.world.entity_mut(entity).insert(value);
        entity
    }

    fn settings(&self) -> &ParticleSystem2D { authored(&self.state, &self.app).unwrap() }
    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn assert_issue(&self, field: &str) { assert_eq!(self.state.particle_inspector.issue.as_ref().unwrap().field, field); }
}

const LOOP_START: &str = "Particle2DField_ring_buffer.start";
const LOOP_END: &str = "Particle2DField_ring_buffer.end";

#[test]
fn particle_ring_buffer_inspector_layout_and_keyboard() {
    let mut editor = Editor::new();
    let emitter = editor.attach_fixture(ParticleSystem2D::default());
    for width in [360.0, 200.0] {
        let tree = |editor: &mut Editor| {
            let mut tree = UiTree::new();
            let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(680.0), ..Default::default() });
            let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(680.0), clip_children: true, ..Default::default() });
            tree.add_child(root, body);
            build(&mut tree, &editor.app, &editor.state, body, emitter, width);
            tree.set_root(root);
            tree.compute_layout(width, 680.0);
            crate::menus::attach_active_popover(&mut tree, root, &mut editor.app, &editor.state, width, 680.0);
            tree.compute_layout(width, 680.0);
            register_focus(&mut tree, &editor.state);
            tree
        };
        let current = tree(&mut editor);
        assert!(find_rect(&current, LOOP_START).is_none());
        let mode = find_rect(&current, RING_MODE).unwrap();
        editor.pointer(&current, [mode.x + mode.width * 0.5, mode.y + mode.height * 0.5], ElementState::Pressed);
        let current = tree(&mut editor);
        for index in 0..3 {
            let id = format!("CanvasPick_{RING_MODE}_{index}");
            let rect = find_rect(&current, &id).unwrap();
            assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= width);
            assert_eq!(hover_name(&current, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
        }
        editor.key(KeyCode::Escape);
        editor.key(KeyCode::Space);
        editor.key(KeyCode::ArrowUp);
        editor.key(KeyCode::Enter);
        assert_eq!(editor.settings().ring_buffer, ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 });
        let current = tree(&mut editor);
        let [start, end, space] = [LOOP_START, LOOP_END, "Particle2DSpace"].map(|id| find_rect(&current, id).unwrap());
        assert_eq!(start.y == end.y, width >= 260.0);
        assert!(end.y + end.height <= space.y);
        for (rect, id) in [(start, LOOP_START), (end, LOOP_END), (space, "Particle2DSpace")] {
            assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= width);
            assert_eq!(hover_name(&current, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
        }
        editor.key(KeyCode::Tab);
        assert_eq!(fields::current(&editor.state), Some(fields::LOOP_RANGE[0]));
        editor.key(KeyCode::Tab);
        assert_eq!(fields::current(&editor.state), Some(fields::LOOP_RANGE[1]));
        editor.controls.modifiers = winit::keyboard::ModifiersState::SHIFT;
        editor.key(KeyCode::Tab);
        editor.controls.modifiers = winit::keyboard::ModifiersState::empty();
        assert_eq!(fields::current(&editor.state), Some(fields::LOOP_RANGE[0]));
        assert!(editor.state.undo(&mut editor.app).is_some());
        assert_eq!(editor.settings().ring_buffer, ParticleRingBuffer2D::Disabled);
        assert_eq!(editor.state.particle_inspector.focus.as_deref(), Some(RING_MODE));
    }
}

#[test]
fn particle_ring_buffer_inspector_range_history_and_repair() {
    let mut editor = Editor::new();
    editor.attach_fixture(ParticleSystem2D::default());
    editor.click(RING_MODE);
    editor.click(&format!("CanvasPick_{RING_MODE}_2"));
    editor.type_field(fields::LOOP_RANGE[0], ".25");
    editor.type_field(fields::LOOP_RANGE[1], ".75");
    editor.key(KeyCode::Enter);
    let quarter = ParticleRingBuffer2D::LoopUntilReplaced { start: 0.25, end: 0.75 };
    assert_eq!(editor.settings().ring_buffer, quarter);
    assert_eq!(editor.history(), (2, 0));
    for (index, (start, end, invalid)) in [
        ("", ".75", [true, false]), ("abc", ".75", [true, false]), ("NaN", ".75", [true, false]),
        ("0", "inf", [false, true]), ("-.1", ".75", [true, false]), (".25", "1.1", [false, true]),
        (".5", ".5", [true, true]), (".8", ".2", [true, true]),
    ].into_iter().enumerate() {
        editor.state.scene_dirty = false;
        if start.is_empty() { editor.click(LOOP_START); editor.key(KeyCode::Backspace); }
        else { editor.type_field(fields::LOOP_RANGE[0], start); }
        editor.type_field(fields::LOOP_RANGE[1], end);
        if index % 2 == 0 && start != ".5" {
            editor.key(KeyCode::Enter);
            assert_eq!(fields::current(&editor.state), Some(fields::LOOP_RANGE[1]));
        } else {
            editor.key(KeyCode::Tab);
            assert!(fields::current(&editor.state).is_none());
            assert_eq!(editor.state.particle_inspector.focus.as_deref(), Some("Particle2DSpace"));
            assert_eq!(fields::display(&editor.state, fields::LOOP_RANGE[0], ".25"), start);
        }
        assert_eq!(editor.state.particle_inspector.loop_draft.invalid, invalid);
        assert_eq!(editor.settings().ring_buffer, quarter);
        assert_eq!(editor.history(), (2, 0));
        assert!(!editor.state.scene_dirty);
        assert!(find_rect(&editor.tree(), "Particle2D::note-loop-range-error::line-0").is_some());
        editor.key(KeyCode::Escape);
        assert_eq!(editor.state.particle_inspector.loop_draft.invalid, [false; 2]);
        assert_eq!(fields::display(&editor.state, fields::LOOP_RANGE[0], "0.25"), "0.25");
        assert_eq!(fields::display(&editor.state, fields::LOOP_RANGE[1], "0.75"), "0.75");
        assert!(find_rect(&editor.tree(), "Particle2D::note-loop-range-error::line-0").is_none());
        assert_eq!(editor.history(), (2, 0));
        assert!(!editor.state.scene_dirty);
    }
    editor.type_field(fields::LOOP_RANGE[0], ".8");
    editor.key(KeyCode::Tab);
    assert_eq!(editor.settings().ring_buffer, quarter);
    editor.controls.handle_ime_commit("9e-1", &mut editor.state);
    editor.key(KeyCode::Enter);
    assert_eq!(editor.settings().ring_buffer, ParticleRingBuffer2D::LoopUntilReplaced { start: 0.8, end: 0.9 });
    assert_eq!(editor.history(), (3, 0));
    editor.type_field(fields::LOOP_RANGE[0], "0");
    editor.type_field(fields::LOOP_RANGE[1], "1");
    editor.key(KeyCode::Enter);
    let default_loop = ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 };
    assert_eq!(editor.settings().ring_buffer, default_loop);
    assert_eq!(editor.history(), (4, 0));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.click(RING_MODE);
    editor.click(&format!("CanvasPick_{RING_MODE}_1"));
    assert!(find_rect(&editor.tree(), LOOP_START).is_none());
    for (label, value) in [("Change Particle Ring Buffer Mode", quarter), ("Edit Particle Loop Range", default_loop), ("Change Particle Ring Buffer Mode", ParticleRingBuffer2D::Disabled)] {
        assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some(label));
        assert_eq!(editor.settings().ring_buffer, value);
    }
    for value in [default_loop, quarter, ParticleRingBuffer2D::PauseUntilReplaced] {
        assert!(editor.state.redo(&mut editor.app).is_some());
        assert_eq!(editor.settings().ring_buffer, value);
    }
    editor.click(RING_MODE);
    editor.click(&format!("CanvasPick_{RING_MODE}_2"));
    assert_eq!(editor.settings().ring_buffer, default_loop);
    let before = editor.history();
    editor.click(RING_MODE);
    editor.click(&format!("CanvasPick_{RING_MODE}_2"));
    assert_eq!(editor.history(), before);

    let entity = editor.state.selected.unwrap();
    editor.app.world.get_mut::<ParticleSystem2D>(entity).unwrap().ring_buffer = ParticleRingBuffer2D::LoopUntilReplaced { start: 0.8, end: 0.2 };
    editor.click("Particle2DRepair");
    editor.type_field(fields::LOOP_RANGE[0], "0");
    editor.type_field(fields::LOOP_RANGE[1], "1");
    editor.click("Particle2DRepairApply");
    assert_eq!(editor.settings().ring_buffer, default_loop);
    assert_eq!(editor.history().0, before.0 + 1);
}

#[test]
fn particle_2d_inspector_menu_creation_attachment_reset_and_remove() {
    let mut editor = Editor::new();
    let camera = editor.state.selected.unwrap();
    editor.state.select_entity(None, &editor.app);
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-effects");
    assert!(editor.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Select a GameObject")));
    editor.state.close_menus();
    editor.state.scene_is_2d = false;
    editor.state.cam_target = me_base::Vec3::new(2.0, 3.0, 7.0);
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    editor.click(particle_2d_ops::CREATE);
    let emitter = editor.state.selected.unwrap();
    assert_ne!(emitter, camera);
    assert!(editor.state.scene_is_2d);
    assert_eq!(editor.state.viewport_tab, crate::state::ViewportTab::Scene);
    assert_eq!(editor.app.world.get::<me_ecs::LocalTransform>(emitter).unwrap().translation, [2.0, 3.0, 0.0]);
    assert_eq!(*editor.settings(), ParticleSystem2D::default());
    assert_eq!(editor.history(), (1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get_entity(emitter).is_err());
    editor.state.redo(&mut editor.app).unwrap();
    let mut particles = editor.app.world.query::<&ParticleSystem2D>();
    assert_eq!(particles.single(&editor.app.world).unwrap(), &ParticleSystem2D::default());

    editor.state.select_entity(Some(camera), &editor.app);
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-effects");
    editor.click(particle_2d_ops::ATTACH);
    assert_eq!(*editor.settings(), ParticleSystem2D::default());
    assert_eq!(editor.history(), (2, 0));
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-effects");
    assert!(editor.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Already added")));
    assert_eq!(editor.history(), (2, 0));
    editor.state.close_menus();

    editor.input("duration", "2.75");
    editor.click(MENU);
    editor.click("Particle2DReset");
    assert_eq!(*editor.settings(), ParticleSystem2D::default());
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().duration, 2.75);

    editor.click(MENU);
    editor.click("Particle2DRemove");
    assert!(authored(&editor.state, &editor.app).is_none());
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-effects");
    editor.click("InspAddParticle2D");
    assert_eq!(*editor.settings(), ParticleSystem2D::default());
    editor.state.undo(&mut editor.app).unwrap();
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().duration, 2.75);
}

#[test]
fn particle_2d_inspector_numeric_groups_validate_and_repair_in_one_transaction() {
    let mut editor = Editor::new();
    let original = ParticleSystem2D { duration: 0.1, rate_per_second: 30.0,
        bursts: vec![ParticleBurst::default(), ParticleBurst { time_seconds: 1.0 / 30.0, count: 3 }], ..Default::default() };
    let emitter = editor.attach_fixture(original.clone());
    editor.input("duration", "0.03");
    editor.assert_issue("bursts[1].time_seconds");
    assert_eq!(fields::current(&editor.state), Some("duration"));
    editor.key(KeyCode::Escape);
    editor.input("rate_per_second", "-1");
    editor.assert_issue("rate_per_second");
    editor.click("Particle2DFoldAppearance");
    assert!(fields::current(&editor.state).is_none());
    assert!(editor.state.status_message.contains("restored committed values"));
    editor.input("lifetime[0]", "2");
    editor.assert_issue("lifetime[1]");
    editor.key(KeyCode::Escape);
    editor.input("duration", "NaN");
    editor.assert_issue("duration");
    editor.key(KeyCode::Escape);
    editor.input("duration", "0.1");
    assert_eq!(editor.history(), (0, 0));
    assert!(!editor.state.scene_dirty);
    assert_eq!(*editor.settings(), original);

    editor.type_field("lifetime[0]", "2");
    editor.type_field("lifetime[1]", "3");
    assert_eq!(editor.settings().lifetime, [1.0; 2]);
    editor.key(KeyCode::Enter);
    assert_eq!(editor.settings().lifetime, [2.0, 3.0]);
    assert_eq!(editor.history(), (1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(*editor.settings(), original);

    editor.click("Particle2DFoldShape");
    editor.click("Particle2DShape");
    editor.click("CanvasPick_Particle2DShape_1");
    assert_eq!(editor.settings().shape, ParticleShape::Box { half_extents: [0.5; 2] });
    editor.click("Particle2DShape");
    editor.click("CanvasPick_Particle2DShape_2");
    editor.type_field("shape.inner_radius", "1");
    editor.type_field("shape.radius", "0.5");
    editor.key(KeyCode::Enter);
    editor.assert_issue("shape.inner_radius");
    assert_eq!(editor.settings().shape, ParticleShape::Disk { inner_radius: 0.0, radius: 0.5 });
    editor.key(KeyCode::Escape);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().shape, ParticleShape::Box { half_extents: [0.5; 2] });

    let invalid = ParticleSystem2D { duration: 0.0, rate_per_second: 100_001.0, ..original.clone() };
    editor.app.world.entity_mut(emitter).insert(invalid.clone());
    report_invalid(&mut editor.state, &editor.app);
    report_invalid(&mut editor.state, &editor.app);
    assert_eq!(editor.state.console_logs.iter().filter(|entry| entry.message.contains("Invalid particle settings")).count(), 1);
    editor.state.scene_dirty = false;
    let history = editor.history().0;
    editor.click("Particle2DRepair");
    editor.input("duration", "0.1");
    editor.click("Particle2DRepairApply");
    editor.assert_issue("rate_per_second");
    assert_eq!(*editor.settings(), invalid);
    assert!(!editor.state.scene_dirty);
    editor.input("rate_per_second", "30");
    editor.click("Particle2DRepairApply");
    assert_eq!(*editor.settings(), original);
    assert_eq!(editor.history().0, history + 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(*editor.settings(), invalid);
}

#[test]
fn particle_2d_inspector_curve_and_gradient_drafts_apply_cancel_and_validate_keys() {
    let mut editor = Editor::new();
    let mut original = ParticleSystem2D::default();
    original.size_curve[1].value = 0.0;
    editor.attach_fixture(original.clone());
    editor.click("Particle2DFoldAppearance");
    editor.click("Particle2DSizeCurve");
    editor.click("Particle2DCurveInsert");
    let tree = editor.tree();
    let plot = find_rect(&tree, curve::PLOT).unwrap();
    let point = [plot.x + plot.width * 0.5, plot.y + plot.height * 0.5];
    editor.pointer(&tree, point, ElementState::Pressed);
    editor.pointer(&tree, point, ElementState::Released);
    let curve = editor.state.particle_inspector.curve.as_ref().unwrap();
    assert_eq!(curve.read("key.t").as_deref().unwrap().parse::<f32>().unwrap(), 0.5);
    assert_eq!(curve.read("key.multiplier").as_deref(), Some("0.5"));
    editor.input("key.t", "1");
    editor.assert_issue("key.t");
    editor.key(KeyCode::Escape);
    editor.input("key.multiplier", "17");
    editor.assert_issue("key.multiplier");
    editor.key(KeyCode::Escape);
    editor.input("key.multiplier", "0.75");
    assert_eq!(*editor.settings(), original);
    assert_eq!(editor.history(), (0, 0));
    editor.click("Particle2DCurveApply");
    assert_eq!(editor.settings().size_curve[1], me_vfx::ParticleSizeKey { t: 0.5, value: 0.75 });
    assert_eq!(editor.history(), (1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(*editor.settings(), original);

    editor.click("Particle2DColorCurve");
    editor.click(GRADIENT);
    editor.click("ColorSwatch_5");
    assert_ne!(picker_color(&editor.state), [1.0; 4]);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.state.particle_inspector.curve.as_ref().unwrap().rgba().unwrap(), [1.0; 4]);
    editor.input("key.rgba[3]", "0.25");
    assert_eq!(editor.state.particle_inspector.curve.as_ref().unwrap().rgba().unwrap()[3], 0.25);
    editor.click("Particle2DCurveCancel");
    assert_eq!(*editor.settings(), original);
    assert_eq!(editor.history(), (0, 1));
    editor.click("Particle2DColorCurve");
    editor.input("key.rgba[3]", "0.25");
    editor.click("Particle2DCurveApply");
    assert_eq!(editor.settings().color_gradient[0].value[3], 0.25);
    assert_eq!(editor.history(), (1, 0));

    let mut draft = Curve::new(&original, false);
    assert!(draft.press(UiRect { x: 0.0, y: 0.0, width: 210.0, height: 116.0 }, [9.0, 101.0]).is_ok());
    assert!(draft.drag.is_some());
    draft.move_pointer([210.0, -10.0]);
    assert_eq!(draft.read("key.t").unwrap().parse::<f32>().unwrap(), 1.0_f32.next_down());
    assert_eq!(draft.read("key.multiplier").as_deref(), Some("16"));
    draft.delete_key();
    draft.delete_key();
    assert_eq!(draft.len(), 1);
    for i in 0..31 { draft.insert_key(i as f32 / 32.0).unwrap(); }
    assert_eq!(draft.len(), 32);
    assert!(draft.insert_key(0.97).is_err());
    assert!(draft.validate().is_ok());
}

#[test]
fn particle_2d_inspector_light_mode_is_one_transaction() {
    let mut editor = Editor::new();
    let unlit = ParticleSystem2D { sorting_layer: "Foreground".into(), order_in_layer: 12, blend_mode: ParticleBlendMode::Additive, ..Default::default() };
    editor.attach_fixture(unlit.clone());
    assert_eq!(unlit.light_mode, ParticleLightMode2D::Unlit);
    editor.click("Particle2DFoldRendering");
    editor.click(LIGHT_MODE_LIT);
    let lit = ParticleSystem2D { light_mode: ParticleLightMode2D::Lit, ..unlit.clone() };
    assert_eq!(editor.settings(), &lit);
    assert_eq!(editor.history(), (1, 0));
    editor.click(LIGHT_MODE_LIT);
    assert_eq!(editor.history(), (1, 0));

    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit Particle Light Mode"));
    assert_eq!(editor.settings(), &unlit);
    assert_eq!(editor.history(), (0, 1));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Edit Particle Light Mode"));
    assert_eq!(editor.settings(), &lit);
    editor.click(LIGHT_MODE_UNLIT);
    assert_eq!(editor.settings(), &unlit);
    assert_eq!(editor.history(), (2, 0));
}

#[test]
fn particle_2d_inspector_narrow_rows_tab_and_play_lock() {
    let mut editor = Editor::new();
    let emitter = editor.attach_fixture(ParticleSystem2D {
        bursts: vec![ParticleBurst::default()], shape: ParticleShape::Disk { inner_radius: 0.0, radius: 0.5 }, ..Default::default()
    });
    editor.state.particle_inspector.folds = [true; FOLDS.len()];
    editor.state.particle_inspector.issue = Some(Issue::new("bursts[0].time_seconds", "must be smaller than the configured particle emission duration"));
    for width in [200.0, 259.0, 260.0, 299.0, 300.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        build(&mut tree, &editor.app, &editor.state, root, emitter, width);
        tree.set_root(root);
        tree.compute_layout(width, 1400.0);
        let rect = |id| find_rect(&tree, id).unwrap();
        let header = rect("Particle2DFoldComponent");
        let title = tree.iter().filter_map(|(_, node)| {
            if !node.name.starts_with("Particle2DFoldComponent::lbl") { return None; }
            let WidgetKind::Label { text, font_size } = &node.kind else { return None; };
            assert!(crate::kit::measure(text, *font_size, node.style.font) <= node.computed_rect.width);
            assert!(node.computed_rect.y + node.computed_rect.height <= header.y + header.height);
            Some(text.as_str())
        }).collect::<Vec<_>>().join(" ");
        assert_eq!(title, "Particle System 2D");
        assert_eq!(rect("Particle2DField_duration").height, 24.0);
        let lit = rect(LIGHT_MODE_LIT);
        let unlit = rect(LIGHT_MODE_UNLIT);
        assert_eq!((lit.y, lit.height), (unlit.y, 24.0));
        assert!(lit.width > 25.0 && unlit.width > 25.0 && lit.x + lit.width <= unlit.x);
        let min = rect("Particle2DField_lifetime[0]");
        let max = rect("Particle2DField_lifetime[1]");
        assert_eq!(min.y != max.y, width < 260.0);
        assert_eq!(rect("Particle2DField_shape.inner_radius").y != rect("Particle2DField_shape.radius").y, width < 260.0);
        assert_eq!(rect("Particle2DField_bursts[0].time_seconds").y != rect("Particle2DField_bursts[0].count").y, width < 260.0);
        assert!(tree.iter().any(|(_, node)| node.name.contains("bursts[0].time_seconds-issue::line-1")));
        for (_, node) in tree.iter() {
            let bounds = node.computed_rect;
            assert!(bounds.x + bounds.width <= width + 0.5, "{} overflows {width}: {bounds:?}", node.name);
        }
    }

    editor.click("Particle2DColorCurve");
    let curve_tree = |state: &EditorState, height| {
        let mut tree = UiTree::new();
        let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(height), ..Default::default() });
        assert!(attach(&mut tree, root, state, [200.0, height]));
        tree.set_root(root);
        tree.compute_layout(200.0, height);
        register_focus(&mut tree, state);
        tree
    };
    let assert_hit = |tree: &UiTree, name| {
        let rect = find_rect(tree, name).unwrap();
        assert_eq!(hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), name);
    };
    let tree = curve_tree(&editor.state, 280.0);
    let viewport = find_rect(&tree, curve::SCROLL).unwrap();
    let cancel = find_rect(&tree, "Particle2DCurveCancel").unwrap();
    let apply = find_rect(&tree, "Particle2DCurveApply").unwrap();
    let right = |rect: UiRect| rect.x + rect.width;
    let bottom = |rect: UiRect| rect.y + rect.height;
    assert!(viewport.height > 0.0 && bottom(viewport) <= cancel.y && right(cancel) <= apply.x);
    let [next, insert, delete] = ["Particle2DCurveNext", "Particle2DCurveInsert", "Particle2DCurveDelete"].map(|name| find_rect(&tree, name).unwrap());
    assert!(bottom(next) <= insert.y && right(insert) <= delete.x && right(delete) <= right(viewport));
    let alpha = "Particle2DField_key.rgba[3]";
    assert!(find_rect(&tree, alpha).unwrap().y >= bottom(viewport));
    let wheel = |editor: &mut Editor, tree: &UiTree, lines| {
        editor.controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, lines), Some(tree), &mut editor.state, &mut editor.app);
    };
    editor.controls.handle_cursor_moved(viewport.x + 2.0, viewport.y + 2.0, Some(&tree), &mut editor.state, &mut editor.app);
    let outer_scroll = editor.state.insp_scroll;
    wheel(&mut editor, &tree, -100.0);
    assert_eq!(editor.state.insp_scroll, outer_scroll);
    let scrolled = curve_tree(&editor.state, 280.0);
    let max_scroll = editor.state.particle_inspector.scroll_max.get();
    assert!(max_scroll > 0.0);
    assert_eq!(editor.state.particle_inspector.curve.as_ref().unwrap().scroll, max_scroll);
    assert_hit(&scrolled, alpha);
    assert_eq!(find_rect(&scrolled, "Particle2DCurveCancel").unwrap(), cancel);
    assert_eq!(find_rect(&scrolled, "Particle2DCurveApply").unwrap(), apply);
    wheel(&mut editor, &scrolled, 100.0);
    let _ = curve_tree(&editor.state, 280.0);
    for name in [
        "Particle2DCurveApply", "Particle2DCurveClose", curve::PLOT, "Particle2DCurveNext", "Particle2DCurveInsert", "Particle2DCurveDelete",
        "Particle2DField_key.t", GRADIENT, "Particle2DField_key.rgba[0]", "Particle2DField_key.rgba[1]", "Particle2DField_key.rgba[2]", alpha,
        "Particle2DCurveCancel", "Particle2DCurveApply",
    ] {
        editor.key(KeyCode::Tab);
        assert_eq!(editor.state.particle_inspector.focus.as_deref(), Some(name),
            "curve traversal in {:?}, keyboard focus {:?}, stops {:?}",
            editor.state.focus_panel, editor.state.focused_input, editor.state.particle_inspector.order.borrow());
        let tree = curve_tree(&editor.state, 280.0);
        assert_hit(&tree, name);
        if let Some(field) = name.strip_prefix(fields::PREFIX) { assert_eq!(fields::current(&editor.state), Some(field)); }
    }
    assert!(editor.state.particle_inspector.curve.as_ref().unwrap().scroll > 0.0);
    editor.controls.modifiers = winit::keyboard::ModifiersState::SHIFT;
    for name in ["Particle2DCurveCancel", alpha] {
        editor.key(KeyCode::Tab);
        assert_eq!(editor.state.particle_inspector.focus.as_deref(), Some(name));
        assert_hit(&curve_tree(&editor.state, 280.0), name);
    }
    editor.controls.modifiers = winit::keyboard::ModifiersState::empty();
    editor.state.select_entity(None, &editor.app);
    assert!(editor.state.particle_inspector.curve.is_none());

    editor.state.select_entity(Some(emitter), &editor.app);
    editor.click("Particle2DSizeCurve");
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.particle_inspector.curve.is_none());
    editor.state.is_paused = true;
    let original = editor.settings().clone();
    handle("Particle2DRemove", &mut editor.state, &mut editor.app);
    handle("Particle2DLoop", &mut editor.state, &mut editor.app);
    assert_eq!(*editor.settings(), original);
    assert_eq!(editor.history(), (0, 0));
}

struct FlipbookProject(std::path::PathBuf);

impl Drop for FlipbookProject {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn flipbook_sprite() -> (Editor, std::path::PathBuf, FlipbookProject) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let name = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let sandbox = repo.join("tmp/docs-artifacts/subtask-45a662ac").join(name);
    let assets = sandbox.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let project = FlipbookProject(sandbox.clone());
    let from = repo.join("assets/tilemap-rule-tile/Textures/RuleSwatches.png");
    let path = assets.join("RuleSwatches.png");
    std::fs::copy(&from, &path).unwrap();
    std::fs::copy(me_asset::AssetMeta::sidecar_path(&from), me_asset::AssetMeta::sidecar_path(&path)).unwrap();
    (Editor::with_state(EditorState::for_project(sandbox, assets)), path, project)
}

#[test]
fn flipbook_project_fill_drop_reorder_and_recovery_are_atomic() {
    use flipbook_actions::{ADD, DROP};
    use me_vfx::FlipbookStartPhase2D::FixedFrame;

    let (mut editor, sprite, _project) = flipbook_sprite();
    let original = ParticleSystem2D { sprite_path: "assets/outer.png".into(), sprite_slice_id: 9, ..Default::default() };
    editor.attach_fixture(original.clone());
    editor.click("Particle2DFoldFlipbook");
    editor.click("Particle2DFlipbookEnabled");
    assert!(find_rect(&editor.tree(), "Particle2DFlipbookEmptyBanner").is_some());

    let at = editor.state.project_items().iter().position(|asset| asset.path == sprite).unwrap();
    let tree = editor.tree();
    let center = |id: &str| {
        let rect = find_rect(&tree, id).unwrap();
        let xy = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, xy[0], xy[1]), id);
        xy
    };
    let project_item = format!("ProjItem_{at}");
    let origin = center(&project_item);
    let drop = center(DROP);
    editor.pointer(&tree, origin, ElementState::Pressed);
    assert!(find_rect(&editor.tree(), DROP).is_some(), "drag press must preserve the particle Inspector");
    editor.controls.handle_cursor_moved(drop[0], drop[1], Some(&tree), &mut editor.state, &mut editor.app);
    assert!(matches!(editor.state.particle_inspector.flipbook.hover, Some((_, flipbook_actions::DropFeedback::Replace(6)))));
    editor.pointer(&tree, drop, ElementState::Released);

    let filled = editor.settings().clone();
    assert_eq!(sprite_ref(&filled), sprite_ref(&original));
    assert_eq!(filled.flipbook.frames.iter().map(|frame| frame.sprite_slice_id).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    assert_eq!(editor.history(), (2, 0));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Fill Particle Flipbook Slices"));
    let before_fill = editor.settings().clone();
    assert!(before_fill.flipbook.frames.is_empty());
    editor.state.show_activity_bar = false;
    let dock_width = 1600.0 - crate::dock_host::DOCK_SPLIT_PX;
    editor.state.dock.set_split_ratio("r", (dock_width - 199.5) / dock_width);
    editor.click("Particle2DFoldRendering");
    editor.click(&project_item);
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&sprite));
    assert_eq!(editor.state.focus_panel, FocusPanel::Inspector);
    let fill = "Particle2DFlipbookFillSelected";
    let tree = editor.tree();
    assert_eq!(find_rect(&tree, "InspectorBody").unwrap().width, 200.0);
    let rect = find_rect(&tree, fill).unwrap();
    assert_eq!((rect.width, rect.height), (184.0, 24.0));
    editor.key(KeyCode::Tab);
    assert_eq!(editor.state.particle_inspector.focus.as_deref(), Some(fill),
        "keyboard focus {:?}, stops {:?}", editor.state.focused_input, editor.state.particle_inspector.order.borrow());
    let tree = editor.tree();
    let rect = find_rect(&tree, fill).unwrap();
    assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), fill);
    assert_eq!(editor.settings(), &before_fill);
    assert_eq!(editor.history(), (1, 1));
    editor.key(KeyCode::Enter);
    assert_eq!(editor.settings(), &filled);
    assert_eq!(editor.history(), (2, 0));
    editor.key(KeyCode::Enter);
    assert_eq!(editor.history(), (2, 0));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Fill Particle Flipbook Slices"));
    assert_eq!(editor.settings(), &before_fill);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Fill Particle Flipbook Slices"));
    editor.click("Particle2DFlipbookDown_0");
    assert_eq!(editor.settings().flipbook.frames[0].sprite_slice_id, 2);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Reorder Particle Flipbook Frame"));
    assert_eq!(editor.settings(), &filled);
    editor.input(flipbook_actions::START, "5");
    let before_delete = editor.settings().clone();
    editor.click("Particle2DFlipbookDelete_5");
    assert_eq!(editor.settings().flipbook.start_phase, FixedFrame(4));
    assert!(editor.settings().validate().is_ok());
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Remove Particle Flipbook Frame"));
    assert_eq!(editor.settings(), &before_delete);
    editor.click("Particle2DFlipbookClearAll");
    assert!(editor.settings().flipbook.enabled && editor.settings().flipbook.frames.is_empty());
    assert_eq!(editor.settings().flipbook.start_phase, FixedFrame(0));
    assert!(find_rect(&editor.tree(), "Particle2DFlipbookEmptyBanner").is_some());
    let cleared = editor.history();
    editor.click(ADD);
    editor.key(KeyCode::Escape);
    assert!(editor.settings().flipbook.frames.is_empty());
    assert_eq!(editor.history(), cleared);
    editor.click(ADD);
    let i = editor.state.asset_index.iter().position(|asset| asset.path == sprite).unwrap();
    editor.click(&format!("CanvasPick_{ADD}_{i}-4"));
    assert_eq!(editor.settings().flipbook.frames[0].sprite_slice_id, 4);
    assert_eq!(editor.history(), (cleared.0 + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    editor.click("Particle2DFlipbookAddEmpty");
    assert!(editor.settings().flipbook.frames[0].is_empty());
    assert!(find_rect(&editor.tree(), "Particle2DFlipbookMissingCard").is_none());
    editor.click("Particle2DFlipbookClearAll");
    editor.click("Particle2DFlipbookDisableBtn");
    assert!(!editor.settings().flipbook.enabled);
    assert_eq!(sprite_ref(editor.settings()), sprite_ref(&original));
}

#[test]
fn flipbook_fill_button_sorts_before_truncating_and_keeps_paging_local() {
    let (mut editor, source, _project) = flipbook_sprite();
    let mut meta = crate::canvas_preview::asset_meta(&source).unwrap();
    let slice = meta.sprite.slices[0].clone();
    meta.sprite.slices = (1..=66).rev().map(|id| me_asset::SpriteSlice { id, name: format!("Frame {id}"), ..slice.clone() }).collect();
    meta.sprite.next_slice_id = 67;
    meta.write(&source).unwrap();
    editor.attach_fixture(ParticleSystem2D::default());
    editor.click("Particle2DFoldFlipbook");
    editor.click("Particle2DFlipbookEnabled");
    let i = editor.state.project_items().iter().position(|asset| asset.path == source).unwrap();
    editor.click(&format!("ProjItem_{i}"));
    let before = editor.history().0;
    editor.click("Particle2DFlipbookFillSelected");
    assert!(editor.settings().flipbook.frames.iter().map(|frame| frame.sprite_slice_id).eq(1..=64));
    assert_eq!(editor.history(), (before + 1, 0));
    assert_eq!(editor.state.status_message, "Truncated to max 64 flipbook frames");
    for _ in 0..7 { editor.click("Particle2DFlipbookPageNext"); }
    assert!(find_rect(&editor.tree(), "Particle2DFlipbookRow_63").is_some());
    assert_eq!(editor.history(), (before + 1, 0));
    editor.click("Particle2DFlipbookFillSelected");
    assert_eq!(editor.history(), (before + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.settings().flipbook.frames.is_empty());
}

#[test]
fn flipbook_repair_and_numeric_scrub_cancel_use_the_edit_draft() {
    use me_vfx::ParticleFlipbookMode2D as Mode;
    let mut editor = Editor::new();
    let mut original = ParticleSystem2D::default();
    original.flipbook.mode = Mode::FixedFps { fps: 300.0 };
    editor.attach_fixture(original.clone());
    editor.click("Particle2DRepair");
    editor.click("Particle2DFoldFlipbook");
    editor.input(flipbook_actions::FPS, "30");
    assert_eq!(editor.history(), (0, 0));
    editor.click("Particle2DRepairApply");
    assert_eq!(editor.history(), (1, 0));
    assert_eq!(editor.settings().flipbook.mode, Mode::FixedFps { fps: 30.0 });

    editor.click("Particle2DFlipbookEnabled");
    let baseline = editor.history();
    let tree = editor.tree();
    let rect = find_rect(&tree, "Particle2DField_flipbook.mode.fps").unwrap();
    let start = [rect.x + 16.0, rect.y + rect.height / 2.0];
    let end = [start[0] + 20.0, start[1]];
    editor.pointer(&tree, start, ElementState::Pressed);
    editor.controls.handle_cursor_moved(end[0], end[1], Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.numeric_draft, "35");
    editor.key(KeyCode::Escape);
    editor.pointer(&tree, end, ElementState::Released);
    assert_eq!(editor.history(), baseline);
    assert_eq!(editor.settings().flipbook.mode, Mode::FixedFps { fps: 30.0 });
    editor.pointer(&tree, start, ElementState::Pressed);
    editor.pointer(&tree, end, ElementState::Released);
    assert_eq!(editor.history(), (baseline.0 + 1, 0));
    assert_eq!(editor.settings().flipbook.mode, Mode::FixedFps { fps: 35.0 });
}

#[test]
fn flipbook_static_geometry_hits_and_rebind_preserves_a_missing_reference() {
    use me_vfx::{FlipbookStartPhase2D::FixedFrame, ParticleFlipbookFrame2D};
    let (mut editor, source, _project) = flipbook_sprite();
    editor.state.selected_asset = Some(source.clone());
    let meta = crate::canvas_preview::asset_meta(&source).unwrap();
    let frame = ParticleFlipbookFrame2D { sprite_guid: Some(meta.guid), sprite_path: editor.state.rel_path(&source), sprite_slice_id: 1 };
    let missing = ParticleFlipbookFrame2D { sprite_slice_id: 999, ..frame.clone() };
    let mut value = ParticleSystem2D::default();
    value.flipbook.enabled = true;
    value.flipbook.frames = vec![frame.clone(); 10];
    value.flipbook.frames[1] = missing.clone();
    value.flipbook.frames[2] = ParticleFlipbookFrame2D::default();
    value.flipbook.start_phase = FixedFrame(0);
    let entity = editor.attach_fixture(value.clone());
    let flipbook = FOLDS.iter().position(|&fold| fold == "Flipbook").unwrap();
    editor.state.particle_inspector.folds[flipbook] = true;
    let mut captured = me_scene::capture_scene_snapshot(&mut editor.app.world, "Prefab fixture");
    let source_record = captured.entities.iter_mut().find(|record| record.particle_system_2d.is_some()).unwrap();
    source_record.particle_system_2d.as_mut().unwrap().flipbook = Default::default();
    let source_id = source_record.stable_id;
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::format::SCENE_SCHEMA_VERSION, name: captured.name, entities: captured.entities };
    let fields = prefab.particle_overrides(source_id, &value).unwrap();
    assert_eq!(fields, [me_scene::PrefabParticleField::Flipbook]);
    editor.state.particle_inspector.prefab.register(&source, &prefab, &[(source_id, entity)].into_iter().collect());
    editor.state.particle_inspector.focus = Some("Particle2DFlipbookDown_0".into());

    for width in [200.0, 260.0, 360.0, 550.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        tree.set_root(root);
        build(&mut tree, &editor.app, &editor.state, root, entity, width);
        tree.compute_layout(width, 1800.0);
        register_focus(&mut tree, &editor.state);
        let rect = |id| find_rect(&tree, id).unwrap();
        assert!(find_rect(&tree, "Particle2DFlipbookRow_8").is_none());
        assert_eq!(rect("Particle2DFlipbookRow_0::thumbnail").width, 20.0);
        assert_eq!(rect("Particle2DFoldFlipbook::override").width, 3.0);
        if width == 200.0 {
            assert_eq!(rect("Particle2DFlipbookRow_0").width, 184.0);
            assert_eq!(rect("Particle2DFlipbookRow_0::top").width, 176.0);
            assert_eq!(rect("Particle2DFlipbookFrame_0").width, 124.0);
            assert_eq!(rect("Particle2DFlipbookRebind_1").width, 172.0);
            assert_eq!(rect("Particle2DFlipbookRebind_1").height, 24.0);
            let down = rect("Particle2DFlipbookDown_0");
            assert_eq!([down.width, down.height], [22.0, 20.0]);
            assert_eq!(rect("Particle2DFlipbookPing_0").x - down.x - down.width, 2.0);
        }
        for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("Particle2DFlipbook") || node.name == "Particle2DFoldFlipbook::override") {
            let bounds = node.computed_rect;
            assert!(bounds.x + bounds.width <= width + 0.01, "{} overflows {width}: {bounds:?}", node.name);
            if matches!(node.kind, WidgetKind::Button { .. }) {
                assert_eq!(hover_name(&tree, bounds.x + bounds.width / 2.0, bounds.y + bounds.height / 2.0), node.name);
                assert!(node.children.iter().all(|&child| tree.get(child).unwrap().name.contains("::")));
            }
            if node.name.contains("thumbnail") || node.name.contains("::stripe") || node.name.ends_with("Line") || node.name.ends_with("::override") {
                assert_eq!(node.style.corner_radius, 0.0, "{}", node.name);
            }
            if node.name == "Particle2DFlipbookFrame_2::lbl" {
                assert_eq!(node.style.text_color, crate::theme_ext::hex(0x9DA5B4));
            }
            if node.name == "Particle2DFoldFlipbook::override" {
                assert_eq!(node.style.fill_color, crate::theme_ext::hex(0x4CA6FF));
            }
            if node.name == "Particle2DFlipbookDown_0" {
                assert_eq!((node.style.border_width, node.style.border_color), (1.0, pk::PINK));
            }
        }
    }

    editor.click("Particle2DFlipbookPageNext");
    assert!(find_rect(&editor.tree(), "Particle2DFlipbookRow_8").is_some());
    assert_eq!(editor.history(), (0, 0));
    editor.click("Particle2DFlipbookRebind_1");
    let i = editor.state.asset_index.iter().position(|asset| asset.path == source).unwrap();
    editor.click(&format!("CanvasPick_Particle2DFlipbookRebind_1_{i}-1"));
    assert_eq!(editor.settings().flipbook.frames[1], frame);
    assert_eq!(editor.history(), (1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().flipbook.frames[1], missing);
    editor.click("Particle2DFlipbookSetEmpty_1");
    assert!(editor.settings().flipbook.frames[1].is_empty());
}
#[path = "inspector_particle_2d_collision_tests.rs"] mod collision_tests;
#[path = "inspector_particle_2d_sub_emitter_tests.rs"] mod sub_emitter_tests;

#[test]
fn prewarm_inspector_undo_preserves_disabled_value_and_ignores_input() {
    let mut editor = Editor::new();
    let emitter = editor.attach_fixture(ParticleSystem2D::default());
    editor.click("Particle2DPrewarm");
    assert!(editor.settings().prewarm);
    assert_eq!(editor.history(), (1, 0));
    editor.click("Particle2DLoop");
    assert!(editor.settings().prewarm && !editor.settings().looping);
    // Disabled checks are transparent. Exercise a real click through the visible
    // check and a stale command, neither of which may edit the saved value.
    let tree = editor.tree();
    let rect = find_rect(&tree, "Particle2DPrewarm").unwrap();
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&tree, point[0], point[1]), "InspectorContent");
    editor.pointer(&tree, point, ElementState::Pressed);
    editor.pointer(&tree, point, ElementState::Released);
    assert!(handle("Particle2DPrewarm", &mut editor.state, &mut editor.app));
    assert!(editor.settings().prewarm && !editor.settings().looping);
    assert_eq!(editor.history(), (2, 0));
    for (label, expected) in [("Toggle Loop", true), ("Toggle Particle Prewarm", false)] {
        assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some(label));
        assert_eq!(editor.settings().prewarm, expected);
        assert!(editor.settings().looping);
    }
    for label in ["Toggle Particle Prewarm", "Toggle Loop"] {
        assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some(label));
        assert!(editor.settings().prewarm);
    }
    assert!(!editor.settings().looping);

    editor.app.world.get_mut::<ParticleSystem2D>(emitter).unwrap().trigger_only = true;
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    build(&mut tree, &editor.app, &editor.state, root, emitter, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 600.0);
    let (_, node) = tree.iter().find(|(_, node)| node.name == "Particle2DPrewarm").unwrap();
    assert!(matches!(node.kind, WidgetKind::Panel));
    assert!(tree.iter().any(|(_, node)| node.name == "Particle2DPrewarm::ck"));
    let help: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("Particle2D::note-prewarm::text-")).filter_map(|(_, node)| {
        if let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
    }).collect();
    assert_eq!(help.join(" "), "Enable Loop and turn off Trigger Only to use Prewarm.");
}

#[test]
fn prewarm_inspector_uses_author_snapshot_during_play_and_reset_defaults_off() {
    let mut editor = Editor::new();
    let emitter = editor.attach_fixture(ParticleSystem2D { prewarm: true, ..Default::default() });
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.is_paused = true;
    {
        let mut live = editor.app.world.get_mut::<ParticleSystem2D>(emitter).unwrap();
        live.prewarm = false;
        live.looping = false;
    }
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(360.0), ..Default::default() });
    build(&mut tree, &editor.app, &editor.state, root, emitter, 360.0);
    let (_, control) = tree.iter().find(|(_, node)| node.name == "Particle2DPrewarm").unwrap();
    assert!(matches!(control.kind, WidgetKind::Panel));
    assert!(tree.iter().any(|(_, node)| node.name == "Particle2DPrewarm::ck"));
    handle("Particle2DPrewarm", &mut editor.state, &mut editor.app);
    assert_eq!(editor.history(), (0, 0));
    editor.state.exit_play_mode(&mut editor.app);
    assert!(editor.settings().prewarm && editor.settings().looping);
    handle("Particle2DReset", &mut editor.state, &mut editor.app);
    assert!(!editor.settings().prewarm);
}

#[test]
fn particle_locked_owner_blocks_stale_commands_and_preserves_repair() {
    let mut editor = Editor::new();
    let original = ParticleSystem2D { duration: 0.0, ..Default::default() };
    let emitter = editor.attach_fixture(original.clone());
    editor.click("Particle2DRepair");
    editor.input("duration", "2");
    let repair = editor.state.particle_inspector.repair.clone().unwrap();
    assert_eq!(repair.duration, 2.0);
    editor.type_field("duration", "3");
    editor.state.scene_dirty = false;
    let history = editor.history();
    editor.state.locked_entities.insert(emitter.to_bits());
    editor.key(KeyCode::Enter);
    for id in ["CanvasPick_Particle2DShape_2", "Particle2DEnabled", "Particle2DReset", "Particle2DRemove", "Particle2DRepairApply"] {
        assert!(handle(id, &mut editor.state, &mut editor.app));
    }
    assert_eq!(editor.state.particle_inspector.repair.as_ref(), Some(&repair));
    assert_eq!(editor.settings(), &original);
    assert!(!particle_2d_ops::edit(&mut editor.state, &mut editor.app, emitter, "Remove Particle System 2D", ParticleEdit::Remove));
    assert_eq!(editor.history(), history);
    assert!(!editor.state.scene_dirty);
    editor.state.locked_entities.remove(&emitter.to_bits());
    editor.click("Particle2DRepairApply");
    assert_eq!(editor.settings(), &repair);
    assert_eq!(editor.history(), (history.0 + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings(), &original);
}

#[cfg(test)]
#[path = "inspector_particle_2d_tests/flipbook_menu.rs"]
mod flipbook_menu;

#[path = "inspector_particle_2d_tests/lifecycle.rs"]
mod lifecycle;

#[path = "inspector_particle_2d_tests/motion.rs"]
mod motion;

#[path = "inspector_particle_2d_tests/author_controls.rs"]
mod author_controls;
