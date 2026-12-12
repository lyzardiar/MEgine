use super::*;
use crate::inspector_particle_2d::trails::{EDIT_GRADIENT, ENABLED, FOLD};
use me_vfx::{ParticleColorKey, ParticleTrails2D};
use winit::keyboard::ModifiersState;

const MAX: &str = "trails.max_points_per_particle";
const DISTANCE: &str = "trails.min_vertex_distance";
const WIDTH: &str = "trails.width";

fn narrow_tree(editor: &mut Editor, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, -editor.state.insp_scroll]), width: Some(width), ..Default::default()
    });
    tree.add_child(root, body);
    tree.add_child(body, content);
    build(&mut tree, &editor.app, &editor.state, content, editor.state.inspected_entity().unwrap(), width);
    attach(&mut tree, root, &editor.state, [width, height]);
    tree.set_root(root);
    tree.compute_layout(width, height);
    register_focus(&mut tree, &editor.state);
    tree
}

fn rect(tree: &UiTree, name: &str) -> UiRect { find_rect(tree, name).unwrap_or_else(|| panic!("missing {name}")) }

fn hit(tree: &UiTree, name: &str) -> [f32; 2] {
    let r = rect(tree, name);
    let p = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    assert_eq!(hover_name(tree, p[0], p[1]), name, "{r:?}");
    p
}

fn click(editor: &mut Editor, tree: &UiTree, name: &str) {
    let p = hit(tree, name);
    editor.pointer(tree, p, ElementState::Pressed);
    editor.pointer(tree, p, ElementState::Released);
}

#[test]
fn particle_2d_trails_real_hits_tab_scroll_and_popup_at_200_and_360() {
    for width in [200.0, 360.0] {
        let mut editor = Editor::new();
        editor.attach_fixture(ParticleSystem2D::default());
        editor.state.particle_inspector.folds[1..=2].fill(false);
        let tree = narrow_tree(&mut editor, width, 390.0);
        let (fold, check) = (rect(&tree, FOLD), rect(&tree, ENABLED));
        assert!(fold.width >= 20.0 && fold.height >= 20.0 && check.width >= 20.0 && check.height >= 20.0, "{width}px: fold {fold:?}, checkbox {check:?}");
        assert!(fold.x + fold.width <= check.x);
        assert!(rect(&tree, "Particle2DFoldRendering").y < fold.y && fold.y < rect(&tree, "Particle2DFoldSubEmitters").y);
        click(&mut editor, &tree, ENABLED);
        assert!(!trails::expanded(&editor.state));
        let authored = editor.settings().trails.as_ref().unwrap();
        assert_eq!((authored.max_points_per_particle, authored.min_vertex_distance, authored.width), (16, 0.05, 0.1));
        assert_eq!(authored.color_gradient, [ParticleColorKey { t: 0.0, value: [1.0, 1.0, 1.0, 0.0] }, ParticleColorKey { t: 1.0, value: [1.0; 4] }]);
        assert_eq!(editor.history(), (1, 0));

        editor.controls.modifiers = ModifiersState::SHIFT;
        editor.key(KeyCode::Tab);
        editor.controls.modifiers = ModifiersState::empty();
        assert_eq!(focused_control(&editor.state), Some(FOLD));
        editor.key(KeyCode::Enter);
        assert!(trails::expanded(&editor.state));
        assert_eq!(editor.history(), (1, 0));
        let tree = narrow_tree(&mut editor, width, 390.0);
        let ids = [MAX, DISTANCE, WIDTH].map(|field| format!("{}{field}", fields::PREFIX));
        for id in &ids {
            let label = rect(&tree, &format!("{id}::label"));
            let input = rect(&tree, id);
            assert_eq!(label.y + label.height <= input.y, width == 200.0);
            assert!(input.x >= 0.0 && input.x + input.width <= width + 0.5);
        }
        let band = rect(&tree, "Particle2DTrails::swatch");
        let count = rect(&tree, "Particle2DTrails::keyCount");
        let edit = rect(&tree, EDIT_GRADIENT);
        assert!(band.x + band.width <= count.x);
        assert_eq!(band.y + band.height <= edit.y, width == 200.0);
        assert!(edit.x + edit.width <= width + 0.5);

        for id in [ENABLED, &ids[0], &ids[1], &ids[2], EDIT_GRADIENT] {
            editor.key(KeyCode::Tab);
            assert_eq!(focused_control(&editor.state), Some(id));
            hit(&narrow_tree(&mut editor, width, 390.0), id);
        }
        assert!(editor.state.insp_scroll > 0.0);
        editor.controls.modifiers = ModifiersState::SHIFT;
        editor.key(KeyCode::Tab);
        assert_eq!(focused_control(&editor.state), Some(ids[2].as_str()));
        editor.controls.modifiers = ModifiersState::empty();
        editor.key(KeyCode::Tab);
        editor.key(KeyCode::Enter);
        assert!(curve_open(&editor.state));
        let tree = narrow_tree(&mut editor, width, 280.0);
        let (apply, cancel) = (rect(&tree, "Particle2DCurveApply"), rect(&tree, "Particle2DCurveCancel"));
        let scroll = rect(&tree, curve::SCROLL);
        editor.controls.handle_cursor_moved(scroll.x + 2.0, scroll.y + 2.0, Some(&tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -100.0), Some(&tree), &mut editor.state, &mut editor.app);
        let tree = narrow_tree(&mut editor, width, 280.0);
        hit(&tree, "Particle2DCurveKey_1");
        assert_eq!(rect(&tree, "Particle2DCurveApply"), apply);
        assert_eq!(rect(&tree, "Particle2DCurveCancel"), cancel);
        editor.key(KeyCode::Tab);
        assert_eq!(focused_control(&editor.state), Some("Particle2DCurveApply"));
        hit(&tree, "Particle2DCurveApply");
        editor.key(KeyCode::Enter);
        assert!(!curve_open(&editor.state));
        assert_eq!(focused_control(&editor.state), Some(EDIT_GRADIENT));
        assert_eq!(editor.history(), (1, 0));
    }
}

