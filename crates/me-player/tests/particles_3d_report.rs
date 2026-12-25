use me_base::Vec3;
use me_physics::{BodyKind, RigidBody3D};
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, save_scene_bin};
use me_vfx::{ParticleBurst, ParticleShape3D, ParticleSimulationSpace, ParticleSystem3D};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

const DT: f64 = 1.0 / 60.0;
const SCENE: &str = "particles.mscene.bin";

fn write_fixture(project: &Path) {
    let record = |id, x, z| format!(r#"(stable_id: {id}, name: "Record {id}", tag: "", parent_id: None, active: true,
        translation: ({x:.1},0.0,{z:.1}), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"#);
    let records = [record(41, 0.0, 0.0), record(7, 0.0, 0.0), record(12, 0.0, 0.0), record(24, 100.0, 0.0), record(30, 0.0, 0.0),
        record(101, 0.0, 4.0)].join(",");
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Particle Report", entities: [{records}])"#)).unwrap();
    scene.entities[0].particle_system_3d = Some(ParticleSystem3D {
        seed: 7, duration: 4.0 * DT, looping: false, lifetime: [3.0 * DT; 2], rate_per_second: 30.0, max_particles: 2,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 2.0 * DT, count: 1 }], ..Default::default()
    });
    let mut degenerate = ParticleSystem3D { rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], ..Default::default() };
    scene.entities[3].particle_system_3d = Some(degenerate.clone());
    degenerate.start_size = [0.0; 2];
    scene.entities[1].particle_system_3d = Some(degenerate.clone());
    degenerate.start_size = [0.25; 2];
    for key in &mut degenerate.color_gradient { key.value[3] = 0.0; }
    scene.entities[2].particle_system_3d = Some(degenerate);
    scene.entities[4].scale = [0.0, 1.0, 1.0];
    scene.entities[4].particle_system_3d = Some(ParticleSystem3D { direction: [1.0, 0.0, 0.0], ..Default::default() });
    scene.entities[5].camera = Some(me_render::Camera3D { clear_flags: me_render::CameraClearFlags::SolidColor, ..Default::default() });
    save_scene_bin(&project.join(SCENE), &scene).unwrap();
}

