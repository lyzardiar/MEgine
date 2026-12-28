use me_app::Time;
use me_ecs::{Entity, World};
use me_script::ScriptHost;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-physics-2d-box-cast";
const PROJECT: &str = "assets/physics-2d-box-cast";
pub const SCENE: &str = "assets/scenes/Main.mscene.ron";
const SCRIPT: &str = "assets/scripts/BoxCastChecks.js";
const CASES: [&str; 5] = ["BC-01", "BC-02", "BC-03", "BC-04", "BC-05"];

#[derive(Deserialize, Serialize)]
struct CaseResult {
    id: String,
    passed: bool,
    details: Value,
}

#[derive(Serialize)]
pub struct Report {
    frame: u64,
    fixed_step: u64,
    cases: BTreeMap<String, CaseResult>,
    errors: Vec<String>,
}

pub fn collect(world: &mut World) -> Report {
    let mut report = Report { frame: world.resource::<Time>().frame_count, fixed_step: me_physics::sample_physics_2d(world, &[], &[], &[]).fixed_step,
        cases: BTreeMap::new(), errors: Vec::new() };
    let Some(mut host) = world.get_non_send_mut::<ScriptHost>() else {
        report.errors.push("Play script host is missing".into());
        return report;
    };
    for log in host.drain_logs() {
        if log.fault_kind.is_some() { report.errors.push(log.formatted_message()); }
        let Some(payload) = log.message.strip_prefix("box-cast-2d ") else { continue; };
        if log.origin.hook != "onAwake" || log.origin.frame != 0 || log.origin.entity_stable_id != Some(1) || log.origin.slot_id != Some(1)
            || !log.origin.script_path.replace('\\', "/").ends_with(SCRIPT) {
            report.errors.push(format!("unexpected box cast record source: {} (frame {}, hook {})", log.origin.script_path, log.origin.frame, log.origin.hook));
            continue;
        }
        match serde_json::from_str::<CaseResult>(payload) {
            Ok(mut case) if CASES.contains(&case.id.as_str()) && !report.cases.contains_key(&case.id) => {
                if let Err(error) = resolve_hit_ids(world, &mut case.details) {
                    report.errors.push(format!("{}: {error}", case.id));
                    case.passed = false;
                    case.details = Value::String(error);
                }
                report.cases.insert(case.id.clone(), case);
            }
            _ => report.errors.push(format!("invalid or duplicate box cast record: {payload}")),
        }
    }
    for id in CASES {
        if !report.cases.contains_key(id) { report.errors.push(format!("missing {id} script result")); }
    }
    if report.frame != 0 || report.fixed_step != 0 { report.errors.push("expected frame zero before any physics step".into()); }
    report
}

fn resolve_hit_ids(world: &World, details: &mut Value) -> Result<(), String> {
    match details {
        Value::Object(hit) if hit.contains_key("entity") => {
            // Resolve the script's actual hit handle while the Play world is still live.
            let handle = hit.remove("entity_handle").ok_or_else(|| format!("missing runtime handle for {}", hit["entity"]))?;
            let [lo, hi]: [u32; 2] = serde_json::from_value(handle).map_err(|error| format!("invalid runtime handle: {error}"))?;
            let entity = Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)).ok_or("invalid box cast hit entity")?;
            let name = hit["entity"].as_str().ok_or("box cast hit has no entity name")?;
            let actual_name = world.get::<crate::SceneName>(entity).ok_or("box cast hit entity has no scene name")?;
            if name != actual_name.0 { return Err(format!("box cast hit name mismatch: expected {name}, got {}", actual_name.0)); }
            let stable_id = crate::scene_record_id(world, entity).ok_or_else(|| format!("box cast hit {} has no stable_id", actual_name.0))?;
            hit.insert("stable_id".into(), Value::from(stable_id));
        }
        Value::Object(object) => { for value in object.values_mut() { resolve_hit_ids(world, value)?; } }
        Value::Array(items) => { for item in items { resolve_hit_ids(world, item)?; } }
        _ => {}
    }
    Ok(())
}

