use super::*;
use me_anim::{AnimationClip, AnimatorParam};
use me_base::{Mat4, Vec3};

fn plan(targets: Value) -> Plan { serde_json::from_value(json!({ "output": "samples.jsonl", "targets": targets })).unwrap() }

#[test]
fn replay_sample_selects_duplicate_names_and_reads_hierarchy_without_mutating() {
    let mut world = World::new();
    let parent = world.spawn((SceneName("Container".into()), SceneRecordId(10), SceneActive(false))).id();
    let child = world.spawn((SceneName("Instance".into()), ParentEntity(parent), WorldTransform { matrix: Mat4::from_translation(Vec3::new(3.0, 2.0, 1.0)).to_cols_array() },
        UiText { text: "A汉B".into(), ..Default::default() })).id();
    let other = world.spawn((SceneName("Instance".into()), WorldTransform::IDENTITY, UiText { text: "Open".into(), ..Default::default() })).id();
    world.spawn((SceneRecordId(11), SceneActive(true)));
    let settings = plan(json!([
        { "key": "instances", "name": "Instance", "min_matches": 2, "max_matches": 2, "transform": true, "text_bytes": 3 },
        { "key": "record", "scene_record_id": 11 },
        { "key": "empty", "name_prefix": "Unspawned", "min_matches": 0, "max_matches": 6 },
    ]));
    settings.validate().unwrap();
    let result = collect_targets(&mut world, &settings.targets).unwrap();
    let nodes = &result["instances"];
    assert_eq!(nodes.len(), 2);
    assert!(nodes[0]["entity_bits"].as_u64() < nodes[1]["entity_bits"].as_u64());
    let entry = |entity: Entity| nodes.iter().find(|node| node["entity_bits"] == entity.to_bits()).unwrap();
    assert_eq!(entry(child)["active"], true);
    assert_eq!(entry(child)["effective_active"], false);
    assert_eq!(entry(child)["parent"]["scene_record_id"], 10);
    assert_eq!(entry(child)["transform"]["position"], json!([3.0, 2.0, 1.0]));
    assert_eq!(entry(child)["transform"]["rotation"], json!([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(entry(child)["text"], "A");
    assert_eq!(entry(child)["text_truncated"], true);
    assert_eq!(entry(other)["effective_active"], true);
    assert_eq!(result["record"][0]["scene_record_id"], 11);
    assert!(result["record"][0].get("text").is_none());
    assert!(result["empty"].is_empty());
    assert_eq!(world.get::<UiText>(child).unwrap().text, "A汉B");
}

#[test]
fn replay_sample_reads_actual_skinned_clip_and_controller_parameter() {
    let mut world = World::new();
    let mut player = AnimatorStateMachine::new("Clip-A");
    player.add_clip(AnimationClip { name: "Clip-A".into(), duration: 1.0, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() });
    player.add_clip(AnimationClip { name: "Clip-B".into(), duration: 2.0, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() });
    player.transition_to("Clip-B", 0.1);
    let mut controller = AnimatorController::idle();
    controller.parameters.push(AnimatorParam { name: "Motion".into(), value: AnimatorParamValue::Int(7) });
    world.spawn((SceneName("Model".into()), player, controller));
    let settings = plan(json!([{ "key": "model", "name_prefix": "Mod", "animation": true, "parameters": ["Motion"] }]));
    let result = collect_targets(&mut world, &settings.targets).unwrap();
    let animation = &result["model"][0]["animation"];
    assert_eq!(animation["clip"], "Clip-B");
    assert_eq!(animation["clip_time"], json!(0.0));
    assert_eq!(animation["blending"], true);
    assert_eq!(animation["parameters"]["Motion"], 7);
    assert_eq!(animation["controller"]["state"], "Idle");
}

#[test]
fn replay_sample_validates_plan_and_reports_missing_or_ambiguous_targets() {
    let mut world = World::new();
    let target = plan(json!([{ "key": "target", "name": "Node" }]));
    assert!(collect_targets(&mut world, &target.targets).unwrap_err().contains("matched 0"));
    world.spawn(SceneName("Node".into()));
    let with_transform = plan(json!([{ "key": "target", "name": "Node", "transform": true }]));
    assert!(collect_targets(&mut world, &with_transform.targets).unwrap_err().contains("WorldTransform missing"));
    world.spawn(SceneName("Node".into()));
    assert!(collect_targets(&mut world, &target.targets).unwrap_err().contains("more than 1"));
    for invalid in [
        json!([{ "key": "target" }]),
        json!([{ "key": "target", "name": "Node", "scene_record_id": 2 }]),
        json!([{ "key": "target", "name": "Node", "parameters": ["Motion"] }]),
        json!([{ "key": "target", "name": "Node", "min_matches": 0, "max_matches": 256, "text_bytes": 4096 }]),
    ] {
        assert!(plan(invalid).validate().is_err());
    }
}

#[test]
fn replay_sample_filters_inclusive_frames_and_flushes_before_returning() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let input = stage.path().join("plan.json");
    let output = stage.path().join("evidence/samples.jsonl");
    fs::write(&input, serde_json::to_vec(&json!({
        "output": "evidence/samples.jsonl",
        "ranges": [{ "first": 0, "last": 2, "every": 2 }],
        "targets": [{ "key": "target", "name": "Node" }],
    })).unwrap()).unwrap();
    let mut replay = ReplaySample::load(&input).unwrap();
    assert!(replay.validate_frames(1).is_err());
    replay.validate_frames(2).unwrap();
    let mut world = World::new();
    world.spawn(SceneName("Node".into()));
    replay.sample(&mut world, 0, 0, None).unwrap();
    assert_eq!(fs::read_to_string(&output).unwrap().lines().count(), 1);
    replay.sample(&mut world, 1, 4, None).unwrap();
    replay.sample(&mut world, 2, 8, None).unwrap();
    replay.finish().unwrap();
    let recorded: Vec<Value> = fs::read_to_string(&output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[1]["frame"], 2);
    assert_eq!(recorded[1]["fixed_step"], 8);
    assert!(ReplaySample::load(&input).unwrap().sample(&mut world, 0, 0, None).is_err());
}

#[test]
fn counter_frames_are_bounded_sorted_and_aligned_with_samples() {
    let base = json!({ "output": "counters.jsonl", "ranges": [{ "first": 2, "last": 8, "every": 2 }],
        "targets": [{ "key": "target", "name": "Node" }] });
    for invalid in [json!([2, 2]), json!([4, 2]), json!([3]), json!([10]), json!((0..257).collect::<Vec<_>>())] {
        let mut input = base.clone();
        input["counter_frames"] = invalid;
        assert!(serde_json::from_value::<Plan>(input).unwrap().validate().is_err());
    }
    let mut input = base;
    input["counter_frames"] = json!([2, 6, 8]);
    assert!(serde_json::from_value::<Plan>(input).unwrap().validate().is_ok());
}

#[test]
fn counters_are_opt_in_and_exit_samples_see_teardown() {
    use super::super::replay_counters::{finish_exit, snapshot};
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let input = stage.path().join("plan.json");
    let output = stage.path().join("counters.jsonl");
    fs::write(&input, serde_json::to_vec(&json!({
        "output": "counters.jsonl", "ranges": [{ "first": 0, "last": 2 }], "counter_frames": [2],
        "targets": [{ "key": "target", "name": "Node" }],
    })).unwrap()).unwrap();
    let mut replay = ReplaySample::load(&input).unwrap();
    let mut world = World::new();
    let baseline = world.entity_count();
    world.spawn(SceneName("Node".into()));
    let unnamed = world.spawn_empty().id();
    assert!(!replay.counter_frame(0));
    assert!(replay.counter_frame(2));
    replay.sample(&mut world, 0, 0, None).unwrap();
    assert!(replay.sample(&mut world, 2, 2, None).is_err());
    let counters = snapshot(&world, None);
    replay.sample(&mut world, 2, 2, Some(counters)).unwrap();
    replay.finish().unwrap();
    replay.queue_exit(&mut world).unwrap();
    assert_eq!(world.entity_count(), baseline + 2);
    world.despawn(unnamed);
    finish_exit(&mut world).unwrap();
    finish_exit(&mut world).unwrap();
    let rows: Vec<Value> = fs::read_to_string(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].get("counters").is_none());
    assert_eq!(rows[1]["counters"]["world_entities"], baseline + 2);
    assert_eq!(rows[2]["kind"], "exit");
    assert_eq!(rows[2]["counters"]["world_entities"], baseline + 1);
    assert!(rows[2]["counters"]["render"].is_null());
    assert!(rows[2]["counters"]["scripts"].is_null());
}
