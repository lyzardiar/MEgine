//! CO-07 scene loading and Player archive receipt.

use super::{Player, Result, message, require, shared, write_json};
use me_base::Vec2;
use me_ecs::{SceneRecordId, World};
use me_physics::{CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, QueryFilter2D, RuntimeBodyBinding,
    sample_physics_2d, sync_bodies_and_colliders_2d};
use me_scene::{SceneName, scene_record_id};
use serde_json::{Value, json};
use shared::{GROUP_A, GROUP_B, GROUP_NAME, LEGACY_BIN, LEGACY_RON, POINT_A, POINT_B, SOURCE_A, SOURCE_B, TILE_GROUP, TILEMAP, entity, owners, physics};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};

pub(super) fn run(player: &mut Player, output: &Path, saved_ron: &Path, saved_bin: &Path) -> Result {
    let root = output.join("archive-project");
    let setup = (|| -> Result {
        fs::create_dir(&root).map_err(|error| format!("create fresh Player project {}: {error}", root.display()))?;
        fs::create_dir(root.join("assets")).map_err(message)?;
        fs::write(root.join(me_project::PROJECT_FILE), r#"(schema_version: 1, name: "Composite Archive QA", engine_version: "2.0.0-alpha.0", startup_scene: "assets/legacy41.mscene.ron")"#).map_err(message)?;
        Ok(())
    })();
    let mut cases = vec![case("CO-07.saved", &setup, |steps| saved(player, &root, saved_ron, saved_bin, steps))];
    let legacy_setup = setup.and_then(|()| install_legacy(&root));
    cases.push(case("CO-07.legacy", &legacy_setup, |steps| legacy(player, &root, steps)));
    cases.push(case("CO-07.tilemap-slot", &legacy_setup, |steps| tilemap_slot(player, &root, steps)));
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed;
    let report = output.join("player-archive-receipt.json");
    write_json(&report, &json!({"schema_version": 1, "host": "player", "exit_code": u8::from(failed != 0), "cases": cases}))?;
    println!("Composite Collider 2D Player: {passed} passed, {failed} failed; {}", report.display());
    for case in cases.iter().filter(|case| case["passed"] == false) { eprintln!("{} {}", case["id"], case["error"]); }
    require(failed == 0, || format!("see {}", report.display()))
}

fn install_legacy(root: &Path) -> Result {
    shared::install(root)?;
    // Player preflight resolves the Tile's Sprite GUID before building collision geometry.
    let textures = root.join("assets/particles-2d-collision/textures");
    fs::create_dir_all(&textures).map_err(message)?;
    fs::write(textures.join("seam_tile.png"), include_bytes!("../../../../assets/particles-2d-collision/textures/seam_tile.png")).map_err(message)?;
    fs::write(textures.join("seam_tile.png.meta"), include_bytes!("../../../../assets/particles-2d-collision/textures/seam_tile.png.meta")).map_err(message)
}

fn case(id: &str, setup: &Result, check: impl FnOnce(&mut Vec<Value>) -> Result) -> Value {
    let mut steps = Vec::new();
    let result = setup.clone().and_then(|()| catch_unwind(AssertUnwindSafe(|| check(&mut steps)))
        .unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into()))
            .unwrap_or_else(|| "probe panicked".into()))));
    json!({"id": id, "passed": result.is_ok(), "error": result.err(), "steps": steps})
}

fn saved(player: &mut Player, root: &Path, ron: &Path, bin: &Path, steps: &mut Vec<Value>) -> Result {
    let mut documents = Vec::new();
    let mut profiles = Vec::new();
    for (kind, source) in [("ron", ron), ("bin", bin)] {
        let path = root.join("assets").join(format!("author-saved.mscene.{kind}"));
        fs::copy(source, &path).map_err(|error| format!("stage Editor {kind} {}: {error}", source.display()))?;
        player.load(root, &path)?;
        let document = crate::read_player_scene(&path)?;
        let world = &mut player.app().world;
        for id in [SOURCE_A, SOURCE_B] {
            let source = entity(world, id)?;
            let authored = document.entities.iter().find(|record| record.stable_id == id).and_then(|record| record.collider_2d.as_ref())
                .ok_or_else(|| format!("Editor saved collider #{id} missing"))?;
            require(world.get::<me_physics::Collider2D>(source) == Some(authored), || format!("Player changed authored collider #{id}"))?;
        }
        let profile = saved_profile(world)?;
        steps.push(json!({"checkpoint": format!("13-reopened-{kind}"), "file": source, "observations": profile}));
        profiles.push(profile);
        documents.push(document);
    }
    require(documents[0] == documents[1] && profiles[0] == profiles[1], || "Editor saved RON and binary differ in authored fields or Player runtime observations".into())
}

