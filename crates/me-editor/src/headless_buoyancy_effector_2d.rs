use crate::headless_physics_3d::evidence::{require, sha256};
use crate::physics_2d::{BUOYANCY_EDGE, BUOYANCY_TICK, buoyancy_effector, buoyancy_guides};
use crate::state::{EditorLayout, EditorState};
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{BuoyancyEffector2D, Collider2D, ColliderShape2D, buoyancy_surface_2d};
use me_project::{Project, Role, StartupReporter};
use me_scene::{SceneName, TransactionLog, buoyancy_effector_2d_probe as probe, load_scene_ron, save_scene_ron};
use me_ui::{UiTree, dock::DockTab};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    probe::arguments(args).map(|options| options.and_then(|(output, project)| run(&output, &project)))
}

fn run(output: &Path, root: &Path) -> Result<(), String> {
    me_base::init_telemetry(true);
    let project = Project::open(root).map_err(message)?;
    let scene = project.scene(None, Role::Editor, true).map_err(message)?.absolute;
    if !scene.to_string_lossy().ends_with(".mscene.ron") { return Err("Editor startup scene must be an authored .mscene.ron".into()); }
    let mut reporter = StartupReporter::new(None, Role::Editor, root, None).map_err(message)?;
    reporter.acquire_project_activity(&project.root).map_err(message)?;
    let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(message)?;
    let parent = fs::canonicalize(parent).map_err(message)?;
    let stage = me_project::StagingDir::new(&parent).map_err(message)?;
    let mut editor = Editor::new(&project.root, &project.assets);
    editor.open(&scene)?;
    let mut cases = Vec::new();
    let first_step = editor.play().and_then(|()| probe::first_step(&mut editor.app, &scene));
    editor.stop();
    cases.push(first_step.unwrap_or_else(|error| failed("BE2-07", error)));
    cases.extend(buoyancy_effector::verify_authoring());
    cases.push(case("BE2-U03", editor.open(&scene).and_then(|_| projection(&mut editor))));
    cases.push(case("BE2-U05", editor.open(&scene).and_then(|_| visibility(&mut editor))));
    let source = load_scene_ron(&scene).map_err(message)?;
    cases.push(case("BE2-U06", save_reopen(&source, stage.path())));
    probe::write_report(output, "Editor", cases)
}

fn case(id: &str, result: Result<Value, String>) -> Value {
    match result {
        Ok(evidence) => json!({ "case": id, "passed": true, "evidence": evidence }),
        Err(error) => failed(id, error),
    }
}

fn failed(id: &str, error: String) -> Value { json!({ "case": id, "passed": false, "error": error }) }
fn message(error: impl std::fmt::Display) -> String { error.to_string() }

struct Editor { state: EditorState, app: App }

impl Editor {
    fn new(project: &Path, assets: &Path) -> Self {
        let mut state = EditorState::for_project(project.to_owned(), assets.to_owned());
        state.apply_layout(EditorLayout::Default);
        Self { state, app: crate::build_editor_app(true) }
    }

    fn open(&mut self, path: &Path) -> Result<Entity, String> {
        self.stop();
        self.state.open_scene_document(path, &mut self.app)?;
        require(self.state.active_scene_path.as_deref() == Some(path), || format!("Editor did not open {}", path.display()))?;
        self.state.scene_is_2d = true;
        self.state.show_gizmos = true;
        self.select_liquid()
    }

