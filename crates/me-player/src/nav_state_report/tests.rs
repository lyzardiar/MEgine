use super::*;
use me_scene::{AgentState, NavMeshAssetStatus3D, NavPathStatus3D, bake_scene_navmesh_3d, save_scene_bin};
use me_scene_importer::load_scene_ron;

const SCENE: &str = "assets/static-navmesh-3d/NavObstacleCourse.mscene.ron";
const SCRIPT: &str = "assets/static-navmesh-3d/scripts/NavGoalDriver.js";

#[test]
fn nav_state_report_replays_cooked_scene_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let base = root.join("tmp/docs-artifacts/task_1f4d3923");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let project = stage.path();
    fs::create_dir_all(project.join(SCRIPT).parent().unwrap()).unwrap();
    for path in [SCRIPT.to_owned(), format!("{SCRIPT}.meta")] { fs::copy(root.join(&path), project.join(path)).unwrap(); }
    let mut scene = load_scene_ron(&root.join(SCENE)).unwrap();
    assert_eq!(scene.schema_version, me_scene::SCENE_SCHEMA_VERSION);
    let mut baking = crate::new_player_app(true);
    let entities = me_scene::format::try_restore_scene_snapshot(&mut baking.world, &scene).unwrap();
    let (guid, path) = bake_scene_navmesh_3d(&mut baking.world, project, SCENE, entities[&3], |_| None).unwrap();
    let surface = scene.entities.iter_mut().find(|row| row.stable_id == 3).unwrap().navmesh_surface_3d.as_mut().unwrap();
    surface.asset_guid = Some(guid);
    surface.asset_path = path.clone();
    let cooked = Path::new(SCENE).with_extension("bin");
    save_scene_bin(&project.join(&cooked), &scene).unwrap();

    let report = project.join("nav.ron");
    let png = project.join("nav.png");
    let plan = project.join("queries.ron");
    fs::write(&plan, "[(id:\"N1\",start:(-4.0,0.0,0.0),goal:(4.0,0.0,0.0))]").unwrap();
    let args = ["--width", "128", "--height", "96", "--frames", "30", "--headless-capture", png.to_str().unwrap(),
        "--nav-state-report", report.to_str().unwrap(), "--nav-query-plan", plan.to_str().unwrap()].map(std::ffi::OsString::from);
    let options = crate::args::Options::parse(args).unwrap().unwrap();
    let mut app = crate::load_app(project, Some(&cooked), true).unwrap();
    crate::headless_capture::capture(&mut app, project, Some(&cooked), None, None, &options, crate::StartupProfile::default()).unwrap();
    crate::end_player_session(&mut app);
    assert_eq!(image::image_dimensions(&png).unwrap(), (128, 96));
    let report: Evidence = ron::from_str(&fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(report.scene, cooked.to_string_lossy().replace('\\', "/"));
    assert_eq!(report.queries[0].status, NavPathStatus3D::Complete);
    assert!(report.queries[0].waypoints.len() > 2);
    assert_eq!(report.frames.iter().map(|frame| frame.fixed_step).collect::<Vec<_>>(), [0, 30]);
    let [start, moved] = report.frames.as_slice() else { unreachable!() };
    assert_eq!(start.asset_status, NavMeshAssetStatus3D::Ready);
    assert_eq!(start.asset_guid, Some(guid));
    assert_eq!(start.asset_path, path);
    assert_eq!(start.agents[0].path_status, Some(NavPathStatus3D::Complete));
    assert_eq!(moved.agents[0].state, AgentState::Moving);
    assert_ne!(moved.agents[0].position, start.agents[0].position);
}
