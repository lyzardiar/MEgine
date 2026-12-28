use me_app::App;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneRecordId, World};
use me_physics::{Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsWorld2D, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D, sample_physics_2d, sync_bodies_and_colliders_2d};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, HashSet}, ffi::OsString, fs, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-physics-2d-overlap-point";
pub const SCENE: &str = "assets/scenes/Main.mscene.ron";
const SCRIPT: &str = "assets/scripts/OverlapPointChecks.js";
const SAMPLE_COUNT: usize = 74;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptSample {
    id: String,
    label: String,
    ctx: Vec<Handle>,
    me: Vec<Handle>,
    frozen: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handle { lo: u32, hi: u32 }

#[derive(Serialize)]
struct Sample {
    id: String,
    label: String,
    phase: &'static str,
    fixed_step: Option<u64>,
    ctx: Vec<String>,
    me: Vec<String>,
    frozen: bool,
    query_state_unchanged: Option<bool>,
}

#[derive(Default, Serialize)]
pub struct Report {
    schema: &'static str,
    side: &'static str,
    fixture_sha256: String,
    errors: Vec<String>,
    samples: Vec<Sample>,
}

impl Report {
    fn capture(&mut self, world: &mut World, marker: Entity, stage: &str, phase: &'static str, target: Option<Entity>, count: usize) -> Result<(), String> {
        world.get_mut::<crate::SceneName>(marker).ok_or("missing OP2 stage marker")?.0 = format!("OP2 {stage}");
        let before = target.map(|entity| query_state(world, entity)).transpose()?;
        me_script::script_update_system(world);
        let after = target.map(|entity| query_state(world, entity)).transpose()?;
        world.get_mut::<crate::SceneName>(marker).ok_or("missing OP2 stage marker")?.0 = "OP2 idle".into();
        let fixed_step = world.contains_resource::<PhysicsWorld2D>().then(|| sample_physics_2d(world, &[], &[], &[]).fixed_step);
        let expected_step = match phase { "fixed" => Some(1), "no-world" => None, _ => Some(0) };
        if fixed_step != expected_step { return Err(format!("{stage}: expected step {expected_step:?}, got {fixed_step:?}")); }
        let original_count = self.samples.len();
        let logs = world.get_non_send_mut::<me_script::ScriptHost>().ok_or("missing native script host")?.drain_logs();
        for log in logs {
            if log.fault_kind.is_some() { return Err(log.formatted_message()); }
            let Some(payload) = log.message.strip_prefix("overlap-point-2d ") else { continue; };
            let origin = &log.origin;
            if origin.hook != "onUpdate" || origin.slot_id != Some(1) || origin.entity_stable_id != Some(503)
                || !Path::new(&origin.script_path.replace('\\', "/")).ends_with(SCRIPT) {
                return Err(format!("{stage}: unexpected script record source {origin:?}"));
            }
            let batch: Vec<ScriptSample> = serde_json::from_str(payload).map_err(|error| format!("{stage}: {error}"))?;
            for raw in batch {
                let resolve = |handles| stable_ids(world, handles).map_err(|error| format!("{}/{}: {error}", raw.id, raw.label));
                let ctx = resolve(raw.ctx)?;
                let me = resolve(raw.me)?;
                self.samples.push(Sample { id: raw.id, label: raw.label, phase, fixed_step, ctx, me, frozen: raw.frozen,
                    query_state_unchanged: before.as_ref().map(|_| before == after) });
            }
        }
        if self.samples.len() - original_count != count { return Err(format!("{stage}: expected {count} script records, got {}", self.samples.len() - original_count)); }
        Ok(())
    }
}

fn stable_ids(world: &World, handles: Vec<Handle>) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    handles.into_iter().map(|Handle { lo, hi }| {
        let id = Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)).and_then(|entity| crate::scene_record_id(world, entity))
            .filter(|&id| id != 0).ok_or("unresolved entity handle")?;
        if !seen.insert(id) { return Err(format!("duplicate ID {id}")); }
        Ok(id.to_string())
    }).collect()
}

#[derive(PartialEq)]
struct QueryState {
    step: u64,
    colliders: usize,
    pose: (me_base::Vec2, f32),
    collisions: Vec<me_physics::CollisionEvent2D>,
    triggers: Vec<me_physics::TriggerEvent2D>,
}

fn query_state(world: &World, entity: Entity) -> Result<QueryState, String> {
    let state = sample_physics_2d(world, &[], &[], &[entity]);
    let body = state.bodies[0].ok_or("missing OP2-09 runtime body")?;
    Ok(QueryState { step: state.fixed_step, colliders: world.resource::<PhysicsWorld2D>().collider_count(),
        pose: (body.position, body.angle), collisions: state.events.collisions, triggers: state.events.triggers })
}

pub fn replay(app: &mut App, step_once: impl FnOnce(&mut App)) -> Report {
    let mut report = Report::default();
    if let Err(error) = replay_stages(app, step_once, &mut report) { report.errors.push(error); }
    report
}