fn saved_profile(world: &mut World) -> Result<Value> {
    let (a, b, group) = (entity(world, SOURCE_A)?, entity(world, SOURCE_B)?, entity(world, GROUP_B)?);
    require(entity(world, GROUP_A).is_err(), || "deleted group #101 was recreated".into())?;
    let mut names = world.query::<(&SceneRecordId, &SceneName, &CompositeCollider2D)>();
    let replacements: Vec<_> = names.iter(world).filter_map(|(id, name, _)| (name.0 == GROUP_NAME).then_some(id.0)).collect();
    require(replacements.len() == 1, || "saved scene must contain exactly one same-name replacement group".into())?;
    let replacement = entity(world, replacements[0])?;

    let missing = RuntimeBodyBinding::Missing(GROUP_A);
    let bound = RuntimeBodyBinding::Entity { entity: group, stable_id: GROUP_B };
    require(world.get::<CompositeMember2D>(a).is_some_and(|member| member.group == missing)
        && world.get::<CompositeMember2D>(b).is_some_and(|member| member.group == bound), || "Player restored incorrect missing or valid references".into())?;
    let physics = physics(world);
    require(physics.composite_member_status(a) == Some(CompositeMemberStatus2D::Fallback { group: None, issue: CompositeIssue2D::MissingGroup(GROUP_A) })
        && physics.composite_member_status(b) == Some(CompositeMemberStatus2D::Consumed { group }), || "Player published incorrect member statuses".into())?;
    require(physics.composite_snapshot(replacement).is_none() && physics.composite_group_issue(replacement) == Some(CompositeIssue2D::Empty),
        || "same-name replacement captured the missing member".into())?;
    let union = physics.composite_snapshot(group).ok_or("group #102 has no published union")?;
    require((union.area - 2.0).abs() <= 1e-4 && union.rings.len() == 1 && !union.rings[0].is_hole && union.rings[0].vertices.len() == 4,
        || "group #102 expected a single rectangular outer ring of area 2".into())?;
    let sample = sample_physics_2d(world, &[], &[], &[]);
    require(sample.fixed_step == 0 && sample.fixed_dt == 1.0 / 60.0 && sample.events.triggers.is_empty() && sample.events.collisions.is_empty(),
        || "saved scene must publish its F0 geometry before stepping".into())?;

    let mut queries = Vec::new();
    for (point, id) in [(POINT_A, SOURCE_A), (POINT_B, GROUP_B)] {
        let hit = physics.raycast(Vec2::new(point[0], 3.0), Vec2::NEG_Y, 5.0, true, QueryFilter2D::default()).ok_or_else(|| format!("saved F0 ray missed #{id}"))?;
        let point_owners = owners(world, point);
        let ray_owner = scene_record_id(world, hit.entity);
        require(point_owners == [id] && ray_owner == Some(id) && (hit.toi - 2.5).abs() <= 1e-4 && hit.normal.dot(Vec2::Y) >= 0.99 && !hit.is_sensor,
            || format!("saved queries at {point:?} expected #{id}, got {point_owners:?} and {ray_owner:?} {hit:?}"))?;
        queries.push(json!({"point": point, "owners": point_owners, "ray": {"owner": ray_owner, "toi": hit.toi, "point": hit.point.to_array(), "normal": hit.normal.to_array()}}));
    }
    Ok(json!({"fixed_step": sample.fixed_step, "members": [
        {"stable_id": SOURCE_A, "binding": missing, "status": "Fallback", "published_group": null},
        {"stable_id": SOURCE_B, "binding": bound, "status": "Consumed", "published_group": GROUP_B}],
        "missing_group": GROUP_A, "same_name_replacement": replacements[0], "union": {"stable_id": GROUP_B, "area": union.area, "rings":
            union.rings.iter().map(|ring| json!({"hole": ring.is_hole, "island": ring.island, "vertices": ring.vertices})).collect::<Vec<_>>()}, "queries": queries}))
}

fn legacy(player: &mut Player, root: &Path, steps: &mut Vec<Value>) -> Result {
    let [ron, bin] = [LEGACY_RON, LEGACY_BIN].map(|name| root.join("assets").join(name));
    require(crate::read_player_scene(&ron)? == crate::read_player_scene(&bin)?, || "old RON and MSCENE41 decoded to different authored fields".into())?;
    let mut profiles = Vec::new();
    for path in [ron, bin] {
        player.load(root, &path)?;
        shared::require_legacy_world(&mut player.app().world)?;
        let profile = shared::legacy_profile(player.app())?;
        steps.push(json!({"checkpoint": "legacy-fixed-steps", "file": path, "observations": profile}));
        profiles.push(profile);
    }
    require(profiles[0] == profiles[1], || "old RON and MSCENE41 differ in query, event or Tilemap chunk traces".into())
}

fn tilemap_slot(player: &mut Player, root: &Path, steps: &mut Vec<Value>) -> Result {
    let path = root.join("assets").join(LEGACY_RON);
    player.load(root, &path)?;
    let app = player.app();
    let compare_slots = shared::slot_checkpoint(&mut app.world)?;
    let (tilemap, group) = (entity(&mut app.world, TILEMAP)?, entity(&mut app.world, TILE_GROUP)?);
    app.world.entity_mut(group).insert(CompositeCollider2D::default());
    app.world.entity_mut(tilemap).insert(CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id: TILE_GROUP } });
    sync_bodies_and_colliders_2d(&mut app.world);
    steps.push(compare_slots(&app.world)?);
    steps.push(shared::slot_trigger_trace(app)?);
    Ok(())
}
