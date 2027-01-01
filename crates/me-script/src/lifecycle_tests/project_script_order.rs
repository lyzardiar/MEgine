use super::*;
use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptLifecycleStage, ScriptOrderEntry};
use std::collections::BTreeMap;

const SOURCE: &str = r#"
    export default {
        onStart(ctx) { ctx.log.info("S" + ctx.slotId); },
        onFixedUpdate(ctx) { ctx.log.info("F" + ctx.slotId); },
        onUpdate(ctx) { ctx.log.info("U" + ctx.slotId); },
    };
"#;
const STAGE_SOURCE: &str = r#"
    export default {
        onAwake(ctx) { ctx.log.info("A" + ctx.slotId); },
        onEnable(ctx) { ctx.log.info("E" + ctx.slotId); },
        onStart(ctx) { ctx.log.info("S" + ctx.slotId); },
        onFixedUpdate(ctx) { ctx.log.info("F" + ctx.slotId); },
        onUpdate(ctx) { ctx.log.info("U" + ctx.slotId); },
    };
"#;
const EARLY: &str = "assets/early.js";
const LATE: &str = "assets/late.js";

fn write_script(project: &Project, name: &str) -> AssetGuid {
    let path = project.write(name, SOURCE);
    let mut meta = me_asset::AssetMeta::for_path(name, me_asset::ImporterKind::Script);
    meta.guid = AssetGuid::from_hash(name.as_bytes());
    meta.write(&path).unwrap();
    meta.guid
}

fn write_order(project: &Project, entries: &[(AssetGuid, i32)]) {
    let settings = ProjectScriptOrder {
        schema_version: 1,
        entries: entries.iter().map(|&(guid, priority)| ScriptOrderEntry { guid, priority, stage_priorities: BTreeMap::new() }).collect(),
    };
    project.write(SCRIPT_ORDER_PATH, &ron::to_string(&settings).unwrap());
}

#[test]
fn project_script_order_applies_to_desktop_callbacks_and_new_slots() {
    let project = Project::new();
    let early = write_script(&project, EARLY);
    let late = write_script(&project, LATE);
    let mut app = app();
    let mut by_guid = slot(9, EARLY);
    by_guid.script_guid = Some(early);
    let mut explicit = slot(4, EARLY);
    explicit.execution_priority = 30;
    let actor = app.world.spawn((HierarchyOrder(0), ScriptComponents::from_slots(vec![slot(5, LATE), by_guid, slot(2, EARLY), explicit], 10))).id();
    let options = || ScriptSessionOptions::editor(project.root(), None);

    begin_play_session(&mut app.world, options()).unwrap();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S5", "F5", "S9", "F9", "S2", "F2", "S4", "F4", "U5", "U9", "U2", "U4"]);
    end_play_session(&mut app.world);

    write_order(&project, &[(early, -20), (late, 10)]);
    begin_play_session(&mut app.world, options()).unwrap();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S9", "F9", "S2", "F2", "S5", "F5", "S4", "F4", "U9", "U2", "U5", "U4"]);
    let authored: Vec<_> = app.world.get::<ScriptComponents>(actor).unwrap().slots.iter().map(|slot| slot.execution_priority).collect();
    assert_eq!(authored, [0, 0, 0, 30]);

    let additive = app.world.spawn((HierarchyOrder(1), ScriptComponents::from_slots(vec![slot(6, LATE), slot(7, EARLY)], 8))).id();
    activate_scene_entities(&mut app.world, &std::collections::HashSet::from([additive]));
    assert_eq!(trace(&mut app.world), ["S7", "S6"]);
    app.world.get_mut::<ScriptComponents>(actor).unwrap().slots[3].execution_priority = -30;
    sync_play_session(&mut app.world);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F4", "F9", "F2", "F7", "F5", "F6", "U4", "U9", "U2", "U7", "U5", "U6"]);
}

#[test]
fn project_script_order_freezes_until_restart_and_rejects_invalid_configuration() {
    let project = Project::new();
    let early = write_script(&project, EARLY);
    let late = write_script(&project, LATE);
    write_order(&project, &[(early, -10)]);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(2, LATE), slot(1, EARLY)], 3));
    let options = || ScriptSessionOptions::player(project.root(), None);
    begin_play_session(&mut app.world, options()).unwrap();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S1", "F1", "S2", "F2", "U1", "U2"]);

    project.write(SCRIPT_ORDER_PATH, "(schema_version: 2, entries: [])");
    let error = preflight(&mut app.world, &options()).unwrap_err();
    assert_eq!(error.failures.len(), 1);
    assert_eq!(error.failures[0].origin.script_path, SCRIPT_ORDER_PATH);
    let error = begin_play_session(&mut app.world, options()).unwrap_err();
    assert!(matches!(error, ScriptSessionStartError::Preflight(_)));
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F1", "F2", "U1", "U2"]);

    write_order(&project, &[(early, 20), (late, -10)]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F1", "F2", "U1", "U2"]);
    begin_play_session(&mut app.world, options()).unwrap();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S2", "F2", "S1", "F1", "U2", "U1"]);
}

