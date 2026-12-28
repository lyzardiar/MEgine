//! Windowless script priority verification with the production Player archive and session.

#[path = "../../me-editor/src/script_priority_replay.rs"]
mod replay;

use me_app::App;
use me_project::{Project, Role};
use replay::{Host, Report, SHARED_SOURCE};
use serde_json::json;
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

const FLAG: &str = "--script-execution-priority-report";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    let args = args.to_vec();
    Some((|| {
        std::thread::Builder::new().name("script-priority-player".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&args)).map_err(|error| error.to_string())?.join()
            .map_err(|_| "Player script priority verification failed".to_owned())?
    })())
}

fn verify(args: &[OsString]) -> Result<(), String> {
    let (mut project, mut output, mut nographics) = (None, None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") => { nographics = true; continue; }
            Some("--project") if project.is_none() => &mut project,
            Some(FLAG) if output.is_none() => &mut output,
            _ => return Err(format!("unexpected script priority option {arg:?}")),
        };
        let path = args.next().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--")).ok_or_else(|| format!("{arg:?} requires a path"))?;
        *target = Some(PathBuf::from(path));
    }
    if !nographics { return Err(format!("{FLAG} requires --nographics")); }
    let project = Project::open(&project.ok_or("--project requires the Cook fixture")?).map_err(|error| error.to_string())?;
    let output = output.ok_or("missing report directory")?;
    let source = fs::read_to_string(project.root.join(SHARED_SOURCE)).map_err(|error| error.to_string())?;
    let revision = if source.contains("const revision = 2;") { 2 } else { 1 };
    let mut report = Report::create(&output, "player", &project.root);
    let startup = project.scene(None, Role::Player, false).map_err(|error| error.to_string())?;
    let scene = me_scene_importer::load_scene_bin(&startup.absolute).map_err(|error| error.to_string())?;
    if scene.entities.iter().any(|entity| entity.stable_id == 501 && entity.scripts.iter().any(|slot| slot.slot_id == 41 && slot.execution_priority == -30)) {
        for run in 1..=2 {
            let mut host = Player::open(&project, replay::BIN_SCENE).unwrap();
            let session = format!("SP-04-cook-{run}");
            let events = report.start(&mut host, &session, revision);
            replay::expect(&events, "Awake:A Enable:A Awake:B Enable:B Awake:C Enable:C Awake:D Enable:D", revision);
            host.frame(replay::H);
            replay::expect(&report.record(&mut host, &session, "fixed-first", revision),
                "Start:A Fixed:A Start:C Fixed:C Start:B Fixed:B Start:D Fixed:D Update:A Update:C Update:B Update:D Batch", revision);
            host.stop();
            report.record(&mut host, &session, "stop", revision);
        }
    } else {
        replay::shared_cases(&mut report, revision, false, |scene| Box::new(Player::open(&project, scene).unwrap()));
    }
    report.write(json!({"type": "complete", "status": "passed"}));
    println!("Script execution priority Player PASS {}", output.display());
    Ok(())
}

struct Player {
    app: App,
    project: PathBuf,
    entry: String,
}

impl Player {
    fn open(project: &Project, scene: &str) -> Result<Self, String> {
        let scene = project.scene(Some(Path::new(scene)), Role::Player, false).map_err(|error| error.to_string())?;
        let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
        app.tick_edit_only();
        replay::track(&mut app);
        Ok(Self { app, project: project.root.clone(), entry: project.manifest.script_entry.clone() })
    }
}

impl Host for Player {
    fn app(&mut self) -> &mut App { &mut self.app }

    fn enter(&mut self) {
        crate::begin_player_session(&mut self.app, &self.project, Some(self.entry.clone())).unwrap();
        let assets = me_scene::animation_2d::AnimationAssets2D::load(&mut self.app.world, &self.project).unwrap();
        me_scene::animation_2d::AnimationRuntime2D::begin(&mut self.app.world, assets);
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut self.app.world);
    }

    fn frame(&mut self, dt: f32) { self.app.tick(dt); }

    fn stop(&mut self) { crate::end_player_session(&mut self.app); }
}
