use crate::control_actions::handle_unity_command;
use crate::gizmo_wave12;
use crate::inspector_wave12_actions::{
    self, ADD_PERCEPTION, ADD_STIMULUS, CREATE_AI_AGENT, CREATE_CLOTH, CREATE_SOFT_BODY,
    CREATE_VEHICLE,
};
use crate::state::EditorState;
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_physics::{Cloth3D, SoftBody3D, Vehicle3D};
use me_render::DynamicMesh3D;
use me_scene::{
    AiPerception3D, AiStimulusSource3D, BehaviorTreeAgent3D, NavAgent3D, SceneName,
};
use std::fs;
use std::path::Path;

fn temp_project() -> (me_project::StagingDir, EditorState, App) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/wave12-editor-tests");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let project = stage.path().join("Game");
    let assets = project.join("assets");
    fs::create_dir_all(&assets).unwrap();
    let mut state = EditorState::for_project(project, assets);
    let app = crate::build_editor_app(true);
    state.is_playing = false;
    state.is_paused = false;
    (stage, state, app)
}

fn find_by_name(app: &mut App, name: &str) -> Option<Entity> {
    let mut q = app.world.query::<(Entity, &SceneName)>();
    q.iter(&app.world).find(|(_, n)| n.0 == name).map(|(e, _)| e)
}

fn child_names(app: &mut App, parent: Entity) -> Vec<String> {
    let mut q = app.world.query::<(&ParentEntity, &SceneName)>();
    let mut out: Vec<String> = q
        .iter(&app.world)
        .filter(|(p, _)| p.0 == parent)
        .map(|(_, n)| n.0.clone())
        .collect();
    out.sort();
    out
}

#[test]
fn create_wave12_objects_and_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();

    // 1. AI Agent
    assert!(handle_unity_command(CREATE_AI_AGENT, &mut state, &mut app, None));
    let ai = state.selected.expect("AI Agent selected");
    assert!(app.world.get::<NavAgent3D>(ai).is_some());
    assert!(app.world.get::<BehaviorTreeAgent3D>(ai).is_some());
    assert!(app.world.get::<AiPerception3D>(ai).is_some());
    state.undo(&mut app);
    assert!(find_by_name(&mut app, "AI Agent").is_none());
    state.redo(&mut app);
    assert!(find_by_name(&mut app, "AI Agent").is_some());

    // 2. Vehicle + chassis + 4 wheel children
    assert!(handle_unity_command(CREATE_VEHICLE, &mut state, &mut app, None));
    let veh = state.selected.expect("Vehicle selected");
    assert!(app.world.get::<Vehicle3D>(veh).is_some());
    let children = child_names(&mut app, veh);
    assert_eq!(
        children,
        vec!["ChassisMesh", "Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR"]
    );
    state.undo(&mut app);
    assert!(find_by_name(&mut app, "Vehicle").is_none());
    assert!(find_by_name(&mut app, "Wheel_FL").is_none());
    state.redo(&mut app);
    let veh_restored = find_by_name(&mut app, "Vehicle").expect("Vehicle restored");
    assert_eq!(child_names(&mut app, veh_restored).len(), 5);

    // 3. Cloth with DynamicMesh3D preview
    assert!(handle_unity_command(CREATE_CLOTH, &mut state, &mut app, None));
    let cloth = state.selected.expect("Cloth selected");
    assert!(app.world.get::<Cloth3D>(cloth).is_some());
    assert!(app.world.get::<DynamicMesh3D>(cloth).is_some());
    state.undo(&mut app);
    assert!(find_by_name(&mut app, "Cloth").is_none());
    state.redo(&mut app);
    let cloth_restored = find_by_name(&mut app, "Cloth").expect("Cloth restored");
    assert!(app.world.get::<DynamicMesh3D>(cloth_restored).is_some());

    // 4. Soft Body with DynamicMesh3D preview
    assert!(handle_unity_command(CREATE_SOFT_BODY, &mut state, &mut app, None));
    let soft = state.selected.expect("Soft Body selected");
    assert!(app.world.get::<SoftBody3D>(soft).is_some());
    assert!(app.world.get::<DynamicMesh3D>(soft).is_some());
    state.undo(&mut app);
    assert!(find_by_name(&mut app, "Soft Body").is_none());
    state.redo(&mut app);
    let soft_restored = find_by_name(&mut app, "Soft Body").expect("Soft Body restored");
    assert!(app.world.get::<DynamicMesh3D>(soft_restored).is_some());
}

