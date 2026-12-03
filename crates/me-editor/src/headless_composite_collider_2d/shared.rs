//! CO-07 fixtures and deterministic physics observations shared by Editor and Player.

use super::{Result, message, require};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneRecordId, World, tilemap::{CellCoord, Tilemap}};
use me_physics::{CompositeCollider2D, CompositeMember2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, QueryFilter2D, TriggerEvent2D,
    sample_physics_2d, sync_bodies_and_colliders_2d};
use me_scene::scene_record_id;
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

pub(super) const GROUP_A: u64 = 101;
pub(super) const GROUP_B: u64 = 102;
pub(super) const SOURCE_A: u64 = 103;
pub(super) const SOURCE_B: u64 = 104;
pub(super) const GROUP_NAME: &str = "Assembly Group With A Deliberately Long Stable Reference";
pub(super) const POINT_A: [f32; 2] = [0.5, 0.0];
pub(super) const POINT_B: [f32; 2] = [3.5, 0.0];

pub(super) const LEGACY_RON: &str = "legacy41.mscene.ron";
pub(super) const LEGACY_BIN: &str = "legacy41.mscene.bin";
pub(super) const TILEMAP: u64 = 16;
const SENSOR: u64 = 17;
pub(super) const TILE_GROUP: u64 = 18;
const TILE_POINT: [f32; 2] = [16.5, 0.5];
const CHUNK_POINT: [f32; 2] = [32.5, 0.5];
const PRIMITIVE_POINT: [f32; 2] = [19.5, 0.5];

pub(super) fn install(root: &Path) -> Result<Vec<PathBuf>> {
    let assets = root.join("assets");
    let files: [(&str, &[u8]); 4] = [
        (LEGACY_RON, include_bytes!("../../../me-scene/tests/fixtures/composite-collider-co07-v41.mscene.ron")),
        (LEGACY_BIN, include_bytes!("../../../me-scene/tests/fixtures/composite-collider-co07-v41.mscene.bin")),
        ("probe-solid.tile.ron", include_bytes!("../../../../assets/particles-2d-collision/tiles/SeamBlock.tile.ron")),
        ("probe-solid.tile.ron.meta", include_bytes!("../../../../assets/particles-2d-collision/tiles/SeamBlock.tile.ron.meta")),
    ];
    require(files[1].1.starts_with(b"MSCENE41"), || "frozen fixture lacks MSCENE41 header".into())?;
    files.into_iter().map(|(name, bytes)| {
        let path = assets.join(name);
        fs::write(&path, bytes).map_err(message)?;
        Ok(path)
    }).collect()
}

pub(super) fn require_legacy_world(world: &mut World) -> Result {
    require(world.query::<&CompositeCollider2D>().iter(world).next().is_none() && world.query::<&CompositeMember2D>().iter(world).next().is_none(),
        || "pre-composite archive restored group or member fields".into())
}

pub(super) fn legacy_profile(app: &mut App) -> Result<Value> {
    let tilemap = entity(&mut app.world, TILEMAP)?;
    let sensor = entity(&mut app.world, SENSOR)?;
    let sample = sample_physics_2d(&app.world, &[], &[], &[]);
    require(sample.fixed_step == 0 && sample.fixed_dt == 1.0 / 60.0, || format!("legacy F0 was {} at dt {}", sample.fixed_step, sample.fixed_dt))?;
    require(sample.events.triggers.is_empty() && sample.events.collisions.is_empty(), || "legacy scene emitted events before the first step".into())?;
    let mut rays = Vec::new();
    let fixtures = [(11, [0.0, 0.0], 2.5), (12, [4.0, 0.0], 2.5), (13, [8.0, 0.0], 2.5), (14, [12.0, 0.0], 2.0),
        (TILEMAP, TILE_POINT, 2.0), (TILEMAP, CHUNK_POINT, 2.0), (TILEMAP, PRIMITIVE_POINT, 2.0)];
    for (id, point, expected_toi) in fixtures {
        let origin = Vec2::new(point[0], 3.0);
        let direction = Vec2::NEG_Y;
        let hit = physics(&app.world).raycast(origin, direction, 5.0, true, QueryFilter2D::default()).ok_or_else(|| format!("legacy ray missed #{id} at {point:?}"))?;
        let owner = scene_record_id(&app.world, hit.entity);
        require(owner == Some(id) && (hit.toi - expected_toi).abs() <= 1e-4 && hit.normal.dot(Vec2::Y) >= 0.99 && !hit.is_sensor,
            || format!("legacy ray at {point:?}: expected #{id} TOI {expected_toi}, got {owner:?} {hit:?}"))?;
        require(owners(&app.world, point) == [id], || format!("legacy point {point:?} changed ownership"))?;
        rays.push(json!({"owner": owner, "toi": hit.toi, "point": hit.point.to_array(), "normal": hit.normal.to_array()}));
    }
    let mut trace = Vec::new();
    for (id, point, _) in fixtures {
        let owner = entity(&mut app.world, id)?;
        for (pose, kind) in [(point, PhysicsEventKind::Enter), ([-2.0, 0.0], PhysicsEventKind::Exit)] {
            set_sensor(&mut app.world, sensor, pose)?;
            app.tick_fixed_once();
            let expected = TriggerEvent2D { kind, sensor, other: owner };
            let actual = &app.world.resource::<PhysicsEvents2D>().triggers;
            require(actual == &[expected] && app.world.resource::<PhysicsEvents2D>().collisions.is_empty(),
                || format!("legacy sensor expected {expected:?} at {pose:?}, got {actual:?}"))?;
            let step = sample_physics_2d(&app.world, &[], &[], &[]).fixed_step;
            trace.push(json!({"fixed_step": step, "kind": format!("{kind:?}"), "sensor": SENSOR, "other": id}));
        }
    }

    let removed = physics(&app.world).chunk_collider_handle(tilemap, [0, 0]).ok_or("legacy first Tilemap chunk missing")?;
    let unchanged = physics(&app.world).chunk_collider_handle(tilemap, [1, 0]).ok_or("legacy neighboring Tilemap chunk missing")?;
    require(app.world.get_mut::<Tilemap>(tilemap).ok_or("legacy Tilemap missing")?.set_tile(CellCoord::new(0, 0), None).map_err(message)?,
        || "legacy Tilemap cell edit did not change the chunk".into())?;
    app.tick_fixed_once();
    let retired = physics(&app.world).collider_entity(removed).is_none();
    let retained = physics(&app.world).chunk_collider_handle(tilemap, [1, 0]) == Some(unchanged);
    require(retired && retained && owners(&app.world, TILE_POINT).is_empty() && owners(&app.world, CHUNK_POINT) == [TILEMAP],
        || "legacy Tilemap rebuild left an old chunk or replaced an unaffected chunk".into())?;
    require(app.world.resource::<PhysicsEvents2D>().triggers.is_empty(), || "unoccupied legacy Tilemap edit emitted an event".into())?;
    Ok(json!({"f0_rays": rays, "trigger_trace": trace, "tilemap_update": {"removed": [0, 0], "retired": retired, "retained": retained, "unaffected": [1, 0]}}))
}

