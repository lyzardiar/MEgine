//! Offline fixture generation and Editor navigation acceptance replay.

mod faults;
mod authoring;
mod replay;
mod reports;
mod feedback;
mod views;
mod narrow;

use crate::state::EditorState;
use me_app::App;
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, SceneRecordId};
use me_scene::{NavMeshAssetStatus3D, NavMeshRegistry3D, NavMeshSurface3D, NavPathResult3D, NavQueryOptions3D};
use std::{fs, path::Path};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/static-navmesh-3d";
const SCENE: &str = "assets/static-navmesh-3d/NavObstacleCourse.mscene.ron";
const MESH: &str = "assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin";
const SIDE: &str = "assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin.meta";
const GUID: AssetGuid = AssetGuid([93, 184, 34, 210, 77, 19, 68, 142, 155, 12, 201, 45, 88, 160, 7, 31]);

pub(crate) fn run(args: &[String]) -> Result {
    if let Some(index) = args.iter().position(|arg| arg == "--compare-static-navmesh-3d") {
        require(args.iter().any(|arg| arg == "--nographics"), "navigation report comparison requires --nographics")?;
        let [left, right, ..] = &args[index + 1..] else { return Err("comparison requires Editor and Player RON paths".into()); };
        return reports::compare(Path::new(left), Path::new(right));
    }
    let (index, flag) = args.iter().enumerate().find(|(_, arg)| matches!(arg.as_str(), "--verify-static-navmesh-3d" | "--bake-static-navmesh-3d-fixture"))
        .ok_or("missing static navigation command")?;
    require(args.iter().any(|arg| arg == "--nographics"), "static navigation commands require --nographics")?;
    let path = args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(Path::new).ok_or("static navigation command requires a directory")?;
    me_base::init_telemetry(true);
    if flag == "--bake-static-navmesh-3d-fixture" {
        let mut editor = Editor::open(path)?;
        editor.bake()?;
        let mesh = editor.registry().loaded_mesh.as_ref().ok_or("baked fixture mesh unavailable")?;
        println!("{} · {} polygons · {} islands", MESH, mesh.polygons().len(), mesh.baked().island_count);
        return Ok(());
    }
    let root = std::env::current_dir()?;
    fs::create_dir_all(path)?;
    let project = path.join("project");
    if root.join(PACK).canonicalize()? == project.join(PACK).canonicalize().unwrap_or_default() {
        return Err("verification must use an isolated stage directory".into());
    }
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project.join(PACK))?;
    fs::write(project.join(me_project::PROJECT_FILE), format!("(name: \"Static Navigation 3D\", engine_version: {:?}, startup_scene: {:?})", me_project::ENGINE_VERSION, SCENE))?;
    me_project::Project::open(&project)?;
    let mut editor = Editor::open(&project)?;
    if args.iter().any(|arg| arg == "--nav-link-ui") {
        let capture = args.iter().any(|arg| arg == "--nav-ui-frames").then(|| views::WindowCapture::new(path)).transpose()?;
        return narrow::verify_links(&mut editor, path, capture);
    }
    if args.iter().any(|arg| arg == "--nav-ui-only") {
        let capture = args.iter().any(|arg| arg == "--nav-ui-frames").then(|| views::WindowCapture::new(path)).transpose()?;
        return narrow::verify(&mut editor, capture);
    }
    let options = args.iter().any(|arg| arg == "--nav-cpu-only");
    let images = if options { None } else { Some(views::Capture::new()?) };
    replay::verify(&mut editor, path, images)
}

struct Editor { app: App, state: EditorState }

impl Editor {
    fn open(project: &Path) -> Result<Self> {
        Self::open_scene(project, Path::new(SCENE))
    }

    fn open_scene(project: &Path, scene: &Path) -> Result<Self> {
        let project = project.canonicalize()?;
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(project.clone(), me_project::asset_mount(&project));
        state.open_scene_document(&project.join(scene), &mut app)?;
        let mut editor = Self { app, state };
        editor.refresh();
        Ok(editor)
    }

    fn refresh(&mut self) {
        self.app.tick_edit_only();
        me_scene::refresh_navmesh_editor_3d(&mut self.app.world, &self.state.project_root, |_| None);
    }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        self.app.world.query::<(Entity, &SceneRecordId)>().iter(&self.app.world)
            .find_map(|(entity, stable)| (stable.0 == id).then_some(entity)).ok_or_else(|| format!("fixture entity #{id} missing").into())
    }

    fn registry(&self) -> &NavMeshRegistry3D { self.app.world.resource::<NavMeshRegistry3D>() }

    fn query(&self, start: [f32; 3], goal: [f32; 3], options: NavQueryOptions3D) -> NavPathResult3D {
        self.registry().find_path(Vec3::from_array(start), Vec3::from_array(goal), options)
    }

    fn bake(&mut self) -> Result {
        let entity = self.entity(3)?;
        let surface = self.app.world.get::<NavMeshSurface3D>(entity).ok_or("fixture nav surface missing")?;
        require(surface.asset_guid == Some(GUID) && surface.asset_path == MESH, "fixture navigation identity drifted")?;
        let (guid, path) = me_scene::bake_scene_navmesh_3d(&mut self.app.world, &self.state.project_root, "NavObstacleCourse", entity, |_| None)?;
        require(guid == GUID && path == MESH && self.registry().status == NavMeshAssetStatus3D::Ready, "fixture bake did not preserve the binding or reach Ready")
    }

    fn command(&mut self, name: &str) -> Result {
        require(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), format!("unknown Editor command {name}"))?;
        self.refresh();
        Ok(())
    }
}

fn require(ok: bool, context: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(context.into().into()) } }
