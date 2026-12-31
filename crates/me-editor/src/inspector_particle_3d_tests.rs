use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput,
    workspace::{build_editor_ui_tree, find_rect}};
use me_scene::TransactionLog;
use me_ui::{UiStyle, WidgetKind};
use me_vfx::{ParticleColorKey, ParticleSizeKey};
use std::{fs, path::{Path, PathBuf}};

#[path = "inspector_particle_3d/tests/multiedit.rs"]
mod multiedit;

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new(mut state: EditorState) -> Self {
        let mut app = crate::build_editor_app(true);
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 900.0)
    }

    fn command(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn click(&mut self, id: &str) {
        let (tree, point) = self.center(id);
        self.mouse(&tree, point, ElementState::Pressed);
        self.mouse(&tree, point, ElementState::Released);
    }

    fn center(&mut self, id: &str) -> (UiTree, [f32; 2]) {
        let mut tree = self.tree();
        let mut rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        if let Some(body) = find_rect(&tree, "InspectorBody")
            && crate::controls_ctx::region_at(&tree, rect.x + rect.width * 0.5, body.y + 2.0, &["InspectorBody"]).is_some()
            && !id.starts_with("Particle3DCurve") && !id.starts_with("Particle3DField_key.") && !id.starts_with("CanvasPick_")
            && (rect.y < body.y || rect.y + rect.height > body.y + body.height) {
            self.state.insp_scroll = (self.state.insp_scroll + rect.y - body.y - body.height * 0.5).max(0.0);
            tree = self.tree();
            rect = find_rect(&tree, id).unwrap();
        }
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), id, "{id} at {rect:?}");
        (tree, point)
    }

    fn mouse(&mut self, tree: &UiTree, [x, y]: [f32; 2], event: ElementState) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, event, tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }

    fn group(&mut self, entries: &[(&str, &str)]) {
        for (field, value) in entries {
            self.click(&format!("{}{field}", fields::PREFIX));
            self.input.handle_ime_commit(value, &mut self.state);
        }
        self.key(KeyCode::Enter);
    }

    fn value(&self) -> &ParticleSystem3D { settings(&self.state, &self.app).unwrap() }
    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }
}

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn project_editor() -> (Editor, PathBuf, Project) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = repo.join("tmp/docs-artifacts/subtask_ea37396e").join(format!("{}-{nonce}", std::process::id()));
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    let sprite = root.join("assets/RuleSwatches.png");
    let from = repo.join("assets/tilemap-rule-tile/Textures/RuleSwatches.png");
    fs::copy(&from, &sprite).unwrap();
    fs::copy(me_asset::AssetMeta::sidecar_path(&from), me_asset::AssetMeta::sidecar_path(&sprite)).unwrap();
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    (Editor::new(state), sprite, Project(root))
}

#[test]
fn particle_3d_module_multiedit_validates_and_commits_as_one_transaction() {
    use me_vfx::SerializedParticleModules3D;

    let mut editor = Editor::new(EditorState::default());
    let first = editor.state.selected.unwrap();
    editor.app.world.entity_mut(first).insert((ParticleSystem3D::default(), SerializedParticleModules3D { stretch: 0.2, ..Default::default() }));
    let second = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY,
        ParticleSystem3D::default(), SerializedParticleModules3D { stretch: 0.4, ..Default::default() })).id();
    editor.state.pick_object(&mut editor.app, Some(second), FocusPanel::Hierarchy, true, false);
    assert_eq!(editor.state.inspected_entities(), &[first, second]);
    let read = |editor: &Editor| [first, second].map(|entity| editor.app.world.get::<SerializedParticleModules3D>(entity).unwrap().clone());
    let original = read(&editor);
    let before = editor.history();

    editor.click("Particle3DFoldCollision");
    editor.group(&[("collision.restitution", "0.75"), ("collision.radius_scale", "-1")]);
    assert_eq!(read(&editor), original);
    assert_eq!(editor.history(), before);
    assert!(editor.state.particle_3d_inspector.issue.is_some());
    editor.key(KeyCode::Escape);

    editor.group(&[("collision.restitution", "0.75"), ("collision.radius_scale", "0.5")]);
    let changed = original.clone().map(|mut value| {
        value.collision.restitution = 0.75;
        value.collision.radius_scale = 0.5;
        value
    });
    assert_eq!(read(&editor), changed);
    assert_eq!(editor.history(), (before.0 + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), original);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), changed);
}