pub(super) fn slot_checkpoint(world: &mut World) -> Result<impl FnOnce(&World) -> Result<Value> + use<>> {
    let tilemap = entity(world, TILEMAP)?;
    let slots = [[0, 0], [1, 0]].map(|coord| physics(world).chunk_collider_handle(tilemap, coord));
    require(slots.iter().all(Option::is_some) && physics(world).collider_handles(tilemap).count() == 3
        && owners(world, PRIMITIVE_POINT) == [TILEMAP] && owners(world, TILE_POINT) == [TILEMAP], || "Tilemap fixture needs two chunks and one independent Collider2D".into())?;
    let original = physics(world).collider_handles(tilemap).find(|handle| !slots.contains(&Some(*handle))).ok_or("independent Tilemap slot missing")?;
    Ok(move |world: &World| {
        let current = [[0, 0], [1, 0]].map(|coord| physics(world).chunk_collider_handle(tilemap, coord));
        let retired = physics(world).collider_entity(original).is_none();
        require(current == slots && retired && physics(world).collider_handles(tilemap).count() == 2
            && owners(world, PRIMITIVE_POINT) == [TILE_GROUP] && owners(world, TILE_POINT) == [TILEMAP] && owners(world, CHUNK_POINT) == [TILEMAP],
            || "grouping the independent slot changed Tilemap ownership or chunk handles".into())?;
        Ok(json!({"checkpoint": "tilemap-unchanged-slots", "source": TILEMAP, "group": TILE_GROUP, "kept_chunks": [[0, 0], [1, 0]],
            "retired_primitive_handle": retired, "primitive_owner": owners(world, PRIMITIVE_POINT), "tile_owner": owners(world, TILE_POINT)}))
    })
}

pub(super) fn slot_trigger_trace(app: &mut App) -> Result<Value> {
    let sensor = entity(&mut app.world, SENSOR)?;
    let (tilemap, group) = (entity(&mut app.world, TILEMAP)?, entity(&mut app.world, TILE_GROUP)?);
    let enter_tilemap = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: tilemap };
    let enter_group = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: group };
    let mut trace = Vec::new();
    for (point, expected) in [(TILE_POINT, vec![enter_tilemap]), (PRIMITIVE_POINT, vec![enter_group, TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter_tilemap }]),
        (TILE_POINT, vec![enter_tilemap, TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter_group }])] {
        set_sensor(&mut app.world, sensor, point)?;
        app.tick_fixed_once();
        let events = app.world.resource::<PhysicsEvents2D>();
        require(events.triggers == expected && events.collisions.is_empty(), || format!("co-entity Tilemap transition {point:?}: {:?}", events.triggers))?;
        let step = sample_physics_2d(&app.world, &[], &[], &[]).fixed_step;
        trace.push(json!({"fixed_step": step, "point": point, "events": events.triggers.iter().map(|event| (format!("{:?}", event.kind),
            scene_record_id(&app.world, event.sensor), scene_record_id(&app.world, event.other))).collect::<Vec<_>>() }));
    }
    Ok(json!({"checkpoint": "tilemap-trigger-identity", "events": trace}))
}

pub(super) fn entity(world: &mut World, id: u64) -> Result<Entity> {
    world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, key)| (key.0 == id).then_some(entity))
        .ok_or_else(|| format!("missing stable scene entity #{id}"))
}

pub(super) fn physics(world: &World) -> &PhysicsWorld2D { world.resource() }

pub(super) fn owners(world: &World, point: [f32; 2]) -> Vec<u64> {
    physics(world).intersect_point(point.into(), QueryFilter2D::default()).into_iter().filter_map(|entity| scene_record_id(world, entity)).collect()
}

fn set_sensor(world: &mut World, sensor: Entity, [x, y]: [f32; 2]) -> Result {
    world.get_mut::<LocalTransform>(sensor).ok_or("fixture sensor transform missing")?.translation = [x, y, 0.0];
    sync_bodies_and_colliders_2d(world);
    Ok(())
}