#[test]
fn wave12_component_edits_presets_and_sliders_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();

    // Add AiPerception3D & AiStimulusSource3D on AI Agent
    assert!(handle_unity_command(CREATE_AI_AGENT, &mut state, &mut app, None));
    let ai = state.selected.unwrap();
    assert!(handle_unity_command(ADD_STIMULUS, &mut state, &mut app, None));
    assert!(app.world.get::<AiStimulusSource3D>(ai).is_some());

    // Load Guard Alert preset on BehaviorTreeAgent3D
    let guard_name = me_ai::BehaviorTreeAsset::guard_alert_preset().name;
    assert!(handle_unity_command("W12BtPresetGuard", &mut state, &mut app, None));
    assert_eq!(
        app.world.get::<BehaviorTreeAgent3D>(ai).unwrap().inline_tree.as_ref().unwrap().name,
        guard_name
    );

    // Perception slider edit + undo/redo
    let old_range = app.world.get::<AiPerception3D>(ai).unwrap().config.vision_range;
    assert!(inspector_wave12_actions::slider("W12PercVisionRange", 0.5, &mut state, &mut app));
    let new_range = app.world.get::<AiPerception3D>(ai).unwrap().config.vision_range;
    assert!((new_range - old_range).abs() > 0.5);
    state.undo(&mut app);
    assert!((app.world.get::<AiPerception3D>(ai).unwrap().config.vision_range - old_range).abs() < 1e-4);
    state.redo(&mut app);
    assert!((app.world.get::<AiPerception3D>(ai).unwrap().config.vision_range - new_range).abs() < 1e-4);

    // Verify ADD_PERCEPTION on a blank empty object
    assert!(handle_unity_command("CreateEmptyBtn", &mut state, &mut app, None));
    let empty = state.selected.unwrap();
    assert!(handle_unity_command(ADD_PERCEPTION, &mut state, &mut app, None));
    assert!(app.world.get::<AiPerception3D>(empty).is_some());

    // Vehicle slider edit + undo
    assert!(handle_unity_command(CREATE_VEHICLE, &mut state, &mut app, None));
    let veh = state.selected.unwrap();
    let old_force = app.world.get::<Vehicle3D>(veh).unwrap().engine_force_max;
    assert!(inspector_wave12_actions::slider("W12VehEngineForce", 0.9, &mut state, &mut app));
    assert!((app.world.get::<Vehicle3D>(veh).unwrap().engine_force_max - old_force).abs() > 100.0);
    state.undo(&mut app);
    assert!((app.world.get::<Vehicle3D>(veh).unwrap().engine_force_max - old_force).abs() < 1e-2);

    // Cloth slider edit + undo
    assert!(handle_unity_command(CREATE_CLOTH, &mut state, &mut app, None));
    let cloth = state.selected.unwrap();
    let old_w = app.world.get::<Cloth3D>(cloth).unwrap().width;
    assert!(inspector_wave12_actions::slider("W12ClothWidth", 0.8, &mut state, &mut app));
    assert!((app.world.get::<Cloth3D>(cloth).unwrap().width - old_w).abs() > 0.5);
    state.undo(&mut app);
    assert!((app.world.get::<Cloth3D>(cloth).unwrap().width - old_w).abs() < 1e-3);

    // SoftBody slider edit + undo
    assert!(handle_unity_command(CREATE_SOFT_BODY, &mut state, &mut app, None));
    let soft = state.selected.unwrap();
    let old_mass = app.world.get::<SoftBody3D>(soft).unwrap().total_mass;
    assert!(inspector_wave12_actions::slider("W12SoftMass", 0.6, &mut state, &mut app));
    assert!((app.world.get::<SoftBody3D>(soft).unwrap().total_mass - old_mass).abs() > 1.0);
    state.undo(&mut app);
    assert!((app.world.get::<SoftBody3D>(soft).unwrap().total_mass - old_mass).abs() < 1e-3);
}

#[test]
fn asset_create_behavior_tree_writes_valid_mbt_and_meta() {
    let (_stage, mut state, mut app) = temp_project();
    assert!(handle_unity_command("AssetCreate_BehaviorTree", &mut state, &mut app, None));

    let path = state.selected_asset.clone().expect("created .mbt.ron should be selected");
    assert!(
        path.file_name().unwrap().to_string_lossy().ends_with(".mbt.ron"),
        "expected .mbt.ron file, got {}",
        path.display()
    );
    let bytes = fs::read(&path).unwrap();
    let parsed = me_ai::BehaviorTreeAsset::from_ron_bytes(&bytes).expect("valid .mbt.ron RON");
    parsed.validate().expect("behavior tree preset must validate");

    let meta_path = AssetMeta::sidecar_path(&path);
    assert!(meta_path.is_file(), "expected sidecar {}", meta_path.display());
    let rel = state.asset_rel(&path);
    let meta = AssetMeta::read(&path, &rel, ImporterKind::BehaviorTree).unwrap();
    assert_eq!(meta.importer, ImporterKind::BehaviorTree);
}

#[test]
fn gizmo_wave12_emits_lines_for_all_four_components() {
    let (_stage, mut state, mut app) = temp_project();
    state.show_gizmos = true;
    state.scene_is_2d = false;

    for cmd in [CREATE_AI_AGENT, CREATE_VEHICLE, CREATE_CLOTH, CREATE_SOFT_BODY] {
        assert!(handle_unity_command(cmd, &mut state, &mut app, None));
        let entity = state.selected.unwrap();
        let wt = app
            .world
            .get::<WorldTransform>(entity)
            .copied()
            .unwrap_or_default();
        let mut lines = Vec::new();
        gizmo_wave12::append_lines(&mut lines, &app, &state, Some(entity), Some(&wt));
        assert!(!lines.is_empty(), "expected gizmo lines for {cmd}");
    }
}