fn capture(project: &Path, frame: u32, png: &str, report: Option<&str>) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_me-player"));
    command.arg("--project").arg(project).args(["--scene", SCENE, "--width", "128", "--height", "96", "--frames", &frame.to_string(), "--headless-capture"]).arg(project.join(png));
    if let Some(report) = report { command.arg("--particles-3d-report").arg(project.join(report)); }
    let output = command.output().unwrap();
    assert!(output.status.success(), "Player exited {}\n{}\n{}", output.status, String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

fn read_report(project: &Path, name: &str) -> Value { serde_json::from_slice(&fs::read(project.join(name)).unwrap()).unwrap() }

#[test]
fn particles_3d_report_samples_f0_through_f7_without_changing_capture() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_7d515adf");
    fs::create_dir_all(&artifacts).unwrap();
    let fixture = StagingDir::new(&artifacts).unwrap();
    let project = fixture.path();
    write_fixture(project);
    capture(project, 0, "f0.png", Some("f0.json"));
    capture(project, 7, "f7.png", Some("f7.json"));
    capture(project, 4, "f4.png", Some("f4.json"));
    capture(project, 4, "f4-without-report.png", None);
    let f0 = read_report(project, "f0.json");
    let report = read_report(project, "f7.json");
    let frames = report["frames"].as_array().unwrap();
    assert_eq!(f0["frames"], serde_json::json!([frames[0]]));
    assert_eq!(read_report(project, "f4.json")["frames"].as_array().unwrap(), &frames[..=4]);
    assert_eq!(frames.len(), 8);
    assert_eq!(report["host"], "player");
    assert_eq!(report["fixed_dt"].as_f64().unwrap(), DT);
    assert_eq!(report["scene"], SCENE);
    assert_eq!((report["width"].as_u64(), report["height"].as_u64()), (Some(128), Some(96)));
    assert_eq!(report["format"], "Rgba8UnormSrgb");
    assert!(!report["adapter"].as_str().unwrap().is_empty());
    assert!(report["driver"].is_string() && report["driver_info"].is_string());

    let expected = [[0, 0, 0, 0, 0], [2, 2, 0, 0, 2], [3, 2, 0, 1, 2], [4, 2, 0, 2, 2],
        [5, 3, 2, 2, 1], [5, 3, 2, 2, 1], [5, 3, 2, 2, 1], [5, 3, 3, 2, 0]];
    for (step, frame) in frames.iter().enumerate() {
        assert_eq!(frame["frame"], step);
        let emitters = frame["emitters"].as_array().unwrap();
        assert_eq!(emitters.iter().map(|emitter| emitter["entity_id"].as_u64().unwrap()).collect::<Vec<_>>(), [7, 12, 24, 30, 41]);
        assert_eq!(emitters[3]["diagnostic"]["code"], "InvalidTransform");
        let main = &emitters[4];
        assert_eq!(main["seed"], 7);
        assert_eq!(main["fixed_step"], step);
        assert_eq!(main["invalid"], 0);
        assert!(main["diagnostic"].is_null());
        assert_eq!(["requested", "spawned", "expired", "dropped_capacity", "alive"].map(|key| main[key].as_u64().unwrap()), expected[step], "F{step}");
        assert_eq!(frame["cameras"], serde_json::json!([{ "entity_id": 101, "submitted_quads": expected[step][4] }]), "F{step}");
        if step == 0 {
            assert!(emitters.iter().all(|emitter| emitter["alive"] == 0 && emitter["particles"] == serde_json::json!([])));
        } else {
            assert!(emitters[..3].iter().all(|emitter| emitter["alive"] == 1));
            assert_eq!(emitters[0]["particles"][0]["size"], 0.0);
            assert_eq!(emitters[1]["particles"][0]["color"][3], 0.0);
        }
    }
    assert_eq!(frames[1]["emitters"][4]["particles"][0]["ordinal"], 0);
    assert_eq!(frames[1]["emitters"][4]["particles"][1]["ordinal"], 1);
    let particle = &frames[4]["emitters"][4]["particles"][0];
    assert_eq!(particle["ordinal"], 4);
    assert_eq!(particle["center"], serde_json::json!([0.0, 0.0, 0.0]));
    assert_eq!(particle["color"], serde_json::json!([1.0, 1.0, 1.0, 1.0]));
    assert_eq!(particle["size"], 0.25);
    let f4_png = fs::read(project.join("f4.png")).unwrap();
    assert_eq!(f4_png, fs::read(project.join("f4-without-report.png")).unwrap());
    assert_ne!(f4_png, fs::read(project.join("f0.png")).unwrap());
    println!("F0..F7: counts, culling and F4 capture match (adapter={}, backend={}, driver={}, driver_info={}, format={})",
        report["adapter"], report["backend"], report["driver"], report["driver_info"], report["format"]);
    println!("BLAKE3 fixture={} F4.compared.png={}", blake3::hash(&fs::read(project.join(SCENE)).unwrap()), blake3::hash(&f4_png));
}

