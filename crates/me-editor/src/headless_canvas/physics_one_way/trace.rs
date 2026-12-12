use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, LocalTransform, ParentEntity, Resource, World, bevy_ecs};
use me_physics::{PhysicsEvents2D, PhysicsWorld2D, sync_bodies_and_colliders_2d};
use me_scene::{SceneName, scene_record_id};
use me_script::ScriptFixedUpdate;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Resource)]
struct Trace {
    entities: BTreeMap<u64, (Entity, String)>,
    phases: Vec<Value>,
    steps: Vec<Value>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Stage::FixedUpdate, before_script.before(ScriptFixedUpdate).before(PhysicsFixedUpdate))
        .add_systems(Stage::FixedUpdate, before_fixed_physics.after(ScriptFixedUpdate).before(PhysicsFixedUpdate))
        .add_systems(Stage::FixedUpdate, after_writeback.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents));
}

pub(super) fn start(app: &mut App) {
    app.world.resource_mut::<Time>().max_fixed_substeps = 4;
    sync_bodies_and_colliders_2d(&mut app.world);
    let world = &mut app.world;
    let entities = world.query::<(Entity, &SceneName)>().iter(world).filter_map(|(entity, name)| {
        scene_record_id(world, entity).map(|id| (id, (entity, name.0.clone())))
    }).collect();
    let mut trace = Trace { entities, phases: Vec::new(), steps: Vec::new() };
    trace.steps.push(json!({ "step": 0, "phases": [sample(world, &trace, "initial", false)] }));
    world.insert_resource(trace);
}

fn before_script(world: &mut World) {
    if !world.contains_resource::<Trace>() { return; }
    world.resource_scope(|world, mut trace: me_ecs::Mut<Trace>| {
        let phase = sample(world, &trace, "before_script", false);
        trace.phases.push(phase);
        let remove = match world.resource::<Time>().frame_count {
            2 => "Dead_Reference",
            153 => "Actor_Tmp",
            _ => return,
        };
        if let Some((entity, _)) = trace.entities.values().find(|(_, name)| name == remove) {
            assert!(world.despawn(*entity), "native removal of {remove}");
            if remove == "Dead_Reference" {
                let find = |name| trace.entities.values().find(|(_, n)| n == name).unwrap().0;
                let actor = find("Actor_S5");
                let deck = find("Deck_Flat");
                for target in [*entity, find("Deck_Inactive"), find("No_Collider"), find("Deck_Sensor")] {
                    assert!(!PhysicsWorld2D::can_allow_one_way_pass_through(world, actor, Some(target), 0.0));
                }
                for duration in [-1.0, f32::NAN] {
                    assert!(!PhysicsWorld2D::can_allow_one_way_pass_through(world, actor, Some(deck), duration));
                }
            }
        }
    });
}

fn before_fixed_physics(world: &mut World) {
    if !world.contains_resource::<Trace>() { return; }
    world.resource_scope(|world, mut trace: me_ecs::Mut<Trace>| {
        let phase = sample(world, &trace, "before_fixed_physics", false);
        trace.phases.push(phase);
    });
}

fn after_writeback(world: &mut World) {
    if !world.contains_resource::<Trace>() { return; }
    world.resource_scope(|world, mut trace: me_ecs::Mut<Trace>| {
        let time = world.resource::<Time>();
        assert_eq!(time.fixed_steps_this_frame, 1, "trace requires one fixed substep per host frame");
        let phase = sample(world, &trace, "after_writeback", true);
        trace.phases.push(phase);
        let phases = std::mem::take(&mut trace.phases);
        trace.steps.push(json!({ "step": time.frame_count, "phases": phases }));
    });
}

fn sample(world: &World, trace: &Trace, phase: &str, include_events: bool) -> Value {
    let physics = world.resource::<PhysicsWorld2D>();
    let id = |target| trace.entities.iter().find_map(|(id, (entity, _))| (*entity == target).then_some(*id))
        .expect("event endpoint lacks a fixture stable ID");
    let mut bodies = BTreeMap::new();
    let mut platforms = BTreeMap::new();
    let mut live_ids = Vec::new();
    let mut probe = None;
    for (id, (entity, name)) in &trace.entities {
        if world.get_entity(*entity).is_err() { continue; }
        live_ids.push(id);
        if name.starts_with("Deck_") {
            let chunks = [0, 1].map(|x| physics.chunk_collider_handle(*entity, [x, 0]).is_some());
            platforms.insert(name, json!({ "hooks": physics.one_way_platform_has_active_hooks(*entity), "chunks": chunks }));
        } else if name == "OneWayProbe" {
            probe = world.get::<me_scene::UiText>(*entity).map(|text| text.text.as_str());
        }
        if !name.starts_with("Actor_") { continue; }
        let transform = world.get::<LocalTransform>(*entity).expect("fixture actor has no pose");
        // Physics writes LocalTransform in this schedule. WorldTransform propagates in PostUpdate.
        assert!(world.get::<ParentEntity>(*entity).is_none(), "report actors must be scene roots");
        let contacts: Vec<_> = trace.entities.values().filter_map(|(platform, name)| {
            (name.starts_with("Deck_") && physics.has_active_collision_pair(*entity, *platform)).then_some(name)
        }).collect();
        let exemptions: Vec<_> = trace.entities.values().filter_map(|(platform, name)| {
            (name.starts_with("Deck_") && physics.is_one_way_pass_through_active(*platform, *entity)).then_some(name)
        }).collect();
        bodies.insert(name, json!({ "position": transform.translation, "velocity": physics.body_velocity(*entity).map(|v| v.to_array()),
            "sleeping": physics.body_is_sleeping(*entity), "contacts": contacts, "exemptions": exemptions }));
    }
    let events = include_events.then(|| {
        let events = world.resource::<PhysicsEvents2D>();
        json!({
            "collisions": events.collisions.iter().map(|e| json!([format!("{:?}", e.kind), id(e.entity_a), id(e.entity_b),
                e.normal_a_to_b.to_array(), e.point.to_array()])).collect::<Vec<_>>(),
            "triggers": events.triggers.iter().map(|e| json!([format!("{:?}", e.kind), id(e.sensor), id(e.other)])).collect::<Vec<_>>(),
        })
    });
    json!({ "phase": phase, "bodies": bodies, "platforms": platforms, "pass_through_count": physics.one_way_pass_through_count(),
        "probe": probe, "events": events, "live_ids": live_ids })
}

pub(super) fn write(app: &mut App, path: &Path, expected_steps: u32) -> Result<(), String> {
    let time = *app.world.resource::<Time>();
    let trace = app.world.remove_resource::<Trace>().ok_or("fixed-step trace was not initialized")?;
    if trace.steps.len() != expected_steps as usize + 1 || time.frame_count != u64::from(expected_steps) {
        return Err(format!("expected {expected_steps} fixed steps, observed {}", time.frame_count));
    }
    let report = json!({
        "version": 1, "fixed_dt": time.fixed_dt, "max_substeps": time.max_fixed_substeps,
        "entities": trace.entities.into_iter().map(|(id, (_, name))| (id, name)).collect::<BTreeMap<_, _>>(),
        "steps": trace.steps,
        "sampling": {
            "before_script": "before native despawn and script fixed callback",
            "before_fixed_physics": "after native despawn and script commit, before physics sync/wake/solver",
            "after_writeback": "after solver and ECS pose writeback, before script physics-event dispatch",
        },
    });
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    fs::write(path, serde_json::to_vec(&report).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))
}
