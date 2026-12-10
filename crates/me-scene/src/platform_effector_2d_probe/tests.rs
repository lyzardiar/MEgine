use super::*;
use crate::format::try_restore_scene_snapshot;
use crate::{SceneAsset, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use me_app::{App, CorePlugin};
use me_physics::PhysicsPlugin;
use std::path::Path;

struct SceneHost {
    app: App,
    scene: SceneAsset,
}

impl SceneHost {
    fn new(scene: SceneAsset) -> Self {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
        Self { app, scene }
    }
}

impl Host for SceneHost {
    fn reset(&mut self) -> Result<&mut App, String> {
        try_restore_scene_snapshot(&mut self.app.world, &self.scene).map_err(|error| error.to_string())?;
        Ok(&mut self.app)
    }

    fn app(&mut self) -> &mut App { &mut self.app }
    fn paused_frame(&mut self, _: f32) -> Result<(), String> { Ok(()) }
}

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/platform-effector-2d") }

fn artifacts() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_19a645b9/scene-tests");
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn pe2_01_through_08_fixed_step_replay() {
    let scene = load_scene_ron(&fixtures().join("legacy70.mscene.ron")).unwrap();
    let mut host = SceneHost::new(scene);
    run(&mut host, &Options { output: artifacts().join("pe2-01-08.json"), project: fixtures(), archive: None }, "scene-test").unwrap();
}

#[test]
fn pe2_09_legacy_ron_replay() {
    let source = fixtures().join("legacy70.mscene.ron");
    Archive::LegacyRon.validate_source(true, &std::fs::read(&source).unwrap()).unwrap();
    replay_archive(load_scene_ron(&source).unwrap(), Archive::LegacyRon, "source");
}

#[test]
fn pe2_09_legacy_bin_replay() {
    let binary = fixtures().join("legacy70.mscene.bin");
    Archive::LegacyBin.validate_source(false, &std::fs::read(&binary).unwrap()).unwrap();
    let scene = load_scene_bin(&binary).unwrap();
    assert_eq!(scene, load_scene_ron(&fixtures().join("legacy70.mscene.ron")).unwrap());
    replay_archive(scene, Archive::LegacyBin, "binary");
}

fn replay_archive(scene: SceneAsset, archive: Archive, phase: &str) {
    let dir = artifacts();
    run(&mut SceneHost::new(scene), &Options {
        output: dir.join(format!("pe2-09-{}-{phase}.json", archive.name())), project: dir, archive: Some(archive),
    }, "scene-test").unwrap();
}

#[test]
fn pe2_09_current_archive_roundtrip() {
    let old_ron = load_scene_ron(&fixtures().join("legacy70.mscene.ron")).unwrap();
    let dir = artifacts();
    for archive in [Archive::Omitted, Archive::Disabled, Archive::Enabled] {
        let mut scene = old_ron.clone();
        if archive != Archive::Omitted {
            scene.entities[0].one_way_platform_2d = Some(OneWayPlatform2D {
                enabled: archive == Archive::Enabled, local_up: [1.0, 0.0], surface_arc_deg: 90.0, max_penetration: 0.04,
            });
            scene.physics_2d.gravity = [0.0, -12.0];
            scene.entities[1].translation[1] = 1.0;
            scene.entities[1].rigid_body_2d.as_mut().unwrap().linear_velocity[1] = -3.0;
        }
        let mut editor = SceneHost::new(scene.clone());
        let world = &mut editor.reset().unwrap().world;
        let captured = capture_scene_document(world, &scene.name);
        let source = dir.join(format!("{}.mscene.ron", archive.name()));
        save_scene_ron(&source, &captured).unwrap();
        Archive::validate_source(archive, true, &std::fs::read(&source).unwrap()).unwrap();
        let reopened = load_scene_ron(&source).unwrap();
        assert_eq!(reopened.entities[0].one_way_platform_2d, scene.entities[0].one_way_platform_2d);
        replay_archive(reopened.clone(), archive, "source");
        let cooked = dir.join(format!("{}.mscene.bin", archive.name()));
        save_scene_bin(&cooked, &reopened).unwrap();
        Archive::validate_source(archive, false, &std::fs::read(&cooked).unwrap()).unwrap();
        replay_archive(load_scene_bin(&cooked).unwrap(), archive, "binary");
    }
}
