use me_app::{App, Time};
use me_base::Vec2;
use me_ecs::{WorldTransform, transform::RuntimeDisplayTransforms};
use me_physics::{PhysicsPlugin, PhysicsWorld2D, RigidBody2D, RigidBodyInterpolation2D as Mode};
use me_scene::{SceneAsset, load_scene_bin, load_scene_ron, restore_scene_snapshot};
use me_scene::camera_follow_2d::{CameraFollow2DPlugin, begin_play_camera_follow_2d};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const H: f32 = 1.0 / 64.0;

fn load(path: &Path, binary: bool) -> SceneAsset {
    let result = if binary { load_scene_bin(path) } else { load_scene_ron(path) };
    result.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn legacy_trace(scene: &SceneAsset, rate: usize, frames: usize) -> Vec<Value> {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(CameraFollow2DPlugin);
    app.world.resource_mut::<Time>().fixed_dt = H;
    let entities = restore_scene_snapshot(&mut app.world, scene);
    let actor = entities[&1];
    assert_eq!(app.world.get::<RigidBody2D>(actor).unwrap().interpolation, Mode::None);
    assert!(app.world.get::<RigidBody2D>(entities[&2]).is_none());
    begin_play_camera_follow_2d(&mut app.world);
    assert!(app.world.resource_mut::<PhysicsWorld2D>().set_body_additional_solver_iterations(actor, 60));
    let mut samples = Vec::new();
    for frame in 0..frames {
        app.tick(if frame == 0 { 0.0 } else { 1.0 / rate as f32 });
        let authority = app.world.get::<WorldTransform>(actor).unwrap();
        let display = app.world.resource::<RuntimeDisplayTransforms>();
        let present = me_render::display_transform(Some(display), actor, authority);
        assert_eq!(present.to_mat4(), authority.to_mat4(), "legacy None frame {frame}");
        let matrix = authority.to_mat4();
        let position = matrix.w_axis.truncate().truncate();
        let angle = matrix.x_axis.y.atan2(matrix.x_axis.x).to_degrees();
        let step = frame * 64 / rate;
        assert!(position.abs_diff_eq(Vec2::new((2 * step) as f32, step as f32), 1e-4));
        let angle_delta = (angle - (170.0 + 20.0 * step as f32) + 180.0).rem_euclid(360.0) - 180.0;
        assert!(angle_delta.abs() <= 0.01, "legacy frame {frame}: angle {angle}");
        samples.push(json!({"frame": frame, "fixed_step": step, "authority": [position.x, position.y, angle],
            "display": [position.x, position.y, angle], "display_equals_authority": true}));
    }
    samples
}

fn compare_fields(path: &str, left: Option<&Value>, right: Option<&Value>, fields: &mut Vec<Value>) {
    match (left, right) {
        (Some(Value::Object(a)), Some(Value::Object(b))) if !a.is_empty() || !b.is_empty() => {
            for key in a.keys().chain(b.keys().filter(|key| !a.contains_key(*key))) {
                let key_path = key.replace('~', "~0").replace('/', "~1");
                compare_fields(&format!("{path}/{key_path}"), a.get(key), b.get(key), fields);
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) if !a.is_empty() || !b.is_empty() => {
            for index in 0..a.len().max(b.len()) {
                compare_fields(&format!("{path}/{index}"), a.get(index), b.get(index), fields);
            }
        }
        _ => fields.push(json!({"path": path, "expected": left, "actual": right,
            "expected_present": left.is_some(), "actual_present": right.is_some(), "equal": left == right})),
    }
}

fn compare(case: &str, expected: &SceneAsset, actual: &SceneAsset) -> Value {
    let left = serde_json::to_value(expected).expect("serialize expected SceneAsset");
    let right = serde_json::to_value(actual).expect("serialize actual SceneAsset");
    let mut fields = Vec::new();
    compare_fields("", Some(&left), Some(&right), &mut fields);
    let differences = fields.iter().filter(|field| field["equal"] != true).count();
    let scene_equal = expected == actual;
    println!("RI-08 {case}: {} fields, {differences} differences, SceneAsset equal={scene_equal}", fields.len());
    json!({"case": case, "scene_asset_equal": scene_equal, "differences": differences, "fields": fields})
}

fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let fixture = args.next().expect("fixture directory");
    let archive = args.next().expect("archive-rework directory");
    let report = args.next().expect("output JSON path");
    assert!(args.next().is_none(), "unexpected probe arguments");

    let legacy_bin_path = fixture.join("rigidbody_interpolation_v44.bin");
    let legacy_ron_path = fixture.join("rigidbody_interpolation_v44.ron");
    assert!(std::fs::read(&legacy_bin_path).unwrap().starts_with(b"MSCENE44"));
    for path in [&legacy_ron_path, &archive.join("ri-08-initial.ron")] {
        assert!(!std::fs::read_to_string(path).unwrap().contains("interpolation:"),
            "{} must be missing the interpolation field", path.display());
    }
    let legacy_bin = load(&legacy_bin_path, true);
    let legacy_ron = load(&legacy_ron_path, false);
    let mut comparisons = vec![compare("frozen MSCENE44 vs missing-field RON", &legacy_ron, &legacy_bin)];
    let mut traces = Vec::new();
    for (rate, frames) in [(32, 3), (64, 5), (128, 7)] {
        let bin = legacy_trace(&legacy_bin, rate, frames);
        let ron = legacy_trace(&legacy_ron, rate, frames);
        assert_eq!(bin, ron, "legacy data at {rate} Hz");
        println!("RI-08 {rate} Hz: {frames} frames per legacy input, None display equals authority");
        traces.push(json!({"rate_hz": rate, "mode": "None", "mscene44": bin, "missing_field_ron": ron}));
    }

    let mut expected = load(&archive.join("ri-08-initial.ron"), false);
    let (index, actor) = expected.entities.iter_mut().enumerate().find(|(_, entity)| entity.stable_id == 101)
        .expect("authoring actor stable_id=101");
    let body = actor.rigid_body_2d.as_mut().expect("authoring actor rigid body");
    assert_eq!(body.interpolation, Mode::None);
    body.interpolation = Mode::Interpolate;

    for name in ["RI08", "Main"] {
        let source = load(&archive.join(format!("source/assets/scenes/{name}.mscene.ron")), false);
        let cooked = load(&archive.join(format!("cooked/assets/scenes/{name}.mscene.bin")), true);
        if name == "RI08" {
            comparisons.push(compare("initial RON with only Actor mode set to Interpolate vs saved RON", &expected, &source));
        }
        comparisons.push(compare(&format!("{name} source RON vs new Cook BIN"), &source, &cooked));
    }
    let passed = comparisons.iter().all(|case| case["scene_asset_equal"] == true && case["differences"] == 0);
    let output = json!({"case": "RI-08", "passed": passed, "legacy_traces": traces, "comparisons": comparisons,
        "expected_authoring_change": {"stable_id": 101, "path": format!("/entities/{index}/rigid_body_2d/interpolation"),
            "before": "None", "after": "Interpolate"}});
    std::fs::write(report, serde_json::to_vec_pretty(&output).unwrap()).expect("write RI-08 report");
    assert!(passed, "RI-08 decoded archive fields differ");
}
