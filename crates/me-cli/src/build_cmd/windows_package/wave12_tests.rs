use super::*;
use me_asset::ImporterKind;
use std::fs;

fn sample_bt_ron() -> String {
    me_ai::BehaviorTreeAsset::patrol_and_chase_preset()
        .to_ron_string()
        .expect("preset serializes to RON")
}

fn scene_with_agents(agents: impl IntoIterator<Item = (&'static str, me_scene::BehaviorTreeAgent3D)>) -> SceneAsset {
    let mut app = me_app::App::new();
    app.add_plugin(me_app::CorePlugin);
    for (name, agent) in agents {
        app.world.spawn((
            me_scene::SceneName(name.into()),
            me_ecs::LocalTransform::default(),
            me_ecs::WorldTransform::IDENTITY,
            agent,
        ));
    }
    me_scene::capture_scene_document(&mut app.world, "Main")
}

#[test]
fn behavior_tree_assets_are_collected_validated_and_staged() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let staged = stage.path().join("package");
    let ai_dir = project.join("assets/ai");
    fs::create_dir_all(&ai_dir).unwrap();

    let by_guid_rel = "assets/ai/Guard.mbt.ron";
    let by_path_rel = "assets/ai/Patrol.mbt.ron";
    let bt_ron = sample_bt_ron();
    fs::write(project.join(by_guid_rel), &bt_ron).unwrap();
    fs::write(project.join(by_path_rel), &bt_ron).unwrap();
    let guard_meta = AssetMeta::for_path(by_guid_rel, ImporterKind::BehaviorTree);
    guard_meta.write(&project.join(by_guid_rel)).unwrap();

    let scene = scene_with_agents([
        (
            "Guard",
            me_scene::BehaviorTreeAgent3D {
                asset_guid: Some(guard_meta.guid),
                asset_path: String::new(),
                ..Default::default()
            },
        ),
        (
            "Patrol",
            me_scene::BehaviorTreeAgent3D {
                asset_guid: None,
                asset_path: by_path_rel.into(),
                ..Default::default()
            },
        ),
        (
            "Inline",
            me_scene::BehaviorTreeAgent3D {
                inline_tree: Some(me_ai::BehaviorTreeAsset::patrol_and_chase_preset()),
                ..Default::default()
            },
        ),
    ]);

    let assets = NativeAssets::collect(&project, &project, [(Path::new("assets/scenes/Main.mscene.ron"), &scene)]).unwrap();
    let payload = assets.stage(&project, &project, &staged).unwrap();
    assert!(payload.contains_key(by_guid_rel));
    assert!(payload.contains_key(&format!("{by_guid_rel}.meta")));
    assert!(payload.contains_key(by_path_rel));
    assert!(staged.join(by_guid_rel).is_file());
    assert!(staged.join(format!("{by_guid_rel}.meta")).is_file());
    assert!(staged.join(by_path_rel).is_file());
}

#[test]
fn corrupt_or_missing_behavior_tree_asset_fails_preflight() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path();
    let bad_rel = "assets/ai/Broken.mbt.ron";
    let bad_path = project.join(bad_rel);
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, "(schema_version: 1, name: \"Broken\", root: 99, nodes: [])").unwrap();

    let mut scene = scene_with_agents([(
        "BrokenGuard",
        me_scene::BehaviorTreeAgent3D {
            asset_path: bad_rel.into(),
            ..Default::default()
        },
    )]);

    let err = NativeAssets::collect(project, project, [(Path::new("assets/scenes/Main.mscene.ron"), &scene)])
        .err()
        .expect("corrupt .mbt.ron must fail preflight");
    assert_eq!(err.code, "NativeBehaviorTreePreflightFailed");

    scene.entities[0].behavior_tree_3d.as_mut().unwrap().asset_path = "assets/ai/Missing.mbt.ron".into();
    let err = NativeAssets::collect(project, project, [(Path::new("assets/scenes/Main.mscene.ron"), &scene)])
        .err()
        .expect("missing .mbt.ron must fail preflight");
    assert_eq!(err.code, "NativeBehaviorTreePreflightFailed");
}
