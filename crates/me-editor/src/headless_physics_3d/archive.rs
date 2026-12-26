use super::{Replay, SIDE, capture_game, new_renderer, evidence::{Event, Fixture, Result, physics, require}};
use me_asset::AssetMeta;
use me_physics::{Collider3D, PhysicsSettings3D, RigidBody3D};
use me_scene::{SceneOp, TransactionBatch, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn round_trip(project: &Path, scene: &Path, output: &Path) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    let before = capture_scene_document(&mut replay.app.world, "round trip");
    let drop = fixture.entity(101);
    let sensor = fixture.entity(102);
    let mut body = *replay.app.world.get::<RigidBody3D>(drop).ok_or("fixture ball body missing")?;
    body.linear_damping = 0.125;
    body.lock_rotation = [true, false, true];
    let mask = 1u32 << 31;
    let settings = PhysicsSettings3D { gravity: [0.01, -9.4, -0.01] };
    let mut shape = *replay.app.world.get::<Collider3D>(drop).ok_or("fixture ball collider missing")?;
    shape.collision_mask = mask;
    shape.density = 1.25;
    let ops = vec![
        SceneOp::SetRigidBody3D { entity_bits: drop.to_bits(), body: Some(body) },
        SceneOp::SetCollider3D { entity_bits: drop.to_bits(), collider: Some(shape) },
        SceneOp::SetCollisionMasks3D { updates: vec![(sensor.to_bits(), mask)] },
        SceneOp::SetSceneLayer { entity_bits: drop.to_bits(), layer: 31 },
        SceneOp::SetSceneLayer { entity_bits: sensor.to_bits(), layer: 31 },
        SceneOp::SetPhysicsSettings3D(settings),
    ];
    replay.state.commit_tx(&mut replay.app, TransactionBatch { label: "3D Physics archival round trip".into(), ops })
        .ok_or("3D authoring transaction was rejected")?;
    let changed = capture_scene_document(&mut replay.app.world, "round trip");
    require(changed != before && changed.physics_3d == settings && changed.physics_2d == before.physics_2d,
        || "3D gravity or 2D settings isolation failed".into())?;
    for id in [101, 102] {
        let actor = changed.entities.iter().find(|entity| entity.stable_id == id).ok_or("missing high-layer actor")?;
        require(actor.layer == 31 && actor.collider_3d.is_some_and(|collider| collider.collision_mask == mask), || format!("missing Layer 31 mask on #{id}"))?;
    }
    replay.state.undo(&mut replay.app).ok_or("undo did not apply")?;
    require(capture_scene_document(&mut replay.app.world, "round trip") == before, || "undo lost authoring data".into())?;
    replay.state.redo(&mut replay.app).ok_or("redo did not apply")?;
    require(capture_scene_document(&mut replay.app.world, "round trip") == changed, || "redo lost authoring data".into())?;

    let subdir = output.join("archive");
    fs::create_dir(&subdir).map_err(|err| err.to_string())?;
    let ron = subdir.join("round-trip.mscene.ron");
    let bin = subdir.join("round-trip.mscene.bin");
    let authored_side = fs::read(project.join(SIDE)).map_err(|err| err.to_string())?;
    for path in [&ron, &bin] { fs::write(AssetMeta::sidecar_path(path), &authored_side).map_err(|err| err.to_string())?; }
    save_scene_ron(&ron, &changed).map_err(|err| err.to_string())?;
    save_scene_bin(&bin, &changed).map_err(|err| err.to_string())?;
    for (path, roundtrip) in [(&ron, load_scene_ron(&ron)), (&bin, load_scene_bin(&bin))] {
        require(roundtrip.map_err(|error| error.to_string())? == changed, || format!("archive fields changed in {}", path.display()))?;
        require(fs::read(AssetMeta::sidecar_path(path)).map_err(|err| err.to_string())? == authored_side, || format!("sidecar changed for {}", path.display()))?;
    }
    require(fs::read(project.join(SIDE)).map_err(|err| err.to_string())? == authored_side, || "project fixture sidecar was changed".into())?;

    let mut high = Replay::open(project, &bin)?;
    let actors = Fixture::read(&mut high.app.world)?;
    high.pause_at_zero()?;
    let mut pair = Vec::new();
    for step in 1..=60 {
        high.step(step)?;
        pair.extend(actors.events(&high.app.world, step)?.into_iter().filter(|event| (event.first, event.second) == (102, 101)));
    }
    let signatures: Vec<_> = pair.iter().map(Event::signature).collect();
    require(signatures == [("trigger", "enter", 102, 101), ("trigger", "exit", 102, 101)], || format!("Layer 31 mutual trigger got {signatures:?}"))?;
    Ok(json!({ "formats": ["RON", "binary"], "sidecar_bytes": authored_side.len(), "layer": 31, "mask": "0x80000000",
        "events": pair.iter().map(Event::json).collect::<Vec<_>>(), "archives": [ron, bin] }))
}

pub(super) fn legacy(source: &Path, output: &Path, capture: bool) -> Result<Value> {
    let mut historical = Vec::new();
    for version in 3..=8 {
        let path = source.join(format!("crates/me-scene/tests/fixtures/legacy-v{version}.bin"));
        let scene = load_scene_bin(&path).map_err(|err| format!("MSCENE{version:02}: {err}"))?;
        defaults(&scene)?;
        historical.push(format!("MSCENE{version:02}"));
    }
    let path = source.join("crates/me-scene/tests/fixtures/legacy-v2.ron");
    let scene = load_scene_ron(&path).map_err(|err| format!("legacy v2 PBR fixture: {err}"))?;
    defaults(&scene)?;
    let mut app = crate::build_editor_app(true);
    let mut state = crate::state::EditorState::default();
    state.project_root = source.join("assets/pbr-showcase");
    state.game_aspect = crate::state::GameAspect::Free;
    me_scene::format::try_restore_scene_snapshot(&mut app.world, &scene).map_err(|error| error.to_string())?;
    app.tick_fixed_once();
    let engine = physics(&app.world)?;
    let extracted = app.world.resource::<me_render::ExtractedScene>();
    require(engine.rigid_body_set.is_empty() && engine.collider_set.is_empty() && extracted.active_camera.is_some()
        && !extracted.draws.is_empty(), || "PBR showcase lost its camera/draws or gained 3D physics handles".into())?;
    let draws = extracted.draws.len();
    let render = if capture {
        let (_, mut compositor) = new_renderer()?;
        Some(capture_game(&mut compositor, &mut Replay { app, state }, &output.join("legacy-pbr.png"))?)
    } else { None };
    Ok(json!({ "historical": historical, "pbr_scene": path, "extracted_draws": draws, "capture": render }))
}

fn defaults(scene: &me_scene::SceneAsset) -> Result {
    require(scene.physics_3d == PhysicsSettings3D::default() && !scene.entities.is_empty()
        && scene.entities.iter().all(|actor| actor.rigid_body_3d.is_none() && actor.collider_3d.is_none()), || format!("legacy scene defaults invalid for {}", scene.name))
}
