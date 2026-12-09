use me_app::App;
use me_project::{Project, Role, RuntimeSceneCatalog, StartupReporter};
use me_scene::platform_effector_2d_probe as platform;
use me_scene::{SceneAsset, surface_effector_2d_probe::{self as probe, Host}};
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    probe::arguments(args).map(|options| options.and_then(|(output, project)| run(&output, &project, None)))
}

pub(crate) fn run_platform_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    platform::arguments(args).map(|options| options.and_then(|options| run(&options.output, &options.project, Some(&options))))
}

fn run(output: &Path, root: &Path, verification: Option<&platform::Options>) -> Result<(), String> {
    me_base::init_telemetry(true);
    let project = Project::open(root).map_err(|error| error.to_string())?;
    let built = RuntimeSceneCatalog::from_build(&project).map_err(|error| error.to_string())?;
    let entry = built.as_ref().map(|catalog| catalog.startup().map(|entry| Path::new(entry.load_path()))).transpose().map_err(|error| error.to_string())?;
    let scene = project.scene(entry, Role::Player, true).map_err(|error| error.to_string())?;
    if !scene.relative.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.bin")) {
        return Err("Player startup scene must be a production-cooked .mscene.bin".into());
    }
    if let Some(archive) = verification.and_then(|options| options.archive) {
        archive.validate_source(false, &std::fs::read(&scene.absolute).map_err(|error| error.to_string())?)?;
    }
    let catalog = match built { Some(catalog) => catalog, None => project.scene_list().map_err(|error| error.to_string())?.catalog };
    let relative = scene.relative.to_string_lossy().replace('\\', "/");
    let active = catalog.active_entry(&relative).map_or(relative.as_str(), |entry| entry.path.as_str());
    let mut reporter = StartupReporter::new(None, Role::Player, root, None).map_err(|error| error.to_string())?;
    reporter.acquire_project_activity(&project.root).map_err(|error| error.to_string())?;
    let asset = crate::read_player_scene(&scene.absolute)?;
    let mut host = PlayerGame { project: &project, scene: &scene.absolute, asset: &asset, catalog: &catalog, active, app: crate::new_player_app(true), started: false };
    let result = match verification {
        Some(options) => platform::run(&mut host, options, "player"),
        None => probe::run(&mut host, output),
    };
    host.stop();
    result
}

struct PlayerGame<'a> {
    project: &'a Project,
    scene: &'a Path,
    asset: &'a SceneAsset,
    catalog: &'a RuntimeSceneCatalog,
    active: &'a str,
    app: App,
    started: bool,
}

impl PlayerGame<'_> {
    fn stop(&mut self) {
        if self.started {
            crate::end_player_session(&mut self.app);
            self.started = false;
        }
    }
}

impl Host for PlayerGame<'_> {
    fn reset(&mut self) -> Result<&mut App, String> {
        self.stop();
        let root = &self.project.root;
        let script_entry = Some(self.project.manifest.script_entry.clone());
        crate::restore_player_scene(&mut self.app, root, self.scene, self.asset)?;
        self.app.world.insert_resource(crate::action_input::OverridePath(root.join(me_platform::action_model::INPUT_OVERRIDES_PATH)));
        let scripts = me_script::ScriptSessionOptions::player(root, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut self.app.world, self.catalog.clone(), self.active, scripts, 0);
        self.started = true;
        crate::begin_player_session(&mut self.app, root, script_entry)?;
        Ok(&mut self.app)
    }

    fn app(&mut self) -> &mut App { &mut self.app }

    fn paused_frame(&mut self, _dt: f32) -> Result<(), String> {
        // Deliver a presentation frame while the replay clock is stopped.
        self.app.tick(0.0);
        Ok(())
    }
}
