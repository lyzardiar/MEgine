//! Unit tests for Wave 8 Editor Authoring deliverables.

use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_asset::{AssetMeta, ImporterKind, MeshCompression, MeshPlatformTarget};
use me_base::spline_shape_2d::SplineEndCapMode2D;
use me_ecs::LocalTransform;
use me_physics::{Collider2D, ColliderShape2D, polygon2d::validate_polygon};
use me_render::{
    FoliageSway3D, InstancedFoliage3D, SpriteRenderer, SpriteShape2D, SpriteShapeColliderSync,
    TransparencyMode, WaterSurface3D,
};
use me_ui::{UiRect, UiTree};
use me_vfx::{ParticleSimulationBackend2D, ParticleSystem2D};
use std::fs;
use std::path::Path;
use winit::event::{ElementState, MouseButton};

fn temp_project() -> (me_project::StagingDir, std::path::PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir_all(&assets).unwrap();
    (stage, assets)
}

fn rgba_from_rows(rows: &[&str]) -> Vec<u8> {
    rows.iter()
        .flat_map(|row| row.bytes().flat_map(|px| [255, 255, 255, if px == b'#' { 255 } else { 0 }]))
        .collect()
}

#[test]
fn wave8_sprite_outline_multi_island_and_simplified_over_64_corners() {
    let (stage, assets) = temp_project();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);

    // Multi-island sprite -> MultiPolygon with 2 paths.
    let multi_rel = "assets/TwoIslands.png";
    let multi_path = stage.path().join(multi_rel);
    let multi_rows = ["#..##", "#..##"];
    image::RgbaImage::from_raw(5, 2, rgba_from_rows(&multi_rows)).unwrap().save(&multi_path).unwrap();
    let mut multi_meta = AssetMeta::for_path(multi_rel, ImporterKind::Sprite);
    multi_meta.sprite.pixels_per_unit = 1.0;
    multi_meta.write(&multi_path).unwrap();
    let multi_entity = app.world.spawn(SpriteRenderer {
        sprite_guid: Some(multi_meta.guid),
        sprite_path: multi_rel.into(),
        ..Default::default()
    }).id();
    state.select_entity(Some(multi_entity), &app);
    assert!(crate::physics_2d::handle_command("P2SpriteOutline", &mut state, &mut app));
    assert!(matches!(
        &app.world.get::<Collider2D>(multi_entity).unwrap().shape,
        ColliderShape2D::MultiPolygon { paths } if paths.len() == 2 && paths.iter().all(|p| validate_polygon(p).is_ok())
    ));

    // >64-corner comb sprite -> simplified valid single Polygon with <= 64 vertices.
    let comb_top = format!("{}#", "#.".repeat(17));
    let comb_bot = "#".repeat(comb_top.len());
    let comb_rows = [comb_top.as_str(), comb_bot.as_str()];
    let comb_rel = "assets/DetailedComb.png";
    let comb_path = stage.path().join(comb_rel);
    image::RgbaImage::from_raw(comb_top.len() as u32, 2, rgba_from_rows(&comb_rows)).unwrap().save(&comb_path).unwrap();
    let mut comb_meta = AssetMeta::for_path(comb_rel, ImporterKind::Sprite);
    comb_meta.sprite.pixels_per_unit = 1.0;
    comb_meta.write(&comb_path).unwrap();
    let comb_entity = app.world.spawn(SpriteRenderer {
        sprite_guid: Some(comb_meta.guid),
        sprite_path: comb_rel.into(),
        ..Default::default()
    }).id();
    state.select_entity(Some(comb_entity), &app);
    assert!(crate::physics_2d::handle_command("P2SpriteOutline", &mut state, &mut app));
    let shape = &app.world.get::<Collider2D>(comb_entity).unwrap().shape;
    assert!(matches!(shape, ColliderShape2D::Polygon { vertices } if vertices.len() <= 64 && validate_polygon(vertices).is_ok()));
}

