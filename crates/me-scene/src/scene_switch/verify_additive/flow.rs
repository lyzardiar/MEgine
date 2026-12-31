use super::{Host, MAIN, Result, check, fixture::{self, CHILD_ID, PROBE_ID, SCENE_ENTITIES}, observe::{Report, Slot, State, active_probe, invoke, live_entity_count}};
use me_project::{Project, SceneEntry};
use me_script::{SceneSwitchQueue, ScriptLog};
use std::{collections::BTreeSet, path::Path};

const CORRUPT: &str = "SceneCorruptOrUnsupported";
const THROW: &str = "ADDITIVE_PROBE_CALLBACK_ROLLBACK";
const INIT: &[&str] = &["awake:Outpost", "enable:Outpost", "start:Outpost", "firstTick:Outpost"];
const LOAD: &[&str] = &["awake:Additive", "enable:Additive", "start:Additive", "firstTick:Additive"];
const UNLOAD: &[&str] = &["disable:Additive", "destroy:Additive", "reentry:false,false,false"];
const DESTROY_MAIN: &[&str] = &["disable:Outpost", "destroy:Outpost"];
type RetiredEntities = BTreeSet<(String, u64)>;

pub(super) fn run<H: Host>(report: &mut Report<'_, H>, role: &str, project: &Project) -> Result<()> {
    check(role.eq_ignore_ascii_case("editor") || role.eq_ignore_ascii_case("player"), "expected Editor or Player verification host")?;
    let catalog = fixture::catalog(project)?;
    let [main, additive, next, missing_file, missing_dependency, corrupt_asset] = catalog.enabled() else { unreachable!("fixture catalog has six scenes") };
    let load_index = Request::Named("probeLoadIndex");
    let load_path = Request::Path(additive.load_path());
    report.step("A1", "startup", |host| host.step(false), |_, state, events| {
        check(fixture::matches_scene(&state.main, main) && state.additive.is_null(), "Outpost is not the only startup scene")?;
        check(state.residency.len() == 2 && state.main_script_count == Some(0.0), "Outpost must start with two textures and a zero counter")?;
        layout(state, &["Outpost"])?;
        trace(events, INIT)
    })?;
    report.step("A1", "increment-main", click, |before, after, events| {
        let mut expected = previous(before)?.clone();
        expected.main_script_count = Some(1.0);
        expected.unchanged(after)?;
        trace(events, &["count:Outpost:1"])
    })?;
    let main_residency = report.last_state()?.residency.clone();
    load(report, "A1", "load-by-index", load_index, additive, None)?;
    report.step("A2", "duplicate-load", |host| load_path.advance(host, false), |before, after, events| preserved(before, after, events, None))?;
    request(report, "A2", "load-main-as-additive", "probeLoadMain", Some("AdditiveTargetIsMain"))?;
    report.step("A2", "load-second-additive", |host| Request::Named("probeLoadOther").advance(host, false), |before, after, events| {
        let before = previous(before)?;
        check(after.main == before.main && fixture::matches_scene(&after.additive, next)
            && after.runtime_error.is_none(), "Sanctum did not attach to the existing scene set")?;
        layout(after, &["Outpost", "Additive", "Sanctum"])?;
        check(after.entity_count == before.entity_count + SCENE_ENTITIES as u32 && after.main_script_count == before.main_script_count
            && before.entities.iter().all(|(name, entity)| after.entities.get(name) == Some(entity)), "loading Sanctum changed the existing scene set")?;
        check(after.residency.len() == 4 && before.residency.is_subset(&after.residency), "Sanctum did not add its exclusive texture")?;
        trace(events, &["awake:Sanctum", "enable:Sanctum", "start:Sanctum", "firstTick:Sanctum"])
    })?;
    report.step("A2", "unload-older-by-name", |host| Request::Named("probeUnloadNamed").advance(host, false), |before, after, events| {
        let before = previous(before)?;
        check(after.main == before.main && after.additive == before.additive && after.runtime_error.is_none(), "named unload changed the active scene metadata")?;
        layout(after, &["Outpost", "Sanctum"])?;
        check(after.entity_count + SCENE_ENTITIES as u32 == before.entity_count && after.main_script_count == before.main_script_count
            && after.entities.iter().all(|(name, entity)| before.entities.get(name) == Some(entity)), "named unload changed a surviving scene")?;
        check(after.residency.len() == 3 && main_residency.is_subset(&after.residency)
            && after.residency.is_subset(&before.residency), "named unload did not release one exclusive texture")?;
        trace(events, UNLOAD)
    })?;
    report.step("A2", "unload-latest", |host| Request::Named("probeUnload").advance(host, false), |before, after, events| {
        let before = previous(before)?;
        check(after.main == before.main && after.additive.is_null() && after.runtime_error.is_none(), "latest scene was not unloaded")?;
        layout(after, &["Outpost"])?;
        check(after.entity_count + SCENE_ENTITIES as u32 == before.entity_count && after.main_script_count == before.main_script_count
            && after.entities.iter().all(|(name, entity)| before.entities.get(name) == Some(entity)), "latest unload changed Outpost")?;
        check(after.residency == main_residency, "latest unload did not restore Outpost texture residency")?;
        trace(events, &["disable:Sanctum", "destroy:Sanctum"])
    })?;
    load(report, "A2", "reload-for-unload-and-reentry", load_index, additive, None)?;
    let mut retired = unload(report, "A2", "unload-and-reentry", &main_residency)?;
    request(report, "A2", "unload-empty-slot", "probeUnload", None)?;
    for (load_step, unload_step) in [("reload-by-path", "unload-again"), ("load-third-cycle", "unload-third-cycle")] {
        load(report, "A3", load_step, load_path, additive, Some(&retired))?;
        retired.extend(unload(report, "A3", unload_step, &main_residency)?);
    }

    for (step, callback, code, target, dependency) in [
        ("missing-scene-file", "probeMissingFile", "SceneFileMissing", missing_file, None),
        ("missing-dependency", "probeMissingDependency", CORRUPT, missing_dependency, Some((fixture::MISSING_TEXTURE, "missing Sprite source or sidecar"))),
        ("corrupt-asset", "probeCorruptAsset", CORRUPT, corrupt_asset, Some((fixture::CORRUPT_TEXTURE, "image decode error"))),
    ] {
        report.step("A4", step, |host| Request::Named(callback).advance(host, false), |before, after, events| {
            preserved(before, after, events, Some(code))?;
            diagnostic_target(after, project, target)?;
            if let Some((dependency, reason)) = dependency {
                check(after.runtime_error.as_ref().and_then(|error| error["message"].as_str())
                    .is_some_and(|message| message.replace('\\', "/").contains(dependency) && message.contains(reason)),
                    &format!("preflight diagnostic did not identify {dependency}: {reason}"))?;
            }
            Ok(())
        })?;
    }
    injected_failure(report, "host-load-preflight-failure", "probeLoadIndex")?;
    load(report, "A4", "load-for-unload-preflight", load_index, additive, Some(&retired))?;
    injected_failure(report, "host-unload-preflight-failure", "probeUnload")?;
    retired.extend(unload(report, "A4", "unload-after-rejected-preflight", &main_residency)?);

    load(report, "A5", "load-for-callback-rollback", load_index, additive, Some(&retired))?;
    report.step("A5", "throwing-callback", |host| {
        let world = &mut host.app().world;
        let entity = active_probe(world)?;
        let error = invoke(world, entity, "probeThrow").err().ok_or("throwing callback returned success")?;
        check(error.to_string().contains(THROW), "callback failed before its intentional throw")?;
        host.step(false)
    }, |before, after, events| {
        previous(before)?.unchanged(after)?;
        let faults: Vec<_> = events.iter().filter(|event| event.fault_kind.is_some()).collect();
        check(after.runtime_error.is_none() && matches!(faults.as_slice(), [fault] if fault.message.contains(THROW)),
            "expected one script exception and no scene transaction error")?;
        trace_messages(events, &[])
    })?;
    report.step("A5", "increment-preserved-main", click, |before, after, events| {
        let mut expected = previous(before)?.clone();
        expected.main_script_count = Some(2.0);
        expected.unchanged(after)?;
        trace(events, &["count:Outpost:2"])
    })?;

    report.step("A5", "single-failure-with-additive", |host| Request::Named("probeSingleMissing").advance(host, false), |before, after, events| {
        preserved(before, after, events, Some("SceneFileMissing"))?;
        diagnostic_target(after, project, missing_file)
    })?;
    report.step("A5", "single-success-with-additive", |host| Request::Named("probeSingleNext").advance(host, false), |before, after, events| {
        let old = previous(before)?;
        check(fixture::matches_scene(&after.main, next) && after.additive.is_null() && after.runtime_error.is_none(), "Single did not activate Sanctum and clear the overlay")?;
        layout(after, &["Sanctum"])?;
        check(after.main_script_count == Some(0.0) && after.residency.len() == 2 && main_residency.intersection(&after.residency).count() == 1
            && old.residency.intersection(&after.residency).count() == 1,
            "Single did not restart the script and keep only the shared texture handle")?;
        check(after.entities.values().all(|entity| old.entities.values().all(|previous| previous.handle != entity.handle)), "Single reused a live entity handle")?;
        trace(events, &[UNLOAD, DESTROY_MAIN, &["awake:Sanctum", "enable:Sanctum", "start:Sanctum", "firstTick:Sanctum"]].concat())
    })?;
    report.step("A5", "single-return", |host| Request::Named("probeSingleMain").advance(host, false), |before, after, events| {
        let old = previous(before)?;
        check(fixture::matches_scene(&after.main, main) && after.additive.is_null() && after.main_script_count == Some(0.0) && after.runtime_error.is_none(), "Single return did not recreate Outpost")?;
        layout(after, &["Outpost"])?;
        check(after.residency.len() == 2 && old.residency.intersection(&after.residency).count() == 1,
            "Single return did not keep just the shared handle")?;
        trace(events, &[&["disable:Sanctum", "destroy:Sanctum"][..], INIT].concat())
    })?;
    load(report, "A5", "load-for-stop", load_index, additive, None)?;
    report.stop(role, |before, after, runtime, events| {
        check(fixture::matches_scene(&runtime.main, main) && fixture::matches_scene(&runtime.additive, additive), "Stop did not begin with both runtime scenes")?;
        check(before["document"] == MAIN && before["dirty"] == true && before["undoDepth"].as_u64().is_some_and(|depth| depth > 0)
            && before["redoDepth"].is_u64() && !before["selected"].is_null() && !before["snapshot"].is_null(), "missing dirty edit document, selection, history or scene snapshot")?;
        check(before == after, "Editor Stop changed the edit document, dirty flag, selection, undo/redo or scene snapshot")?;
        trace(events, &[UNLOAD, DESTROY_MAIN].concat())
    })
}

