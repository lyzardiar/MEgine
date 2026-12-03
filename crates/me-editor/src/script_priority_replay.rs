use me_app::{App, Stage, Time};
use me_ecs::{Entity, HierarchyOrder, IntoScheduleConfigs, Resource, World, bevy_ecs};
use me_script::{ScriptComponents, ScriptFixedUpdate, ScriptHost, ScriptLogOrigin, ScriptSlot, ScriptTeardownTrace};
use serde::Serialize;
use serde_json::json;
use std::{fs::{self, File}, io::Write, path::Path};

pub(super) const FIXTURE: &str = "assets/script-execution-priority";
pub(super) const RON_SCENE: &str = "assets/script-execution-priority/scenes/Main.mscene.ron";
pub(super) const BIN_SCENE: &str = "assets/script-execution-priority/scenes/Main.mscene.bin";
pub(super) const LEGACY_RON: &str = "assets/script-execution-priority/scenes/Legacy.mscene.ron";
pub(super) const LEGACY_SCENE: &str = "assets/script-execution-priority/scenes/Legacy.mscene.bin";
pub(super) const SHARED_SOURCE: &str = "assets/script-execution-priority/Scripts/Shared.js";
pub(super) const H: f32 = 1.0 / 64.0;
const STARTUP: &str = "Awake:A Enable:A Awake:B Enable:B Awake:C Enable:C Awake:D Enable:D";
const STOP: &str = "Disable:D Destroy:D Disable:C Destroy:C Disable:B Destroy:B Disable:A Destroy:A";
const SLOTS: [(char, u64, u32); 5] = [('A', 501, 41), ('B', 501, 7), ('C', 502, 25), ('D', 503, 9), ('E', 503, 2)];

pub(super) type Log = (ScriptLogOrigin, String);

pub(super) trait Host {
    fn app(&mut self) -> &mut App;
    fn enter(&mut self);
    fn frame(&mut self, dt: f32);
    fn stop(&mut self);
    fn logs(&mut self) -> Vec<Log> { drain(&mut self.app().world) }
}

fn drain(world: &mut World) -> Vec<Log> {
    world.get_non_send_mut::<ScriptHost>().expect("fixture ScriptPlugin").drain_logs()
        .into_iter().map(|log| (log.origin, log.message)).collect()
}

#[derive(Default, Resource)]
struct FixedLog {
    step: u64,
    samples: Vec<(u64, Vec<Log>)>,
}

pub(super) fn track(app: &mut App) {
    app.world.resource_mut::<Time>().fixed_dt = H;
    app.world.insert_resource(ScriptTeardownTrace);
    app.world.init_resource::<FixedLog>();
    app.add_systems(Stage::FixedUpdate, (|world: &mut World| {
        let logs = drain(world);
        let mut fixed = world.resource_mut::<FixedLog>();
        fixed.step += 1;
        let step = fixed.step;
        fixed.samples.push((step, logs));
    }).after(ScriptFixedUpdate));
}

pub(super) fn entity(world: &mut World, id: u64) -> Entity {
    let mut query = world.query_filtered::<Entity, me_ecs::With<ScriptComponents>>();
    query.iter(world).find(|&entity| me_scene::scene_record_id(world, entity) == Some(id)).expect("fixture entity")
}

pub(super) fn slot(world: &mut World, label: char, edit: impl FnOnce(&mut ScriptSlot)) {
    let (_, stable, id) = SLOTS.into_iter().find(|s| s.0 == label).unwrap();
    let entity = entity(world, stable);
    edit(world.get_mut::<ScriptComponents>(entity).unwrap().slots.iter_mut().find(|slot| slot.slot_id == id).unwrap());
}

