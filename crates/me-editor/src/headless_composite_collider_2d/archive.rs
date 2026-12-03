use super::{Probe, Result, asset, author, message, require};
use super::input::CTRL;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, tilemap::{CellCoord, Tilemap}};
use me_physics::{CompositeCollider2D, CompositeMember2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, QueryFilter2D, TriggerEvent2D,
    sample_physics_2d, sync_bodies_and_colliders_2d};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};
use winit::keyboard::KeyCode;

const LEGACY_RON: &str = "legacy41.mscene.ron";
const LEGACY_BIN: &str = "legacy41.mscene.bin";
const TILEMAP: u64 = 16;
const SENSOR: u64 = 17;
const TILE_GROUP: u64 = 18;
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

pub(super) fn legacy(probe: &mut Probe) -> Result {
    let ron = asset(probe, LEGACY_RON);
    let bin = asset(probe, LEGACY_BIN);
    let documents = [me_scene::load_scene_ron(&ron).map_err(message)?, me_scene::load_scene_bin(&bin).map_err(message)?];
    require(documents[0] == documents[1], || "old RON and MSCENE41 decoded to different authored fields".into())?;
    let mut profiles = Vec::new();
    for path in [ron, bin] {
        probe.open(&path)?;
        let world = &mut probe.editor.app.world;
        require(world.query::<&CompositeCollider2D>().iter(world).next().is_none() && world.query::<&CompositeMember2D>().iter(world).next().is_none(),
            || "pre-composite archive restored group or member fields".into())?;
        probe.key(KeyCode::KeyP, CTRL);
        require(probe.editor.state.is_playing, || "legacy document did not start Play".into())?;
        let profile = legacy_profile(probe)?;
        probe.key(KeyCode::KeyP, CTRL);
        require(!probe.editor.state.is_playing, || "legacy document did not Stop".into())?;
        probe.steps.push(json!({"checkpoint": "legacy-fixed-steps", "file": path, "observations": profile}));
        profiles.push(profile);
    }
    require(profiles[0] == profiles[1], || "old RON and MSCENE41 differ in query, event or Tilemap chunk traces".into())
}

fn legacy_profile(probe: &mut Probe) -> Result<Value> {
    let tilemap = probe.entity(TILEMAP)?;
    let sensor = probe.entity(SENSOR)?;
    let sample = sample_physics_2d(&probe.editor.app.world, &[], &[], &[]);
    require(sample.fixed_step == 0 && sample.fixed_dt == 1.0 / 60.0, || format!("legacy F0 was {} at dt {}", sample.fixed_step, sample.fixed_dt))?;
    require(sample.events.triggers.is_empty() && sample.events.collisions.is_empty(), || "legacy scene emitted events before the first step".into())?;
    let mut rays = Vec::new();
    let fixtures = [(11, [0.0, 0.0], 2.5), (12, [4.0, 0.0], 2.5), (13, [8.0, 0.0], 2.5), (14, [12.0, 0.0], 2.0),
        (TILEMAP, TILE_POINT, 2.0), (TILEMAP, CHUNK_POINT, 2.0), (TILEMAP, PRIMITIVE_POINT, 2.0)];
    for (id, point, expected_toi) in fixtures {
        let origin = Vec2::new(point[0], 3.0);
        let direction = Vec2::NEG_Y;
        let hit = physics(probe).raycast(origin, direction, 5.0, true, QueryFilter2D::default()).ok_or_else(|| format!("legacy ray missed #{id} at {point:?}"))?;
        let owner = probe.stable(hit.entity);
        require(owner == Some(id) && (hit.toi - expected_toi).abs() <= 1e-4 && hit.normal.dot(Vec2::Y) >= 0.99 && !hit.is_sensor,
            || format!("legacy ray at {point:?}: expected #{id} TOI {expected_toi}, got {owner:?} {hit:?}"))?;
        require(owners(probe, point) == [id], || format!("legacy point {point:?} changed ownership"))?;
        rays.push(json!({"owner": owner, "toi": hit.toi, "point": hit.point.to_array(), "normal": hit.normal.to_array()}));
    }
    let mut trace = Vec::new();
    for (id, point, _) in fixtures {
        let owner = probe.entity(id)?;
        for (pose, kind) in [(point, PhysicsEventKind::Enter), ([-2.0, 0.0], PhysicsEventKind::Exit)] {
            set_sensor(probe, sensor, pose);
            fixed_step(probe);
            let expected = TriggerEvent2D { kind, sensor, other: owner };
            let actual = &probe.editor.app.world.resource::<PhysicsEvents2D>().triggers;
            require(actual == &[expected] && probe.editor.app.world.resource::<PhysicsEvents2D>().collisions.is_empty(),
                || format!("legacy sensor expected {expected:?} at {pose:?}, got {actual:?}"))?;
            let step = sample_physics_2d(&probe.editor.app.world, &[], &[], &[]).fixed_step;
            trace.push(json!({"fixed_step": step, "kind": format!("{kind:?}"), "sensor": SENSOR, "other": id}));
        }
    }

    let removed = physics(probe).chunk_collider_handle(tilemap, [0, 0]).ok_or("legacy first Tilemap chunk missing")?;
    let unchanged = physics(probe).chunk_collider_handle(tilemap, [1, 0]).ok_or("legacy neighboring Tilemap chunk missing")?;
    require(probe.editor.app.world.get_mut::<Tilemap>(tilemap).ok_or("legacy Tilemap missing")?.set_tile(CellCoord::new(0, 0), None).map_err(message)?,
        || "legacy Tilemap cell edit did not change the chunk".into())?;
    fixed_step(probe);
    let retired = physics(probe).collider_entity(removed).is_none();
    let retained = physics(probe).chunk_collider_handle(tilemap, [1, 0]) == Some(unchanged);
    require(retired && retained && owners(probe, TILE_POINT).is_empty() && owners(probe, CHUNK_POINT) == [TILEMAP],
        || "legacy Tilemap rebuild left an old chunk or replaced an unaffected chunk".into())?;
    require(probe.editor.app.world.resource::<PhysicsEvents2D>().triggers.is_empty(), || "unoccupied legacy Tilemap edit emitted an event".into())?;
    Ok(json!({"f0_rays": rays, "trigger_trace": trace, "tilemap_update": {"removed": [0, 0], "retired": retired, "retained": retained, "unaffected": [1, 0]}}))
}