fn previous(state: Option<&State>) -> Result<&State> { state.ok_or_else(|| "missing before state".into()) }

fn click(host: &mut impl Host) -> Result<()> {
    let world = &mut host.app().world;
    let entity = active_probe(world)?;
    me_script::call_canvas_entity_click(world, entity, 1);
    Ok(())
}

#[derive(Clone, Copy)]
enum Request<'a> { Named(&'a str), Path(&'a str) }

impl Request<'_> {
    fn advance(self, host: &mut impl Host, inject: bool) -> Result<()> {
        let world = &mut host.app().world;
        let entity = active_probe(world)?;
        let revision = world.resource::<SceneSwitchQueue>().revision;
        let entity_count = live_entity_count(world);
        match self {
            Self::Named(callback) => invoke(world, entity, callback)?,
            Self::Path(path) => me_script::call_canvas_global_input(world, entity, "probeLoadPath", path, 1)?,
        }
        check(world.resource::<SceneSwitchQueue>().revision == revision && live_entity_count(world) == entity_count,
            "scene request committed inside its script callback")?;
        host.step(inject)
    }
}

fn diagnostic_target(state: &State, project: &Project, target: &SceneEntry) -> Result<()> {
    let actual = state.runtime_error.as_ref().and_then(|error| error["path"].as_str()).map(Path::new);
    let expected = Path::new(target.load_path());
    check(actual.is_some_and(|path| path == expected || path == me_project::cache_paths::to_display_path(&project.root.join(expected))),
        &format!("preflight diagnostic did not identify {}", expected.display()))
}

