use me_app::Time;
use me_ecs::World;
use me_script::ScriptHost;
use serde::{Deserialize, Serialize};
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
    details: serde_json::Value,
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
            Ok(case) if CASES.contains(&case.id.as_str()) && !report.cases.contains_key(&case.id) => { report.cases.insert(case.id.clone(), case); }
            _ => report.errors.push(format!("invalid or duplicate box cast record: {payload}")),
        }
    }
    for id in CASES {
        if !report.cases.contains_key(id) { report.errors.push(format!("missing {id} script result")); }
    }
    if report.frame != 0 || report.fixed_step != 0 { report.errors.push("expected frame zero before any physics step".into()); }
    report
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
    let scene = crate::format::load_scene_ron(&project.join(SCENE)).unwrap();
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
}
