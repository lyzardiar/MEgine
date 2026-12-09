use me_app::App;
use me_project::{Project, Role, RuntimeSceneCatalog, StartupReporter};
use me_scene::{SceneAsset, constant_force_2d_probe::{self as probe, Host, Options}};
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    probe::arguments(args).map(|options| options.and_then(run))
}

fn run(options: Options) -> Result<(), String> {
    me_base::init_telemetry(true);
    let project = Project::open(&options.project).map_err(|error| error.to_string())?;
    let catalog = RuntimeSceneCatalog::from_build(&project).map_err(|error| error.to_string())?.ok_or("Player requires a production Cook scene catalog")?;
    let startup = catalog.startup().map_err(|error| error.to_string())?;
    let scene = project.scene(Some(Path::new(startup.load_path())), Role::Player, true).map_err(|error| error.to_string())?;
    if !scene.relative.to_string_lossy().ends_with(".mscene.bin") { return Err("Player requires a production-cooked .mscene.bin startup scene".into()); }
    let active = startup.path.clone();
    let mut reporter = StartupReporter::new(None, Role::Player, &options.project, None).map_err(|error| error.to_string())?;
    reporter.acquire_project_activity(&project.root).map_err(|error| error.to_string())?;
    let asset = crate::read_player_scene(&scene.absolute)?;
    let metadata = probe::SceneInput::read("player", &scene.relative, &scene.absolute)?;
    let mut host = PlayerGame { project: &project, scene: &scene.absolute, asset: &asset, catalog: &catalog, active: &active, app: crate::new_player_app(true), started: false };
    let result = probe::run(&mut host, &options, metadata);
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

    fn paused_frame(&mut self, _: f32) -> Result<(), String> {
        self.app.tick(0.0);
        Ok(())
    }

    fn step_once(&mut self) -> Result<(), String> {
        self.app.tick_fixed_once();
        Ok(())
    }
}