fn request<H: Host>(report: &mut Report<'_, H>, case: &str, step: &str, callback: &str, code: Option<&str>) -> Result<()> {
    report.step(case, step, |host| Request::Named(callback).advance(host, false), |before, after, events| preserved(before, after, events, code))
}

fn injected_failure<H: Host>(report: &mut Report<'_, H>, step: &str, callback: &str) -> Result<()> {
    report.step("A4", step, |host| Request::Named(callback).advance(host, true), |before, after, events| {
        preserved(before, after, events, Some(CORRUPT))?;
        check(after.runtime_error.as_ref().and_then(|error| error["message"].as_str())
            .is_some_and(|message| message.to_ascii_lowercase().contains("injected")), "expected the host's injected preflight diagnostic")
    })
}

fn preserved(before: Option<&State>, after: &State, events: &[ScriptLog], code: Option<&str>) -> Result<()> {
    let before = previous(before)?;
    before.unchanged(after)?;
    if let Some(code) = code {
        let actual = after.runtime_error.as_ref().ok_or("expected a runtime diagnostic")?;
        check(actual["code"] == code, &format!("expected diagnostic {code}, observed {actual}"))?;
    } else {
        check(after.runtime_error == before.runtime_error, "idempotent request modified the diagnostic")?;
    }
    trace(events, &[])
}

