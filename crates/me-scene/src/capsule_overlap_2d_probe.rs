use crate::{SceneName, capsule_cast_2d_probe::parse_replay_paths};
use me_base::Vec2;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneRecordId, SiblingIndex, World};
use me_physics::{CapsuleAxis2D, Collider2D, ComputedTileColliderChunks2D, PhysicsWorld2D, QueryFilter2D, SceneLayer,
    TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TilemapCollider2D, sync_bodies_and_colliders_2d};
use me_script::ScriptHost;
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, fs, path::Path};

const VERIFY: &str = "--verify-physics-2d-capsule-overlap";
const SCRIPT: &str = "assets/scripts/CapsuleOverlapChecks.js";
pub const SCENE: &str = "assets/scenes/Main.mscene.ron";
pub const LAST_STEP: u64 = 2;
const SAMPLE_COUNTS: [usize; 3] = [34, 4, 4];

#[derive(Deserialize, Serialize)]
struct Frame {
    step: u64,
    samples: Vec<serde_json::Value>,
}

#[derive(Default, Serialize)]
pub struct Report {
    frames: Vec<Frame>,
    errors: Vec<String>,
    #[serde(skip)]
    replacement: Option<(Entity, LocalTransform, HierarchyOrder, SiblingIndex, Collider2D)>,
}

impl Report {
    pub fn collect(&mut self, world: &mut World, step: u64) {
        if let Err(error) = self.collect_frame(world, step) {
            self.errors.push(error);
        }
        if let Err(error) = self.prepare_next_frame(world, step) {
            self.errors.push(error);
        }
    }

    fn collect_frame(&mut self, world: &mut World, step: u64) -> Result<(), String> {
        let fixed_step = me_physics::sample_physics_2d(world, &[], &[], &[]).fixed_step;
        if fixed_step != step { return Err(format!("expected physics step {step}, got {fixed_step}")); }
        let Some(logs) = world.get_non_send_mut::<ScriptHost>().map(|mut host| host.drain_logs()) else {
            return Err("Play script host is missing".into());
        };
        let mut frames = Vec::new();
        for log in logs {
            if log.fault_kind.is_some() { return Err(log.formatted_message()); }
            let Some(payload) = log.message.strip_prefix("capsule-overlap-2d ") else { continue; };
            let hook = if step == 0 { "onAwake" } else { "onUpdate" };
            let origin = &log.origin;
            if origin.hook != hook || origin.frame != step || origin.entity_stable_id != Some(1) || origin.slot_id != Some(1)
                || !Path::new(&origin.script_path.replace('\\', "/")).ends_with(SCRIPT) {
                return Err(format!("step {step}: unexpected script origin {}/{}", origin.script_path, origin.hook));
            }
            frames.push(serde_json::from_str::<Frame>(payload).map_err(|error| error.to_string())?);
        }
        let [frame]: [Frame; 1] = frames.try_into().map_err(|frames: Vec<Frame>| format!("step {step}: expected one script record, got {}", frames.len()))?;
        if frame.step != step || SAMPLE_COUNTS.get(step as usize) != Some(&frame.samples.len()) {
            return Err(format!("step {step}: unexpected payload step {} or sample count {}", frame.step, frame.samples.len()));
        }
        self.frames.push(frame);
        Ok(())
    }

