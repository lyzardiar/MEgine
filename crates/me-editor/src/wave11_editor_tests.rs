use crate::control_actions::handle_unity_command;
use crate::controls::terrain_brush;
use crate::inspector_terrain_3d::{ADD_LIGHTMAP, CREATE_TERRAIN};
use crate::lighting_panel::lightmap_gi::{self, GiPhase, SECTION as GI_SECTION};
use crate::state::EditorState;
use me_app::App;
use me_physics::ColliderGeometry3D;
use me_render::{
    BakedLightmap3D, BakedLightmapAtlas, LightmapBakeMode, Terrain3D, TerrainBrushMode,
    TerrainRayHit, apply_terrain_brush, bake_scene_lightmaps,
};
use me_scene::lightmap_bake::build_bake_scene_input;
use me_scene::terrain_runtime::sync_terrain_colliders;
use me_scene::{SceneOp, TransactionBatch};
use std::fs;
use std::path::Path;

fn temp_project() -> (me_project::StagingDir, EditorState, App) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/wave11-editor-tests");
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

#[test]
fn create_terrain_syncs_heightfield_collider_and_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();
    assert!(handle_unity_command(CREATE_TERRAIN, &mut state, &mut app, None));

    let entity = state.selected.expect("created terrain should be selected");
    let terrain = app.world.get::<Terrain3D>(entity).expect("Terrain3D component missing");
    assert_eq!(terrain.resolution, 65);
    assert!(terrain.heights.iter().any(|&h| h > 0.0));

    let geom = app
        .world
        .get::<ColliderGeometry3D>(entity)
        .expect("ColliderGeometry3D should be synced");
    match geom {
        ColliderGeometry3D::HeightField { nrows, ncols, heights, scale } => {
            assert_eq!(*nrows, 65);
            assert_eq!(*ncols, 65);
            assert_eq!(heights.len(), 65 * 65);
            assert!((scale[0] - terrain.size_x).abs() < 1e-4);
            assert!((scale[2] - terrain.size_z).abs() < 1e-4);
        }
        other => panic!("expected HeightField collider, got {other:?}"),
    }

    assert!(handle_unity_command(ADD_LIGHTMAP, &mut state, &mut app, None));
    assert!(app.world.get::<BakedLightmap3D>(entity).is_some());
    state.undo(&mut app);
    assert!(app.world.get::<BakedLightmap3D>(entity).is_none());
    state.redo(&mut app);
    assert!(app.world.get::<BakedLightmap3D>(entity).is_some());

    // Undo lightmap + terrain creation.
    state.undo(&mut app);
    state.undo(&mut app);
    assert!(app.world.get::<Terrain3D>(entity).is_none());

    state.redo(&mut app);
    sync_terrain_colliders(&mut app.world);
    let restored = state.selected.or_else(|| {
        let mut q = app.world.query::<(me_ecs::Entity, &Terrain3D)>();
        q.iter(&app.world).next().map(|(e, _)| e)
    });
    assert!(restored.is_some());
    assert!(app.world.get::<ColliderGeometry3D>(restored.unwrap()).is_some());
}

#[test]
fn terrain_brush_raise_and_splat_commit_single_undoable_stroke() {
    let (_stage, mut state, mut app) = temp_project();
    assert!(handle_unity_command(CREATE_TERRAIN, &mut state, &mut app, None));
    let entity = state.selected.unwrap();

    let original = app.world.get::<Terrain3D>(entity).unwrap().clone();
    let original_heights = original.heights.clone();
    let original_splats = original.splat_weights.clone();

    // Raise stroke simulated through brush state + release transaction commit.
    assert!(terrain_brush::handle_command(
        "TerrainBrush_Raise",
        &mut state.tools.terrain_brush,
        Some(&mut app.world),
    ));
    state.tools.terrain_brush.radius = 12.0;
    state.tools.terrain_brush.strength = 2.0;
    state.tools.terrain_brush.stroke_before = Some(original.clone());
    state.tools.terrain_brush.dragging_entity = Some(entity);
    {
        let brush = state.tools.terrain_brush.effective_brush().unwrap();
        let mut terrain = app.world.get_mut::<Terrain3D>(entity).unwrap();
        assert!(apply_terrain_brush(&mut terrain, &brush, [0.0, 0.0], 0.15));
    }
    state.tools.terrain_brush.stroke_dirty = true;
    terrain_brush::release(&mut state, &mut app);

    let after_raise = app.world.get::<Terrain3D>(entity).unwrap().clone();
    assert_ne!(after_raise.heights, original_heights);

    // PaintSplat stroke on layer 3 (Snow).
    assert!(terrain_brush::handle_command(
        "TerrainBrush_Splat",
        &mut state.tools.terrain_brush,
        Some(&mut app.world),
    ));
    assert!(terrain_brush::handle_command(
        "TerrainBrushLayer_3",
        &mut state.tools.terrain_brush,
        Some(&mut app.world),
    ));
    state.tools.terrain_brush.stroke_before = Some(after_raise.clone());
    state.tools.terrain_brush.dragging_entity = Some(entity);
    {
        let brush = state.tools.terrain_brush.effective_brush().unwrap();
        assert_eq!(brush.mode, TerrainBrushMode::PaintSplat { layer: 3 });
        let mut terrain = app.world.get_mut::<Terrain3D>(entity).unwrap();
        assert!(apply_terrain_brush(&mut terrain, &brush, [0.0, 0.0], 0.25));
    }
    state.tools.terrain_brush.stroke_dirty = true;
    terrain_brush::release(&mut state, &mut app);

    let after_splat = app.world.get::<Terrain3D>(entity).unwrap().clone();
    assert_ne!(after_splat.splat_weights, after_raise.splat_weights);

    // Undo splat -> undo raise -> exact original arrays restored.
    state.undo(&mut app);
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().splat_weights, after_raise.splat_weights);
    state.undo(&mut app);
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().heights, original_heights);
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().splat_weights, original_splats);

    // Redo both strokes -> exact final state restored.
    state.redo(&mut app);
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().heights, after_raise.heights);
    state.redo(&mut app);
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().splat_weights, after_splat.splat_weights);
}