fn layout(state: &State, names: &[&str]) -> Result<()> {
    let fixture_count = state.entities.keys().filter(|name| ["Outpost", "Additive", "Sanctum"].iter()
        .any(|scene| name.as_str() == *scene || name.strip_prefix(*scene).is_some_and(|suffix| suffix.starts_with(' ')))).count();
    check(fixture_count == SCENE_ENTITIES * names.len(), "unexpected fixture entity count")?;
    let record_ids: BTreeSet<_> = state.entities.values().filter_map(|entity| entity.record_id).collect();
    check(record_ids.len() == state.entities.len(), "runtime record IDs collide")?;
    let mut generations = BTreeSet::new();
    for name in names {
        let root = state.entities.get(*name).ok_or("missing probe root")?;
        let generation = root.instance_generation.ok_or("probe root has no scene instance")?;
        check(generations.insert(generation) && root.local_id == Some(PROBE_ID), "scene roots must have distinct generations and the same authored ID")?;
        let is_main = state.main["name"] == *name;
        if is_main { check(root.record_id == Some(PROBE_ID), "main probe lost its local record ID")?; }
        let child = state.entities.get(&format!("{name} Child")).ok_or("missing probe child")?;
        check(child.local_id == Some(CHILD_ID), "probe child lost its authored ID")?;
        if is_main { check(child.record_id == Some(CHILD_ID), "main child lost its local record ID")?; }
        for suffix in ["Child", "Texture 103", "Texture 104"] {
            let member = state.entities.get(&format!("{name} {suffix}")).ok_or("missing internal reference target")?;
            check(member.instance_generation == Some(generation) && member.parent_handle.as_ref() == Some(&root.handle), "internal parent reference crossed scene ownership")?;
        }
        check(state.entities.get(&format!("{name} Camera")).is_some_and(|camera| camera.instance_generation == Some(generation)), "missing camera for scene instance")?;
    }
    Ok(())
}

fn load<H: Host>(report: &mut Report<'_, H>, case: &str, step: &str, request: Request<'_>, additive: &SceneEntry, retired: Option<&RetiredEntities>) -> Result<()> {
    report.step(case, step, |host| request.advance(host, false), |before, after, events| {
        let before = previous(before)?;
        check(after.main == before.main && fixture::matches_scene(&after.additive, additive)
            && after.runtime_error.is_none(), "Additive did not attach to Outpost")?;
        layout(after, &["Outpost", "Additive"])?;
        check(after.entity_count == before.entity_count + SCENE_ENTITIES as u32,
            &format!("additive load expected {SCENE_ENTITIES} more live entities, observed {} -> {}", before.entity_count, after.entity_count))?;
        check(after.main_script_count == before.main_script_count
            && before.entities.iter().all(|(name, entity)| after.entities.get(name) == Some(entity)), "additive load replaced a main entity or reset its script")?;
        check(after.residency.len() == 3 && before.residency.is_subset(&after.residency), "additive load did not add exactly one exclusive texture")?;
        if let Some(retired) = retired {
            check(after.entities.values().all(|entity| retired.iter().all(|(handle, generation)| {
                entity.handle != *handle && entity.instance_generation != Some(*generation)
            })), "additive reload reused a retired handle or scene generation")?;
        }
        trace(events, LOAD)
    })
}

fn unload<H: Host>(report: &mut Report<'_, H>, case: &str, step: &str, main_residency: &BTreeSet<Slot>) -> Result<RetiredEntities> {
    let mut retired = BTreeSet::new();
    report.step(case, step, |host| {
        Request::Named("probeUnload").advance(host, false)?;
        host.step(false)
    }, |before, after, events| {
        let before = previous(before)?;
        check(after.main == before.main && after.additive.is_null() && after.runtime_error.is_none(), "unload or teardown reentry changed the target scene")?;
        layout(after, &["Outpost"])?;
        check(after.entity_count + SCENE_ENTITIES as u32 == before.entity_count,
            &format!("additive unload expected {SCENE_ENTITIES} fewer live entities, observed {} -> {}", before.entity_count, after.entity_count))?;
        check(after.main_script_count == before.main_script_count
            && after.entities.iter().all(|(name, entity)| before.entities.get(name) == Some(entity)), "unload changed a main entity or reset its script")?;
        check(&after.residency == main_residency, "unload did not retain both main textures and release the exclusive additive texture")?;
        for (name, entity) in &before.entities {
            if !after.entities.contains_key(name) {
                retired.insert((entity.handle.clone(), entity.instance_generation.ok_or("unloaded entity has no scene generation")?));
            }
        }
        trace(events, UNLOAD)
    })?;
    Ok(retired)
}

fn trace(events: &[ScriptLog], expected: &[&str]) -> Result<()> {
    check(events.iter().all(|event| event.fault_kind.is_none()), "unexpected script fault")?;
    trace_messages(events, expected)
}

fn trace_messages(events: &[ScriptLog], expected: &[&str]) -> Result<()> {
    let actual: Vec<_> = events.iter().filter_map(|event| event.message.strip_prefix("additive-probe:")).filter(|event| !event.starts_with("api:")).collect();
    check(actual == expected, &format!("expected script event order {expected:?}, observed {actual:?}"))
}