fn replay_stages(app: &mut App, step_once: impl FnOnce(&mut App), report: &mut Report) -> Result<(), String> {
    let world = &mut app.world;
    let entities: BTreeMap<_, _> = world.query::<(Entity, &SceneRecordId)>().iter(world).map(|(entity, id)| (id.0, entity)).collect();
    let find = |id| entities.get(&id).copied().ok_or_else(|| format!("missing fixture entity {id}"));
    let marker = find(1)?;
    let capsule = find(103)?;
    report.capture(world, marker, "shape", "f0", None, 12)?;
    world.get_mut::<Collider2D>(capsule).ok_or("missing capsule")?.shape = ColliderShape2D::CapsuleY { half_height: 1.0, radius: 0.5 };
    sync_bodies_and_colliders_2d(world);
    for (stage, count) in [("vertical", 1), ("rotation", 3), ("region", 8), ("edge", 6), ("filter", 11)] {
        report.capture(world, marker, stage, "f0", None, count)?;
    }

    let order = [find(601)?, find(602)?, find(603)?, find(604)?, find(605)?];
    // Assign the fixture's declared IDs from the full handles before reading any hits.
    let mut order = order;
    order[1..3].sort_unstable_by_key(|entity| entity.to_bits());
    order[3..5].sort_unstable_by_key(|entity| entity.to_bits());
    for (index, &entity) in order.iter().enumerate() {
        let mut entity = world.entity_mut(entity);
        entity.insert(SceneRecordId(601 + index as u64));
        match index {
            0 => { entity.insert(HierarchyOrder(2)); }
            1 | 2 => { entity.insert(HierarchyOrder(10)); }
            _ => { entity.remove::<HierarchyOrder>(); }
        }
    }
    sync_bodies_and_colliders_2d(world);
    report.capture(world, marker, "order", "f0", None, 2)?;
    let mut reinsert = Vec::new();
    for entity in order {
        reinsert.push((entity, world.entity_mut(entity).take::<Collider2D>().ok_or("missing order collider")?));
    }
    sync_bodies_and_colliders_2d(world);
    for (entity, collider) in reinsert.into_iter().rev() {
        world.entity_mut(entity).insert(collider);
        sync_bodies_and_colliders_2d(world);
    }
    report.capture(world, marker, "reverse", "f0", None, 1)?;

    let tilemap = find(701)?;
    let chunk = |x| TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, 0.0], [0.5, 1.0])]) };
    world.entity_mut(tilemap).insert((TilemapCollider2D::default(), ComputedTileColliderChunks2D {
        chunks: BTreeMap::from([([-1, 0], chunk(-0.5)), ([0, 0], chunk(0.5))]),
    }));
    sync_bodies_and_colliders_2d(world);
    let physics = world.resource::<PhysicsWorld2D>();
    let left = physics.chunk_collider_handle(tilemap, [-1, 0]).ok_or("OP2-07 left chunk was not published")?;
    let right = physics.chunk_collider_handle(tilemap, [0, 0]).ok_or("OP2-07 right chunk was not published")?;
    if left == right || !physics.collider_handle_is_live(left) || !physics.collider_handle_is_live(right) {
        return Err("OP2-07 requires two distinct live chunk handles".into());
    }
    report.capture(world, marker, "chunks", "f0", None, 4)?;
    report.capture(world, marker, "invalid", "f0", None, 18)?;
    let published = world.remove_resource::<PhysicsWorld2D>().ok_or("missing published physics world")?;
    let no_world = report.capture(world, marker, "no-world", "no-world", None, 1);
    world.insert_resource(published);
    no_world?;

    let old = find(901)?;
    report.capture(world, marker, "initial", "f0", Some(old), 1)?;
    world.get_mut::<LocalTransform>(old).ok_or("missing Q transform")?.translation[0] = 4.0;
    for stage in ["unpublished-old", "unpublished-new"] {
        report.capture(world, marker, stage, "before-sync", Some(old), 1)?;
    }
    sync_bodies_and_colliders_2d(world);
    for stage in ["published-old", "published-new"] {
        report.capture(world, marker, stage, "after-sync", Some(old), 1)?;
    }
    let pose = *world.get::<LocalTransform>(old).ok_or("missing Q transform")?;
    let body = *world.get::<me_physics::RigidBody2D>(old).ok_or("missing Q rigid body")?;
    let collider = world.entity_mut(old).take::<Collider2D>().ok_or("missing Q collider")?;
    let replacement = world.try_despawn_no_free(old).map_err(|error| format!("OP2-09 failed to despawn Q: {error}"))?;
    world.spawn_at(replacement, (SceneRecordId(902), crate::SceneName("Q2".into()), pose, body, collider))
        .map_err(|error| format!("OP2-09 failed to spawn Q2: {error}"))?;
    if old.index() != replacement.index() || old == replacement { return Err("OP2-09 replacement did not reuse Q's entity index".into()); }
    sync_bodies_and_colliders_2d(world);
    report.capture(world, marker, "replacement", "after-sync", Some(replacement), 1)?;
    step_once(app);
    report.capture(&mut app.world, marker, "fixed", "fixed", Some(replacement), 1)
}

