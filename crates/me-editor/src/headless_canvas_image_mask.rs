//! Offscreen Canvas image-mask checks from the Editor entry points and pinned fixture truth.

use super::{Editor, Result, require, stencil_checks};
use crate::inspector_2d::inspector_ui_mask::tests as authoring;
use crate::viewport_tabs::canvas_image_mask_gizmos::tests as scene;
use me_ecs::{Entity, Mut, World};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_platform::MouseButton::Left;
use me_scene::{DropdownOption, SceneName, UiDropdown, UiImage, UiInputField, UiMask};
use me_ui::UiRect;
use me_ui_bridge::{CanvasImeEvent, CanvasPointerSample, CanvasRuntime, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction, canvas_replay::{CanvasEvent, load_event_script}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const PACK: &str = "assets/canvas-image-mask";
const MAIN: &str = "assets/canvas-image-mask/scenes/Main.mscene.ron";
const WORLD: &str = "assets/canvas-image-mask/scenes/WorldTilt.mscene.ron";
const FULL: [u32; 2] = [1280, 720];
const SMALL: [u32; 2] = [960, 540];

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-canvas-image-mask")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-image-mask requires --nographics")?;
        let directory = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-canvas-image-mask <output directory>")?.clone();
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        let worker = std::thread::Builder::new().name("canvas-image-mask-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&directory), no_timestamps).map_err(|error| error.to_string()))?;
        worker.join().map_err(|_| "Canvas image mask verification worker panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path, no_timestamps: bool) -> Result {
    let root = std::env::current_dir()?;
    require(root.join(MAIN).is_file(), "run the Canvas image mask verification from the repository root")?;
    let output = std::path::absolute(output)?;
    fs::create_dir_all(&output)?;
    let mut reports = Vec::new();
    for (ids, label, check) in [
        ("IM-01", "create, attach, remove, history, Play/Stop", authoring::ui_mask_editor_create_add_reset_remove_and_play_restore as fn()),
        ("IM-02/10/13", "cutoff editing, cancellation and narrow hits", authoring::ui_mask_editor_cutoff_narrow_hit_invalid_number_and_cancel),
        ("IM-08/10", "relink and geometry recovery", authoring::ui_mask_editor_relinks_broken_source_and_restores_geometry),
        ("IM-09/13", "depth recovery and narrow diagnostics", authoring::ui_mask_editor_depth_convert_lift_and_restore_canvas_pose),
        ("IM-08", "five Hierarchy states", authoring::ui_mask_editor_badges_follow_five_states_and_shared_menu),
        ("IM-03/11", "Scene probes, author picking, ghost and Game isolation", scene::image_mask_scene_fixture_probe_pick_and_ghost),
        ("IM-11/13", "Scene toolbar and Alt+M", scene::image_mask_scene_toolbar_and_hotkey_contract),
    ] {
        record(&mut reports, ids, label, || { check(); Ok(Value::Null) });
    }
    record(&mut reports, "IM-02/03/04/05/06/07/08/10/14", "Editor Game pixels, hits, replay and invalidation", || fixture(&root, &output, no_timestamps));
    record(&mut reports, "IM-12", "Stencil attachment and truncation in the Frame Debugger", || {
        stencil_checks::run(&output.join("stencil"), no_timestamps)?;
        Ok(json!("stencil/im12-stencil.json"))
    });
    record(&mut reports, "IM-14", "historical archives", || archives(&root));
    let passed = reports.iter().filter(|row| row["passed"] == true).count();
    let report = json!({ "editor_checks": reports, "passed": passed, "player_comparison": "candidate-validation" });
    fs::write(output.join("receipt.json"), serde_json::to_vec_pretty(&report)?)?;
    require(passed == reports.len(), format!("Canvas image mask: {passed}/{} Editor checks passed", reports.len()))?;
    println!("Canvas image mask: {passed}/{} Editor checks passed", reports.len());
    Ok(())
}

fn record(reports: &mut Vec<Value>, ids: &str, label: &str, check: impl FnOnce() -> Result<Value>) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check))
        .map_err(|panic| panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("assertion failed").to_owned())
        .and_then(|result| result.map_err(|error| error.to_string()));
    println!("{ids} {label}: {}", if result.is_ok() { "PASS" } else { "FAIL" });
    reports.push(match result {
        Ok(evidence) => json!({ "cases": ids, "label": label, "passed": true, "evidence": evidence }),
        Err(error) => json!({ "cases": ids, "label": label, "passed": false, "error": error }),
    });
}