fn keys(world: &mut World) -> serde_json::Value {
    let mut query = world.query::<(Entity, Option<&HierarchyOrder>, &ScriptComponents)>();
    let mut keys = Vec::new();
    for (entity, order, component) in query.iter(world) {
        let stable = me_scene::scene_record_id(world, entity).unwrap();
        for (index, slot) in component.slots.iter().enumerate() {
            keys.push((slot.execution_priority, order.map_or(u32::MAX, |order| order.0), entity.to_bits(),
                index, stable, slot.slot_id, slot.enabled, component.next_slot_id));
        }
    }
    keys.sort_unstable();
    json!(keys.into_iter().map(|(priority, hierarchy, bits, index, stable, id, enabled, next_id)| json!({
        "priority": priority, "hierarchy_order": hierarchy, "entity_bits": bits, "slot_index": index,
        "entity_stable_id": stable, "slot_id": id, "enabled": enabled, "next_slot_id": next_id,
    })).collect::<Vec<_>>())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Event {
    pub hook: String,
    pub label: char,
    pub revision: u32,
    pub retired: bool,
    pub frame: u64,
    pub fixed_step: u64,
    pub during_fixed_step: bool,
    pub sequence: usize,
    pub entity_stable_id: Option<u64>,
    pub slot_id: Option<u32>,
    pub source: String,
}

pub(super) struct Report {
    file: File,
    sequence: usize,
}

impl Report {
    pub(super) fn create(output: &Path, side: &str, project: &Path) -> Self {
        fs::create_dir_all(output).expect("create script priority report directory");
        let mut report = Self { file: File::create(output.join(format!("{side}.jsonl"))).unwrap(), sequence: 0 };
        let mut inputs: Vec<_> = [BIN_SCENE, LEGACY_SCENE, SHARED_SOURCE, "assets/script-execution-priority/Scripts/Other.js",
            "assets/script-execution-priority/Scripts/NoFixed.js", "assets/script-execution-priority/Scripts/Batch.js"]
            .into_iter().map(|path| {
                let bytes = fs::read(project.join(path)).unwrap();
                let mut input = json!({"path": path, "blake3": blake3::hash(&bytes).to_hex().as_str()});
                if path == LEGACY_SCENE {
                    assert!(bytes.starts_with(b"MSCENE45"), "{path} must use the historical writer's MSCENE45 format");
                    input["magic"] = json!("MSCENE45");
                }
                input
            }).collect();
        for path in [RON_SCENE, LEGACY_RON] {
            if let Ok(bytes) = fs::read(project.join(path)) {
                inputs.push(json!({"path": path, "blake3": blake3::hash(&bytes).to_hex().as_str()}));
            }
        }
        report.write(json!({ "type": "inputs", "side": side, "project": project, "fixed_dt": H, "inputs": inputs }));
        report
    }

    pub(super) fn write(&mut self, value: serde_json::Value) { writeln!(self.file, "{value}").expect("write script priority report"); }

    pub(super) fn start(&mut self, host: &mut dyn Host, session: &str, rev: u32) -> Vec<Event> {
        self.sequence = 0;
        *host.app().world.resource_mut::<FixedLog>() = FixedLog::default();
        host.enter();
        self.record(host, session, "enter", rev)
    }

    pub(super) fn record(&mut self, host: &mut dyn Host, session: &str, checkpoint: &str, rev: u32) -> Vec<Event> {
        let (step, samples) = {
            let mut fixed = host.app().world.resource_mut::<FixedLog>();
            (fixed.step, std::mem::take(&mut fixed.samples))
        };
        let mut events = Vec::new();
        for (step, logs) in samples {
            events.extend(logs.into_iter().filter_map(|log| self.event(log, step, true, rev)));
        }
        events.extend(host.logs().into_iter().filter_map(|log| self.event(log, step, false, rev)));
        let ordering = if checkpoint == "stop" { None } else { Some(keys(&mut host.app().world)) };
        self.write(json!({"type": "callbacks", "session": session, "checkpoint": checkpoint, "fixed_step": step, "keys": ordering, "events": events }));
        events
    }

    fn event(&mut self, (origin, message): Log, step: u64, fixed: bool, rev: u32) -> Option<Event> {
        let (label, revision, retired) = if let Some(payload) = message.strip_prefix("SP ") {
            let (label, revision) = payload.split_once(' ').expect("fixture callback log format");
            (label.chars().next().unwrap(), revision.parse().unwrap(), false)
        } else if let Some(payload) = message.strip_prefix("ScriptTeardown ") {
            let (mode, generation) = payload.split_once(' ').expect("teardown trace format");
            let slot = SLOTS.into_iter().find(|s| Some(s.1) == origin.entity_stable_id && Some(s.2) == origin.slot_id).unwrap();
            let revision = if matches!(slot.0, 'A' | 'C') { rev + u32::from(generation.parse::<u64>().unwrap() > 0) } else { 1 };
            (slot.0, revision, mode == "retired")
        } else { return None; };
        if origin.hook != "onBatchUpdate" {
            let expected = SLOTS.into_iter().find(|s| s.0 == label).expect("fixture label");
            assert_eq!((origin.entity_stable_id, origin.slot_id), (Some(expected.1), Some(expected.2)), "callback origin {origin:?}");
        }
        let hook = match origin.hook.as_str() {
            "onBatchUpdate" => "Batch",
            "onFixedUpdate" => "Fixed",
            other => other.strip_prefix("on").expect("fixture lifecycle hook"),
        };
        self.sequence += 1;
        Some(Event { hook: hook.into(), label, revision, retired, frame: origin.frame, fixed_step: step, during_fixed_step: fixed,
            sequence: self.sequence, entity_stable_id: origin.entity_stable_id, slot_id: origin.slot_id, source: origin.script_path })
    }
}

pub(super) fn expect(events: &[Event], expected: &str, rev: u32) {
    let actual: Vec<_> = events.iter().map(|event| {
        let expected_rev = if matches!(event.label, 'A' | 'C') && !event.retired { rev } else { 1 };
        assert_eq!(event.revision, expected_rev, "{}:{} revision", event.hook, event.label);
        if event.hook == "Batch" { "Batch".into() }
        else { format!("{}{}:{}", if event.retired { "~" } else { "" }, event.hook, event.label) }
    }).collect();
    assert_eq!(actual.join(" "), expected);
    assert!(events.iter().all(|event| match event.hook.as_str() {
        "Fixed" => event.during_fixed_step,
        "Update" | "Batch" => !event.during_fixed_step,
        _ => true,
    }));
}

fn phase(hook: &str, order: &str) -> String {
    order.chars().map(|label| format!("{hook}:{label}")).collect::<Vec<_>>().join(" ")
}

pub(super) fn dispatch(order: &str, fixed_steps: usize) -> String {
    let fixed = format!("{} ", phase("Fixed", order)).repeat(fixed_steps);
    format!("{fixed}{} Batch", phase("Update", order))
}

fn first(order: &str, hook: &str) -> String {
    order.chars().map(|label| format!("Start:{label} {hook}:{label}")).collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, Debug)]