#[test]
fn project_script_order_persists_for_hot_reloaded_slots() {
    let project = Project::new();
    let early = write_script(&project, EARLY);
    write_script(&project, LATE);
    write_order(&project, &[(early, -10)]);
    let case_alias = "assets/EARLY.js";
    let legacy_path = if project.root().join(case_alias).is_file() { case_alias } else { EARLY };
    let mut app = app();
    let actor = app.world.spawn((HierarchyOrder(0), ScriptComponents::from_slots(vec![slot(2, LATE), slot(1, legacy_path)], 3))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["S1", "F1", "S2", "F2", "U1", "U2"]);

    let revised = SOURCE.replace("\"S\"", "\"T\"").replace("\"F\"", "\"R\"").replace("\"U\"", "\"V\"");
    project.write(EARLY, &revised);
    let watch = script_reload_watch(&app.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut app.world);
    app.tick_fixed_once();
    let host = app.world.non_send::<ScriptHost>();
    assert_eq!(host.slot_status(actor, 1).unwrap().generation, 1);
    assert_eq!(host.slot_status(actor, 2).unwrap().generation, 0);
    assert_eq!(trace(&mut app.world), ["T1", "R1", "F2", "V1", "U2"]);

    let spawned = app.world.spawn((HierarchyOrder(1), ScriptComponents::from_slots(vec![slot(3, legacy_path)], 4))).id();
    app.tick_fixed_once();
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(spawned, 3).unwrap().generation, 1);
    assert_eq!(trace(&mut app.world), ["R1", "T3", "R3", "F2", "V1", "V3", "U2"]);
}

#[test]
fn project_script_order_sorts_each_lifecycle_stage_independently() {
    let project = Project::new();
    let first = write_script(&project, EARLY);
    let second = write_script(&project, LATE);
    project.write(EARLY, STAGE_SOURCE);
    project.write(LATE, STAGE_SOURCE);
    let mut settings = ProjectScriptOrder::default();
    settings.entries.push(ScriptOrderEntry {
        guid: first,
        priority: 10,
        stage_priorities: BTreeMap::from([
            (ScriptLifecycleStage::Awake, -20),
            (ScriptLifecycleStage::OnEnable, 20),
            (ScriptLifecycleStage::Start, -10),
            (ScriptLifecycleStage::FixedUpdate, 30),
            (ScriptLifecycleStage::Update, -30),
            (ScriptLifecycleStage::LateUpdate, 40),
        ]),
    });
    settings.entries.push(ScriptOrderEntry {
        guid: second,
        priority: 0,
        stage_priorities: BTreeMap::from([
            (ScriptLifecycleStage::Awake, 20),
            (ScriptLifecycleStage::OnEnable, -20),
            (ScriptLifecycleStage::Start, 10),
            (ScriptLifecycleStage::FixedUpdate, -30),
            (ScriptLifecycleStage::Update, 30),
            (ScriptLifecycleStage::LateUpdate, -40),
        ]),
    });
    project.write(SCRIPT_ORDER_PATH, &ron::to_string(&settings).unwrap());

    let mut app = app();
    let mut s1 = slot(1, EARLY);
    s1.script_guid = Some(first);
    let mut s2 = slot(2, LATE);
    s2.script_guid = Some(second);
    let mut override_slot = slot(3, LATE);
    override_slot.script_guid = Some(second);
    override_slot.execution_priority = -50;
    let entity = app.world.spawn((HierarchyOrder(0), ScriptComponents::from_slots(vec![s2, s1, override_slot], 4))).id();

    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    // Awake: 3(-50), 1(-20), 2(20). OnEnable: 3(-50), 2(-20), 1(20).
    assert_eq!(trace(&mut app.world), ["A3", "A1", "A2", "E3", "E2", "E1"]);

    let late_order: Vec<_> = {
        let host = app.world.non_send::<ScriptHost>();
        host.session.as_ref().unwrap().stage_order(ScriptLifecycleStage::LateUpdate)
            .into_iter().map(|(_, slot_id)| slot_id).collect()
    };
    assert_eq!(late_order, [3, 2, 1]);

    app.tick(0.125);
    // Start: 3(-50), 1(-10), 2(10). FixedUpdate: 3(-50), 2(-30), 1(30). Update: 3(-50), 1(-30), 2(30).
    assert_eq!(trace(&mut app.world), ["S3", "S1", "S2", "F3", "F2", "F1", "U3", "U1", "U2"]);

    let _ = entity;
}
