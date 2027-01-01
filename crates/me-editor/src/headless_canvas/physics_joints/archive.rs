//! Scene document save, current binary round-trip, and frozen 2D Physics fixtures.

use super::*;
use me_base::Vec2;
use me_physics::{FixedJoint2D, HingeJoint2D, PhysicsEventKind as Event, PhysicsEvents2D, PhysicsWorld2D, QueryFilter2D, RuntimeBodyBinding};
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch, capture_scene_document, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin};

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    let project = output.join("archive-project");
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    let mut archive_editor = Verification::with_gpu(&project, WIDE, std::sync::Arc::clone(&editor.gpu));
    let mut guids = Vec::new();
    for (tag, scene) in [("main", MAIN), ("broken", BROKEN)] {
        let path = project.join(scene);
        let meta = fs::read(me_asset::AssetMeta::sidecar_path(&path))?;
        let info = me_asset::AssetMeta::read(&path, scene, me_asset::ImporterKind::Scene)?;
        assert_eq!(info.importer, me_asset::ImporterKind::Scene);
        guids.push(info.guid);
        round_trip(&mut archive_editor, output, scene, &path, tag, &meta)?;
    }

    assert_ne!(guids[0], guids[1], "Main and BrokenRef must have distinct GUIDs");

    let mut archive_world = me_ecs::World::new();
    let mut plain_world = me_ecs::World::new();
    plain_world.spawn((me_ecs::LocalTransform::IDENTITY, me_scene::SceneName("JointFreeNode".into())));
    let plain_doc = capture_scene_document(&mut plain_world, "JointFreeCurrent");
    let plain_ron = output.join("joint-free-current.mscene.ron");
    let plain_bin = output.join("joint-free-current.mscene.bin");
    me_scene::save_scene_ron(&plain_ron, &plain_doc)?;
    save_scene_bin(&plain_bin, &plain_doc)?;
    let frozen = [plain_ron, plain_bin];
    for path in &frozen {
        let name = path.file_name().unwrap().to_string_lossy();
        let scene = if name.ends_with(".ron") { load_scene_ron(path)? } else { load_scene_bin(path)? };
        assert_eq!(scene.schema_version, me_scene::SCENE_SCHEMA_VERSION);
        restore_scene_snapshot(&mut archive_world, &scene);
        assert!(archive_world.query::<&FixedJoint2D>().iter(&archive_world).next().is_none(), "{name} gained a fixed joint");
        assert!(archive_world.query::<&HingeJoint2D>().iter(&archive_world).next().is_none(), "{name} gained a hinge joint");
    }
    legacy_physics(editor)?;
    write_json(&output.join("archives.json"), &json!({ "current_round_trips": ["Main", "BrokenRef"],
        "frozen_archives": frozen.iter().map(|path| path.file_name().unwrap().to_string_lossy()).collect::<Vec<_>>(),
        "old_fixture": "physics-2d-mvp: F0/F90 raycast, counts, transforms and events",
        "sidecar_bytes_unchanged": true, "unique_scene_guids": true }))
}

fn round_trip(editor: &mut Verification, output: &Path, relative: &str, path: &Path, tag: &str, meta: &[u8]) -> VerifyResult {
    let name = load_scene_ron(path)?.name;
    open(editor, relative)?;
    let owner = select(editor, "Limited_Arm");
    let orphan = editor.entity("Orphaned_Crate");
    let before = *editor.app.world.get::<HingeJoint2D>(owner).unwrap();
    let edited = HingeJoint2D { collide_connected: !before.collide_connected, ..before };
    let edit = SceneOp::SetCanvasComponent { entity_bits: owner.to_bits(), component: Box::new(CanvasComponentEdit::HingeJoint2D(Some(edited))) };
    assert!(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Joint archive proof".into(), ops: vec![edit] }).is_some());
    assert_eq!(editor.app.world.get::<HingeJoint2D>(owner), Some(&edited));
    let expected_orphan = if tag == "broken" { RuntimeBodyBinding::Missing(40) } else {
        RuntimeBodyBinding::Entity { entity: editor.entity("Removable_Anchor"), stable_id: 40 }
    };
    assert_eq!(editor.app.world.get::<HingeJoint2D>(orphan).unwrap().connected_body, expected_orphan);
    let expected = capture_scene_document(&mut editor.app.world, &name);
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert!(!editor.state.scene_dirty, "scene save failed");
    assert_eq!(fs::read(me_asset::AssetMeta::sidecar_path(path))?, meta);
    assert_eq!(load_scene_ron(path)?, expected, "RON round-trip");
    let bin = output.join(format!("{tag}-round-trip.mscene.bin"));
    save_scene_bin(&bin, &expected)?;
    assert_eq!(load_scene_bin(&bin)?, expected, "binary round-trip");
    open(editor, relative)?;
    assert_eq!(capture_scene_document(&mut editor.app.world, &name), expected, "Editor document reopen");
    Ok(())
}

fn legacy_physics(editor: &mut Verification) -> VerifyResult {
    open(editor, LEGACY)?;
    let [floor, gate, falling, slider, pushed] = ["Static_Floor", "Sensor_DropGate", "Dynamic_Crate", "Kinematic_Slider", "Dynamic_SliderBox"].map(|name| editor.entity(name));
    runtime::play(editor);
    let physics = editor.app.world.resource::<PhysicsWorld2D>();
    assert_eq!((physics.rigid_body_count(), physics.collider_count(), physics.joint_count()), (5, 6, 0));
    let filter = QueryFilter2D { include_sensors: true, ..Default::default() };
    let hits = physics.raycast_all(Vec2::new(-3.0, 4.5), Vec2::NEG_Y, 10.0, true, filter);
    assert_eq!(hits.iter().map(|hit| hit.entity).collect::<Vec<_>>(), [falling, gate, floor]);
    let mut gate_events = [0, 0];
    let mut floor_enter = false;
    for _ in 0..90 {
        runtime::step(editor, 1);
        let events = editor.app.world.resource::<PhysicsEvents2D>();
        for e in &events.triggers {
            if (e.sensor, e.other) == (gate, falling) { gate_events[usize::from(e.kind == Event::Exit)] += 1; }
        }
        floor_enter |= events.collisions.iter().any(|e| e.kind == Event::Enter &&
            [e.entity_a, e.entity_b].contains(&floor) && [e.entity_a, e.entity_b].contains(&falling));
    }
    assert_eq!(gate_events, [1, 1]);
    assert!(floor_enter);
    let world = &editor.app.world;
    let crate_pos = runtime::position(world, falling);
    let slider_pos = runtime::position(world, slider);
    assert!((-2.55..=-2.45).contains(&crate_pos.y) && (3.48..=3.52).contains(&slider_pos.x) && runtime::position(world, pushed).x >= 4.45);
    assert_eq!(world.resource::<PhysicsWorld2D>().joint_count(), 0);
    editor.click("PlayButton");
    Ok(())
}