#[test]
fn particle_3d_mesh_drop_uses_project_guid_and_refreshes_after_move() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_vfx::{ParticleModules3D, SerializedParticleModules3D};

    let (mut editor, _, project) = project_editor();
    let assets = project.0.join("assets");
    let mesh = assets.join("ParticleMesh.glb");
    let relative = "assets/ParticleMesh.glb";
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/abyssal-garden/Models/boulder_cluster_a.glb");
    fs::copy(source, &mesh).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::GltfMesh);
    editor.state.refresh_assets();
    editor.command(ADD_INSP);
    let owner = editor.state.selected.unwrap();
    editor.click("Particle3DFoldMesh");
    let before = editor.history();
    let drag = |editor: &mut Editor| {
        let (tree, drop_point) = editor.center(advanced::MESH);
        let row = tree.iter().find_map(|(_, node)| (node.name.starts_with("ProjItem_")
            && crate::canvas_ops::project_drag_asset(&editor.state, &node.name).is_some_and(|asset| asset.path == mesh)).then(|| node.name.clone())).unwrap();
        let rect = find_rect(&tree, &row).unwrap();
        editor.mouse(&tree, [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5], ElementState::Pressed);
        editor.mouse(&tree, drop_point, ElementState::Released);
    };

    drag(&mut editor);
    assert_eq!(editor.history(), before);
    assert!(editor.app.world.get::<SerializedParticleModules3D>(owner).is_none());
    assert!(editor.state.particle_3d_inspector.issue.is_some());
    meta.write(&mesh).unwrap();
    editor.state.refresh_assets();
    drag(&mut editor);
    let authored = editor.app.world.get::<SerializedParticleModules3D>(owner).unwrap().clone();
    assert_eq!((authored.mesh_guid, authored.mesh_path.as_str()), (Some(meta.guid), relative));
    assert_eq!(editor.history(), (before.0 + 1, 0));

    let sync = |editor: &mut Editor| me_scene::particle_modules_3d::sync_project(&mut editor.app.world, &editor.state.project_root, editor.state.asset_index_revision);
    sync(&mut editor).unwrap();
    let moved = assets.join("MovedParticleMesh.glb");
    fs::rename(AssetMeta::sidecar_path(&mesh), AssetMeta::sidecar_path(&moved)).unwrap();
    fs::rename(&mesh, &moved).unwrap();
    editor.state.refresh_assets();
    sync(&mut editor).unwrap();
    assert!(editor.app.world.get::<ParticleModules3D>(owner).unwrap().mesh.is_some());
    assert_eq!(editor.app.world.get::<SerializedParticleModules3D>(owner), Some(&authored));

    let other = project.0.join("OtherProject");
    fs::create_dir_all(other.join("assets")).unwrap();
    let other_mesh = other.join(relative);
    fs::copy(&moved, &other_mesh).unwrap();
    AssetMeta::for_path("assets/DifferentIdentity.glb", ImporterKind::GltfMesh).write(&other_mesh).unwrap();
    let revision = editor.state.asset_index_revision;
    assert!(me_scene::particle_modules_3d::sync_project(&mut editor.app.world, &other, revision).is_err());
    assert!(editor.app.world.get::<ParticleModules3D>(owner).unwrap().mesh.is_none());
    sync(&mut editor).unwrap();
    assert!(editor.app.world.get::<ParticleModules3D>(owner).unwrap().mesh.is_some());

    fs::remove_file(AssetMeta::sidecar_path(&moved)).unwrap();
    editor.state.refresh_assets();
    assert!(sync(&mut editor).is_err());
    assert!(me_scene::particle_modules_3d::mesh_problem(&editor.app.world, owner).is_some());
    assert!(editor.app.world.get::<ParticleModules3D>(owner).unwrap().mesh.is_none());
}

#[test]
fn particle_3d_creation_menu_spawns_an_undoable_standalone_emitter() {
    let mut editor = Editor::new(EditorState::default());
    let selected = editor.state.selected.unwrap();
    let point = me_base::Vec3::new(1.0, 2.0, 3.0);
    editor.state.cam_target = point;

    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-effects");
    editor.click(CREATE);

    let emitter = editor.state.selected.unwrap();
    assert_ne!(emitter, selected);
    assert!(editor.app.world.get::<ParticleSystem3D>(selected).is_none());
    assert!(editor.app.world.get::<me_ecs::ParentEntity>(emitter).is_none());
    assert!(editor.app.world.get::<ParticleSystem2D>(emitter).is_none());
    assert_eq!(editor.app.world.get::<me_scene::SceneName>(emitter).unwrap().0, TITLE);
    assert_eq!(editor.app.world.get::<me_ecs::LocalTransform>(emitter).unwrap().translation, point.to_array());
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    assert_eq!(editor.history(), (1, 0));

    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Particle System 3D"));
    assert!(editor.app.world.get_entity(emitter).is_err());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Particle System 3D"));
    let (restored, settings) = editor.app.world.query::<(Entity, &ParticleSystem3D)>()
        .single(&editor.app.world).unwrap();
    assert_eq!(settings, &ParticleSystem3D::default());
    assert_eq!(editor.app.world.get::<me_ecs::LocalTransform>(restored).unwrap().translation, point.to_array());
    assert_eq!(editor.history(), (1, 0));

    editor.state.close_menus();
    editor.click("Hier_Create");
    editor.click("MenuSub_go-effects");
    editor.click(CREATE);
    assert_ne!(editor.state.selected, Some(restored));
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    assert_eq!(editor.history(), (2, 0));

    let tree = editor.tree();
    let view = find_rect(&tree, "scene_view").unwrap();
    let [x, y] = [view.x + view.width * 0.4, view.y + view.height * 0.5];
    editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    for event in [ElementState::Pressed, ElementState::Released] {
        editor.input.handle_mouse_button(MouseButton::Right, event, &tree, &mut editor.state, &mut editor.app, None);
    }
    assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
    let point = editor.state.scene_context_position().or(editor.state.scene_ctx_front).unwrap();
    editor.click("MenuSub_scene-create");
    editor.click("MenuNestedSub_go-effects");
    editor.click(CREATE);
    let emitter = editor.state.selected.unwrap();
    assert_eq!(editor.app.world.get::<me_ecs::LocalTransform>(emitter).unwrap().translation, point.to_array());
    assert_eq!(editor.history(), (3, 0));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}