    fn select_liquid(&mut self) -> Result<Entity, String> {
        let entity = probe::find_entity(&mut self.app.world, probe::LIQUID_ID)?;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    fn play(&mut self) -> Result<(), String> {
        self.state.enter_play_mode(&mut self.app);
        require(self.state.game_live() && self.state.play_step_count == 0, || "Editor did not enter Play at step zero".into())
    }

    fn stop(&mut self) {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
    }

    fn scene_nodes(&mut self) -> Value {
        let mut tree = UiTree::new();
        crate::viewport_tabs::build_scene_pane(&mut tree, &mut self.app, &self.state, 640.0, 480.0);
        scene_nodes(&tree)
    }

    fn height(&self, entity: Entity) -> Option<f32> {
        let value = *self.app.world.get::<BuoyancyEffector2D>(entity)?;
        buoyancy_surface_2d(&self.app.world, entity, value).height
    }
}

impl Drop for Editor {
    fn drop(&mut self) { self.stop(); }
}

fn scene_nodes(tree: &UiTree) -> Value {
    let nodes = |name: &str| tree.iter().filter(|(_, node)| node.name == name).map(|(_, node)| json!({
        "position": node.style.absolute_pos, "size": [node.style.width, node.style.height],
        "color": node.style.fill_color, "pointer_transparent": node.style.hit_test_transparent,
    })).collect::<Vec<_>>();
    json!({ "boundary": nodes(BUOYANCY_EDGE), "ticks": nodes(BUOYANCY_TICK), "colliders": nodes("scene_view::physics_outline") })
}

fn boundary_count(nodes: &Value) -> usize { nodes["boundary"].as_array().map_or(0, Vec::len) }

fn projection(editor: &mut Editor) -> Result<Value, String> {
    let liquid = editor.select_liquid()?;
    let target = probe::find_entity(&mut editor.app.world, probe::TARGET_ID)?;
    let parent = editor.app.world.spawn((SceneName("Projection parent".into()),
        LocalTransform::from_trs(Vec3::new(3.0, 4.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 1.0)))).id();
    editor.app.world.entity_mut(liquid).insert((ParentEntity(parent), LocalTransform::from_translation(Vec3::X),
        BuoyancyEffector2D { surface_offset: -0.5, ..Default::default() }));
    editor.app.tick_edit_only();
    require(editor.height(liquid).is_some_and(|height| (height - 1.5).abs() < 1e-5), || "parented surface height differs from 1.5 m".into())?;
    let size = Vec2::new(640.0, 416.0);
    let mut frames = Vec::new();
    for (index, (distance, y)) in [(10.0, 0.0), (3.0, 1.0)].into_iter().enumerate() {
        editor.state.cam_distance = distance;
        editor.state.cam_target = Vec3::new(1.0, y, 0.0);
        editor.app.world.entity_mut(liquid).insert(Collider2D { shape: ColliderShape2D::Ball { radius: 0.05 }, ..Default::default() });
        editor.app.world.entity_mut(target).insert(Collider2D { shape: if index == 0 { ColliderShape2D::Ball { radius: 1.0 } }
            else { ColliderShape2D::Cuboid { half_extents: [1.0, 1.0] } }, ..Default::default() });
        let mut target_transform = editor.app.world.get_mut::<LocalTransform>(target).ok_or("missing target transform")?;
        target_transform.rotation = Quat::from_rotation_z(0.6).to_array();
        target_transform.translation[1] = 1.5;
        editor.app.world.get_mut::<LocalTransform>(liquid).ok_or("missing liquid transform")?.rotation = Quat::from_rotation_z(0.9).to_array();
        editor.app.world.get_mut::<LocalTransform>(liquid).ok_or("missing liquid transform")?.scale = [0.2, -3.0, 1.0];
        editor.app.tick_edit_only();
        let guides = buoyancy_guides(&editor.app, &editor.state, size).ok_or("missing visible surface guides")?;
        let [a, b] = guides.edge;
        let expected_y = (1.0 - (1.5 - y) / (distance * 0.45_f32).max(0.5)) * size.y * 0.5;
        require(a.distance(Vec2::new(0.0, expected_y)) <= 1.0 && b.distance(Vec2::new(size.x, expected_y)) <= 1.0,
            || format!("clipped projection differs from y={expected_y}: {a:?} {b:?}"))?;
        require(guides.ticks.len() == 2 && guides.ticks.iter().all(|[a, b]| (*b - *a).distance(Vec2::Y * 6.0) < 0.01),
            || "surface ticks do not point toward projected world -Y".into())?;
        let nodes = editor.scene_nodes();
        require(boundary_count(&nodes) == 1 && nodes["colliders"].as_array().is_some_and(|nodes| !nodes.is_empty()), || "surface or independent Collider outline is missing".into())?;
        require(nodes["boundary"][0]["pointer_transparent"] == true, || "surface boundary intercepts pointer events".into())?;
        frames.push(json!({ "camera_distance": distance, "camera_y": y, "viewport": size.to_array(), "expected_y": expected_y,
            "endpoints": guides.edge.map(|point| point.to_array()), "ticks": guides.ticks.iter().map(|tick| tick.map(|point| point.to_array())).collect::<Vec<_>>(),
            "boundary": nodes["boundary"], "collider_strokes": nodes["colliders"].as_array().map(Vec::len) }));
    }
    let narrow = buoyancy_guides(&editor.app, &editor.state, Vec2::new(32.0, 120.0)).ok_or("missing narrow guide")?;
    require(narrow.ticks.len() == 1 && (narrow.ticks[0][0].x - 16.0).abs() < 0.01, || "short visible boundary must have one midpoint tick".into())?;
    editor.state.cam_target.y = 100.0;
    require(boundary_count(&editor.scene_nodes()) == 0 && editor.height(liquid).is_some_and(|height| (height - 1.5).abs() < 1e-5),
        || "offscreen surface changed height or kept a boundary".into())?;
    Ok(json!({ "surface_y": 1.5, "views": frames, "short_view_tick_count": narrow.ticks.len(), "offscreen_boundary_count": 0 }))
}

fn visibility(editor: &mut Editor) -> Result<Value, String> {
    let liquid = editor.select_liquid()?;
    let initial = editor.height(liquid).ok_or("missing author height")?;
    let baseline = boundary_count(&editor.scene_nodes());
    require(baseline == 1, || "baseline surface guide missing".into())?;
    let mut counts = serde_json::Map::new();
    crate::physics_2d::handle_command(buoyancy_effector::FOLD, &mut editor.state, &mut editor.app);
    let folded = boundary_count(&editor.scene_nodes());
    crate::physics_2d::handle_command(buoyancy_effector::FOLD, &mut editor.state, &mut editor.app);
    require(folded == baseline, || "Inspector fold changed surface visibility".into())?;
    editor.state.select_entity(None, &editor.app);
    counts.insert("empty_selection".into(), json!(boundary_count(&editor.scene_nodes())));
    editor.select_liquid()?;
    editor.state.hidden_entities.insert(liquid.to_bits());
    counts.insert("hidden".into(), json!(boundary_count(&editor.scene_nodes())));
    editor.state.hidden_entities.remove(&liquid.to_bits());
    editor.state.show_gizmos = false;
    counts.insert("gizmos_off".into(), json!(boundary_count(&editor.scene_nodes())));
    editor.state.show_gizmos = true;
    editor.state.scene_is_2d = false;
    counts.insert("scene_3d".into(), json!(boundary_count(&editor.scene_nodes())));
    editor.state.scene_is_2d = true;
    let game_pane = |editor: &mut Editor| {
        let mut tree = UiTree::new();
        crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, 640.0, 480.0);
        boundary_count(&scene_nodes(&tree))
    };
    counts.insert("game_docked".into(), json!(game_pane(editor)));
    editor.state.dock.toggle_maximize(DockTab::new("game_view", "Game", true));
    let workspace = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 1200.0, 700.0);
    counts.insert("game_maximized".into(), json!(boundary_count(&scene_nodes(&workspace))));
    editor.state.dock.toggle_maximize(DockTab::new("game_view", "Game", true));
    require(counts.values().all(|value| value == 0) && boundary_count(&editor.scene_nodes()) == baseline, || "surface overlay visibility gates failed".into())?;

    let history = |editor: &Editor| {
        let log = editor.app.world.resource::<TransactionLog>();
        (log.undo_labels(), log.redo_labels(), editor.state.scene_dirty)
    };
    editor.state.edit_selected_transform(&mut editor.app, |transform| transform.translation[2] += 0.25, "Move liquid depth");
    let before = history(editor);
    editor.play()?;
    let runtime = editor.select_liquid()?;
    crate::physics_2d::begin_field("CanvasEdit_P2_BuoyancyOffset_0", &mut editor.state, &editor.app);
    require(!crate::physics_2d::buoyancy_draft_active(&editor.state), || "runtime author field remained editable".into())?;
    editor.app.world.get_mut::<LocalTransform>(runtime).ok_or("missing runtime transform")?.translation[1] += 0.5;
    editor.app.tick(0.0);
    let play = editor.height(runtime);
    let live_nodes = editor.scene_nodes();
    editor.state.toggle_pause();
    editor.app.world.get_mut::<LocalTransform>(runtime).ok_or("missing paused transform")?.translation[1] += 0.25;
    editor.app.tick_edit_only();
    let pause = editor.height(runtime);
    let paused_nodes = editor.scene_nodes();
    editor.app.world.get_mut::<LocalTransform>(runtime).ok_or("missing step transform")?.translation[1] += 0.25;
    editor.state.step_play_frame(&mut editor.app);
    let step = editor.height(runtime);
    let step_nodes = editor.scene_nodes();
    require([play, pause, step] == [Some(initial + 0.5), Some(initial + 0.75), Some(initial + 1.0)], || format!("runtime surface heights: {play:?}, {pause:?}, {step:?}"))?;
    require([&live_nodes, &paused_nodes, &step_nodes].into_iter().all(|nodes| boundary_count(nodes) == baseline)
        && live_nodes["boundary"] != paused_nodes["boundary"] && paused_nodes["boundary"] != step_nodes["boundary"],
        || "runtime surface boundary did not track Play, Pause, and Step".into())?;
    editor.stop();
    let restored = editor.select_liquid()?;
    require(editor.height(restored) == Some(initial) && history(editor) == before, || "Stop did not restore author height, dirty flag, and history".into())?;
    Ok(json!({ "hidden_boundary_counts": counts, "scene_boundary_count": baseline, "folded_boundary_count": folded,
        "play": { "height": play, "boundary": live_nodes["boundary"] }, "pause": { "height": pause, "boundary": paused_nodes["boundary"] },
        "step": { "height": step, "boundary": step_nodes["boundary"] },
        "restored_surface_y": initial, "restored_history": before }))
}