enum Case { UpdateFirst, FixedFirst, MissingFixed, Equal, SlotSwap, PrioritySwap, EntityTie, Boundaries, LegacyRon, LegacyBin, Toggle }

pub(super) fn shared_cases(report: &mut Report, rev: u32, include_legacy_ron: bool, mut open: impl FnMut(&str) -> Box<dyn Host>) {
    for case in [Case::UpdateFirst, Case::FixedFirst, Case::MissingFixed, Case::Equal, Case::SlotSwap,
        Case::PrioritySwap, Case::EntityTie, Case::Boundaries, Case::LegacyRon, Case::LegacyBin, Case::Toggle] {
        if rev != 1 && matches!(case, Case::MissingFixed) { continue; }
        let scene = match case {
            Case::LegacyRon if !include_legacy_ron => continue,
            Case::LegacyRon => LEGACY_RON,
            Case::LegacyBin => LEGACY_SCENE,
            _ => BIN_SCENE,
        };
        let mut previous = None;
        for run in 1..=2 {
            let name = format!("{case:?}-{run}");
            report.write(json!({"type": "scene", "session": name, "path": scene}));
            let mut host = open(scene);
            let events = shared_case(report, host.as_mut(), case, &name, rev);
            if let Some(previous) = &previous { assert_eq!(previous, &events, "independent session {name}"); }
            previous = Some(events);
        }
    }
}