#[derive(Deserialize)]
struct Truth { main: Main, world_tilt: WorldTilt, replay: Replay, channel_error: Tolerance }
#[derive(Deserialize)]
struct Main { pixels: Vec<Pixel> }
#[derive(Deserialize)]
struct WorldTilt { probes: Vec<WorldProbe> }
#[derive(Deserialize)]
struct Tolerance { endpoints: u8, intermediate: u8 }
#[derive(Deserialize)]
struct Pixel { id: String, at: [u32; 2], rgba: [u8; 4] }
#[derive(Deserialize)]
struct WorldProbe { #[serde(flatten)] pixel: Pixel, hit: Option<String> }
#[derive(Deserialize)]
struct Replay { steps: Vec<Step>, cumulative: Cumulative }
#[derive(Deserialize)]
struct Step { step: usize, clicks: Vec<Click>, cancels: Vec<Cancel> }
#[derive(Deserialize, PartialEq, Eq, Debug, serde::Serialize)]
struct Click { target: String, target_count: u32 }
#[derive(Deserialize, PartialEq, Eq, Debug, serde::Serialize)]
struct Cancel { target: String, reason: String }
#[derive(Deserialize)]
struct Cumulative { clicks: usize, cancels: usize, button_clicks: BTreeMap<String, u32> }

fn fixture(root: &Path, output: &Path, no_timestamps: bool) -> Result<Value> {
    let project = output.join("project");
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project.join(PACK))?;
    let atlases = me_asset::bake_sprite_atlases(&project, false)?;
    require(atlases.len() == 1 && !atlases[0].pages.is_empty(), "expected one baked zero-padding fixture atlas")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
    let pack = project.join(PACK);
    let mut editor = Editor::new(gpu, project);
    editor.state.game_aspect = crate::state::GameAspect::Free;
    editor.state.game_maximize_on_play = false;
    let read_truth = |name: &str| -> Result<Truth> { Ok(serde_json::from_slice(&fs::read(pack.join("repros").join(name))?)?) };
    let full = read_truth("truth-1280x720.json")?;
    let small = read_truth("truth-960x540.json")?;
    editor.load(MAIN)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.enter_play_mode(&mut editor.app);
    require(editor.state.is_playing, "fixture did not enter Play")?;
    let mut size = FULL;
    let mut pixels = vec![capture(&mut editor, output, "main-initial", size, full.main.pixels.iter(), &full.channel_error)?];
    let names = names(&mut editor.app.world);
    let atlas = atlas_source(&mut editor, names["Mask_ShowGraphic"])?;
    let events = load_event_script(&pack.join("repros/mask_flow.ron"))?;
    let mut replay = Vec::new();
    let mut totals = [0, 0];
    let steps = full.replay.steps.iter().chain(&small.replay.steps);
    require(events.len() == steps.clone().count(), "different fixture and truth step counts")?;
    for (events, expected) in events.into_iter().zip(steps) {
        let mut clicks = Vec::new();
        let mut cancels = Vec::new();
        for event in events {
            if let CanvasEvent::Resize(w, h) = event {
                size = [w, h];
                editor.state.sync_game_slot(&mut editor.app, slot(size));
                continue;
            }
            editor.app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| -> Result {
                match event {
                    CanvasEvent::Pointer(action, position) => {
                        let routed = runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position, action, time: expected.step as u64 });
                        if let Some(click) = routed.click { clicks.push(Click { target: name(world, click.button)?, target_count: click.count }); }
                    }
                    CanvasEvent::Wheel { position, delta, shift } => { runtime.route_wheel(world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time: expected.step as u64 }); }
                    CanvasEvent::FocusLost => runtime.focus_lost(world),
                    _ => return Err("unexpected input in mask_flow.ron".into()),
                }
                for event in runtime.take_pointer_cancels() {
                    let target = event.receiver.ok_or("missing canceled receiver")?.entity;
                    let reason = event.cancel_reason.ok_or("missing cancel reason")?;
                    cancels.push(Cancel { target: name(world, target)?, reason: format!("{reason:?}") });
                }
                Ok(())
            })?;
        }
        require(clicks == expected.clicks && cancels == expected.cancels,
            format!("step {} got {clicks:?}/{cancels:?}, expected {:?}/{:?}", expected.step, expected.clicks, expected.cancels))?;
        totals[0] += clicks.len();
        totals[1] += cancels.len();
        replay.push(json!({"step": expected.step, "size": size, "clicks": clicks, "cancels": cancels}));
        if expected.step == 16 { check_counts(&editor, &names, totals, &full.replay.cumulative)?; }
    }
    require(size == SMALL, "replay did not resize the Game slot")?;
    check_counts(&editor, &names, totals, &small.replay.cumulative)?;
    pixels.push(capture(&mut editor, output, "main-after-replay", size, small.main.pixels.iter(), &small.channel_error)?);
    editor.state.exit_play_mode(&mut editor.app);
    let invalidation = runtime_invalidation(&mut editor)?;
    let controls = alpha_and_dropdown(&mut editor)?;
    editor.load(WORLD)?;
    editor.state.enter_play_mode(&mut editor.app);
    let mut world_hits = Vec::new();
    for (size, truth) in [(FULL, &full), (SMALL, &small)] {
        let probes = &truth.world_tilt.probes;
        pixels.push(capture(&mut editor, output, "world-tilt", size, probes.iter().map(|probe| &probe.pixel), &truth.channel_error)?);
        let runtime = editor.app.world.resource::<CanvasRuntime>();
        for probe in probes {
            let hit = runtime.frame().hit_test_detail(probe.pixel.at.map(|n| n as f32))
                .map(|hit| name(&editor.app.world, hit.button.unwrap_or(hit.entity))).transpose()?;
            require(hit == probe.hit, format!("WorldTilt {:?} at {size:?} got hit {hit:?}, expected {:?}", probe.pixel.at, probe.hit))?;
            world_hits.push(json!({"size": size, "at": probe.pixel.at, "hit": hit}));
        }
    }
    Ok(json!({ "adapter": editor.gpu.caps.adapter_name, "backend": format!("{:?}", editor.gpu.caps.backend),
        "replay": replay, "clicks": totals[0], "cancels": totals[1], "pixels": pixels, "world_hits": world_hits, "runtime_invalidation": invalidation,
        "atlas": atlas, "controls": controls }))
}