fn save_reopen(source: &me_scene::SceneAsset, stage: &Path) -> Result<Value, String> {
    let assets = stage.join("assets");
    fs::create_dir_all(&assets).map_err(message)?;
    let mut editor = Editor::new(stage, &assets);
    let value = BuoyancyEffector2D { surface_offset: -0.25, density: 2.0, linear_drag: 4.0, angular_drag: 8.0, affected_layers: 1 << 2, ..Default::default() };
    let mut results = Vec::new();
    for (name, expected) in [("enabled", Some(value)), ("closed", Some(BuoyancyEffector2D { enabled: false, ..value })), ("removed", None), ("legacy", None)] {
        let mut document = source.clone();
        let record = document.entities.iter_mut().find(|record| record.stable_id == probe::LIQUID_ID).ok_or("source is missing liquid stable ID 41")?;
        record.buoyancy_effector_2d = (name != "legacy").then_some(value);
        record.translation = [0.0, 0.25, 0.0];
        let path = assets.join(format!("{name}.mscene.ron"));
        if name == "legacy" {
            let text = ron::ser::to_string_pretty(&me_scene::SceneAsset { schema_version: 72, ..document }, ron::ser::PrettyConfig::default()).map_err(message)?;
            fs::write(&path, text).map_err(message)?;
        } else { save_scene_ron(&path, &document).map_err(message)?; }
        let hash_before = sha256(fs::File::open(&path).map_err(message)?)?;
        editor.open(&path)?;
        if name == "closed" {
            require(crate::physics_2d::handle_command(buoyancy_effector::ENABLE, &mut editor.state, &mut editor.app), || "Inspector did not toggle Enabled".into())?;
        }
        if name == "removed" {
            let open = crate::physics_2d::popup_press(buoyancy_effector::MENU, &mut editor.state, &mut editor.app);
            let removed = crate::physics_2d::popup_press(buoyancy_effector::REMOVE, &mut editor.state, &mut editor.app);
            require(open && removed, || "Inspector did not handle Remove Buoyancy Effector 2D".into())?;
        }
        if name != "legacy" { editor.state.save_current_scene(&mut editor.app); }
        let liquid = editor.open(&path)?;
        let actual = editor.app.world.get::<BuoyancyEffector2D>(liquid).copied();
        let boundary = boundary_count(&editor.scene_nodes());
        let inspector = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 1200.0, 700.0);
        let card = inspector.iter().any(|(_, node)| node.name == "P2BuoyancyHeader");
        let hash_after = sha256(fs::File::open(&path).map_err(message)?)?;
        require(actual == expected && card == expected.is_some() && !editor.state.scene_dirty && editor.height(liquid) == expected.map(|_| 0.0), || format!("{name}: wrong component, Inspector card, or dirty state after reopen"))?;
        require(match expected { Some(config) if config.enabled => boundary == 1, Some(_) => boundary > 1, None => boundary == 0 },
            || format!("{name}: wrong surface boundary style"))?;
        require(name != "legacy" || hash_before == hash_after, || "opening old RON rewrote the source".into())?;
        results.push(json!({ "variant": name, "stable_id": probe::LIQUID_ID, "author": actual, "surface_y": editor.height(liquid), "inspector_card": card,
            "boundary_strokes": boundary, "dirty": editor.state.scene_dirty, "sha256_before": hash_before, "sha256_after": hash_after }));
    }
    let prefab = prefab_reopen(&mut editor, source, &assets, value)?;
    Ok(json!({ "scenes": results, "prefab": prefab }))
}

