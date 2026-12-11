use me_app::Time;
use me_ecs::{Entity, World};
use me_script::ScriptHost;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ffi::OsString, fs, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-physics-2d-capsule-cast";
pub const SCENE: &str = "assets/scenes/Main.mscene.ron";
const SCRIPT: &str = "assets/scripts/CapsuleCastChecks.js";
pub const LAST_STEP: u64 = 3;
const CASES: [(&str, usize); 8] = [("CC-01", 4), ("CC-02", 3), ("CC-03", 6), ("CC-04", 4), ("CC-05", 48), ("CC-06", 10), ("CC-07", 5), ("CC-08", 1)];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
enum Phase {
    F0,
    #[serde(rename = "fixed")]
    Fixed,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    phase: Phase,
    step: u64,
    passed: bool,
    details: Details,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Details {
    Samples(Vec<Sample>),
    Diagnostic(String),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    label: String,
    // A miss must be explicit null.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    hit: Option<Hit>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Hit {
    entity: String,
    #[serde(skip_serializing)]
    entity_handle: [u32; 2],
    #[serde(skip_deserializing)]
    stable_id: u64,
    distance: f64,
    center: [f64; 2],
    normal: [f64; 2],
    #[serde(rename = "isSensor")]
    is_sensor: bool,
}

#[derive(Default, Serialize)]
pub struct Report {
    cases: Vec<Case>,
    errors: Vec<String>,
}

impl Report {
    pub fn collect(&mut self, world: &mut World, step: u64) {
        let (phase, hook, steps_this_frame) = if step == 0 { (Phase::F0, "onAwake", 0) } else { (Phase::Fixed, "onUpdate", 1) };
        let time = world.resource::<Time>();
        let physics_step = me_physics::sample_physics_2d(world, &[], &[], &[]).fixed_step;
        if time.frame_count != step || time.fixed_steps_this_frame != steps_this_frame || time.fixed_dt != Time::default().fixed_dt || physics_step != step {
            self.errors.push(format!("{phase:?} step {step}: expected 60 Hz, frame {step}, physics step {step} and {steps_this_frame} steps this frame, got dt={}, frame {}, physics step {physics_step} and {} steps this frame",
                time.fixed_dt, time.frame_count, time.fixed_steps_this_frame));
        }
        let Some(logs) = world.get_non_send_mut::<ScriptHost>().map(|mut host| host.drain_logs()) else {
            self.errors.push(format!("{phase:?} step {step}: Play script host is missing"));
            return;
        };
        let mut count = 0;
        for log in logs {
            if log.fault_kind.is_some() { self.errors.push(log.formatted_message()); }
            let Some(payload) = log.message.strip_prefix("capsule-cast-2d ") else { continue; };
            let expected = CASES.get(count);
            count += 1;
            let origin = &log.origin;
            if origin.hook != hook || origin.frame != step || origin.entity_stable_id != Some(1) || origin.slot_id != Some(1)
                || !Path::new(&origin.script_path.replace('\\', "/")).ends_with(SCRIPT) {
                self.errors.push(format!("{phase:?} step {step}: unexpected script record source {} (frame {}, hook {}, entity {:?}, slot {:?})",
                    origin.script_path, origin.frame, origin.hook, origin.entity_stable_id, origin.slot_id));
                continue;
            }
            let mut case = match serde_json::from_str::<Case>(payload) {
                Ok(case) => case,
                Err(error) => { self.errors.push(format!("{phase:?} step {step}: invalid record {count}: {error}")); continue; }
            };
            let Some(&(id, sample_count)) = expected.filter(|(id, _)| *id == case.id && case.phase == phase && case.step == step) else {
                self.errors.push(format!("{phase:?} step {step}: expected {expected:?}, got {} {:?} step {}", case.id, case.phase, case.step));
                continue;
            };
            if let Err(error) = case.resolve_details(world, sample_count) {
                self.errors.push(format!("{phase:?} step {step} {id}: {error}"));
                case.passed = false;
                case.details = Details::Diagnostic(error);
            }
            if step > 0 && let Details::Samples(samples) = &case.details
                && let Some(Case { details: Details::Samples(initial), .. }) = self.cases.iter().find(|entry| entry.step == 0 && entry.id == case.id)
                && !samples.iter().map(|sample| &sample.label).eq(initial.iter().map(|sample| &sample.label)) {
                self.errors.push(format!("{phase:?} step {step} {}: sample labels or order differ from F0", case.id));
            }
            self.cases.push(case);
        }
        if count != CASES.len() {
            self.errors.push(format!("{phase:?} step {step}: expected {} records, got {count}", CASES.len()));
        }
    }
}

impl Case {
    fn resolve_details(&mut self, world: &World, sample_count: usize) -> Result<(), String> {
        let samples = match (&mut self.details, self.passed) {
            (Details::Samples(samples), true) if samples.len() == sample_count => samples,
            (Details::Diagnostic(message), false) if !message.trim().is_empty() => return Ok(()),
            _ => return Err(format!("expected {sample_count} samples for success or a diagnostic for failure")),
        };
        let mut labels = HashSet::new();
        for sample in samples {
            if sample.label.trim().is_empty() || !labels.insert(&sample.label) {
                return Err(format!("empty or duplicate sample label {:?}", sample.label));
            }
            if let Some(hit) = &mut sample.hit {
                hit.resolve(world).map_err(|error| format!("{}: {error}", sample.label))?;
            }
        }
        Ok(())
    }
}

impl Hit {
    fn resolve(&mut self, world: &World) -> Result<(), String> {
        let [lo, hi] = self.entity_handle;
        let entity = Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)).ok_or("invalid hit entity handle")?;
        let actual = world.get::<crate::SceneName>(entity).ok_or("hit entity has no scene name")?;
        if self.entity != actual.0 || self.entity.trim().is_empty() {
            return Err(format!("hit name mismatch: reported {:?}, world has {:?}", self.entity, actual.0));
        }
        self.stable_id = crate::scene_record_id(world, entity).filter(|&id| id != 0).ok_or("hit entity has no stable_id")?;
        if self.distance < 0.0 || (self.normal[0].hypot(self.normal[1]) - 1.0).abs() > 1e-5 {
            return Err("negative hit distance or non-unit normal".into());
        }
        Ok(())
    }
}