fn atlas_source(editor: &mut Editor, entity: Entity) -> Result<Value> {
    use me_render::sprite_assets::{SpriteAssets, SpriteReference, SpriteSampling};
    let image = editor.app.world.get::<UiImage>(entity).ok_or("missing fixture mask image")?;
    let source = SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id };
    let mut assets = SpriteAssets::open(&editor.state.project_root)?;
    let loaded = assets.resolve_with_alpha(&mut editor.compositor.scene_renderer, &source)?;
    let SpriteSampling::Atlas(sample) = loaded.sampling else { return Err("zero-padding mask used a source fallback".into()); };
    Ok(json!({"guid": sample.guid.to_string(), "page": sample.page, "generation": sample.generation}))
}

fn check_counts(editor: &Editor, names: &BTreeMap<String, Entity>, totals: [usize; 2], expected: &Cumulative) -> Result {
    require(totals == [expected.clicks, expected.cancels], format!("replay totals {totals:?}, expected {}/{}", expected.clicks, expected.cancels))?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    for (target, count) in &expected.button_clicks {
        let entity = *names.get(target).ok_or_else(|| format!("missing button {target}"))?;
        require(runtime.click_count(entity) == *count, format!("{target}: expected {count} cumulative clicks"))?;
    }
    Ok(())
}

fn capture<'a>(editor: &mut Editor, output: &Path, label: &str, size: [u32; 2], samples: impl Iterator<Item = &'a Pixel>, tolerance: &Tolerance) -> Result<Value> {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot(size))?;
    require([image.width(), image.height()] == size, format!("{label} captured at the wrong size"))?;
    editor.state.sync_game_slot(&mut editor.app, slot(size));
    let file = format!("{label}-{}x{}.png", size[0], size[1]);
    image.save(output.join(&file))?;
    let mut pixels = Vec::new();
    for sample in samples {
        let actual = image.get_pixel(sample.at[0], sample.at[1]).0;
        let delta = actual.into_iter().zip(sample.rgba).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
        let allowed = if sample.id == "A1.Rightmost" || sample.rgba.iter().any(|&channel| channel != 0 && channel != 255) { tolerance.intermediate } else { tolerance.endpoints };
        require(delta <= allowed, format!("{label} {} at {:?} got {actual:?} expected {:?} (delta {delta}, allowed {allowed})", sample.id, sample.at, sample.rgba))?;
        pixels.push(json!({"id": sample.id, "at": sample.at, "rgba": actual, "max_delta": delta}));
    }
    Ok(json!({"file": file, "samples": pixels}))
}