#[test]
fn wave8_multipolygon_path_add_remove_and_vertex_delete_with_undo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = me_base::Vec3::ZERO;
    state.cam_distance = 10.0;
    let initial = Collider2D {
        shape: ColliderShape2D::Polygon { vertices: vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] },
        ..Default::default()
    };
    let entity = app.world.spawn((initial, LocalTransform::default(), me_ecs::WorldTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);

    // Add second path -> MultiPolygon (2 paths).
    assert!(crate::physics_2d::handle_command("P2AddPath", &mut state, &mut app));
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::MultiPolygon { paths } if paths.len() == 2));

    // Switch paths via Prev/Next and edit vertices.
    assert!(crate::physics_2d::handle_command("P2PrevPath", &mut state, &mut app));
    assert_eq!(crate::polygon_vertices::inspector_status(&state, &app, entity).unwrap().active_path, 0);
    assert!(crate::physics_2d::handle_command("P2NextPath", &mut state, &mut app));
    assert_eq!(crate::polygon_vertices::inspector_status(&state, &app, entity).unwrap().active_path, 1);

    // Select a vertex on active 4-vertex path and delete it via Inspector button.
    assert!(crate::physics_2d::handle_command("P2EditVertices", &mut state, &mut app));
    let viewport = UiRect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 };
    let model = crate::polygon_vertices::snapshot(&state, &app, viewport).unwrap();
    let v0 = model.handles.iter().find(|h| h.id == crate::polygon_vertices::HandleId::Vertex(0)).unwrap();
    assert!(crate::polygon_vertices::press(&mut state, &mut app, v0.screen, viewport));
    let empty_tree = UiTree::new();
    let _ = crate::polygon_vertices::pointer_button(&mut state, &mut app, &empty_tree, v0.screen, MouseButton::Left, ElementState::Released);
    assert!(crate::physics_2d::handle_command("P2DeleteVertex", &mut state, &mut app));
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::MultiPolygon { paths } if paths[1].len() == 3));
    assert!(state.undo(&mut app).is_some());
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::MultiPolygon { paths } if paths[1].len() == 4));

    // Remove second path -> collapses back to single Polygon; Undo restores MultiPolygon.
    assert!(crate::physics_2d::handle_command("P2RemovePath", &mut state, &mut app));
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::Polygon { .. }));
    assert!(state.undo(&mut app).is_some());
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::MultiPolygon { paths } if paths.len() == 2));
}

#[test]
fn wave8_open_sprite_shape_end_cap_and_collider_sync_with_undo() {
    use crate::inspector_2d::inspector_sprite_shape_2d::{CLOSED, COLLIDER_SYNC, END_CAP, REBUILD_COLLIDER, actions};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.focus_panel = FocusPanel::Inspector;
    let entity = app.world.spawn((SpriteShape2D::default(), LocalTransform::default(), me_ecs::WorldTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);

    // Toggle Closed -> Open.
    assert!(actions::command(CLOSED, &mut state, &mut app));
    assert!(!app.world.get::<SpriteShape2D>(entity).unwrap().is_closed);

    // Select Square end cap.
    assert!(actions::command(END_CAP, &mut state, &mut app));
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert!(actions::command("ShapePick_1", &mut state, &mut app));
    assert_eq!(app.world.get::<SpriteShape2D>(entity).unwrap().end_cap_mode, SplineEndCapMode2D::Square);

    // Enable Edge collider sync -> atomically creates Collider2D::Edge in the same transaction.
    assert!(actions::command(COLLIDER_SYNC, &mut state, &mut app));
    assert!(actions::command("ShapePick_1", &mut state, &mut app));
    assert_eq!(app.world.get::<SpriteShape2D>(entity).unwrap().collider_sync, SpriteShapeColliderSync::Edge);
    assert!(matches!(app.world.get::<Collider2D>(entity).map(|c| &c.shape), Some(ColliderShape2D::Edge { vertices }) if vertices.len() >= 2 && vertices.first() != vertices.last()));

    // Undo reverts BOTH SpriteShape2D.collider_sync AND the synced Collider2D atomically.
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SpriteShape2D>(entity).unwrap().collider_sync, SpriteShapeColliderSync::None);
    assert!(app.world.get::<Collider2D>(entity).is_none());

    // Redo restores both, then delete collider and explicitly invoke Rebuild Collider.
    assert!(state.redo(&mut app).is_some());
    app.world.entity_mut(entity).remove::<Collider2D>();
    assert!(actions::command(REBUILD_COLLIDER, &mut state, &mut app));
    assert!(matches!(app.world.get::<Collider2D>(entity).map(|c| &c.shape), Some(ColliderShape2D::Edge { .. })));

    // Open shape permits deleting control points down to 2 (MIN_OPEN_SPLINE_CONTROL_POINTS).
    assert!(crate::sprite_shape_gizmo::delete_point(&mut state, &mut app, entity, 3));
    assert!(crate::sprite_shape_gizmo::delete_point(&mut state, &mut app, entity, 2));
    assert_eq!(app.world.get::<SpriteShape2D>(entity).unwrap().control_points.len(), 2);
    assert!(!crate::sprite_shape_gizmo::delete_point(&mut state, &mut app, entity, 1));
}