#[test]
fn particle_3d_component_reset_duplicate_and_play_lock() {
    let mut editor = Editor::new(EditorState::default());
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-effects");
    editor.click(ADD_INSP);
    editor.click("Particle3DAddBurst");
    let authored = editor.value().clone();
    assert_ne!(authored, ParticleSystem3D::default());

    for (anchor, add) in [("Menu_Component", ADD), ("OpenAddCompBtn", ADD_INSP)] {
        editor.click(anchor);
        editor.click("MenuSub_comp-effects");
        assert!(find_rect(&editor.tree(), add).is_none());
        editor.command(add);
        assert_eq!(editor.value(), &authored);
        assert_eq!(editor.history(), (2, 0));
        editor.state.close_menus();
    }

    editor.click(MENU);
    editor.click("Particle3DReset");
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    assert_eq!(editor.history(), (3, 0));
    editor.click(MENU);
    editor.click("Particle3DReset");
    assert_eq!(editor.history(), (3, 0));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Reset Particle System 3D"));
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Reset Particle System 3D"));
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    editor.state.undo(&mut editor.app).unwrap();
    let edit_history = editor.history();
    assert_eq!(edit_history, (2, 1));

    editor.click(MENU);
    editor.command("PlayButton");
    assert!(editor.state.is_playing);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert!(find_rect(&editor.tree(), MENU).is_none());
    assert!(picker_entries(&editor.state, &editor.app, MENU).unwrap().iter()
        .all(|entry| matches!(entry, MenuEntry::Item { enabled: false, .. })));

    let selection = editor.state.selected;
    let history = editor.history();
    assert_eq!(history, (0, 0), "Play uses its own transaction log");
    for action in [MENU, "Particle3DReset", "Particle3DRemove", ADD, ADD_INSP, CREATE] {
        editor.command(action);
        assert_eq!(editor.state.open_menu, OpenMenu::None, "{action}");
    }
    assert_eq!(editor.state.selected, selection);
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), history);

    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-effects");
    assert!(find_rect(&editor.tree(), CREATE).is_none());
    editor.state.close_menus();
    editor.command("PlayButton");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), edit_history);
    assert!(find_rect(&editor.tree(), MENU).is_some());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Reset Particle System 3D"));
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), edit_history);
}

fn manual_emitter() -> (Editor, ParticleSystem3D) {
    let mut editor = Editor::new(EditorState::default());
    editor.command(ADD_INSP);
    change(&mut editor.state, &mut editor.app, "Configure Test Emitter", |value| {
        value.play_on_awake = false;
        value.rate_per_second = 0.0;
        value.bursts = vec![ParticleBurst { time_seconds: 0.0, count: 2 }];
    });
    let authored = editor.value().clone();
    (editor, authored)
}

fn play_emitter(editor: &Editor, entity: Entity) -> (u64, usize) {
    let emitter = editor.app.world.resource::<ParticleRuntime3D>().simulation().emitter(entity.to_bits()).unwrap();
    (emitter.fixed_step, emitter.stats.alive)
}