fn runtime_invalidation(editor: &mut Editor) -> Result<Value> {
    editor.load(MAIN)?;
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.sync_game_slot(&mut editor.app, slot(FULL));
    let names = names(&mut editor.app.world);
    let (mask, input, button) = (names["Mask_CancelBench"], names["Input_RuntimeInvalidation"], names["Btn_CancelTarget"]);
    let position = [1088.0, 620.0];
    let runtime = |world: &mut World, action| world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| {
        runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(position), action, time: 100 })
    });
    let world = &mut editor.app.world;
    let press = runtime(world, PointerAction::Press(Left));
    require(press.hit.is_some_and(|hit| hit.button == Some(button)), "invalidation probe failed to press Btn_CancelTarget")?;
    world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| -> Result {
        require(runtime.set_input_focus(world, Some(input)), "invalidation input could not receive focus")?;
        runtime.route_ime(world, CanvasImeEvent::Commit("Keep"), 101);
        runtime.route_ime(world, CanvasImeEvent::Preedit("遮罩", None), 102);
        require(runtime.input_is_composing(), "invalidation input did not enter IME preedit")
    })?;
    world.get_mut::<UiImage>(mask).ok_or("missing cancellation mask image")?.sprite_slice_id = 9999;
    editor.state.sync_game_slot(&mut editor.app, slot(FULL));
    let runtime_state = editor.app.world.resource::<CanvasRuntime>();
    require(!runtime_state.input_is_composing() && runtime_state.focused_input().is_none()
        && !runtime_state.nav_ime_request(&editor.app.world).allowed, "invalid mask retained IME state")?;
    require(editor.app.world.get::<UiInputField>(input).is_some_and(|field| field.text == "Keep"), "invalid mask modified committed input")?;
    require(editor.state.console_logs.iter().any(|entry| entry.message == "Canvas pointer canceled in Game: Some(ReceiverInvalid)"), "missing ReceiverInvalid cancellation")?;
    let release = runtime(&mut editor.app.world, PointerAction::Release(Left));
    require(release.click.is_none(), "release after invalidation produced a click")?;
    let drag = scroll_drag_probe(editor)?;
    editor.state.exit_play_mode(&mut editor.app);
    Ok(json!({"cancel_reason": "ReceiverInvalid", "ime_cleared": true, "committed_text": "Keep", "release_clicks": 0, "drag_cancel": drag}))
}

fn scroll_drag_probe(editor: &mut Editor) -> Result<&'static str> {
    editor.state.exit_play_mode(&mut editor.app);
    editor.load(MAIN)?;
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.sync_game_slot(&mut editor.app, slot(FULL));
    for (position, action) in [([1088.0, 620.0], PointerAction::Press(Left)), ([1088.0, 609.0], PointerAction::Move),
        ([1088.0, 544.0], PointerAction::Release(Left))] {
        let event = editor.state.route_game_pointer(&mut editor.app, slot(FULL), Some(position), action);
        require(event.click.is_none(), "scroll capture fired a button click")?;
    }
    require(editor.state.console_logs.iter().any(|entry| entry.message == "Canvas pointer canceled in Game: Some(ScrollCapture)"), "missing ScrollCapture cancellation")?;
    Ok("ScrollCapture")
}