#[test]
fn wave8_environment_3d_components_lighting_and_particle_backend_undo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn(LocalTransform::default()).id();
    state.select_entity(Some(entity), &app);

    // WaterSurface3D add / edit / undo.
    assert!(crate::inspector_environment_3d::command("AddComp_WaterSurface3D", &mut state, &mut app));
    assert!(app.world.get::<WaterSurface3D>(entity).is_some());
    assert!(crate::inspector_environment_3d::slider("Slider_WaterWaveSpeed", 0.5, &mut state, &mut app));
    assert!((app.world.get::<WaterSurface3D>(entity).unwrap().wave_speed - 5.0).abs() < 1e-4);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<WaterSurface3D>(entity).unwrap().wave_speed, WaterSurface3D::default().wave_speed);

    // FoliageSway3D add / edit / undo.
    assert!(crate::inspector_environment_3d::command("AddComp_FoliageSway3D", &mut state, &mut app));
    assert!(crate::inspector_environment_3d::slider("Slider_SwayBend", 0.25, &mut state, &mut app));
    assert!((app.world.get::<FoliageSway3D>(entity).unwrap().bend_amplitude - 0.5).abs() < 1e-4);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<FoliageSway3D>(entity).unwrap().bend_amplitude, FoliageSway3D::default().bend_amplitude);

    // InstancedFoliage3D add / scatter / clear / undo.
    assert!(crate::inspector_environment_3d::command("AddComp_InstancedFoliage3D", &mut state, &mut app));
    assert!(crate::inspector_environment_3d::command("Btn_FoliageScatterGrid", &mut state, &mut app));
    assert_eq!(app.world.get::<InstancedFoliage3D>(entity).unwrap().instances.len(), 16);
    assert!(crate::inspector_environment_3d::command("Btn_FoliageClearInstances", &mut state, &mut app));
    assert!(app.world.get::<InstancedFoliage3D>(entity).unwrap().instances.is_empty());
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<InstancedFoliage3D>(entity).unwrap().instances.len(), 16);

    // Lighting Procedural Sky, Foliage Wind, Transparency Mode + ProjectEnvironmentSettings sync.
    assert!(crate::preview_lighting::command(&mut state, &mut app, "LightSkyEnabledToggle"));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_SkyRayleigh", 0.5));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_WindSpeed", 0.3));
    assert!(crate::preview_lighting::command(&mut state, &mut app, "Btn_TransparencyWboit"));
    let env = crate::preview_lighting::viewport_environment(&state);
    assert!(env.procedural_sky.enabled);
    assert!((env.procedural_sky.rayleigh_strength - 2.0).abs() < 1e-4);
    assert!((env.foliage_wind.speed - 3.0).abs() < 1e-4);
    assert_eq!(env.transparency_mode, TransparencyMode::WeightedBlendedOit);

    let mut proj = me_project::environment_settings::ProjectEnvironmentSettings::default();
    crate::lighting_panel::sync_to_project_environment(&mut proj, &state.tools);
    let mut restored_tools = crate::tool_state::ToolWindowState::default();
    crate::lighting_panel::apply_from_project_environment(&mut restored_tools, &proj);
    assert_eq!(restored_tools.procedural_sky, state.tools.procedural_sky);
    assert_eq!(restored_tools.foliage_wind, state.tools.foliage_wind);
    assert_eq!(restored_tools.transparency_mode, TransparencyMode::WeightedBlendedOit);

    // Particle 2D Simulation Backend selector + undo.
    let ps = app.world.spawn((ParticleSystem2D::default(), LocalTransform::default())).id();
    state.select_entity(Some(ps), &app);
    assert!(crate::inspector_particle_2d::handle("CanvasPick_Particle2DSimBackend_2", &mut state, &mut app));
    assert_eq!(app.world.get::<ParticleSystem2D>(ps).unwrap().simulation_backend, ParticleSimulationBackend2D::Gpu);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<ParticleSystem2D>(ps).unwrap().simulation_backend, ParticleSimulationBackend2D::Cpu);
}

#[test]
fn wave8_mesh_import_settings_meta_roundtrip_preserves_guid() {
    let (stage, assets) = temp_project();
    let glb_path = assets.join("Hero.glb");
    fs::write(&glb_path, b"glTF").unwrap();
    let original = AssetMeta::for_path("assets/Hero.glb", ImporterKind::GltfMesh);
    let original_guid = original.guid;
    original.write(&glb_path).unwrap();

    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.selected_asset = Some(glb_path.clone());
    assert!(crate::mesh_import_inspector::command("MeshImp_Base_2", &mut state, &mut app));
    assert!(crate::mesh_import_inspector::command("MeshImp_Web_3", &mut state, &mut app));
    assert!(crate::mesh_import_inspector::command("MeshImp_Desktop_0", &mut state, &mut app));
    let draft = crate::mesh_import_inspector::current_draft(&glb_path);
    assert_eq!(draft.compression, MeshCompression::Medium);
    assert_eq!(draft.effective_compression(MeshPlatformTarget::Web), MeshCompression::High);
    assert_eq!(draft.effective_compression(MeshPlatformTarget::Desktop), MeshCompression::Off);
    assert_eq!(draft.effective_compression(MeshPlatformTarget::Android), MeshCompression::Medium);

    let saved = crate::mesh_import_inspector::apply_for_path(&glb_path, draft).unwrap();
    assert_eq!(saved.guid, original_guid);
    let reloaded = crate::mesh_import_inspector::load_settings(&glb_path);
    assert_eq!(reloaded, draft);

    // Revert discards unsaved draft changes.
    assert!(crate::mesh_import_inspector::command("MeshImp_Base_3", &mut state, &mut app));
    assert_eq!(crate::mesh_import_inspector::current_draft(&glb_path).compression, MeshCompression::High);
    assert!(crate::mesh_import_inspector::command("Btn_MeshImpRevert", &mut state, &mut app));
    assert_eq!(crate::mesh_import_inspector::current_draft(&glb_path), draft);
}