pub(super) fn tilemap_slot(probe: &mut Probe) -> Result {
    probe.open(&asset(probe, LEGACY_RON))?;
    author::add_group(probe, TILE_GROUP)?;
    sync_bodies_and_colliders_2d(&mut probe.editor.app.world);
    let tilemap = probe.entity(TILEMAP)?;
    let group = probe.entity(TILE_GROUP)?;
    let slots = [[0, 0], [1, 0]].map(|coord| physics(probe).chunk_collider_handle(tilemap, coord));
    require(slots.iter().all(Option::is_some) && physics(probe).collider_handles(tilemap).count() == 3
        && owners(probe, PRIMITIVE_POINT) == [TILEMAP] && owners(probe, TILE_POINT) == [TILEMAP], || "Tilemap fixture needs two chunks and one independent Collider2D".into())?;
    let original = physics(probe).collider_handles(tilemap).find(|handle| !slots.contains(&Some(*handle))).ok_or("independent Tilemap slot missing")?;
    probe.select(TILEMAP)?;
    probe.control(crate::physics_2d::composite::CHANGE)?;
    author::choose(probe, TILE_GROUP)?;
    author::apply(probe)?;
    author::expect_bound(probe, TILEMAP, TILE_GROUP)?;
    probe.expect_history([2, 0])?;
    sync_bodies_and_colliders_2d(&mut probe.editor.app.world);
    let current = [[0, 0], [1, 0]].map(|coord| physics(probe).chunk_collider_handle(tilemap, coord));
    let retired = physics(probe).collider_entity(original).is_none();
    require(current == slots && retired && physics(probe).collider_handles(tilemap).count() == 2
        && owners(probe, PRIMITIVE_POINT) == [TILE_GROUP] && owners(probe, TILE_POINT) == [TILEMAP] && owners(probe, CHUNK_POINT) == [TILEMAP],
        || "grouping the independent slot changed Tilemap ownership or chunk handles".into())?;
    probe.steps.push(json!({"checkpoint": "tilemap-unchanged-slots", "source": TILEMAP, "group": TILE_GROUP, "kept_chunks": [[0, 0], [1, 0]],
        "retired_primitive_handle": retired, "primitive_owner": owners(probe, PRIMITIVE_POINT), "tile_owner": owners(probe, TILE_POINT)}));
    probe.checkpoint("14-tilemap-independent-slot", &[TILE_GROUP], &[TILEMAP])?;

    probe.key(KeyCode::KeyP, CTRL);
    require(probe.editor.state.is_playing, || "co-entity Tilemap did not enter Play".into())?;
    let sensor = probe.entity(SENSOR)?;
    let (tilemap, group) = (probe.entity(TILEMAP)?, probe.entity(TILE_GROUP)?);
    let enter_tilemap = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: tilemap };
    let enter_group = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: group };
    let mut trace = Vec::new();
    for (point, expected) in [(TILE_POINT, vec![enter_tilemap]), (PRIMITIVE_POINT, vec![enter_group, TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter_tilemap }]),
        (TILE_POINT, vec![enter_tilemap, TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter_group }])] {
        set_sensor(probe, sensor, point);
        fixed_step(probe);
        let events = probe.editor.app.world.resource::<PhysicsEvents2D>();
        require(events.triggers == expected && events.collisions.is_empty(), || format!("co-entity Tilemap transition {point:?}: {:?}", events.triggers))?;
        let step = sample_physics_2d(&probe.editor.app.world, &[], &[], &[]).fixed_step;
        trace.push(json!({"fixed_step": step, "point": point, "events": events.triggers.iter().map(|event| (format!("{:?}", event.kind),
            probe.stable(event.sensor), probe.stable(event.other))).collect::<Vec<_>>() }));
    }
    probe.steps.push(json!({"checkpoint": "tilemap-trigger-identity", "events": trace}));
    probe.key(KeyCode::KeyP, CTRL);
    require(!probe.editor.state.is_playing, || "co-entity Tilemap did not Stop".into())
}

fn physics(probe: &Probe) -> &PhysicsWorld2D { probe.editor.app.world.resource() }

fn owners(probe: &Probe, p: [f32; 2]) -> Vec<u64> {
    physics(probe).intersect_point(p.into(), QueryFilter2D::default()).into_iter().filter_map(|entity| probe.stable(entity)).collect()
}

fn set_sensor(probe: &mut Probe, sensor: Entity, [x, y]: [f32; 2]) {
    probe.editor.app.world.get_mut::<LocalTransform>(sensor).unwrap().translation = [x, y, 0.0];
    sync_bodies_and_colliders_2d(&mut probe.editor.app.world);
}

fn fixed_step(probe: &mut Probe) { probe.editor.app.tick_fixed_once(); }