#[test]
fn particle_3d_inspector_playback_steps_restart_stop_without_history() {
    let (mut editor, authored) = manual_emitter();
    let edit_history = editor.history();
    assert!(find_rect(&editor.tree(), PLAY_RESTART).is_none());
    editor.command("PlayButton");
    editor.command("PauseButton");
    assert!(editor.state.is_playing && editor.state.is_paused);
    let entity = editor.state.selected.unwrap();
    let play_history = editor.history();
    assert_eq!(play_emitter(&editor, entity), (0, 0));

    editor.click(PLAY_RESTART);
    assert_eq!(play_emitter(&editor, entity), (0, 0));
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (1, 2));
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (2, 2));
    editor.click(PLAY_RESTART);
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (1, 2));
    editor.click(PLAY_STOP);
    assert_eq!(play_emitter(&editor, entity), (1, 2));
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (0, 0));
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), play_history);

    editor.command("PlayButton");
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), edit_history);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Configure Test Emitter"));
    assert_eq!(editor.value(), &ParticleSystem3D::default());
}

#[test]
fn particle_3d_inspector_playback_rejects_invalid_targets() {
    use crate::selection::Selection;

    let (mut editor, authored) = manual_emitter();
    editor.command("PlayButton");
    let entity = editor.state.selected.unwrap();
    let (enabled_tree, point) = editor.center(PLAY_RESTART);
    let assert_disabled = |editor: &mut Editor| {
        let tree = editor.tree();
        for name in [PLAY_RESTART, PLAY_STOP] {
            assert!(tree.iter().any(|(_, node)| node.name == name && matches!(node.kind, WidgetKind::Panel)), "{name}");
        }
    };

    editor.state.locked_entities.insert(entity.to_bits());
    assert_disabled(&mut editor);
    editor.command(PLAY_RESTART);
    editor.state.locked_entities.remove(&entity.to_bits());
    editor.state.inspector_locked = true;
    editor.state.locked_entity = Some(entity);
    assert_disabled(&mut editor);
    editor.command(PLAY_RESTART);
    editor.state.inspector_locked = false;
    editor.state.locked_entity = None;

    editor.app.world.get_mut::<ParticleSystem3D>(entity).unwrap().enabled = false;
    assert_disabled(&mut editor);
    editor.mouse(&enabled_tree, point, ElementState::Pressed);
    editor.mouse(&enabled_tree, point, ElementState::Released);
    editor.app.world.entity_mut(entity).insert(authored.clone());

    let other = editor.app.world.spawn(me_ecs::LocalTransform::IDENTITY).id();
    editor.state.select_entities(Selection::group(vec![other, entity]), &editor.app);
    assert!(editor.state.multi_selected());
    assert!(find_rect(&editor.tree(), PLAY_RESTART).is_none());
    editor.command(PLAY_RESTART);
    editor.state.select_entity(Some(entity), &editor.app);
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (0, 0));

    me_vfx::begin_particle_playback_3d(&mut editor.app.world);
    assert_disabled(&mut editor);
    editor.command(PLAY_RESTART);
    me_vfx::initialize_particle_simulation_3d(&mut editor.app.world).unwrap();
    editor.command("StepButton");
    assert_eq!(play_emitter(&editor, entity), (0, 0));
    assert_eq!(editor.value(), &authored);
}