pub fn run_if_requested(args: &[OsString], run: impl FnOnce(&Path) -> Result<Report, String>) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| {
        let (output, project) = parse(args)?;
        let project = fs::canonicalize(&project).map_err(|error| format!("fixture {}: {error}", project.display()))?;
        let report = run(&project)?;
        fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        let path = output.join("box-cast-2d.json");
        fs::write(&path, serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| format!("write {}: {error}", path.display()))?;
        let passed = report.cases.values().filter(|case| case.passed).count();
        println!("Box Cast 2D F0: {passed}/{} passed, {}", CASES.len(), path.display());
        if passed != CASES.len() || !report.errors.is_empty() { return Err(format!("box cast script checks failed, see {}", path.display())); }
        Ok(())
    })
}

fn parse(args: &[OsString]) -> Result<(PathBuf, PathBuf), String> {
    let mut output = None;
    let mut project = None;
    let mut nographics = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !nographics => { nographics = true; continue; }
            Some(VERIFY) if output.is_none() => &mut output,
            Some("--box-cast-project") if project.is_none() => &mut project,
            _ => return Err(format!("unexpected box cast option {arg:?}")),
        };
        let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    if !nographics { return Err(format!("{VERIFY} requires --nographics")); }
    Ok((output.ok_or("missing box cast output directory")?, project.unwrap_or_else(|| PROJECT.into())))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn box_cast_script_entry_runs_at_f0_in_both_session_modes() {
    use me_script::{ScriptSessionOptions, begin_play_session, end_play_session};

    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(PROJECT).canonicalize().unwrap();
    let scene = crate::format::load_fixture_ron_as_current(&project.join(SCENE)).unwrap();
    let mut reports = Vec::new();
    for options in [ScriptSessionOptions::editor(&project, None), ScriptSessionOptions::player(&project, None)] {
        let mut app = me_app::App::new();
        app.add_plugin(me_physics::PhysicsPlugin);
        app.add_plugin(me_script::ScriptPlugin);
        crate::format::try_restore_scene_snapshot(&mut app.world, &scene).unwrap();
        me_physics::sync_bodies_and_colliders_2d(&mut app.world);
        begin_play_session(&mut app.world, options.with_adapter(crate::SceneScriptHost)).unwrap();
        let report = collect(&mut app.world);
        let evidence = serde_json::to_value(&report).unwrap();
        assert!(report.errors.is_empty() && report.cases.values().all(|case| case.passed), "{evidence}");
        end_play_session(&mut app.world);
        reports.push(evidence);
    }
    assert_eq!(reports[0], reports[1]);
    let report = &reports[0];
    let expected_hits = [
        ("BC-01", "/0/hit", "Near wall"), ("BC-01", "/0/endpoint", "Near wall"),
        ("BC-01", "/1/hit", "Near wall"), ("BC-01", "/1/endpoint", "Near wall"),
        ("BC-02", "/0/hit", "Initial overlap"), ("BC-02", "/1/hit", "Initial overlap"),
        ("BC-03", "/nearest", "Absolute nearest"), ("BC-03", "/winner", "Within tolerance"), ("BC-03", "/next", "Outside tolerance"),
        ("BC-04", "/own", "Caster"), ("BC-04", "/solid", "Layer 31 wall"), ("BC-04", "/withSensor", "Sensor"),
        ("BC-04", "/sensorOnly", "Sensor"), ("BC-04", "/layer31", "Layer 31 wall"), ("BC-04", "/layer2", "Layer 2 wall"),
    ];
    for (case, pointer, name) in expected_hits {
        let hit = report["cases"][case]["details"].pointer(pointer).unwrap_or_else(|| panic!("missing {case}{pointer}"));
        let record = scene.entities.iter().find(|record| record.name == name).unwrap();
        assert_eq!(hit["entity"], name, "{case}{pointer}");
        assert_eq!(hit["stable_id"], record.stable_id, "{case}{pointer}");
        assert!(hit.get("entity_handle").is_none(), "{case}{pointer}");
    }
    println!("Box Cast 2D F0: Editor and Player reports match; all {} hit names and stable_ids agree with the fixture", expected_hits.len());
}
