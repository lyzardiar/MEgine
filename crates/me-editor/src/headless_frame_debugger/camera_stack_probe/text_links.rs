//! Fixed-font LK-01 and LK-05 through the offscreen Editor Game replay.

use super::{Editor, Result, replay_inputs, require, start_game};
use image::RgbaImage;
use me_ecs::{Entity, World};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{Project, ProjectFontSettings, Role};
use me_scene::SceneName;
use me_ui::{UiRect, pointer::PointerAction};
use me_ui_bridge::{CanvasFontAssets, CanvasRuntime, canvas_replay::CanvasEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{fs, path::{Path, PathBuf}, time::Instant};

const FLAG: &str = "--verify-canvas-link-game";
const TRUTH: &str = "assets/canvas-text-inline-sprites/truth.json";
const FONTS: [&str; 2] = ["assets/Fonts/MeTestLatin.ttf", "assets/Fonts/MeTestCjk.ttf"];
const CASES: [(&str, &str); 2] = [("LK-01", "Txt_WrapAdjacent"), ("LK-05", "Txt_Clipped")];

#[derive(Deserialize)]
struct Profile { sizes: [[u32; 2]; 2], logical_scale: [f32; 2], pixel_tolerance: u8 }

#[derive(Deserialize)]
struct Case { scene: String, clip_rect: Option<[f32; 4]>, steps: Vec<Step> }

#[derive(Deserialize)]
struct Step { name: String, actions: Vec<(String, f32, f32)>, expect: Expected }

#[derive(Deserialize)]
struct Expected {
    events: Vec<Click>,
    button_clicks: u32,
    #[serde(default)]
    pixels: Vec<Pixel>,
    hit_rects: Option<Vec<HitRect>>,
}

#[derive(Deserialize)]
struct Click { kind: String, id: String, span: u32, count: u32 }

#[derive(Deserialize)]
struct Pixel { at: [u32; 2], rgba: [u8; 4] }

#[derive(Deserialize, Serialize)]
struct HitRect { id: String, span: u32, line: u32, rect: [f32; 4] }

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let Some([project, output]) = args.get(index + 1..index + 3).filter(|paths| paths.iter().all(|path| !path.is_empty() && !path.starts_with("--"))) else {
            return Err(format!("expected {FLAG} <prepared LK project> <new output directory>").into());
        };
        worker(std::env::current_dir()?, project.into(), output.into())
    })())
}

fn worker(root: PathBuf, project: PathBuf, output: PathBuf) -> Result {
    std::thread::Builder::new().name("canvas-link-game".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || verify(&root, &project, &output).map_err(|err| err.to_string()))?
        .join().map_err(|_| "Canvas text-link Game worker panicked")??;
    Ok(())
}

fn fixed_fonts(project: &Path) -> Result<Vec<Value>> {
    let settings = ProjectFontSettings::load(project)?;
    require(!settings.allow_system_fallback && settings.ordered_refs().map(|reference| reference.path.as_str()).eq(FONTS),
        "required fixed project font stack is missing or allows system fallback")?;
    let index = me_asset::FontAssetIndex::scan(project)?;
    settings.ordered_refs().map(|reference| {
        let font = index.resolve(reference).map_err(|err| format!("required fixed project font {}: {err}", reference.path))?;
        Ok(json!({"path": reference.path, "guid": font.key.guid.to_string(), "face": font.key.face_index, "blake3": blake3::Hash::from_bytes(font.content_hash).to_hex().as_str()}))
    }).collect()
}