pub fn run_if_requested(args: &[OsString], run: impl FnOnce(&Path, &Path) -> Result<Report, String>) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| {
        let (output, project) = parse_replay_paths(args, VERIFY, "--capsule-cast-project")?;
        fs::create_dir_all(&output).map_err(|error| format!("create output {}: {error}", output.display()))?;
        let path = output.join("capsule-cast-2d.json");
        let report = fs::canonicalize(&project).map_err(|error| format!("fixture {}: {error}", project.display()))
            .and_then(|project| run(&project, &output))
            .unwrap_or_else(|error| Report { cases: Vec::new(), errors: vec![error] });
        fs::write(&path, serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| format!("write {}: {error}", path.display()))?;
        let passed = report.cases.iter().filter(|case| case.passed).count();
        let expected = (LAST_STEP as usize + 1) * CASES.len();
        println!("Capsule Cast 2D: {passed}/{expected} passed, {}", path.display());
        if passed != expected || report.cases.len() != expected || !report.errors.is_empty() {
            return Err(format!("capsule cast script checks failed, see {}", path.display()));
        }
        Ok(())
    })
}

pub(crate) fn parse_replay_paths(args: &[OsString], verify: &str, project_arg: &str) -> Result<(PathBuf, PathBuf), String> {
    let mut output = None;
    let mut project = None;
    let mut nographics = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !nographics => { nographics = true; continue; }
            Some(flag) if flag == verify && output.is_none() => &mut output,
            Some(flag) if flag == project_arg && project.is_none() => &mut project,
            _ => return Err(format!("unexpected {verify} option {arg:?}")),
        };
        let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    if !nographics { return Err(format!("{verify} requires --nographics")); }
    Ok((output.ok_or_else(|| format!("missing {verify} output directory"))?, project.ok_or_else(|| format!("missing {project_arg} directory"))?))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
