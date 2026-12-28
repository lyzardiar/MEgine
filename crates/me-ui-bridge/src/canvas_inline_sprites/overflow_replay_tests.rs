use super::*;
use crate::{MOUSE_POINTER_ID, canvas_replay::CanvasEvent, canvas_text_overflow_report::CanvasTextOverflowReplay};
use serde_json::{Value, json};

#[test]
#[ignore = "requires the frozen task_cc9e9ccb parent-matrix artifacts"]
fn text_overflow_replays_frozen_parent_matrix() {
    let matrix = PathBuf::from(std::env::var_os("MEGINE_OVERFLOW_PARENT_MATRIX").expect("set MEGINE_OVERFLOW_PARENT_MATRIX"));
    let witness_path = matrix.join("zero-event-witness.json");
    let witness: Vec<Value> = serde_json::from_slice(&fs::read(&witness_path).unwrap()).unwrap();
    assert_eq!(witness.len(), 8);
    for row in &witness {
        let events = row["events"].as_array().unwrap();
        assert_eq!(events.iter().filter(|event| !event["button_click"].is_null()).count(), 1);
    }
    let project = matrix.join("project");
    let mut h = Harness::new();
    let settings = ProjectFontSettings::load_state(&project).for_runtime().0;
    h.fonts = CanvasFontAssets::new(Arc::new(FontAssetIndex::scan(&project).unwrap()), settings, &h.gpu, &mut h.glyphs);
    let mut rows = Vec::new();
    for size in [[320, 180], [640, 360]] {
        for case in ["to04-mixed", "to05", "to07"] {
            let replay_path = matrix.join(format!("{case}.ron"));
            let scene_path = project.join(format!("assets/scenes/{case}.mscene.ron"));
            let mut world = World::new();
            let ids = restore_scene_snapshot(&mut world, &me_scene_importer::load_scene_ron(&scene_path).unwrap());
            world.insert_resource(h.fonts.clone());
            world.init_resource::<CanvasRuntime>();
            world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.begin_play(world));
            let viewport = CanvasViewport::from_target(size[0], size[1], 1.0);
            for (index, mut step) in CanvasTextOverflowReplay::load(&replay_path).unwrap().frames.into_iter().enumerate() {
                step.apply_before(&mut world).unwrap();
                let mut events = world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                    runtime.layout_frame(world, viewport);
                    runtime.take_pointer_cancels()
                });
                for event in step.inputs(&world).unwrap() {
                    let CanvasEvent::Pointer(action, position) = event else { panic!("expected pointer event in {:?}", step.id) };
                    world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                        events.push(runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: index as u64 }));
                        events.extend(runtime.take_pointer_cancels());
                    });
                }
                let links: Vec<_> = events.iter().filter(|event| event.sample.action == PointerAction::Release(Left))
                    .map(|event| event.link_click.as_ref().map(|click| click.link_id.as_str())).collect();
                let cancels: Vec<_> = events.iter().filter_map(|event| event.link_cancel.as_ref().map(|cancel| cancel.reason)).collect();
                let button_clicks = events.iter().filter(|event| event.click.is_some()).count();
                let expected: &[Option<&str>] = match step.id.as_str() {
                    "fragments" => &[Some("mixed"), None, Some("mixed")],
                    "w48" => &[Some("claim"), None],
                    "w56" | "missing" | "restored" => &[Some("claim")],
                    "TO-07-press" | "TO-07-shrink" | "TO-07-restore" => &[],
                    "TO-07-old-release" => &[None],
                    "TO-07-extra-click" => &[Some("extra")],
                    _ => panic!("unexpected frame {:?}", step.id),
                };
                assert_eq!(links, expected, "{size:?} {case} {}", step.id);
                assert_eq!(button_clicks, 0, "{size:?} {case} {}", step.id);
                let expected_cancel = (step.id == "TO-07-shrink").then_some(CanvasLinkCancelReason::ClippedOrMovedOut);
                assert_eq!(cancels, expected_cancel.as_slice(), "{size:?} {case} {}", step.id);
                assert_eq!(events.iter().filter(|event| event.sample.action == PointerAction::Cancel).count(), expected_cancel.as_slice().len(), "{size:?} {case} {}", step.id);
                rows.push(json!({"case": case, "size": size, "frame": step.id,
                    "link_releases": links, "button_clicks": button_clicks, "link_cancels": cancels.iter().map(|reason| format!("{reason:?}")).collect::<Vec<_>>() }));
            }
            if case == "to04-mixed" {
                let point = [55.0 * size[0] as f32 / 320.0, 52.0 * size[1] as f32 / 180.0];
                world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                    route(&mut runtime, world, PointerAction::Press(Left), point);
                    let event = route(&mut runtime, world, PointerAction::Release(Left), point);
                    assert!(event.link_click.is_none());
                    assert_eq!(event.click.map(|click| (click.button, click.count)), Some((ids[&20], 1)));
                    rows.push(json!({"case": case, "size": size, "frame": "ordinary-parent", "link_releases": [Value::Null], "button_clicks": 1, "link_cancels": []}));
                });
            }
        }
    }
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/canvas-text-overflow/task_86d6f090/original-replay.json");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(output, serde_json::to_vec_pretty(&json!({"baseline": witness_path, "baseline_bad_rows": witness.len(), "rows": rows})).unwrap()).unwrap();
}
