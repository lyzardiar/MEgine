use super::{Host, MAIN, Result, fixture::{ADDITIVE, CHILD_ID, PROBE_ID}, prepare, run};
use me_app::App;
use me_project::Role;
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

fn output(test: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_480c1742")
        .join(format!("fixture-{test}-{}", std::process::id()))
}

#[test]
fn fixture_preserves_authored_ids_and_faults() -> Result<()> {
    let output = output("assets");
    let project = prepare(&output)?;
    for role in [Role::Editor, Role::Player] {
        let startup = project.scene(None, role, true)?;
        assert_eq!(startup.absolute, project.root.join(MAIN));
    }
    for path in [MAIN, ADDITIVE] {
        let scene = crate::load_scene_ron(&project.root.join(path))?;
        let child = scene.entities.iter().find(|record| record.stable_id == CHILD_ID).ok_or("child document ID lost")?;
        assert_eq!(child.parent_id, Some(PROBE_ID));
        assert!(scene.entities.iter().any(|record| record.stable_id == PROBE_ID && record.parent_id.is_none()));
    }
    let entries = project.scene_list()?.catalog;
    assert_eq!(entries.enabled()[1].path, ADDITIVE);
    assert!(!project.root.join("assets/scenes/MissingFile.mscene.ron").exists());
    let missing = project.root.join("assets/textures/missing.png");
    let corrupt = project.root.join("assets/textures/corrupt.png");
    assert!(!missing.exists());
    assert!(corrupt.is_file() && image::open(&corrupt).is_err());
    assert!(me_asset::AssetMeta::sidecar_path(&corrupt).is_file());
    let scene = fs::read(project.root.join(ADDITIVE))?;
    assert_eq!(fs::read(prepare(&output)?.root.join(ADDITIVE))?, scene);
    Ok(())
}

#[test]
fn failure_is_written_before_returning_error() -> Result<()> {
    struct FailedHost(App);
    impl Host for FailedHost {
        fn app(&mut self) -> &mut App { &mut self.0 }
        fn step(&mut self, _: bool) -> Result<()> { Err("intentional startup failure".into()) }
        fn residency(&mut self) -> Result<Value> { Ok(json!([])) }
        fn stop(&mut self) -> Result<Option<Value>> { Ok(None) }
    }
    let output = output("report");
    let project = prepare(&output)?;
    let error = run(&mut FailedHost(App::new()), "player", &project, &output).err().ok_or("failure was swallowed")?;
    assert!(error.to_string().contains("A1/startup"));
    let report: Value = serde_json::from_slice(&fs::read(output.join("verification.json"))?)?;
    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(report["host"], "player");
    assert_eq!(report["passed"], false);
    let step = &report["steps"][0];
    assert_eq!(step["case"], "A1");
    assert_eq!(step["step"], "startup");
    assert_eq!(step["ok"], false);
    assert_eq!(step["before"], Value::Null);
    assert!(step["after"].is_object() && step["events"].is_array());
    assert_eq!(step["error"]["assertion"], "intentional startup failure");
    Ok(())
}
