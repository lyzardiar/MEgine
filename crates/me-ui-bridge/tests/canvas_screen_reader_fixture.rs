use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::SceneActive;
use me_platform::KeyCode;
use me_scene::{ScrollRect, UiButton, UiCanvasGroup, UiImage, UiInputField, UiSlider, UiText, UiToggle, load_scene_ron, restore_scene_snapshot};
use me_ui::UiRect;
use me_ui_bridge::{CanvasNavInput, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID};
use serde_json::Value;
use std::{collections::HashSet, path::Path};

const PACK: &str = "assets/canvas-screen-reader";

fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

#[test]
fn screen_reader_fixture_matches_authored_geometry_and_focus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = root.join(PACK);
    let truth: Value = serde_json::from_slice(&std::fs::read(fixture.join("repros/sr-truth.json")).unwrap()).unwrap();
    let mut guids = HashSet::new();
    for (file, expected) in [
        ("scenes/Main.mscene.ron", ImporterKind::Scene),
        ("scenes/Empty.mscene.ron", ImporterKind::Scene),
        ("repros/sr-truth.json", ImporterKind::Raw),
        ("textures/Hole.png", ImporterKind::Sprite),
    ] {
        let path = fixture.join(file);
        let meta: AssetMeta = ron::from_str(&std::fs::read_to_string(AssetMeta::sidecar_path(&path)).unwrap()).unwrap();
        assert!(path.is_file());
        assert_eq!(meta.importer, expected, "{file}");
        assert!(guids.insert(meta.guid), "{file}");
    }
    let scene = load_scene_ron(&root.join(truth["scene"].as_str().unwrap())).unwrap();
    let empty = load_scene_ron(&fixture.join("scenes/Empty.mscene.ron")).unwrap();
    assert!(empty.entities.iter().all(|record| record.ui_canvas.is_none()));
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let mask = world.get::<UiImage>(ids[&32]).unwrap();
    let mask_meta: AssetMeta = ron::from_str(&std::fs::read_to_string(fixture.join("textures/Hole.png.meta")).unwrap()).unwrap();
    assert_eq!(mask.sprite_guid, Some(mask_meta.guid));
    assert_eq!(root.join(&mask.sprite_path), fixture.join("textures/Hole.png"));

    let view = CanvasView::new(1, CanvasViewport::from_target(640, 360, 1.0), None);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let frame = runtime.layout_frame(&mut world, view);
    let case = &truth["cases"][0];
    assert_eq!(case["id"], "SR-01/tree");
    let initial = &case["steps"][0]["expect"];
    assert_eq!(bounds(frame.node(ids[&12]).unwrap().target_rect), [40.0, 40.0, 280.0, 184.0]);
    assert_eq!(bounds(frame.node(ids[&23]).unwrap().target_rect), [56.0, 200.0, 160.0, 32.0]);
    for (node, label) in initial["tree"].as_array().unwrap().iter().zip([120, 122, 22, 124]) {
        let entity = ids[&node["target"].as_u64().unwrap()];
        let actual = bounds(frame.clipped_screen_rect(entity).unwrap());
        let expected: [f32; 4] = serde_json::from_value(node["bounds"].clone()).unwrap();
        assert!(actual.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.001), "{actual:?} != {expected:?}");
        assert_eq!(world.get::<UiText>(ids[&label]).unwrap().text, node["name"].as_str().unwrap());
    }
    assert_eq!(runtime.focused_entity(), Some(ids[&initial["focus"].as_u64().unwrap()]));
    assert!(world.get::<UiButton>(ids[&20]).is_some());
    assert!(!world.get::<UiToggle>(ids[&21]).unwrap().is_on);
    let slider = world.get::<UiSlider>(ids[&22]).unwrap();
    assert_eq!([slider.min_value, slider.max_value, slider.step_size, slider.value], [0.0, 10.0, 2.0, 4.0]);
    assert_eq!(world.get::<UiInputField>(ids[&23]).unwrap().text, initial["tree"][3]["value"].as_str().unwrap());

    for variant in ["hidden", "disabled", "scrolled", "missing_mask"] {
        let mut world = World::new();
        let ids = restore_scene_snapshot(&mut world, &scene);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, view);
        runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], ..Default::default() });
        assert_eq!(runtime.focused_entity(), Some(ids[&21]), "{variant}");
        match variant {
            "hidden" => { world.entity_mut(ids[&21]).insert(SceneActive(false)); }
            "disabled" => world.get_mut::<UiCanvasGroup>(ids[&21]).unwrap().interactable = false,
            "scrolled" => {
                let result = runtime.route_wheel(&mut world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position: [80.0, 120.0], delta: CanvasWheelDelta::Lines([0.0, -16.0]), shift: false, time: 1 });
                assert!(result.consumed && result.layout_changed);
                assert!(world.get::<ScrollRect>(ids[&11]).unwrap().normalized_position[1] < 0.5);
            }
            "missing_mask" => {
                world.entity_mut(ids[&32]).insert(SceneActive(true));
                let frame = runtime.layout_frame(&mut world, view);
                assert!(frame.clipped_screen_rect(ids[&33]).is_none());
                assert!(frame.clipped_screen_rect(ids[&34]).is_none());
                continue;
            }
            _ => unreachable!(),
        }
        let frame = runtime.layout_frame(&mut world, view);
        assert_eq!(frame.clipped_screen_rect(ids[&21]).is_some(), variant == "disabled", "{variant}");
        assert_eq!(runtime.focused_entity(), Some(ids[&22]), "{variant}");
    }
}