#[test]
fn particle_3d_inspector_author_and_scene_roundtrip() {
    let (mut editor, sprite, _project) = project_editor();
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-effects");
    editor.click(ADD_INSP);
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    assert_eq!(editor.history(), (1, 0));

    for id in ["Particle3DEnabled", "Particle3DAwake", "Particle3DLoop"] { editor.click(id); }
    editor.group(&[("duration", "2.5")]);
    editor.group(&[("seed", "0")]);
    editor.click(SHAPE);
    editor.click("CanvasPick_Particle3DShape_2");
    editor.group(&[("shape.half_extents[0]", "1"), ("shape.half_extents[1]", "2"), ("shape.half_extents[2]", "3")]);
    editor.click(SPACE);
    editor.click("CanvasPick_Particle3DSpace_1");
    editor.group(&[("direction[0]", "1"), ("direction[1]", "0"), ("direction[2]", "-0.5")]);
    editor.group(&[("spread_degrees", "30")]);
    editor.group(&[("gravity[0]", "1"), ("gravity[1]", "-9.8"), ("gravity[2]", "-0.5")]);
    editor.group(&[("start_speed[0]", "2"), ("start_speed[1]", "3")]);
    editor.group(&[("lifetime[0]", "2"), ("lifetime[1]", "4")]);
    editor.group(&[("start_size[0]", "0.5"), ("start_size[1]", "0.75")]);
    editor.group(&[("rate_per_second", "14")]);
    editor.click("Particle3DAddBurst");
    editor.group(&[("bursts[0].time_seconds", "1.25"), ("bursts[0].count", "5")]);
    editor.click("Particle3DAddBurst");
    editor.click("Particle3DDeleteBurst_1");
    editor.group(&[("max_particles", "300")]);
    editor.click(BLEND);
    editor.click(&format!("CanvasPick_{BLEND}_1"));
    let index = editor.state.asset_index.iter().position(|entry| entry.path == sprite).unwrap();
    editor.click(TEXTURE);
    editor.click(&format!("CanvasPick_{TEXTURE}_{index}-1"));

    editor.click("Particle3DFoldOverLifetime");
    editor.click("Particle3DSizeCurve");
    editor.group(&[("key.multiplier", "0.5")]);
    let before_apply = editor.history().0;
    editor.click("Particle3DCurveApply");
    assert_eq!(editor.history().0, before_apply + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit Particle Size Curve"));
    assert_eq!(editor.value().size_curve[0].value, 1.0);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Edit Particle Size Curve"));
    editor.click("Particle3DColorCurve");
    editor.group(&[("key.rgba[0]", "0.25"), ("key.rgba[1]", "0.5"), ("key.rgba[2]", "0.75"), ("key.rgba[3]", "0.8")]);
    editor.click("Particle3DCurveApply");

    let expected = ParticleSystem3D { enabled: false, play_on_awake: false, looping: false, duration: 2.5, seed: 0, rate_per_second: 14.0,
        bursts: vec![ParticleBurst { time_seconds: 1.25, count: 5 }], shape: ParticleShape3D::Box { half_extents: [1.0, 2.0, 3.0] },
        simulation_space: ParticleSimulationSpace::Local, direction: [1.0, 0.0, -0.5], spread_degrees: 30.0,
        start_speed: [2.0, 3.0], gravity: [1.0, -9.8, -0.5], lifetime: [2.0, 4.0],
        start_size: [0.5, 0.75], color_gradient: vec![ParticleColorKey { t: 0.0, value: [0.25, 0.5, 0.75, 0.8] }, ParticleColorKey { t: 1.0, value: [1.0; 4] }],
        size_curve: vec![ParticleSizeKey { t: 0.0, value: 0.5 }, ParticleSizeKey { t: 1.0, value: 1.0 }], sprite_guid: crate::canvas_preview::asset_meta(&sprite).map(|meta| meta.guid),
        sprite_path: "assets/RuleSwatches.png".into(), sprite_slice_id: 1, blend_mode: ParticleBlendMode::Additive, max_particles: 300, simulation_backend: Default::default() };
    assert_eq!(editor.value(), &expected);
    editor.click(MENU);
    editor.click("Particle3DRemove");
    assert!(settings(&editor.state, &editor.app).is_none());
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Remove Particle System 3D"));
    assert_eq!(editor.value(), &expected);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Remove Particle System 3D"));
    assert!(settings(&editor.state, &editor.app).is_none());
    editor.state.undo(&mut editor.app).unwrap();

    for extension in ["ron", "bin"] {
        let path = editor.state.assets_root.join(format!("scenes/Author.mscene.{extension}"));
        editor.state.active_scene_path = Some(path.clone());
        editor.command("SaveSceneBtn");
        assert!(!editor.state.scene_dirty && path.is_file());
        editor.state.open_scene_document(&path, &mut editor.app).unwrap();
        let (entity, actual) = editor.app.world.query::<(Entity, &ParticleSystem3D)>().single(&editor.app.world).unwrap();
        assert_eq!(actual, &expected, "{extension}");
        editor.state.select_entity(Some(entity), &editor.app);
    }
}

#[test]
fn particle_3d_inspector_shape_and_motion_use_atomic_validated_transactions() {
    let mut editor = Editor::new(EditorState::default());
    editor.command(ADD_INSP);
    assert!(find_rect(&editor.tree(), "Particle3DField_shape.radius").is_none());
    assert!(find_rect(&editor.tree(), "Particle3DField_shape.half_extents[0]").is_none());
    editor.click(SHAPE);
    editor.click("CanvasPick_Particle3DShape_1");
    assert_eq!(editor.value().shape, ParticleShape3D::Sphere { radius: 0.5 });
    editor.group(&[("shape.radius", "1024")]);
    assert_eq!(editor.value().shape, ParticleShape3D::Sphere { radius: 1024.0 });
    let history = editor.history();
    editor.click(SHAPE);
    editor.click("CanvasPick_Particle3DShape_1");
    assert_eq!(editor.value().shape, ParticleShape3D::Sphere { radius: 1024.0 });
    assert_eq!(editor.history(), history);
    editor.group(&[("shape.radius", "NaN")]);
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "shape.radius");
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Escape);

    editor.click(SHAPE);
    editor.click("CanvasPick_Particle3DShape_2");
    assert_eq!(editor.value().shape, ParticleShape3D::Box { half_extents: [0.5; 3] });
    assert!(find_rect(&editor.tree(), "Particle3DField_shape.radius").is_none());
    let history = editor.history();
    editor.group(&[("shape.half_extents[0]", "9"), ("shape.half_extents[1]", "1025"), ("shape.half_extents[2]", "0")]);
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "shape.half_extents[1]");
    assert_eq!(editor.value().shape, ParticleShape3D::Box { half_extents: [0.5; 3] });
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Escape);
    editor.group(&[("shape.half_extents[0]", "0"), ("shape.half_extents[1]", "1024"), ("shape.half_extents[2]", "2")]);
    assert_eq!(editor.history(), (history.0 + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.value().shape, ParticleShape3D::Box { half_extents: [0.5; 3] });
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.value().shape, ParticleShape3D::Box { half_extents: [0.0, 1024.0, 2.0] });

    editor.group(&[("spread_degrees", "180")]);
    editor.group(&[("gravity[0]", "-1000"), ("gravity[1]", "1000"), ("gravity[2]", "-9.8")]);
    assert_eq!(editor.value().spread_degrees, 180.0);
    assert_eq!(editor.value().gravity, [-1000.0, 1000.0, -9.8]);
    let authored = editor.value().clone();
    let history = editor.history();
    editor.group(&[("spread_degrees", "180.01")]);
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "spread_degrees");
    editor.key(KeyCode::Escape);
    editor.group(&[("gravity[0]", "0"), ("gravity[2]", "-inf")]);
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "gravity[2]");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), history);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.value().gravity, [0.0; 3]);
    assert_eq!(editor.value().spread_degrees, 180.0);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.value(), &authored);

    editor.command("PlayButton");
    assert!(editor.state.is_playing);
    let tree = editor.tree();
    for id in [SHAPE, SPACE, "Particle3DField_shape.half_extents[0]", "Particle3DField_spread_degrees", "Particle3DField_gravity[0]"] {
        assert!(tree.iter().any(|(_, node)| node.name == id && matches!(node.kind, WidgetKind::Panel)), "{id}");
        editor.command(id);
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        assert!(fields::current(&editor.state).is_none());
    }
    editor.command("CanvasPick_Particle3DShape_0");
    editor.command("CanvasPick_Particle3DSpace_1");
    assert_eq!(editor.value(), &authored);
    assert_eq!(editor.history(), (0, 0));
}

