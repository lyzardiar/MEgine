use std::{fs, path::Path, sync::{Arc, atomic::AtomicBool}};

use serde_json::{Value, json};

use super::{AssetIndex, Issue, Scene, Source};

fn saved_project() -> me_project::StagingDir {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/external-projects/Cocos385ReadOnlyDemo/assets");
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    for file in ["Main.scene", "Main.scene.meta", "Tile.png", "Tile.png.meta", "DemoMarker.ts", "DemoMarker.ts.meta"] {
        fs::copy(fixture.join(file), assets.join(file)).unwrap();
    }
    project
}

fn read_scene(root: &Path) -> (AssetIndex, Vec<Issue>, Result<Scene, Issue>) {
    let mut source = Source::new(root, Arc::new(AtomicBool::new(false))).unwrap();
    source.capture(|_| true).unwrap();
    let mut issues = Vec::new();
    let assets = AssetIndex::build(&source, &mut issues).unwrap();
    let scene_asset = assets.entries().iter().find(|asset| asset.path == "assets/Main.scene").unwrap();
    let scene = Scene::read(&source, &assets, scene_asset, Some([320.0, 240.0]));
    (assets, issues, scene)
}

fn node_index(objects: &[Value], name: &str) -> usize {
    objects.iter().position(|object| object["__type__"] == "cc.Node" && object["_name"] == name).unwrap()
}

#[test]
fn external_cocos_duplicate_uuid_keeps_candidates_and_no_target() {
    let project = saved_project();
    let root = project.path();
    fs::copy(root.join("assets/Tile.png"), root.join("assets/Copy.png")).unwrap();
    fs::copy(root.join("assets/Tile.png.meta"), root.join("assets/Copy.png.meta")).unwrap();
    let (assets, issues, scene) = read_scene(root);
    assert!(issues.iter().any(|issue| issue.path == "assets/Copy.png.meta" && issue.code == "DUPLICATE_ASSET_UUID"));
    assert!(assets.entries().iter().filter(|asset| asset.path.ends_with(".png")).all(|asset| asset.id == asset.path));
    let scene = scene.unwrap();
    let frames: Vec<_> = scene.references.iter().filter(|reference| reference.property_path == "_spriteFrame").collect();
    assert_eq!(frames.len(), 2);
    for frame in frames {
        assert_eq!(frame.status, "ambiguous");
        assert!(frame.target_id.is_none());
        assert_eq!(frame.candidates.iter().map(|candidate| candidate.path.as_str()).collect::<Vec<_>>(), ["assets/Copy.png", "assets/Tile.png"]);
    }
}

#[test]
fn external_cocos_out_of_range_local_reference_preserves_static_script_fields() {
    let project = saved_project();
    let root = project.path();
    let path = root.join("assets/Main.scene");
    let mut objects: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let script = objects.iter().position(|value| value["note"] == "Cocos385-read-only").unwrap();
    let invalid = objects.len() + 17;
    objects[script]["target"] = json!({"__id__": invalid});
    fs::write(path, serde_json::to_vec(&objects).unwrap()).unwrap();
    let scene = read_scene(root).2.unwrap();
    let component = scene.component(script).unwrap();
    assert_eq!(component.display_name, "DemoMarker");
    assert_eq!(scene.objects[script]["note"], "Cocos385-read-only");
    let reference = scene.references.iter().find(|reference| reference.owner_id == component.id && reference.property_path == "target").unwrap();
    assert_eq!(reference.raw_token, json!(invalid));
    assert_eq!(reference.status, "invalid");
    assert!(reference.target_id.is_none());
    assert!(scene.issues.iter().any(|issue| issue.code == "INVALID_REFERENCE" && issue.object_id.as_deref() == Some(component.id.as_str())));
    assert!(scene.nodes.iter().any(|node| node.name == "ChildSprite"));
}

#[test]
fn external_cocos_bad_hierarchy_edges_preserve_healthy_branches() {
    let project = saved_project();
    let root = project.path();
    let path = root.join("assets/Main.scene");
    let mut objects: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let canvas = node_index(&objects, "Canvas");
    let camera = node_index(&objects, "Camera");
    let parent = node_index(&objects, "ParentSprite");
    let child = node_index(&objects, "ChildSprite");
    objects[canvas]["_children"].as_array_mut().unwrap().push(json!({"__id__": child}));
    objects[child]["_children"] = json!([{"__id__": parent}]);
    fs::write(path, serde_json::to_vec(&objects).unwrap()).unwrap();
    let scene = read_scene(root).2.unwrap();
    assert_eq!(scene.node(canvas).unwrap().children, [camera, parent]);
    assert_eq!(scene.node(parent).unwrap().children, [child]);
    assert!(scene.node(child).unwrap().children.is_empty());
    assert_eq!(scene.node(child).unwrap().world.w_axis.truncate().to_array(), [224.0, 88.0, 0.0]);
    assert_eq!(scene.node_path(child).as_deref(), Some("Canvas/ParentSprite/ChildSprite"));
    assert!(scene.issues.iter().any(|issue| issue.code == "HIERARCHY_CYCLE"));
    assert!(scene.issues.iter().any(|issue| issue.code == "MULTIPLE_PARENTS"));
}

#[test]
fn external_cocos_parser_stops_at_serialized_object_limit() {
    let project = saved_project();
    let bytes = serde_json::to_vec(&vec![Value::Null; 100_001]).unwrap();
    fs::write(project.path().join("assets/Main.scene"), bytes).unwrap();
    let error = read_scene(project.path()).2.unwrap_err();
    assert_eq!(error.code, "LIMIT_EXCEEDED");
    assert_eq!(error.property_path.as_deref(), Some("sceneObjects"));
    assert_eq!(error.raw_token, Some(json!({"observed": 100_001, "limit": 100_000})));
}

#[test]
fn external_cocos_hierarchy_depth_limit_preserves_shallow_siblings() {
    let project = saved_project();
    let sibling = 262;
    let mut objects = vec![
        json!({"__type__":"cc.SceneAsset", "scene":{"__id__":1}}),
        json!({"__type__":"cc.Scene", "_children":[{"__id__":2}, {"__id__":sibling}]}),
    ];
    for index in 2..sibling {
        let children = if index + 1 < sibling { vec![json!({"__id__":index + 1})] } else { Vec::new() };
        objects.push(json!({"__type__":"cc.Node", "_parent":{"__id__":index - 1}, "_children":children}));
    }
    objects.push(json!({"__type__":"cc.Node", "_name":"Healthy", "_parent":{"__id__":1}}));
    fs::write(project.path().join("assets/Main.scene"), serde_json::to_vec(&objects).unwrap()).unwrap();
    let scene = read_scene(project.path()).2.unwrap();
    assert!(scene.node(256).is_some());
    assert!(scene.node(257).is_none());
    assert_eq!(scene.node(sibling).unwrap().name, "Healthy");
    assert!(scene.issues.iter().any(|issue| issue.code == "LIMIT_EXCEEDED" && issue.property_path.as_deref() == Some("hierarchyDepth")));
}