fn verify(root: &Path, project: &Path, output: &Path) -> Result {
    let project = Project::open(project)?;
    let fonts = fixed_fonts(&project.root)?;
    let truth_bytes = fs::read(root.join(TRUTH))?;
    let truth: Value = serde_json::from_slice(&truth_bytes)?;
    let profile: Profile = serde_json::from_value(truth["profiles"]["LK"].clone())?;
    require(profile.sizes == [[1280, 720], [960, 540]] && profile.logical_scale == [1.0, 0.75] && profile.pixel_tolerance <= 2, "invalid LK profile")?;
    fs::create_dir_all(output)?;
    let frames = output.join("editor-game");
    fs::create_dir(&frames)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let mut runs = Map::new();
    let mut errors = Vec::new();
    for (size, scale) in profile.sizes.into_iter().zip(profile.logical_scale) {
        let resolution = format!("{}x{}", size[0], size[1]);
        let mut cases = Map::new();
        for (id, target) in CASES {
            let case: Case = serde_json::from_value(truth["cases"][id].clone())?;
            require(case.clip_rect.is_some() == (id == "LK-05"), "missing or unexpected LK clip rectangle")?;
            let relative = PathBuf::from(&resolution).join(id);
            fs::create_dir_all(frames.join(&relative))?;
            let mut observations = Map::new();
            let result = (|| -> Result {
                let name = format!("assets/scenes/{}.mscene.ron", case.scene);
                project.scene(Some(Path::new(&name)), Role::Editor, true)?;
                let mut editor = Editor::new(gpu.clone(), project.root.clone());
                editor.load(&name)?;
                let (mut slot, mut tree) = start_game(&mut editor, size)?;
                crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
                editor.state.sync_game_slot(&mut editor.app, slot);
                let epoch = editor.app.world.get_resource::<CanvasFontAssets>().ok_or("fixed project fonts were not published")?.epoch();
                for step in &case.steps {
                    if matches!(step.name.as_str(), "segments" | "hover_both" | "press_both" | "clipped") {
                        require(step.expect.pixels.len() == 2, "missing fixed-font RGBA witnesses")?;
                    }
                    let events = pointer_events(&step.actions, scale)?;
                    let log_start = editor.state.console_logs.len();
                    replay_inputs(&mut editor, &mut slot, &mut tree, events)?;
                    editor.app.tick_fixed_once();
                    let path = Path::new("editor-game").join(&relative).join(format!("{}.png", step.name));
                    let capture = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
                    require(capture.dimensions() == (size[0], size[1]), format!("Game readback {:?} differs from {size:?}", capture.dimensions()))?;
                    capture.save(output.join(&path))?;
                    let actual = observe(&editor, &capture, step, target, case.clip_rect, scale, epoch, log_start, profile.pixel_tolerance)?;
                    observations.insert(step.name.clone(), json!({"frame": path, "font_epoch": epoch, "observed": actual.data, "failures": actual.failures}));
                    errors.extend(actual.failures.into_iter().map(|failure| format!("{resolution}/{id}/{}: {failure}", step.name)));
                }
                require(observations.len() == if id == "LK-01" { 6 } else { 4 }, "missing directed LK checkpoint")?;
                Ok(())
            })();
            if let Err(error) = result { errors.push(format!("{resolution}/{id}: {error}")); }
            cases.insert(id.into(), Value::Object(observations));
        }
        runs.insert(resolution, Value::Object(cases));
    }
    let checked: usize = runs.values().flat_map(|cases| cases.as_object().unwrap().values()).map(|steps| steps.as_object().unwrap().len()).sum();
    let report = output.join("editor-link-game.json");
    fs::write(&report, serde_json::to_vec_pretty(&json!({"schema_version": 1, "adapter": crate::gpu_label(&gpu),
        "exit_code": u8::from(!errors.is_empty()), "checked": checked, "fixture_blake3": blake3::hash(&truth_bytes).to_hex().as_str(),
        "fonts": fonts, "runs": runs, "errors": errors}))?)?;
    println!("Editor Canvas links: {checked} checkpoints, {} failures, {}", errors.len(), report.display());
    require(errors.is_empty(), format!("{} fixed-font Game failures: {}", errors.len(), errors.join("; ")))
}