#[test]
fn particle_3d_inspector_shape_and_motion_track_prefab_overrides() {
    let (mut editor, _, project) = project_editor();
    editor.command(ADD_INSP);
    let entity = editor.state.selected.unwrap();
    let source = "assets/Emitter.prefab.ron";
    let saved = me_scene::save_prefab_subtree(&mut editor.app.world, entity, &project.0, source).unwrap();
    for (owner, link) in saved.links { editor.app.world.entity_mut(owner).insert(link); }
    let path = project.0.join(source);
    let source_bytes = fs::read(&path).unwrap();
    let overrides = |editor: &Editor| editor.app.world.get::<me_scene::PrefabInstanceNode>(entity).unwrap().overridden_fields.clone();
    assert!(overrides(&editor).is_empty());
    let history = editor.history();

    editor.click(SHAPE);
    editor.click("CanvasPick_Particle3DShape_1");
    editor.group(&[("shape.radius", "3")]);
    editor.click(SPACE);
    editor.click("CanvasPick_Particle3DSpace_1");
    editor.group(&[("spread_degrees", "37")]);
    editor.group(&[("gravity[0]", "1"), ("gravity[1]", "-2"), ("gravity[2]", "3")]);
    let expected = ["particle_system_3d.shape", "particle_system_3d.simulation_space", "particle_system_3d.spread_degrees", "particle_system_3d.gravity"];
    let keys = overrides(&editor);
    assert_eq!(keys.len(), expected.len());
    assert!(expected.into_iter().all(|key| keys.contains(key)));
    assert_eq!(editor.history(), (history.0 + 5, 0));
    let authored = editor.value().clone();
    for _ in 0..5 { editor.state.undo(&mut editor.app).unwrap(); }
    assert!(overrides(&editor).is_empty());
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    for _ in 0..5 { editor.state.redo(&mut editor.app).unwrap(); }
    assert_eq!(overrides(&editor), keys);
    assert_eq!(editor.value(), &authored);
    assert_eq!(fs::read(path).unwrap(), source_bytes);
}