#[test]
fn particles_3d_report_preserves_shape_cone_and_simulation_space() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/particles-3d-report");
    fs::create_dir_all(&artifacts).unwrap();
    let fixture = StagingDir::new(&artifacts).unwrap();
    let project = fixture.path();
    let record = |id, parent, z| format!(r#"(stable_id: {id}, name: "Record {id}", tag: "", parent_id: {parent:?},
        translation: (0.0,0.0,{z:.1}), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"#);
    let records = [record(10, None, 0.0), record(11, Some(10), 0.0), record(12, Some(10), 0.0), record(13, None, 0.0), record(101, None, 4.0)].join(",");
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Particle Motion", entities: [{records}])"#)).unwrap();
    scene.entities[0].rotation = [0.0, 0.0, 1.0, 0.0];
    scene.entities[0].scale = [2.0, 3.0, 1.0];
    scene.entities[0].rigid_body_3d = Some(RigidBody3D { kind: BodyKind::KinematicPosition, linear_velocity: [6.0, 0.0, 0.0], ..Default::default() });
    let burst = ParticleSystem3D {
        seed: 7, looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 8 }], ..Default::default()
    };
    let boxed = ParticleSystem3D {
        shape: ParticleShape3D::Box { half_extents: [0.5, 0.25, 0.75] }, start_speed: [0.0; 2], gravity: [0.0, -180.0, 0.0], ..burst.clone()
    };
    scene.entities[1].particle_system_3d = Some(ParticleSystem3D { simulation_space: ParticleSimulationSpace::Local, ..boxed.clone() });
    scene.entities[2].particle_system_3d = Some(boxed);
    scene.entities[3].rotation = scene.entities[0].rotation;
    scene.entities[3].particle_system_3d = Some(ParticleSystem3D {
        shape: ParticleShape3D::Sphere { radius: 0.5 }, start_speed: [6.0; 2], spread_degrees: 30.0, ..burst
    });
    scene.entities[4].camera = Some(me_render::Camera3D { clear_flags: me_render::CameraClearFlags::SolidColor, ..Default::default() });
    save_scene_bin(&project.join(SCENE), &scene).unwrap();
    capture(project, 3, "motion.png", Some("motion.json"));

    let report = read_report(project, "motion.json");
    let frames = report["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 4);
    for (step, frame) in frames.iter().enumerate().skip(1) {
        let emitters = frame["emitters"].as_array().unwrap();
        assert_eq!(emitters.iter().map(|emitter| emitter["entity_id"].as_u64().unwrap()).collect::<Vec<_>>(), [11, 12, 13]);
        for emitter in emitters {
            assert_eq!(emitter["alive"], 8, "F{step}: {emitter}");
            assert!(emitter["diagnostic"].is_null(), "F{step}: {emitter}");
            assert_eq!(emitter["particles"][0]["age_ticks"], step - 1);
        }
        assert_eq!(frame["cameras"], serde_json::json!([{ "entity_id": 101, "submitted_quads": 24 }]), "F{step}");
    }
    let center = |frame: usize, emitter: usize, ordinal: usize| {
        let center = frames[frame]["emitters"][emitter]["particles"][ordinal]["center"].clone();
        Vec3::from_array(serde_json::from_value(center).unwrap())
    };
    let near = |actual: Vec3, expected: Vec3| assert!(actual.distance(expected) < 1e-5, "{actual:?} != {expected:?}");
    let dt = DT as f32;
    let time = 2.0 * dt;
    let gravity_displacement = -180.0 * time * time * 0.5;
    let mut box_spans_axes = false;
    let mut sphere_has_offset = false;
    let mut cone_has_lateral_motion = false;
    for ordinal in 0..8 {
        let local_birth = center(1, 0, ordinal);
        let world_birth = center(1, 1, ordinal);
        near(local_birth, world_birth);
        let offset = (local_birth - Vec3::X * (6.0 * dt)).abs();
        assert!(offset.cmple(Vec3::new(1.00001, 0.75001, 0.75001)).all(), "{offset:?}");
        box_spans_axes |= offset.min_element() > 1e-5;
        near(center(3, 0, ordinal) - local_birth, Vec3::new(6.0 * time, -3.0 * gravity_displacement, 0.0));
        near(center(3, 1, ordinal) - world_birth, Vec3::Y * gravity_displacement);

        let sphere_birth = center(1, 2, ordinal);
        assert!(sphere_birth.length() <= 0.50001, "{sphere_birth:?}");
        sphere_has_offset |= sphere_birth.length_squared() > 1e-5;
        let velocity = (center(2, 2, ordinal) - sphere_birth) / dt;
        assert!((velocity.length() - 6.0).abs() < 1e-4, "{velocity:?}");
        assert!(-velocity.y >= 6.0 * 30.0_f32.to_radians().cos() - 1e-4, "{velocity:?}");
        cone_has_lateral_motion |= velocity.z.abs() > 1e-3;
    }
    assert!(box_spans_axes, "box births must use all three axes");
    assert!(sphere_has_offset, "sphere births must leave the origin");
    assert!(cone_has_lateral_motion, "cone velocities must leave the rotated axis in depth");
}
