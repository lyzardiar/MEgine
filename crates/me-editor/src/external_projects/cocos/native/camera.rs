//! Preserve a single, explicit full-frame color pass. Do not add a default
//! camera to imported Prefabs or turn a depth-only overlay into a clearing pass.
use super::super::Scene;
use me_render::{Camera3D, CameraClearFlags, CameraProjection};
use serde_json::Value;

pub(super) type Selection = Result<(usize, Camera3D), &'static str>;

pub(super) fn select(scene: &Scene) -> Selection {
    if scene.path.to_ascii_lowercase().ends_with(".prefab") {
        return Err("A Prefab camera needs an explicit scene binding");
    }
    let mut active = scene.components.iter().filter(|component| {
        component.raw_type == "cc.Camera"
            && component.enabled
            && scene
                .node(component.node_index)
                .is_some_and(|node| node.active_in_hierarchy)
    });
    let index = active
        .next()
        .ok_or("Camera is inactive in the source hierarchy")?
        .object_index;
    if active.next().is_some() {
        return Err("Multiple active cameras require a native camera stack");
    }
    Ok((index, orthographic(&scene.objects[index])?))
}

fn orthographic(raw: &Value) -> Result<Camera3D, &'static str> {
    if raw["_projection"].as_u64() != Some(0) {
        return Err("Only orthographic cameras are migrated");
    }
    if raw["_clearFlags"].as_u64() != Some(7) {
        return Err("Only a solid color, depth and stencil clear can be migrated");
    }
    if !raw["_targetTexture"].is_null() || raw.get("_usePostProcess").is_some_and(|v| v != false) {
        return Err("Render targets and camera post-processing require a native setup");
    }
    if let Some(rect) = raw.get("_rect") {
        for (key, expected) in [("x", 0.), ("y", 0.), ("width", 1.), ("height", 1.)] {
            if rect[key].as_f64() != Some(expected) {
                return Err("Only a full-screen camera viewport can be migrated");
            }
        }
    }
    let [size, near, far] =
        ["_orthoHeight", "_near", "_far"].map(|key| raw[key].as_f64().unwrap_or(f64::NAN) as f32);
    // Reject values the native projection would clamp or cannot represent.
    if !(0.01..=10000.).contains(&size)
        || !near.is_finite()
        || near < 0.01
        || !far.is_finite()
        || far <= near
        || far < near + 0.01
    {
        return Err("Orthographic camera size or clipping range is outside native limits");
    }
    let mut clear_color = [0.; 4];
    for (dst, channel) in clear_color.iter_mut().zip(["r", "g", "b", "a"]) {
        let byte = raw["_color"][channel]
            .as_u64()
            .and_then(|v| u8::try_from(v).ok())
            .ok_or("Invalid camera clear color")?;
        *dst = f32::from(byte) / 255.;
    }
    Ok(Camera3D {
        projection: CameraProjection::Orthographic,
        orthographic_size: size,
        clear_flags: CameraClearFlags::SolidColor,
        clear_color,
        near,
        far,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source_camera() -> Value {
        json!({
            "__type__":"cc.Camera", "node":{"__id__":2},
            "_projection":0, "_orthoHeight":667.0, "_near":1, "_far":2000,
            "_clearFlags":7, "_color":{"r":54,"g":70,"b":64,"a":255},
            "_rect":{"x":0,"y":0,"width":1,"height":1},
            "_targetTexture":null, "_usePostProcess":false
        })
    }

    #[test]
    fn partial_or_invalid_passes_do_not_become_clearing_cameras() {
        for (key, value) in [
            ("_projection", json!(1)),
            ("_clearFlags", json!(6)),
            ("_clearFlags", json!(14)),
            ("_orthoHeight", json!(-2)),
            ("_orthoHeight", json!(1e80)),
            ("_near", json!(2000)),
            ("_far", json!(0)),
            ("_targetTexture", json!({"__uuid__":"a"})),
            ("_rect", json!({"x":0,"y":0,"width":0.5,"height":1})),
            ("_color", json!({"r":256,"g":0,"b":0,"a":255})),
            ("_usePostProcess", json!(true)),
        ] {
            let mut raw = source_camera();
            raw[key] = value;
            assert!(orthographic(&raw).is_err(), "{key}");
        }
    }

    #[test]
    fn imported_camera_is_editable_and_an_ambiguous_stack_is_reported() {
        use crate::external_projects::cocos::native::{import, tests::fixture};
        use me_project::StagingDir;
        use std::fs;
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path().join("Source");
        fixture(&root);
        fs::write(
            root.join("assets/Stage.scene.meta"),
            json!({
                "importer":"scene","uuid":"b2c1be47-71b3-4dd2-8831-de27e9322064"
            })
            .to_string(),
        )
        .unwrap();
        let mut data = json!([
            {"__type__":"cc.SceneAsset","_name":"Stage","scene":{"__id__":1}},
            {"__type__":"cc.Scene","_name":"Stage","_children":[{"__id__":4}]},
            {"__type__":"cc.Node","_name":"Lens","_parent":{"__id__":4},"_lpos":{"z":1000},"_components":[{"__id__":3}]},
            source_camera(),
            {"__type__":"cc.Node","_name":"Canvas","_parent":{"__id__":1},"_children":[{"__id__":2}],"_components":[{"__id__":5}]},
            {"__type__":"cc.Canvas","node":{"__id__":4},"_cameraComponent":{"__id__":3}}
        ]);
        for (multiple, dest) in [(false, "Single"), (true, "Stack")] {
            if multiple {
                data[1]["_children"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"__id__":6}));
                data.as_array_mut().unwrap().push(json!({"__type__":"cc.Node","_name":"Other","_parent":{"__id__":1},"_components":[{"__id__":7}]}));
                data.as_array_mut().unwrap().push(source_camera());
                data[7]["node"]["__id__"] = json!(6);
            }
            fs::write(root.join("assets/Stage.scene"), data.to_string()).unwrap();
            let out = temp.path().join(dest);
            import(&[
                "--import-cocos".into(),
                root.clone().into_os_string(),
                "--import-to".into(),
                out.clone().into_os_string(),
                "--nographics".into(),
            ])
            .unwrap();
            let path = out.join("assets/scenes/Stage.mscene.ron");
            let mut scene = me_scene::load_scene_ron(&path).unwrap();
            let map: Value =
                serde_json::from_slice(&fs::read(out.join("Migration/Stage.json")).unwrap())
                    .unwrap();
            if multiple {
                assert!(scene.entities.iter().all(|e| e.camera.is_none()));
                assert_eq!(
                    map["conversion"]["limitations"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|entry| entry["reason"].as_str().unwrap().contains("camera stack"))
                        .count(),
                    2
                );
                continue;
            }
            assert_eq!(map["conversion"]["converted"]["Camera3D"], 1);
            let lens = scene
                .entities
                .iter_mut()
                .find(|e| e.name == "Lens")
                .unwrap();
            assert_eq!(lens.translation[2], 1000.);
            assert_eq!(lens.parent_id, Some(super::super::convert::entity_id(4)));
            assert!(lens.rect_transform.is_none());
            let camera = lens.camera.as_mut().unwrap();
            assert_eq!(*camera, orthographic(&source_camera()).unwrap());
            assert_eq!(camera.clear_color, [54. / 255., 70. / 255., 64. / 255., 1.]);
            assert_eq!(
                (camera.orthographic_size, camera.near, camera.far),
                (667., 1., 2000.)
            );
            camera.clear_color[0] = 0.8;
            me_scene::save_scene_ron(&path, &scene).unwrap();
            let edit = me_scene::load_scene_ron(&path).unwrap();
            assert_eq!(
                edit.entities
                    .iter()
                    .find_map(|e| e.camera)
                    .unwrap()
                    .clear_color[0],
                0.8
            );
        }
    }
}
