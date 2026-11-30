use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::TransactionLog;
use winit::event::{ElementState, MouseButton};

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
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
    editor.state.particle_inspector.folds = [true; 6];
    editor.state.particle_inspector.issue = Some(Issue::new("bursts[0].time_seconds", "must be smaller than the configured particle emission duration"));
    for width in [200.0, 259.0, 260.0, 299.0, 300.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        build(&mut tree, &editor.app, &editor.state, root, emitter, width);
        tree.set_root(root);
        tree.compute_layout(width, 1400.0);
        let rect = |id| find_rect(&tree, id).unwrap();
        assert_eq!(rect("Particle2DFoldComponent").height, 28.0);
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
    let mut curve_tree = UiTree::new();
    let root = curve_tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(202.0), height: Some(280.0), ..Default::default() });
    assert!(attach(&mut curve_tree, root, &editor.state, [202.0, 280.0]));
    curve_tree.set_root(root);
    curve_tree.compute_layout(202.0, 280.0);
    register_focus(&mut curve_tree, &editor.state);
    for name in ["Particle2DCurveCancel", "Particle2DCurveApply"] {
        let rect = find_rect(&curve_tree, name).unwrap();
        assert_eq!(hover_name(&curve_tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), name);
    }
    for _ in 0..18 { editor.key(KeyCode::Tab); }
    assert!(editor.state.particle_inspector.curve.as_ref().unwrap().scroll > 0.0);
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