fn alpha_and_dropdown(editor: &mut Editor) -> Result<Value> {
    editor.load(MAIN)?;
    editor.state.enter_play_mode(&mut editor.app);
    let names = names(&mut editor.app.world);
    let (shown, depth_mask, dropdown) = (names["Mask_ShowGraphic"], names["Mask_L4_Diamond"], names["Btn_DeepTarget"]);
    editor.app.world.get_mut::<UiMask>(shown).unwrap().alpha_cutoff = 0.0;
    editor.app.world.get_mut::<UiImage>(shown).unwrap().color[3] = 0.01;
    editor.app.world.entity_mut(dropdown).insert(UiDropdown { options: (0..7).map(|i| DropdownOption { text: format!("Option {i}"), ..Default::default() }).collect(), ..Default::default() });
    editor.state.sync_game_slot(&mut editor.app, slot(FULL));
    let world = &editor.app.world;
    let frame = world.resource::<CanvasRuntime>().frame();
    for (point, expected) in [([176.0, 176.0], "Btn_UnderHole"), ([112.0, 176.0], "Btn_MaskedA1")] {
        let hit = frame.hit_test_detail(point).ok_or("missing zero-cutoff hit")?;
        require(name(world, hit.button.unwrap_or(hit.entity))? == expected, format!("cutoff zero / tint independence at {point:?}"))?;
    }
    let click = |editor: &mut Editor, point| {
        for action in [PointerAction::Press(Left), PointerAction::Release(Left)] {
            editor.state.route_game_pointer(&mut editor.app, slot(FULL), Some(point), action);
        }
    };
    click(editor, [256.0, 536.0]);
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    let popup = runtime.open_dropdown().filter(|popup| popup.host.entity == dropdown).ok_or("masked Dropdown did not open")?;
    let (index, outside) = popup.layout.visible_items(popup.scroll_offset).filter(|&index| index != 0).find_map(|index| {
        let row = popup.layout.row(index, popup.scroll_offset);
        let point = runtime.frame().project_plane(popup.host.canvas, std::array::from_fn(|i| (row.min[i] + row.max[i]) * 0.5))?;
        runtime.frame().window_to_local(dropdown, point).is_some_and(|point| !point.in_clip).then_some((index, point))
    }).ok_or("no visible popup item outside the ancestor clip")?;
    click(editor, outside);
    require(editor.app.world.get::<UiDropdown>(dropdown).is_some_and(|control| control.value == index as i32), "outside popup option did not receive input")?;
    click(editor, [256.0, 536.0]);
    require(editor.app.world.resource::<CanvasRuntime>().open_dropdown().is_some(), "masked Dropdown could not reopen")?;
    editor.app.world.get_mut::<UiImage>(depth_mask).unwrap().sprite_slice_id = 9999;
    editor.state.sync_game_slot(&mut editor.app, slot(FULL));
    require(editor.app.world.resource::<CanvasRuntime>().open_dropdown().is_none()
        && editor.app.world.get::<UiDropdown>(dropdown).is_some_and(|control| control.value == index as i32), "closed host retained popup or changed selection")?;
    editor.state.exit_play_mode(&mut editor.app);
    Ok(json!({"zero_cutoff_rejects_zero_alpha": true, "raw_alpha_ignores_tint": true, "dropdown_outside_selected": index, "dropdown_closed_on_invalidation": true}))
}

fn archives(_root: &Path) -> Result<Value> {
    let dir = std::env::temp_dir().join(format!("me_canvas_image_mask_archives_{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let mut rows = Vec::new();
    for (file, with_mask) in [("no_mask_current.mscene.bin", false), ("with_mask_current.mscene.bin", true)] {
        let mut world = World::new();
        let mut entity = world.spawn((me_ecs::LocalTransform::IDENTITY, SceneName("MaskNode".into())));
        if with_mask {
            entity.insert(UiMask::default());
        }
        let doc = me_scene::capture_scene_document(&mut world, file);
        let bin = dir.join(file);
        me_scene::save_scene_bin(&bin, &doc)?;
        let scene = me_scene::load_scene_bin(&bin)?;
        require(scene.schema_version == me_scene::SCENE_SCHEMA_VERSION, format!("{file}: unexpected schema {}", scene.schema_version))?;
        let masks = scene.entities.iter().filter(|entity| entity.ui_mask.is_some()).count();
        require(masks == usize::from(with_mask), format!("{file}: unexpected UiMask count {masks}"))?;
        rows.push(json!({"sample": file, "ui_mask_count": masks}));
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(json!(rows))
}

fn names(world: &mut World) -> BTreeMap<String, Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).map(|(entity, name)| (name.0.clone(), entity)).collect()
}

fn name(world: &World, entity: Entity) -> Result<String> {
    world.get::<SceneName>(entity).map(|name| name.0.clone()).ok_or_else(|| format!("unnamed entity {entity:?}").into())
}

fn slot([width, height]: [u32; 2]) -> UiRect { UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 } }