#[test]
fn gi_lightmap_baker_produces_atlas_and_handles_panel_commands() {
    let (_stage, mut state, mut app) = temp_project();

    // Verify LightSec_GI panel state transitions.
    assert!(!state.tools.light_folded.contains(GI_SECTION));
    assert!(lightmap_gi::command(&mut state, &mut app, GI_SECTION));
    assert!(state.tools.light_folded.contains(GI_SECTION));
    assert!(lightmap_gi::command(&mut state, &mut app, GI_SECTION));
    assert!(!state.tools.light_folded.contains(GI_SECTION));
    assert!(lightmap_gi::command(&mut state, &mut app, "LightGiRes_128"));
    assert_eq!(state.tools.lightmap_gi.settings.resolution, 128);
    assert!(lightmap_gi::command(&mut state, &mut app, "LightGiBounces_1"));
    assert_eq!(state.tools.lightmap_gi.settings.bounces, 1);
    assert!(lightmap_gi::command(&mut state, &mut app, "LightGiSamples_16"));
    assert_eq!(state.tools.lightmap_gi.settings.hemisphere_samples, 16);
    assert!(lightmap_gi::command(&mut state, &mut app, "LightGiMode_Full"));
    assert_eq!(state.tools.lightmap_gi.settings.mode, LightmapBakeMode::FullBaked);
    assert!(lightmap_gi::command(&mut state, &mut app, "LightGiDenoiseToggle"));
    assert!(!state.tools.lightmap_gi.settings.denoise);
    assert_eq!(state.tools.lightmap_gi.phase, GiPhase::Idle);

    // Build minimal static scene (cube + point light) and bake at low cost.
    let cube = state
        .commit_tx(
            &mut app,
            TransactionBatch {
                label: "SpawnStaticCube".into(),
                ops: vec![SceneOp::Spawn {
                    name: "StaticCube".into(),
                    tag: "Untagged".into(),
                    translation: [0.0, 0.5, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [2.0, 1.0, 2.0],
                    mesh: Some((0, [0.8, 0.8, 0.8, 1.0], 0.0, 0.8, 0)),
                    point_light: None,
                }],
            },
        )
        .unwrap()[0];
    app.world.entity_mut(cube).insert(me_scene::SceneStatic(true));
    let _light = state
        .commit_tx(
            &mut app,
            TransactionBatch {
                label: "SpawnLight".into(),
                ops: vec![SceneOp::Spawn {
                    name: "GiPoint".into(),
                    tag: "Untagged".into(),
                    translation: [0.0, 3.0, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                    mesh: None,
                    point_light: Some(([1.0, 0.9, 0.75], 20.0, 15.0)),
                }],
            },
        )
        .unwrap()[0];
    let _ = cube;
    app.tick_edit_only();

    let env = crate::preview_lighting::viewport_environment(&state);
    let input = build_bake_scene_input(&mut app.world, &env, &|_| None);
    let mut settings = state.tools.lightmap_gi.settings.clone();
    settings.resolution = 64;
    settings.bounces = 1;
    settings.hemisphere_samples = 8;
    let atlas = bake_scene_lightmaps(&input, &settings, None).expect("lightmap bake should succeed");
    assert_eq!(atlas.resolution, 64);
    assert_eq!(atlas.mode, LightmapBakeMode::FullBaked);
    assert!(!atlas.slices_rgba16f.is_empty());
    assert!(!atlas.entities.is_empty());
}

#[test]
fn lightmap_gi_reset_bumps_generation_cancels_job_and_rejects_stale_apply() {
    let (_stage, mut state, _app) = temp_project();
    let scene_a = state.project_root.join("assets/A.mscene.ron");
    let scene_b = state.project_root.join("assets/B.mscene.ron");
    state.active_scene_path = Some(scene_a.clone());

    let gi = &mut state.tools.lightmap_gi;
    let initial_gen = gi.scene_generation;
    let progress = gi.spawn_test_job(Some(scene_a.clone()));
    gi.last_summary = Some("stale summary".into());
    gi.status = "Baking".into();
    assert!(gi.running());
    assert!(!progress.is_cancelled());

    gi.reset_for_scene_change();
    assert_eq!(gi.scene_generation, initial_gen.wrapping_add(1));
    assert!(!gi.running());
    assert!(progress.is_cancelled());
    assert!(gi.needs_gpu_clear());
    assert_eq!(gi.phase, GiPhase::Idle);
    assert!(gi.status.is_empty());
    assert!(gi.last_summary.is_none());

    let atlas = BakedLightmapAtlas {
        resolution: 16,
        mode: LightmapBakeMode::IndirectOnly,
        slices_rgba16f: Vec::new(),
        entities: Vec::new(),
    };

    // Stale generation from Scene A must be rejected.
    gi.set_pending_apply_for_test(initial_gen, atlas.clone(), Some(scene_b.clone()));
    assert!(gi.take_valid_pending_apply(false, &Some(scene_b.clone())).is_none());

    // Current generation must be rejected while playing or when scene path mismatches.
    let current_gen = gi.scene_generation;
    gi.set_pending_apply_for_test(current_gen, atlas.clone(), Some(scene_b.clone()));
    assert!(gi.take_valid_pending_apply(true, &Some(scene_b.clone())).is_none());
    gi.set_pending_apply_for_test(current_gen, atlas.clone(), Some(scene_a));
    assert!(gi.take_valid_pending_apply(false, &Some(scene_b.clone())).is_none());

    // Matching generation, scene path, and Edit mode is accepted.
    gi.set_pending_apply_for_test(current_gen, atlas, Some(scene_b.clone()));
    assert!(gi.take_valid_pending_apply(false, &Some(scene_b)).is_some());
}

#[test]
fn terrain_brush_cancel_restores_pre_stroke_heights_and_clears_state() {
    let (_stage, mut state, mut app) = temp_project();
    assert!(handle_unity_command(CREATE_TERRAIN, &mut state, &mut app, None));
    let entity = state.selected.unwrap();

    let original = app.world.get::<Terrain3D>(entity).unwrap().clone();
    let original_heights = original.heights.clone();

    assert!(terrain_brush::handle_command(
        "TerrainBrush_Raise",
        &mut state.tools.terrain_brush,
        Some(&mut app.world),
    ));
    state.tools.terrain_brush.radius = 12.0;
    state.tools.terrain_brush.strength = 2.0;
    state.tools.terrain_brush.stroke_before = Some(original.clone());
    state.tools.terrain_brush.dragging_entity = Some(entity);
    state.tools.terrain_brush.hover_hit = Some(TerrainRayHit {
        world_pos: me_base::Vec3::ZERO,
        local_xz: [0.0, 0.0],
        normal: me_base::Vec3::Y,
        distance: 10.0,
    });
    {
        let brush = state.tools.terrain_brush.effective_brush().unwrap();
        let mut terrain = app.world.get_mut::<Terrain3D>(entity).unwrap();
        assert!(apply_terrain_brush(&mut terrain, &brush, [0.0, 0.0], 0.2));
    }
    state.tools.terrain_brush.stroke_dirty = true;
    assert_ne!(app.world.get::<Terrain3D>(entity).unwrap().heights, original_heights);

    // Explicit cancel restores heights and clears transient state.
    assert!(terrain_brush::cancel(&mut state.tools.terrain_brush, Some(&mut app.world)));
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().heights, original_heights);
    assert!(state.tools.terrain_brush.dragging_entity.is_none());
    assert!(state.tools.terrain_brush.stroke_before.is_none());
    assert!(!state.tools.terrain_brush.stroke_dirty);
    assert!(state.tools.terrain_brush.hover_hit.is_none());

    // Switching brush modes during a dirty stroke also cancels and restores heights.
    state.tools.terrain_brush.stroke_before = Some(original);
    state.tools.terrain_brush.dragging_entity = Some(entity);
    {
        let brush = state.tools.terrain_brush.effective_brush().unwrap();
        let mut terrain = app.world.get_mut::<Terrain3D>(entity).unwrap();
        assert!(apply_terrain_brush(&mut terrain, &brush, [0.0, 0.0], 0.2));
    }
    state.tools.terrain_brush.stroke_dirty = true;
    assert_ne!(app.world.get::<Terrain3D>(entity).unwrap().heights, original_heights);

    assert!(terrain_brush::handle_command(
        "TerrainBrush_Lower",
        &mut state.tools.terrain_brush,
        Some(&mut app.world),
    ));
    assert_eq!(app.world.get::<Terrain3D>(entity).unwrap().heights, original_heights);
    assert!(state.tools.terrain_brush.dragging_entity.is_none());
    assert!(!state.tools.terrain_brush.stroke_dirty);
}