pub fn run_if_requested(args: &[OsString], side: &'static str, run: impl FnOnce(&Path, &Path) -> Result<Report, String>) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| {
        let (output, project, manifest) = parse(args)?;
        let digest = fixture_digest(&manifest, &project, side)?;
        fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        let mut report = fs::canonicalize(project).map_err(|error| error.to_string()).and_then(|project| run(&project, &output))
            .unwrap_or_else(|error| Report { errors: vec![error], ..Default::default() });
        report.schema = "me.overlap-point-2d.v1";
        report.side = side;
        report.fixture_sha256 = digest;
        let path = output.join("overlap-point-2d.json");
        fs::write(&path, serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
        if report.samples.len() != SAMPLE_COUNT || !report.errors.is_empty() || report.samples.iter().any(|s| !s.frozen || s.ctx != s.me || s.query_state_unchanged == Some(false)) {
            return Err(format!("{side}: OP2 replay failed, see {}", path.display()));
        }
        println!("{side}: collected {SAMPLE_COUNT} OP2 samples in {}", path.display());
        Ok(())
    })
}

fn fixture_digest(manifest: &Path, project: &Path, side: &str) -> Result<String, String> {
    let bytes = fs::read(manifest).map_err(|error| format!("read fixture manifest {}: {error}", manifest.display()))?;
    let manifest: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    // Cook retains the JS source but replaces the source scene with a build catalog entry.
    let sources: &[&str] = if side == "editor-play" { &[SCENE, SCRIPT] } else { &[SCRIPT] };
    for &relative in sources {
        let file = fs::read_to_string(project.join(relative)).map_err(|error| format!("read {relative}: {error}"))?;
        let digest = format!("{:x}", Sha256::digest(file.replace("\r\n", "\n")));
        if manifest["source_sha256"][relative].as_str() != Some(&digest) { return Err(format!("fixture digest mismatch for {relative}")); }
    }
    let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(text.replace("\r\n", "\n"))))
}

fn parse(args: &[OsString]) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let (mut output, mut project, mut manifest) = (None, None, None);
    let mut nographics = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !nographics => { nographics = true; continue; }
            Some(VERIFY) if output.is_none() => &mut output,
            Some("--overlap-point-project") if project.is_none() => &mut project,
            Some("--overlap-point-manifest") if manifest.is_none() => &mut manifest,
            _ => return Err(format!("unexpected OP2 option {arg:?}")),
        };
        *target = Some(PathBuf::from(args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--")).ok_or_else(|| format!("missing path for {arg:?}"))?));
    }
    if !nographics { return Err(format!("{VERIFY} requires --nographics")); }
    Ok((output.ok_or("missing OP2 output directory")?, project.ok_or("missing --overlap-point-project")?, manifest.ok_or("missing --overlap-point-manifest")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_script::{ScriptSessionOptions, begin_play_session, end_play_session};

    #[test]
    fn overlap_point_2d_replay_uses_native_script_host() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/physics-2d-overlap-point").canonicalize().unwrap();
        let scene = crate::format::load_fixture_ron_as_current(&project.join(SCENE)).unwrap();
        let mut app = App::new();
        app.add_plugin(me_physics::PhysicsPlugin);
        app.add_plugin(me_script::ScriptPlugin);
        crate::format::try_restore_scene_snapshot(&mut app.world, &scene).unwrap();
        sync_bodies_and_colliders_2d(&mut app.world);
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(&project, None).with_adapter(crate::SceneScriptHost)).unwrap();
        let report = replay(&mut app, App::tick_fixed_once);
        end_play_session(&mut app.world);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.samples.len(), SAMPLE_COUNT);
        for sample in &report.samples {
            assert!(sample.frozen && sample.ctx == sample.me && sample.query_state_unchanged != Some(false), "{}/{}", sample.id, sample.label);
        }
        for (label, expected) in [
            ("box-corner", &["101"][..]), ("box-out", &[]), ("ring-wall", &["302"]), ("edge-limit", &["401"]), ("edge-far", &[]),
            ("high-bit", &["501"]), ("conflict", &[]), ("reverse", &["601", "602", "603", "604", "605"]),
            ("chunk-seam", &["701"]), ("bad-ref", &[]), ("recover", &["801"]), ("no-world", &[]),
            ("unpublished-new", &[]), ("published-new", &["901"]), ("replacement", &["902"]), ("fixed", &["902"]),
        ] {
            assert_eq!(report.samples.iter().find(|s| s.label == label).unwrap().ctx, expected, "{label}");
        }
    }
}
