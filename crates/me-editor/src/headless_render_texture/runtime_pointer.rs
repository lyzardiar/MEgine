//! RI-06 Game View input isolation with a live auxiliary Canvas.

use super::{Editor, ROOT, Result, fixture_entity, require, start_game};
use me_ecs::ParentEntity;
use me_platform::MouseButton::Left;
use me_render::{RenderTextureFrameState, RenderTextureStatus};
use me_scene::{CanvasRenderMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, SceneName, UiButton, UiCanvas, UiImage};
use me_ui::pointer::PointerAction::{Move, Press, Release};
use me_ui_bridge::{CanvasRuntime, MOUSE_POINTER_ID};
use serde_json::json;
use std::{fs, path::Path};

const POINTS: [[u32; 2]; 2] = [[60, 60], [110, 60]];
const ACTIONS: [me_ui::pointer::PointerAction; 3] = [Move, Press(Left), Release(Left)];
const AUX_COLOR: [u8; 4] = [0, 0, 255, 255];

pub(super) fn verify(editor: &mut Editor, size: [u32; 2], output: &Path) -> Result {
    require(matches!(size, [1280, 720] | [1024, 768]), "RI-06 pointer probe requires a fixture viewport: 1280x720 or 1024x768")?;
    editor.load(&format!("{ROOT}/IsolationAndResize.mscene.ron"))?;
    let (slot, tree) = start_game(editor, size)?;
    let world = &mut editor.app.world;
    let aux_camera = fixture_entity(world, 2)?;
    let main_canvas = fixture_entity(world, 20)?;
    let main_button = fixture_entity(world, 21)?;
    let monitor = fixture_entity(world, 23)?;
    let scaler = *world.get::<CanvasScaler>(main_canvas).ok_or("missing MainHUD scaler")?;
    let mut aux_rect = *world.get::<RectTransform>(main_button).ok_or("missing HudMagenta RectTransform")?;
    world.get_mut::<UiImage>(main_button).ok_or("missing HudMagenta UiImage")?.raycast_target = true;
    world.entity_mut(main_button).insert(UiButton::default());
    // Keep both points in the auxiliary button, including the one outside HudMagenta.
    aux_rect.size_delta[0] = 120.0;
    let aux_canvas = world.spawn((SceneName("AuxPointerCanvas".into()), scaler, UiCanvas {
        render_mode: CanvasRenderMode::ScreenSpaceCamera, camera_binding: RuntimeCanvasCameraBinding::bind(aux_camera), ..Default::default()
    })).id();
    let aux_button = world.spawn((SceneName("AuxPointerButton".into()), ParentEntity(aux_canvas), aux_rect, UiButton::default(),
        UiImage { color: [0.0, 0.0, 1.0, 1.0], raycast_target: true, ..Default::default() })).id();

    let game = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    let world = &editor.app.world;
    let frame = world.resource::<RenderTextureFrameState>();
    let target = frame.camera(aux_camera).ok_or("AuxCam has no Render Texture state")?;
    let live = target.status == RenderTextureStatus::LiveProduced && target.producer == Some(aux_camera)
        && target.effective_size == Some([256, 256]) && target.slot.is_some()
        && frame.consumer(monitor).is_some_and(|consumer| consumer.guid == target.guid && consumer.slot == target.slot);
    let offscreen = json!({"status": format!("{:?}", target.status), "size": target.effective_size, "slot": target.slot,
        "production_serial": frame.production_serial, "live_at_monitor": live});
    // S1-A displays the square 256x256 target in a 200x200 monitor inset 20 px from the top right.
    let coverage = POINTS.map(|[x, y]| {
        let sample = [size[0] - 220 + x * 200 / 256, 20 + y * 200 / 256];
        let actual = game.get_pixel(sample[0], sample[1]).0;
        json!({"target_px": [x, y], "monitor_px": sample, "rgba": actual, "covered": actual == AUX_COLOR})
    });

    let mut steps = Vec::new();
    let mut offscreen_hits = 0;
    let mut offscreen_captures = 0;
    let mut offscreen_receivers = 0;
    let mut offscreen_clicks = 0;
    let mut main_hits = 0;
    let mut main_clicks = 0;
    let mut failures = Vec::new();
    for (point_index, [x, y]) in POINTS.into_iter().enumerate() {
        let position = [x as f32, y as f32];
        let expected_hit = (point_index == 0).then_some(main_button);
        for action in ACTIONS {
            editor.state.game_pointer(&tree, position, action);
            let before = steps.len();
            editor.state.flush_game_pointer_observed(&mut editor.app, |world, event| {
                let runtime = world.resource::<CanvasRuntime>();
                let identify = |entity| world.get::<SceneName>(entity).map(|name| &name.0);
                let hit = event.hit.map(|hit| hit.entity);
                let receiver = event.receiver.map(|receiver| receiver.entity);
                let event_capture = event.capture.map(|receiver| receiver.entity);
                let capture = runtime.pointer_capture(MOUSE_POINTER_ID).map(|receiver| receiver.entity);
                let click = event.click.map(|click| click.button);
                let aux_hit = event.hit.is_some_and(|hit| hit.canvas == aux_canvas || hit.entity == aux_button);
                let aux_capture = [event.capture, runtime.pointer_capture(MOUSE_POINTER_ID)].into_iter().flatten()
                    .any(|receiver| receiver.canvas == aux_canvas || receiver.entity == aux_button);
                let aux_receiver = event.receiver.is_some_and(|receiver| receiver.canvas == aux_canvas || receiver.entity == aux_button);
                let aux_click = click == Some(aux_button);
                offscreen_hits += usize::from(aux_hit);
                offscreen_captures += usize::from(aux_capture);
                offscreen_receivers += usize::from(aux_receiver);
                offscreen_clicks += usize::from(aux_click);
                main_hits += usize::from(hit == Some(main_button));
                main_clicks += usize::from(click == Some(main_button));
                let passed = event.view_id == 2 && event.sample.action == action && event.sample.position == Some(position)
                    && event.cancel_reason.is_none() && hit == expected_hit && !aux_hit && !aux_capture && !aux_receiver && !aux_click
                    && capture == expected_hit.filter(|_| action == Press(Left)) && click == expected_hit.filter(|_| action == Release(Left))
                    && (expected_hit.is_some() || (receiver.is_none() && event_capture.is_none()));
                steps.push(json!({"action": format!("{action:?}"), "position_px": position, "routed": true, "view_id": event.view_id,
                    "sequence": event.sample.time, "hit": hit.and_then(identify), "receiver": receiver.and_then(identify),
                    "event_capture": event_capture.and_then(identify), "capture_after": capture.and_then(identify), "click": click.and_then(identify),
                    "offscreen_hit": aux_hit, "offscreen_capture": aux_capture, "offscreen_receiver": aux_receiver, "offscreen_click": aux_click,
                    "passed": passed}));
                if !passed { failures.push(format!("unexpected Game View result for {action:?} at {position:?}")); }
            });
            let routed_count = steps.len() - before;
            if routed_count == 0 {
                steps.push(json!({"action": format!("{action:?}"), "position_px": position, "routed": false, "passed": false}));
            }
            if routed_count != 1 {
                failures.push(format!("expected one routed {action:?} at {position:?}, got {routed_count}"));
            }
        }
    }
    if !live { failures.push("AuxCam did not produce a live 256x256 target bound to the fixture monitor".into()); }
    if coverage.iter().any(|point| point["covered"] != true) { failures.push("auxiliary button did not cover both input positions".into()); }
    let report = json!({"probe": "RI-06", "viewport": size, "offscreen": offscreen, "coverage": coverage, "steps": steps,
        "main_hits": main_hits, "main_clicks": main_clicks, "offscreen_hits": offscreen_hits, "offscreen_clicks": offscreen_clicks,
        "offscreen_receivers": offscreen_receivers, "offscreen_captures": offscreen_captures, "failures": failures});
    fs::create_dir_all(output)?;
    let path = output.join("pointer-isolation.json");
    fs::write(&path, serde_json::to_vec_pretty(&report)?)?;
    println!("RI-06 pointer isolation: main hits={main_hits}, clicks={main_clicks}; offscreen hits={offscreen_hits}, captures={offscreen_captures}; {}", path.display());
    require(failures.is_empty(), failures.join("; "))
}