fn prefab_reopen(editor: &mut Editor, source: &me_scene::SceneAsset, assets: &Path, value: BuoyancyEffector2D) -> Result<Value, String> {
    use me_asset::{AssetMeta, ImporterKind};
    use crate::inspector_panel::prefab::prefab_ops;
    use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SCENE_SCHEMA_VERSION, SerializedPrefabLink};

    let mut document = source.clone();
    let liquid = document.entities.iter_mut().find(|record| record.stable_id == probe::LIQUID_ID).ok_or("source is missing Prefab liquid")?;
    liquid.buoyancy_effector_2d = Some(value);
    liquid.translation = [0.0, 0.25, 0.0];
    let relative = "assets/Liquid.prefab.ron";
    let path = assets.join("Liquid.prefab.ron");
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Liquid".into(), entities: vec![liquid.clone()] };
    fs::write(&path, ron::to_string(&prefab).map_err(message)?).map_err(message)?;
    let meta = AssetMeta::for_path(relative, ImporterKind::Prefab);
    meta.write(&path).map_err(message)?;
    let field = "buoyancy_effector_2d.enabled";
    liquid.buoyancy_effector_2d = Some(BuoyancyEffector2D { enabled: false, ..value });
    liquid.prefab_link = Some(SerializedPrefabLink { source: PrefabSourceRef { guid: Some(meta.guid), path: relative.into() },
        instance_root_id: probe::LIQUID_ID, source_entity_id: probe::LIQUID_ID, overridden_fields: [field.to_owned()].into_iter().collect() });
    let path = assets.join("PrefabInstance.mscene.ron");
    save_scene_ron(&path, &document).map_err(message)?;
    editor.open(&path)?;
    editor.state.save_current_scene(&mut editor.app);
    let entity = editor.open(&path)?;
    let override_state = editor.app.world.get::<PrefabInstanceNode>(entity).is_some_and(|link| link.overridden_fields.contains(field));
    let closed = editor.app.world.get::<BuoyancyEffector2D>(entity).is_some_and(|current| *current == BuoyancyEffector2D { enabled: false, ..value });
    let closed_strokes = boundary_count(&editor.scene_nodes());
    require(override_state && closed && closed_strokes > 1, || "saved Prefab override did not restore a closed surface".into())?;
    crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 1200.0, 700.0);
    require(prefab_ops::right_click(buoyancy_effector::ENABLE, &mut editor.state, &mut editor.app, [0.0, 0.0]), || "Inspector did not open the Enabled Prefab field menu".into())?;
    require(prefab_ops::click("FieldCtx_RevertField", &mut editor.state, &mut editor.app), || "Inspector did not handle the Prefab revert".into())?;
    editor.state.save_current_scene(&mut editor.app);
    let entity = editor.open(&path)?;
    let inherited = editor.app.world.get::<PrefabInstanceNode>(entity).is_some_and(|link| !link.overridden_fields.contains(field));
    let strokes = boundary_count(&editor.scene_nodes());
    require(inherited && editor.app.world.get::<BuoyancyEffector2D>(entity) == Some(&value) && strokes == 1,
        || "Prefab revert did not restore the inherited enabled surface".into())?;
    Ok(json!({ "field": field, "stable_id": probe::LIQUID_ID, "override_strokes": closed_strokes, "inherited_strokes": strokes }))
}