fn shared_case(report: &mut Report, host: &mut dyn Host, case: Case, name: &str, rev: u32) -> Vec<Event> {
    let mut order = "CBDA".to_owned();
    let mut stop = STOP;
    match case {
        Case::MissingFixed => {
            slot(&mut host.app().world, 'C', |slot| {
                slot.script_guid = None;
                slot.script_path = format!("{FIXTURE}/Scripts/NoFixed.js");
            });
        }
        Case::Equal | Case::SlotSwap | Case::EntityTie => {
            for (label, _, _) in SLOTS { slot(&mut host.app().world, label, |slot| slot.execution_priority = 0); }
            order = "ABCD".into();
        }
        Case::Boundaries => {
            slot(&mut host.app().world, 'A', |slot| slot.execution_priority = i32::MIN);
            slot(&mut host.app().world, 'C', |slot| slot.execution_priority = i32::MAX);
            order = "ABDC".into();
        }
        Case::LegacyRon | Case::LegacyBin => {
            for (label, _, _) in SLOTS { slot(&mut host.app().world, label, |slot| assert_eq!(slot.execution_priority, 0)); }
            order = "ABCD".into();
        }
        _ => {},
    };
    let mut replay = report.start(host, name, rev);
    expect(&replay, STARTUP, rev);
    if matches!(case, Case::EntityTie) {
        // Set the deliberate duplicate only after both hierarchy synchronizers have seen the loaded scene.
        host.frame(H);
        let events = report.record(host, name, "hierarchy-settled", rev);
        expect(&events, &format!("{} {}", first(&order, "Fixed"), dispatch(&order, 0)), rev);
        replay.extend(events);
    }
    let world = &mut host.app().world;
    match case {
        Case::SlotSwap | Case::PrioritySwap => {
            let parent = entity(world, 501);
            world.get_mut::<ScriptComponents>(parent).unwrap().slots.swap(0, 1);
            stop = "Disable:D Destroy:D Disable:C Destroy:C Disable:A Destroy:A Disable:B Destroy:B";
            if matches!(case, Case::SlotSwap) { order = "BACD".into(); }
        }
        Case::EntityTie => {
            let child = entity(world, 502);
            let other = entity(world, 503);
            for entity in [child, other] { world.entity_mut(entity).insert(HierarchyOrder(4)); }
            if child.to_bits() > other.to_bits() {
                order = "ABDC".into();
                stop = "Disable:C Destroy:C Disable:D Destroy:D Disable:B Destroy:B Disable:A Destroy:A";
            }
        }
        _ => {}
    }
    let mut check = |host: &mut dyn Host, checkpoint, dt, expected: &str| {
        host.frame(dt);
        let events = report.record(host, name, checkpoint, rev);
        expect(&events, expected, rev);
        if checkpoint == "two-substeps" {
            let fixed: Vec<_> = events.iter().filter(|event| event.hook == "Fixed").map(|event| (event.frame, event.fixed_step)).collect();
            assert_eq!(fixed, [(3, 2), (3, 2), (3, 2), (3, 2), (3, 3), (3, 3), (3, 3), (3, 3)]);
        }
        replay.extend(events);
    };
    match case {
        Case::EntityTie => check(host, "runtime-key-tie", H, &dispatch(&order, 1)),
        Case::UpdateFirst | Case::Toggle => {
            check(host, "half-1", H / 2.0, &format!("{} Batch", first(&order, "Update")));
            check(host, "half-2", H / 2.0, &dispatch(&order, 1));
            if matches!(case, Case::Toggle) {
                slot(&mut host.app().world, 'C', |slot| slot.enabled = false);
                slot(&mut host.app().world, 'E', |slot| slot.enabled = true);
                check(host, "toggle", H, &format!("Disable:C Awake:E Enable:E Start:E {}", dispatch("EBDA", 1)));
                slot(&mut host.app().world, 'C', |slot| slot.enabled = true);
                check(host, "restore", H, &format!("Enable:C {}", dispatch("ECBDA", 1)));
                stop = "Disable:E Destroy:E Disable:D Destroy:D Disable:C Destroy:C Disable:B Destroy:B Disable:A Destroy:A";
            } else {
                check(host, "two-substeps", 2.0 * H, &dispatch(&order, 2));
            }
        }
        _ => {
            let first = first(&order, "Fixed");
            let first = if matches!(case, Case::MissingFixed) { first.replace(" Fixed:C", "") } else { first };
            check(host, "fixed-first", H, &format!("{first} {}", dispatch(&order, 0)));
        }
    }
    host.stop();
    let shutdown = report.record(host, name, "stop", rev);
    expect(&shutdown, stop, rev);
    replay.extend(shutdown);
    replay
}