fn pointer_events(actions: &[(String, f32, f32)], scale: f32) -> Result<Vec<CanvasEvent>> {
    let mut events = Vec::new();
    for (kind, x, y) in actions {
        let point = Some([x * scale, y * scale]);
        events.push(CanvasEvent::Pointer(PointerAction::Move, point));
        match kind.as_str() {
            "move" => {}
            "press" => events.push(CanvasEvent::left(point, true)),
            "release" => events.push(CanvasEvent::left(point, false)),
            "click" => events.extend([CanvasEvent::left(point, true), CanvasEvent::left(point, false)]),
            _ => return Err(format!("unsupported LK pointer action {kind}").into()),
        }
    }
    Ok(events)
}

struct Observed { data: Value, failures: Vec<String> }

fn observe(editor: &Editor, image: &RgbaImage, step: &Step, target: &str, clip: Option<[f32; 4]>, scale: f32, epoch: u64, log_start: usize,
    tolerance: u8) -> Result<Observed> {
    let world = &editor.app.world;
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    require(frame.view().is_some_and(|view| view.id == 2) && frame.font_epoch() == epoch && frame.missing_font_assets().is_empty(),
        "Game did not consume the fixed project font publication")?;
    let entity = named_entity(world, target)?;
    let parsed = frame.parsed_rich_text(entity).ok_or("missing Game link layout")?;
    let hit_rects = frame.text_link_segments(entity).iter().map(|row| {
        let id = parsed.links().get(row.span_index as usize).ok_or("missing Game text link span")?.link_id.clone();
        Ok(HitRect { id, span: row.span_index, line: row.line_index, rect: logical(row.rect, scale) })
    }).collect::<Result<Vec<_>>>()?;
    let mut failures = Vec::new();
    if let Some(expected) = &step.expect.hit_rects
        && (expected.len() != hit_rects.len() || expected.iter().zip(&hit_rects).any(|(a, b)| a.id != b.id || a.span != b.span || a.line != b.line || !same_rect(a.rect, b.rect))) {
        failures.push("link fragments differ from fixture geometry".into());
    }
    let button_clicks = runtime.click_count(named_entity(world, "AncestorButton")?);
    if button_clicks != step.expect.button_clicks { failures.push(format!("unexpected parent button count {button_clicks}")); }
    let traces: Vec<_> = editor.state.console_logs.iter().skip(log_start).map(|entry| entry.message.as_str())
        .filter(|line| line.starts_with("Canvas link-click:") || line.starts_with("Canvas link-cancel:")).collect();
    let expected = step.expect.events.iter().map(|event| {
        require(event.kind == "click", "unexpected event kind in directed LK truth")?;
        Ok(format!("Canvas link-click: entity={target:?} link_id={:?} span={} count={}", event.id, event.span, event.count))
    }).collect::<Result<Vec<_>>>()?;
    if traces != expected { failures.push(format!("expected events {expected:?}, observed {traces:?}")); }

    let mut max_lsb = 0;
    let mut pixels = Vec::new();
    for sample in &step.expect.pixels {
        let [x, y] = sample.at.map(|axis| (axis as f32 * scale) as u32);
        let actual = image.get_pixel_checked(x, y).ok_or("sample outside Game frame")?.0;
        let delta = rgba_delta(actual, sample.rgba);
        max_lsb = max_lsb.max(delta);
        if delta > tolerance { failures.push(format!("pixel {x},{y} expected {:?}, observed {actual:?}", sample.rgba)); }
        pixels.push(json!({"logical": sample.at, "at": [x, y], "rgba": actual, "expected": sample.rgba, "max_lsb": delta}));
    }
    let clipping = if let Some(clip) = clip {
        let actual = logical(frame.clipped_screen_rect(named_entity(world, "Clip_Viewport")?).ok_or("missing rect mask")?, scale);
        if !same_rect(clip, actual) { failures.push(format!("clip rect expected {clip:?}, observed {actual:?}")); }
        let gate = step.actions.iter().map(|(_, x, y)| {
            let point = frame.window_to_local(entity, [x * scale, y * scale]).ok_or("missing Game clip mapping")?;
            let inside = *y >= clip[1] && *y < clip[1] + clip[3];
            if point.in_clip != inside { failures.push(format!("incorrect clip gate at {x},{y}")); }
            Ok(point.in_clip)
        }).collect::<Result<Vec<_>>>()?;
        let half = hit_rects.iter().find(|row| row.id == "clip_half").ok_or("missing partial link")?.rect;
        let full = hit_rects.iter().find(|row| row.id == "clip_out").ok_or("missing fully clipped link")?.rect;
        let bottom = clip[1] + clip[3];
        let leak = count_pixels(image, [half[0], bottom, full[0] + full[2], full[1] + full[3]], scale,
            |color| rgba_delta(color, [24, 28, 36, 255]) > tolerance)?;
        if leak != 0 { failures.push(format!("{leak} pixels below the clip line differ from the background")); }
        let visible = if step.name == "segments" {
            let count = count_pixels(image, [half[0], half[1], half[0] + half[2], bottom], scale,
                |color| rgba_delta(color, [61, 185, 255, 255]) <= tolerance)?;
            if count == 0 { failures.push("no fixed-font link pixels above the clip line".into()); }
            Some(count)
        } else { None };
        json!({"rect": actual, "input_in_clip": gate, "visible_link_pixels": visible, "outside_non_background_pixels": leak})
    } else { Value::Null };
    Ok(Observed { data: json!({"events": traces, "button_clicks": button_clicks, "hit_rects": hit_rects, "pixels": pixels, "max_lsb": max_lsb,
        "clipping": clipping}), failures })
}