#[test]
fn particle_3d_inspector_drag_rejection_cancel_and_dual_selector() {
    let mut editor = Editor::new(EditorState::default());
    let entity = editor.state.selected.unwrap();
    editor.app.world.entity_mut(entity).insert(ParticleSystem2D::default());
    editor.command(ADD_INSP);
    editor.state.scene_dirty = false;
    let before = editor.history();
    assert_eq!(selected_kind(&editor.state, &editor.app, entity), Some(PreviewKind::TwoD));
    assert_eq!(editor.tree().iter().filter(|(_, node)| node.name == PREVIEW).count(), 1);
    editor.click(PREVIEW);
    editor.click(&format!("CanvasPick_{PREVIEW}_1"));
    assert_eq!(selected_kind(&editor.state, &editor.app, entity), Some(PreviewKind::ThreeD));

    editor.group(&[("direction[1]", "0")]);
    assert_eq!(fields::current(&editor.state), Some("direction[1]"));
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "direction");
    editor.key(KeyCode::Escape);
    editor.group(&[("lifetime[0]", "3")]);
    assert_eq!(editor.state.particle_3d_inspector.issue.as_ref().unwrap().field, "lifetime[1]");
    editor.click("Particle3DFoldOverLifetime");
    assert!(fields::current(&editor.state).is_none());
    editor.click("Particle3DSizeCurve");
    assert!(editor.state.particle_3d_inspector.curve.as_ref().is_some_and(|curve| !curve.can_delete()));
    editor.group(&[("key.multiplier", "3")]);
    editor.click("Particle3DCurveCancel");
    editor.group(&[("seed", "1")]);
    assert_eq!(editor.value(), &ParticleSystem3D::default());
    assert_eq!(editor.history(), before);
    assert!(!editor.state.scene_dirty);

    let (tree, [x, y]) = editor.center("Particle3DField_rate_per_second");
    editor.mouse(&tree, [x, y], ElementState::Pressed);
    editor.input.handle_cursor_moved(x + 30.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.key(KeyCode::Escape);
    editor.mouse(&tree, [x + 30.0, y], ElementState::Released);
    assert_eq!(editor.value().rate_per_second, 10.0);
    assert_eq!(editor.history(), before);
    assert!(!editor.state.scene_dirty);

    let (tree, [x, y]) = editor.center("Particle3DField_rate_per_second");
    editor.mouse(&tree, [x, y], ElementState::Pressed);
    editor.input.handle_cursor_moved(x + 12.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.input.handle_cursor_moved(x + 60.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.history(), before);
    editor.mouse(&tree, [x + 60.0, y], ElementState::Released);
    assert_eq!(editor.value().rate_per_second, 10.2);
    assert_eq!(editor.history().0, before.0 + 1);
    editor.input.modifiers = winit::keyboard::ModifiersState::CONTROL;
    editor.key(KeyCode::KeyZ);
    assert_eq!(editor.value().rate_per_second, 10.0);
    editor.key(KeyCode::KeyY);
    assert_eq!(editor.value().rate_per_second, 10.2);

    editor.input.modifiers = winit::keyboard::ModifiersState::empty();
    crate::particle_preview::sync(&mut editor.state, &mut editor.app, std::time::Instant::now());
    let overlay = crate::particle_preview::input::ROOT;
    let (tree, start) = editor.center("Particle3DField_rate_per_second");
    let rect = find_rect(&tree, overlay).unwrap();
    let end = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert!(crate::controls_ctx::region_at(&tree, end[0], end[1], &[overlay]).is_some());
    let expected = 10.2 + ((end[0] - start[0]) as f64 / 3.0).round() * 0.01;
    let before_release = editor.history();
    editor.mouse(&tree, start, ElementState::Pressed);
    editor.mouse(&tree, end, ElementState::Released);
    assert!((f64::from(editor.value().rate_per_second) - expected).abs() < 0.0001);
    assert_eq!(editor.history().0, before_release.0 + 1);
    assert_eq!(editor.state.selected, Some(entity));
    assert_eq!(editor.state.particle_preview.playback(), crate::particle_preview::Playback::Ready);
}

#[test]
fn particle_3d_inspector_widths_warning_and_hit_rectangles() {
    let mut editor = Editor::new(EditorState::default());
    editor.command(ADD_INSP);
    editor.command("Particle3DAddBurst");
    let entity = editor.state.selected.unwrap();
    editor.app.world.get_mut::<ParticleSystem3D>(entity).unwrap().sprite_path = "assets/missing-long-texture-reference.png".into();
    editor.app.world.get_mut::<ParticleSystem3D>(entity).unwrap().shape = ParticleShape3D::Box { half_extents: [0.5; 3] };
    for width in [440.0, 320.0, 300.0, 299.0, 260.0, 259.0, 200.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("TestInspector", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        build(&mut tree, &editor.app, &editor.state, root, entity, width);
        tree.set_root(root);
        tree.compute_layout(width, 1800.0);
        for id in [SHAPE, SPACE, "Particle3DField_spread_degrees", "Particle3DField_direction[0]", "Particle3DField_direction[2]", "Particle3DField_bursts[0].time_seconds",
            "Particle3DField_bursts[0].count", "Particle3DDeleteBurst_0", TEXTURE, "Particle3DLocateTexture", "Particle3DField_max_particles"] {
            let rect = find_rect(&tree, id).unwrap();
            assert!(rect.width >= 24.0 && rect.height >= 24.0 && rect.x >= 0.0 && rect.x + rect.width <= width + 0.1, "{width} {id}: {rect:?}");
            assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
        }
        for (field, count) in [("shape.half_extents", 3), ("direction", 3), ("gravity", 3), ("start_speed", 2), ("lifetime", 2), ("start_size", 2)] {
            let label = find_rect(&tree, &format!("{field}::label")).unwrap();
            let first = find_rect(&tree, &format!("Particle3DField_{field}[0]")).unwrap();
            if width < 260.0 { assert!(label.y + label.height <= first.y, "{width} {field}"); }
            if width >= 320.0 { assert!(label.x + label.width <= first.x, "{width} {field}"); }
            let mut end = 0.0;
            for axis in 0..count {
                let id = format!("Particle3DField_{field}[{axis}]");
                let rect = find_rect(&tree, &id).unwrap();
                assert_eq!(rect.y, first.y, "{width} {id}");
                assert!(rect.width >= 54.0 && rect.x >= end && rect.x + rect.width <= width, "{width} {id}: {rect:?}");
                assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
                end = rect.x + rect.width;
            }
        }
        assert!(tree.iter().any(|(_, node)| node.name.starts_with("Particle3DTexture::warning")));
    }
    let before = editor.history();
    editor.command("Particle3DRevealTexture");
    assert_eq!(editor.state.particle_3d_inspector.focus.as_deref(), Some(TEXTURE));
    editor.command("Particle3DLocateTexture");
    assert_eq!(editor.state.canvas_picker.as_deref(), Some(TEXTURE));
    assert_eq!(editor.history(), before);
    editor.command(&format!("CanvasPick_{TEXTURE}_none"));
    assert!(sprite_ref(editor.value()).is_empty());
    assert!(!editor.tree().iter().any(|(_, node)| node.name.starts_with("Particle3DTexture::warning")));
}

#[test]
fn particle_3d_inspector_curve_scroll_and_keyboard_focus() {
    let mut editor = Editor::new(EditorState::default());
    editor.command(ADD_INSP);
    editor.command("Particle3DColorCurve");
    let layout = |editor: &mut Editor| build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 260.0, 180.0);
    let tree = layout(&mut editor);
    let scroll = find_rect(&tree, "Particle3DCurveScroll").unwrap();
    for name in ["Particle3DCurveApply", "Particle3DCurveCancel"] {
        let rect = find_rect(&tree, name).unwrap();
        assert!(rect.y >= scroll.y + scroll.height && rect.y + rect.height <= 180.0, "{name}: {rect:?}");
        assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), name);
    }
    let order = editor.state.particle_3d_inspector.order.borrow().iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
    let last_channel = order.iter().position(|name| name == "Particle3DField_key.rgba[3]").unwrap();
    editor.state.particle_3d_inspector.focus = Some(order[last_channel + 1].clone());
    editor.input.modifiers = winit::keyboard::ModifiersState::SHIFT;
    editor.key(KeyCode::Tab);
    let tree = layout(&mut editor);
    assert_eq!(fields::current(&editor.state), Some("key.rgba[3]"));
    let field = find_rect(&tree, &order[last_channel]).unwrap();
    assert!(field.y >= scroll.y && field.y + field.height <= scroll.y + scroll.height + 0.1, "{field:?} in {scroll:?}");
    editor.input.modifiers = winit::keyboard::ModifiersState::empty();
    editor.key(KeyCode::Tab);
    assert_eq!(editor.state.particle_3d_inspector.focus.as_ref(), Some(&order[last_channel + 1]));
}

#[test]
fn particle_3d_inspector_backend_picker_and_status_note() {
    let mut editor = Editor::new(EditorState::default());
    editor.command(ADD_INSP);
    assert_eq!(editor.value().simulation_backend, ParticleSimulationBackend3D::Auto);
    editor.state.particle_3d_inspector.backend_status = "CPU · ParticleCollision3D".into();
    let tree = editor.tree();
    assert!(find_rect(&tree, BACKEND).is_some());
    assert!(find_rect(&tree, "Particle3DBackendStatus::text-0").is_some());

    let before = editor.history();
    editor.click(BACKEND);
    editor.click(&format!("CanvasPick_{BACKEND}_1"));
    assert_eq!(editor.value().simulation_backend, ParticleSimulationBackend3D::Cpu);
    editor.click(BACKEND);
    editor.click(&format!("CanvasPick_{BACKEND}_2"));
    assert_eq!(editor.value().simulation_backend, ParticleSimulationBackend3D::Gpu);
    assert_eq!(editor.history(), (before.0 + 2, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.value().simulation_backend, ParticleSimulationBackend3D::Cpu);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.value().simulation_backend, ParticleSimulationBackend3D::Gpu);
}