    fn prepare_next_frame(&mut self, world: &mut World, step: u64) -> Result<(), String> {
        if step == LAST_STEP { return Ok(()); }
        let named = |world: &mut World, name: &str| {
            world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, value)| (value.0 == name).then_some(entity))
                .ok_or_else(|| format!("fixture entity {name} missing"))
        };
        let (old, replacement) = if step == 0 {
            let r = named(world, "R")?;
            let local = *world.get::<LocalTransform>(r).ok_or("R transform missing")?;
            let order = *world.get::<HierarchyOrder>(r).ok_or("R hierarchy order missing")?;
            let sibling = *world.get::<SiblingIndex>(r).ok_or("R sibling index missing")?;
            let collider = world.get::<Collider2D>(r).ok_or("R collider missing")?.clone();
            self.replacement = Some((r, local, order, sibling, collider));
            world.despawn(r);
            (r, None)
        } else {
            let (r, local, order, sibling, collider) = self.replacement.take().ok_or("R replacement data missing")?;
            let r2 = world.spawn((local, order, sibling, collider, SceneLayer(31), SceneName("R2".into()), SceneRecordId(12))).id();
            if r == r2 { return Err("R2 reused the full R entity ID".into()); }
            (r, Some(r2))
        };

        let b = named(world, "B")?;
        world.entity_mut(b).remove::<ComputedTileColliderChunks2D>();
        world.entity_mut(b).insert(TilemapCollider2D { is_sensor: true, collision_mask: 0, geometry_mode: TileColliderGeometryMode::MergedRects, ..Default::default() });
        sync_bodies_and_colliders_2d(world);
        let chunk = |rects| TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(rects) };
        let mut chunks = [
            ([-1, 0], chunk(vec![([-0.75, 0.0], [0.25, 0.25]), ([-0.125, 0.0], [0.125, 0.25])])),
            ([0, -1], chunk(vec![([0.625, 0.0], [0.125, 0.25])])),
        ];
        if step == 1 { chunks.reverse(); }
        let [first, second] = chunks;
        world.entity_mut(b).insert(ComputedTileColliderChunks2D { chunks: [first].into() });
        sync_bodies_and_colliders_2d(world);
        world.get_mut::<ComputedTileColliderChunks2D>(b).ok_or("B chunk geometry missing")?.chunks.insert(second.0, second.1);
        sync_bodies_and_colliders_2d(world);

        let physics = world.resource::<PhysicsWorld2D>();
        let hits = physics.overlap_capsule(Vec2::ZERO, Vec2::new(4.0, 2.0), CapsuleAxis2D::Horizontal, 0.0, QueryFilter2D::default());
        let mut expected: Vec<_> = replacement.into_iter().collect();
        expected.extend([named(world, "T")?, named(world, "M")?]);
        if hits.iter().any(|hit| hit.entity == old) || !hits.iter().map(|hit| hit.entity).eq(expected) {
            return Err(format!("OCP-06 unexpected hits immediately after synchronization at step {step}: {hits:?}"));
        }
        if me_physics::sample_physics_2d(world, &[], &[], &[]).fixed_step != step {
            return Err(format!("OCP-06 synchronization advanced step {step}"));
        }
        Ok(())
    }

    fn passed(&self) -> bool { self.errors.is_empty() && self.frames.len() == SAMPLE_COUNTS.len() }
}

pub fn run_if_requested(args: &[OsString], run: impl FnOnce(&Path, &Path) -> Result<Report, String>) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| {
        let (output, project) = parse_replay_paths(args, VERIFY, "--capsule-overlap-project")?;
        fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        let report = fs::canonicalize(project).map_err(|error| error.to_string()).and_then(|project| run(&project, &output))
            .unwrap_or_else(|error| Report { errors: vec![error], ..Default::default() });
        let path = output.join("capsule-overlap-2d.json");
        fs::write(&path, serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| format!("write {}: {error}", path.display()))?;
        println!("Capsule Overlap 2D: {}/{} frames, {}", report.frames.len(), SAMPLE_COUNTS.len(), path.display());
        if !report.passed() { return Err(format!("see {}", path.display())); }
        Ok(())
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn capsule_overlap_2d_source_fixture() {
    use me_script::{ScriptSessionOptions, begin_play_session, end_play_session};
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/physics-2d-capsule-overlap").canonicalize().unwrap();
    let scene = crate::format::load_fixture_ron_as_current(&project.join(SCENE)).unwrap();
    let mut app = me_app::App::new();
    app.add_plugin(me_physics::PhysicsPlugin);
    app.add_plugin(me_script::ScriptPlugin);
    crate::format::try_restore_scene_snapshot(&mut app.world, &scene).unwrap();
    sync_bodies_and_colliders_2d(&mut app.world);
    let options = ScriptSessionOptions::editor(&project, None).with_adapter(crate::SceneScriptHost);
    begin_play_session(&mut app.world, options).unwrap();
    let mut report = Report::default();
    report.collect(&mut app.world, 0);
    for step in 1..=LAST_STEP {
        app.tick_fixed_once();
        report.collect(&mut app.world, step);
    }
    end_play_session(&mut app.world);
    assert!(report.passed(), "{}", report.errors.join("\n"));
    println!("capsule-overlap-2d {}", serde_json::to_string(&report).unwrap());
}