fn count_pixels(image: &RgbaImage, rect: [f32; 4], scale: f32, mut matches: impl FnMut([u8; 4]) -> bool) -> Result<usize> {
    let [x0, y0, x1, y1] = rect.map(|axis| axis * scale);
    let [x0, y0, x1, y1] = [x0.floor() as u32, y0.floor() as u32, x1.ceil() as u32, y1.ceil() as u32];
    require(x0 < x1 && y0 < y1 && x1 <= image.width() && y1 <= image.height(), "invalid Game scan region")?;
    Ok((y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| matches(image.get_pixel(x, y).0)).count())
}

fn named_entity(world: &World, name: &str) -> Result<Entity> {
    world.try_query::<(Entity, &SceneName)>().and_then(|mut query| query.iter(world).find_map(|(entity, candidate)| (candidate.0 == name).then_some(entity)))
        .ok_or_else(|| format!("missing Game entity {name}").into())
}

fn logical(rect: UiRect, scale: f32) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height].map(|axis| axis / scale) }
fn same_rect(first: [f32; 4], second: [f32; 4]) -> bool { first.into_iter().zip(second).all(|(a, b)| (a - b).abs() <= 0.01) }
fn rgba_delta(first: [u8; 4], second: [u8; 4]) -> u8 { first.into_iter().zip(second).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0) }

#[test]
#[ignore = "targeted fixed-font Editor Game replay with an isolated LK project"]
fn text_link_fixed_font_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let project = PathBuf::from(std::env::var_os("ME_CANVAS_LINK_PROBE_PROJECT").expect("prepared isolated LK project"));
    let output = PathBuf::from(std::env::var_os("ME_CANVAS_LINK_PROBE_OUTPUT").expect("new proof directory"));
    worker(root, project.clone(), output.clone()).unwrap();
    let incomplete = me_project::StagingDir::new(&output).unwrap();
    for relative in [me_project::PROJECT_FONT_SETTINGS_REL_PATH, FONTS[0], "assets/Fonts/MeTestLatin.ttf.meta"] {
        let destination = incomplete.path().join(relative);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(project.join(relative), destination).unwrap();
    }
    let missing = fixed_fonts(incomplete.path()).unwrap_err().to_string();
    assert!(missing.contains("required fixed project font assets/Fonts/MeTestCjk.ttf"), "{missing}");
    println!("Missing-font negative control: {missing}");
}