#[test]
fn particle_2d_trails_numeric_boundaries_history_and_repair() {
    let mut editor = Editor::new();
    let initial = ParticleSystem2D { trails: Some(ParticleTrails2D::default()), ..Default::default() };
    let emitter = editor.attach_fixture(initial.clone());
    editor.click(FOLD);
    editor.state.scene_dirty = false;
    for (field, raw, range) in [
        (MAX, "1", "[2, 64]"), (MAX, "65", "[2, 64]"), (MAX, "2.5", "[2, 64]"),
        (DISTANCE, "-1", "[0, 1024]"), (DISTANCE, "1025", "[0, 1024]"), (DISTANCE, "NaN", "[0, 1024]"),
        (WIDTH, "-1", "[0, 64]"), (WIDTH, "65", "[0, 64]"), (WIDTH, "Inf", "[0, 64]"), (WIDTH, "64.0000001", "[0, 64]"),
    ] {
        editor.input(field, raw);
        editor.assert_issue(field);
        assert_eq!(fields::current(&editor.state), Some(field));
        assert!(editor.state.status_message.contains(range));
        editor.key(KeyCode::Escape);
        assert_eq!(editor.history(), (0, 0));
    }
    editor.type_field(MAX, "65");
    editor.click(EDIT_GRADIENT);
    assert!(editor.state.status_message.contains("restored committed values"));
    editor.click("Particle2DCurveCancel");
    editor.input(MAX, "16");
    editor.type_field(MAX, "32");
    assert!(handle("Particle2DFoldRendering", &mut editor.state, &mut editor.app));
    assert!(handle("Particle2DFoldRendering", &mut editor.state, &mut editor.app));
    assert_eq!(fields::current(&editor.state), Some(MAX));
    editor.click(FOLD);
    assert_eq!(focused_control(&editor.state), Some(FOLD));
    assert!(fields::current(&editor.state).is_none());
    assert_eq!(*editor.settings(), initial);
    assert_eq!(editor.history(), (0, 0));
    assert!(!editor.state.scene_dirty);

    editor.click(FOLD);
    for (field, raw) in [(MAX, "2"), (MAX, "64"), (DISTANCE, "0"), (DISTANCE, "1024"), (WIDTH, "0"), (WIDTH, "64")] {
        let depth = editor.history().0;
        editor.input(field, raw);
        assert_eq!(editor.history(), (depth + 1, 0));
    }
    let edited = editor.settings().clone();
    editor.type_field(WIDTH, "65");
    editor.click(ENABLED);
    assert!(editor.settings().trails.is_none());
    assert!(editor.state.status_message.contains("restored committed values"));
    assert_eq!(editor.history(), (7, 0));
    assert_eq!(focused_control(&editor.state), Some(ENABLED));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(*editor.settings(), edited);
    editor.state.redo(&mut editor.app).unwrap();
    assert!(editor.settings().trails.is_none());
    editor.tree();
    editor.key(KeyCode::Space);
    assert_eq!(*editor.settings(), initial);

    let mut invalid = initial.clone();
    invalid.trails.as_mut().unwrap().width = -1.0;
    editor.app.world.entity_mut(emitter).insert(invalid.clone());
    editor.click(FOLD);
    assert!(editor.tree().iter().any(|(_, node)| node.name == "Particle2DFoldTrails::issue::line-0"));
    report_invalid(&mut editor.state, &editor.app);
    assert!(editor.state.console_logs.iter().any(|entry| entry.message.contains("trails.width")));
    let depth = editor.history().0;
    editor.click("Particle2DRepair");
    editor.click(FOLD);
    assert!(editor.tree().iter().any(|(_, node)| node.name == "trails.width::issue::line-0"));
    editor.click("Particle2DRepairApply");
    editor.assert_issue(WIDTH);
    editor.input(WIDTH, "0");
    editor.click("Particle2DRepairCancel");
    assert_eq!(*editor.settings(), invalid);
    assert_eq!(editor.history(), (depth, 0));
    editor.click("Particle2DRepair");
    editor.click(ENABLED);
    assert_eq!(*editor.settings(), invalid);
    editor.click("Particle2DRepairApply");
    assert!(editor.settings().trails.is_none());
    assert_eq!(editor.history(), (depth + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(*editor.settings(), invalid);
}

#[test]
fn particle_2d_trails_scene_and_prefab_round_trip() {
    use me_scene::format::{PrefabAsset, SceneName, capture_scene_document};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_5656f01d")
        .join(format!("round-trip-{}", std::process::id())).join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let assets = assets.canonicalize().unwrap();
    let root = assets.parent().unwrap().to_owned();
    let _project = FlipbookProject(root.clone());
    let mut editor = Editor::with_state(EditorState::for_project(root, assets.clone()));
    let initial = ParticleSystem2D { trails: Some(ParticleTrails2D {
        max_points_per_particle: 64, min_vertex_distance: 1024.0, width: 0.0,
        color_gradient: vec![ParticleColorKey { t: 0.25, value: [0.1, 0.2, 0.3, 0.4] }],
    }), ..Default::default() };
    let emitter = editor.attach_fixture(initial.clone());
    editor.app.world.entity_mut(emitter).insert(SceneName("Trail archive fixture".into()));
    let scene = capture_scene_document(&mut editor.app.world, "Trail archive fixture");
    let mut source = scene.entities.into_iter().find(|record| record.particle_system_2d.is_some()).unwrap();
    source.particle_system_2d.as_mut().unwrap().trails = None;
    let prefab = PrefabAsset { schema_version: scene.schema_version, name: "Trail emitter".into(), entities: vec![source] };
    let path = assets.join("trail.prefab.ron");
    std::fs::write(&path, ron::ser::to_string(&prefab).unwrap()).unwrap();
    editor.state.particle_inspector.prefab.register(&path, &prefab, &[(prefab.entities[0].stable_id, emitter)].into());
    let picker = crate::particle_prefab::PICKER;
    editor.click(picker);
    let prefab_before = std::fs::read(&path).unwrap();
    editor.state.locked_entities.insert(emitter.to_bits());
    for action in ["ApplyTrails", "RevertTrails"] {
        crate::particle_prefab::select(&mut editor.state, &mut editor.app, action);
    }
    assert_eq!(std::fs::read(&path).unwrap(), prefab_before);
    assert_eq!(editor.settings(), &initial);
    assert_eq!(editor.history(), (0, 0));
    editor.state.locked_entities.remove(&emitter.to_bits());
    editor.click(&format!("CanvasPick_{picker}_ApplyTrails"));
    let applied: PrefabAsset = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(applied.entities[0].particle_system_2d.as_ref().unwrap().trails, initial.trails);
    assert_eq!(editor.history(), (0, 0));
    editor.click(ENABLED);
    editor.click(picker);
    editor.click(&format!("CanvasPick_{picker}_RevertTrails"));
    assert_eq!(*editor.settings(), initial);
    assert_eq!(editor.history(), (2, 0));

    for extension in ["ron", "bin"] {
        let path = assets.join(format!("trail.mscene.{extension}"));
        let sidecar = me_asset::AssetMeta::sidecar_path(&path);
        editor.state.active_scene_path = Some(path.clone());
        editor.state.save_current_scene(&mut editor.app);
        let metadata = std::fs::read(&sidecar).unwrap();
        let reopen = |editor: &mut Editor| {
            let before = std::fs::read(&path).unwrap();
            editor.state.open_scene_document(&path, &mut editor.app).unwrap();
            let emitter = editor.app.world.query_filtered::<Entity, me_ecs::With<ParticleSystem2D>>().single(&editor.app.world).unwrap();
            editor.state.select_entity(Some(emitter), &editor.app);
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert_eq!(std::fs::read(&sidecar).unwrap(), metadata);
            assert_eq!(editor.state.particle_preview.frame(), 0);
        };
        reopen(&mut editor);
        assert_eq!(*editor.settings(), initial);
        editor.click(ENABLED);
        editor.state.save_current_scene(&mut editor.app);
        reopen(&mut editor);
        assert!(editor.settings().trails.is_none());
        editor.app.world.entity_mut(editor.state.inspected_entity().unwrap()).insert(initial.clone());
    }
    editor.click(MENU);
    editor.click("Particle2DReset");
    assert!(editor.settings().trails.is_none());
}

#[test]
fn particle_2d_trails_gradient_boundaries_cancel_and_play_lock() {
    let mut editor = Editor::new();
    let initial = ParticleSystem2D { trails: Some(ParticleTrails2D::default()), ..Default::default() };
    let emitter = editor.attach_fixture(initial.clone());
    editor.click(FOLD);
    editor.click(EDIT_GRADIENT);
    editor.input("key.t", "1");
    editor.assert_issue("key.t");
    editor.key(KeyCode::Escape);
    assert!(curve_open(&editor.state));
    editor.input("key.rgba[3]", "1.1");
    editor.assert_issue("key.rgba[3]");
    editor.key(KeyCode::Escape);
    editor.click("Particle2DCurveCancel");
    assert_eq!(editor.history(), (0, 0));
    editor.click(EDIT_GRADIENT);
    editor.click("Particle2DCurveDelete");
    editor.input("key.t", "0.25");
    editor.input("key.rgba[3]", "0.5");
    editor.click("Particle2DCurveApply");
    let edited = editor.settings().clone();
    assert_eq!(edited.trails.as_ref().unwrap().color_gradient, [ParticleColorKey { t: 0.25, value: [1.0, 1.0, 1.0, 0.5] }]);
    assert_eq!(edited.color_gradient, initial.color_gradient);
    assert_eq!(editor.history(), (1, 0));

    editor.click(EDIT_GRADIENT);
    for _ in 1..32 { editor.click("Particle2DCurveInsert"); }
    assert_eq!(editor.state.particle_inspector.curve.as_ref().unwrap().len(), 32);
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "Particle2DCurveInsert" && matches!(node.kind, WidgetKind::Panel)));
    editor.click("Particle2DCurveInsert");
    assert_eq!(editor.state.particle_inspector.curve.as_ref().unwrap().len(), 32);
    assert_eq!(editor.history(), (1, 0));
    editor.state.select_entity(None, &editor.app);
    assert!(!curve_open(&editor.state));
    editor.state.select_entity(Some(emitter), &editor.app);

    editor.click(EDIT_GRADIENT);
    editor.input("key.rgba[3]", "0.25");
    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    assert!(!curve_open(&editor.state));
    let tree = editor.tree();
    for name in [ENABLED, "Particle2DField_trails.width", EDIT_GRADIENT] {
        assert!(tree.iter().any(|(_, node)| node.name == name && matches!(node.kind, WidgetKind::Panel)), "{name}");
    }
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(*editor.settings(), edited);
    assert_eq!(editor.history(), (1, 0));
}
