use crate::{CanvasRuntime, PointerAction, canvas_a11y::replay::CanvasA11yCallbackTrace, canvas_replay::CanvasEvent};
use image::RgbaImage;
use me_ecs::{Entity, SiblingIndex, World};
use me_platform::MouseButton;
use me_scene::{CanvasRenderMode, RectMask2D, RectTransform, SceneName, UiCanvas};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}};

pub const FLAG: &str = "--verify-canvas-pixel-snap";
pub const PROJECT: &str = "assets/canvas-pixel-snap";
const TRUTH: &str = include_str!("../../../assets/canvas-pixel-snap/truth.json");
const MAIN: &[u8] = include_bytes!("../../../assets/canvas-pixel-snap/assets/scenes/Main.mscene.ron");
const GREEN: &[u8] = include_bytes!("../../../assets/canvas-pixel-snap/assets/textures/Green.png");
pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Target {
    size: [u32; 2],
    phases: Vec<Phase>,
}

#[derive(Deserialize)]
struct Phase {
    case: String,
    name: String,
    pixels: Vec<(u32, u32, Color)>,
    clicks: Vec<Click>,
    edges: Vec<(String, [f32; 4])>,
}

type Click = (f32, f32, Option<String>);

#[derive(Clone, Copy, Deserialize)]
enum Color { R, G, K }

impl Color {
    fn rgba(self) -> [u8; 4] {
        match self { Self::R => [255, 0, 0, 255], Self::G => [0, 255, 0, 255], Self::K => [0, 0, 0, 255] }
    }
}

pub trait Host {
    fn world(&mut self) -> &mut World;
    fn refresh(&mut self) -> Result;
    fn capture(&mut self) -> Result<RgbaImage>;
    fn dispatch(&mut self, event: CanvasEvent) -> Result;
    fn set_snap(&mut self, entity: Entity, snap: bool) -> Result {
        self.world().get_mut::<UiCanvas>(entity).ok_or("Canvas missing")?.pixel_perfect = snap;
        Ok(())
    }
    fn history(&mut self, _redo: bool) -> Result<bool> { Ok(false) }
    fn scene_preview(&mut self, _probes: &[[f32; 2]]) -> Result<Option<(RgbaImage, Value)>> { Ok(None) }
}

struct Job {
    output: PathBuf,
    project: PathBuf,
    baseline: Option<PathBuf>,
    revision: Option<String>,
}

impl Job {
    fn parse(args: &[OsString]) -> Result<Self> {
        let mut output = None;
        let mut project = None;
        let mut baseline = None;
        let mut revision = None;
        let mut headless = false;
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            let value = |iter: &mut std::slice::Iter<'_, OsString>| {
                iter.next().filter(|value| !value.to_string_lossy().starts_with("--")).cloned().ok_or_else(|| format!("missing value after {}", arg.to_string_lossy()))
            };
            match arg.to_str() {
                Some(FLAG) if output.is_none() => output = Some(PathBuf::from(value(&mut iter)?)),
                Some("--project") if project.is_none() => project = Some(PathBuf::from(value(&mut iter)?)),
                Some("--baseline") if baseline.is_none() => baseline = Some(PathBuf::from(value(&mut iter)?)),
                Some("--freeze-baseline") if revision.is_none() => revision = Some(value(&mut iter)?.into_string().map_err(|_| "invalid baseline revision")?),
                Some("--nographics") if !headless => headless = true,
                _ => return Err(format!("unexpected replay argument {:?}", arg).into()),
            }
        }
        if !headless || output.is_none() { return Err("expected --nographics --verify-canvas-pixel-snap DIR [--project DIR] [--freeze-baseline COMMIT | --baseline DIR]".into()); }
        if let Some(revision) = &revision {
            if baseline.is_some() || revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("--freeze-baseline requires a 40-digit commit and excludes --baseline".into());
            }
        }
        let output = output.unwrap();
        let project = project.unwrap_or_else(|| PathBuf::from(PROJECT)).canonicalize()?;
        if !output.is_absolute() { return Ok(Self { output: std::env::current_dir()?.join(output), project, baseline, revision }); }
        Ok(Self { output, project, baseline, revision })
    }
}

pub fn dispatch<H: Host, B>(args: &[OsString], host: &'static str, setup: impl FnOnce() -> B + Send + 'static) -> Option<std::result::Result<(), String>>
where B: FnMut(&Path, &str, [u32; 2]) -> Result<H> {
    args.iter().find(|arg| *arg == FLAG)?;
    Some((|| {
        let job = Job::parse(args).map_err(|error| error.to_string())?;
        std::thread::Builder::new().name(format!("canvas-pixel-snap-{host}")).stack_size(8 * 1024 * 1024)
            .spawn(move || run(host, job, setup()).map_err(|error| error.to_string()))
            .map_err(|error| error.to_string())?.join().map_err(|_| format!("{host} Canvas pixel snap replay panicked"))?
    })())
}

fn run<H: Host>(host: &str, job: Job, mut build: impl FnMut(&Path, &str, [u32; 2]) -> Result<H>) -> Result {
    fs::create_dir_all(&job.output)?;
    let output = job.output.canonicalize()?;
    let report_name = format!("{host}-pixel-snap.json");
    let mut fixture = blake3::Hasher::new();
    for bytes in [TRUTH.as_bytes(), MAIN, GREEN] { fixture.update(blake3::hash(bytes).as_bytes()); }
    let fixture_hash = fixture.finalize().to_hex().to_string();
    let baseline = job.baseline.as_deref().map(|path| -> Result<_> {
        let base = path.canonicalize()?;
        if output.starts_with(&base) || base.starts_with(&output) { return Err("use disjoint baseline and candidate directories".into()); }
        let frozen: Value = serde_json::from_slice(&fs::read(base.join(&report_name))?)?;
        if frozen["fixture"] != fixture_hash || frozen["host"] != host || frozen["revision"].as_str().is_none()
            || frozen["status"] != "pass" {
            return Err("baseline must be a passing freeze from the same replay fixture and host".into());
        }
        Ok((base, frozen))
    }).transpose()?;
    // Each run owns its artifact files. This also prevents an interrupted rerun from leaving a passing report.
    let report_path = output.join(report_name);
    if report_path.exists() || output.starts_with(&job.project) {
        return Err("use a fresh output directory outside the project".into());
    }
    let mut report = json!({"host":host, "fixture":fixture_hash, "revision":job.revision, "cases":[], "errors":[], "status":"incomplete"});
    let mut errors = Vec::new();
    let mut cases = Vec::new();
    let result = (|| -> Result {
        for target in serde_json::from_str::<Vec<Target>>(TRUTH)? {
            let mut game = build(&job.project, "Main", target.size)?;
            game.world().init_resource::<CanvasA11yCallbackTrace>();
            if report["revision"].is_null() {
                overlay(&mut game, &target, &output, &mut cases, &mut errors)?;
            }
            if baseline.is_some() || !report["revision"].is_null() {
                regression(&mut game, target.size, &output, baseline.as_ref(), &mut cases, &mut errors)?;
            }
            drop(game);
            if report["revision"].is_null() {
                legacy(&job.project, &target, &output, &mut build, &mut cases, &mut errors)?;
            }
        }
        Ok(())
    })();
    if let Err(error) = result { errors.push(error.to_string()); }
    let passed = errors.is_empty();
    report["status"] = json!(if passed { "pass" } else { "fail" });
    report["cps09"] = json!(if baseline.is_some() { "compared" } else if !report["revision"].is_null() { "frozen" } else { "not_requested" });
    report["baseline_revision"] = baseline.as_ref().map_or(Value::Null, |(_, report)| report["revision"].clone());
    report["cases"] = json!(cases);
    report["errors"] = json!(errors);
    fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("Canvas pixel snap {host}: {} observations, {} failures", cases.len(), errors.len());
    if !passed { return Err(format!("see {}", report_path.display()).into()); }
    Ok(())
}

const RECEIVERS: [&str; 6] = ["A", "B", "C", "Rotation", "ThinChild", "Negative"];
const REGRESSION_PROBES: [[f32; 2]; 3] = [[24.25, 30.5], [72.25, 31.25], [3.25, 4.5]];

fn entities(world: &mut World) -> BTreeMap<String, Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).map(|(entity, name)| (name.0.clone(), entity)).collect()
}

fn configure(world: &mut World, nodes: &BTreeMap<String, Entity>, phase: &str, mode: CanvasRenderMode) {
    world.get_mut::<UiCanvas>(nodes["Canvas"]).expect("fixture Canvas").render_mode = mode;
    world.get_mut::<RectMask2D>(nodes["M"]).expect("fixture M").enabled = matches!(phase, "clip" | "clip-off" | "clip-on");
    world.get_mut::<RectMask2D>(nodes["ThinMask"]).expect("fixture ThinMask").enabled = phase == "thin-clip";
    world.get_mut::<RectTransform>(nodes["Rotation"]).expect("fixture Rotation").rotation_degrees = if phase == "right-angle" { 90.0 } else { 45.0 };
    let [a, m] = if phase == "shared-reversed" { [4, 3] } else { [3, 4] };
    world.entity_mut(nodes["A"]).insert(SiblingIndex(a));
    world.entity_mut(nodes["M"]).insert(SiblingIndex(m));
}

fn frame(world: &World) -> &crate::CanvasFrame { world.resource::<CanvasRuntime>().frame() }

fn label(world: &World, entity: Entity) -> Option<&str> { world.get::<SceneName>(entity).map(|name| name.0.as_str()) }

fn sample_click(game: &mut impl Host, nodes: &BTreeMap<String, Entity>, pos: [f32; 2]) -> Result<Value> {
    let world = game.world();
    let layout = frame(world);
    let hit = layout.hit_test(pos).and_then(|hit| label(world, hit.entity)).map(str::to_owned);
    let target = layout.view().and_then(|view| view.viewport.window_to_target_unbounded(pos));
    let probes: BTreeMap<_, _> = RECEIVERS.iter().filter_map(|name| {
        let point = layout.window_to_local(*nodes.get(*name)?, pos)?;
        Some((*name, json!({"rect":point.in_rect, "clip":point.in_clip})))
    }).collect();
    world.resource_mut::<CanvasA11yCallbackTrace>().take();
    for action in [PointerAction::Press(MouseButton::Left), PointerAction::Release(MouseButton::Left)] {
        game.dispatch(CanvasEvent::Pointer(action, Some(pos)))?;
    }
    let world = game.world();
    let trace = world.resource_mut::<CanvasA11yCallbackTrace>().take();
    let callbacks = serde_json::to_value(trace)?.as_array().ok_or("invalid callback trace")?.iter().map(|entry| {
        let name = nodes.iter().find(|(_, entity)| Some(entity.to_bits()) == entry["entity"].as_u64()).map(|(name, _)| name);
        json!({"receiver": name, "kind":entry["kind"]})
    }).collect::<Vec<_>>();
    Ok(json!({"window":pos, "target":target, "hit":hit, "callbacks":callbacks, "probes":probes}))
}

fn check(errors: &mut Vec<String>, key: &str, ok: bool, detail: impl FnOnce() -> String) {
    if !ok { errors.push(format!("{key}: {}", detail())); }
}

fn bounds(frame: &crate::CanvasFrame, entity: Entity) -> Option<[f32; 4]> {
    let r = frame.node(entity)?.target_rect;
    Some([r.x, r.y, r.x + r.width, r.y + r.height])
}

fn write_image(output: &Path, key: &str, image: &RgbaImage) -> Result<Value> {
    let file = format!("{key}.rgba");
    fs::write(output.join(&file), image.as_raw())?;
    Ok(json!({"file":file,"size":[image.width(),image.height()],"blake3":blake3::hash(image.as_raw()).to_hex().to_string()}))
}

fn viewport(game: &mut impl Host, size: [u32; 2], key: &str, errors: &mut Vec<String>) -> Result<Value> {
    let view = frame(game.world()).view().ok_or("Canvas view unavailable")?.viewport;
    let expected = crate::CanvasViewport::from_target(size[0], size[1], 1.0);
    check(errors, key, view == expected, || format!("viewport {view:?}, expected {expected:?}"));
    Ok(json!({"size":view.target_size,"slot":[view.window_slot.x,view.window_slot.y,view.window_slot.width,view.window_slot.height],"dpi":view.dpi_scale}))
}

fn phase_clicks(game: &mut impl Host, nodes: &BTreeMap<String, Entity>, clicks: &[Click], key: &str, shared: bool,
    errors: &mut Vec<String>) -> Result<Vec<Value>> {
    clicks.iter().map(|(x,y,expected)| {
        let mut row = sample_click(game, nodes, [*x,*y])?;
        let event = expected.iter().map(|name| json!({"receiver":name,"kind":"click"})).collect::<Vec<_>>();
        check(errors, key, row["target"] == json!([x,y]), || format!("window ({x},{y}) mapped to {}", row["target"]));
        check(errors, key, row["hit"] == json!(expected) && row["callbacks"] == json!(event),
            || format!("click ({x},{y}) expected {expected:?}, hit {}, callbacks {}", row["hit"], row["callbacks"]));
        if shared {
            for name in ["A", "B"] {
                let covered = json!(expected.as_deref() == Some(name));
                check(errors, key, row["probes"][name]["rect"] == covered, || format!("{name} body at ({x},{y}) expected {covered}"));
            }
        }
        row["expected_click"] = json!(expected);
        Ok(row)
    }).collect()
}

fn overlay(game: &mut impl Host, target: &Target, output: &Path, cases: &mut Vec<Value>, errors: &mut Vec<String>) -> Result {
    let nodes = entities(game.world());
    let size = target.size;
    let mut diagonal = None;
    let mut on_hashes = BTreeMap::new();
    let rotation_crop = if size[0] == 640 { [184,64] } else { [138,48] };
    let rotation_image = |image: &RgbaImage| image::imageops::crop_imm(image, rotation_crop[0], rotation_crop[1], 32, 32).to_image();
    for phase in &target.phases {
        let key = format!("{}-{}-{}", phase.case, size[0], phase.name);
        let snap = !matches!(phase.name.as_str(), "off" | "clip-off" | "diagonal-off");
        configure(game.world(), &nodes, &phase.name, CanvasRenderMode::ScreenSpaceOverlay);
        game.set_snap(nodes["Canvas"], snap)?;
        game.refresh()?;
        let image = game.capture()?;
        let view = viewport(game, size, &key, errors)?;
        check(errors, &key, image.dimensions() == (size[0],size[1]), || format!("image size {:?}", image.dimensions()));
        let pixels: Vec<_> = phase.pixels.iter().map(|&(x,y,color)| {
            let actual = image.get_pixel_checked(x,y).map(|pixel| pixel.0);
            let expected = color.rgba();
            check(errors, &key, actual == Some(expected), || format!("pixel ({x},{y}) {actual:?}, expected {expected:?}"));
            json!({"xy":[x,y],"expected":expected,"actual":actual})
        }).collect();
        let layout = frame(game.world());
        let logical_size = layout.root(nodes["Canvas"]).ok_or("Overlay Canvas root missing from layout")?.layout.logical_size;
        check(errors, &key, logical_size.into_iter().zip([320.0,180.0]).all(|(a,b)| (a-b).abs() <= 1e-4), || format!("Canvas logical dimensions are {logical_size:?}"));
        let edges: BTreeMap<_, _> = phase.edges.iter().map(|(name, expected)| {
            let actual = bounds(layout, nodes[name]);
            check(errors, &key, actual.is_some_and(|edges| edges.iter().zip(*expected).all(|(a,b)| if snap { *a == b } else { (*a-b).abs() <= 1e-4 })),
                || format!("{name} edges {actual:?}, expected {expected:?}"));
            (name, json!({"actual":actual,"expected":expected}))
        }).collect();
        let corners = if phase.name == "right-angle" {
            let id = nodes["Rotation"];
            let rect = layout.node(id).ok_or("missing rotation node")?.local_rect;
            let [l,t,r,b] = phase.edges[0].1;
            let actual = [rect.min, [rect.max[0],rect.min[1]], rect.max, [rect.min[0],rect.max[1]]].map(|point| layout.project_local(id,point));
            let expected = [[r,b],[r,t],[l,t],[l,b]].map(Some);
            let matched = actual.into_iter().zip(expected).all(|(a,b)| a.zip(b)
                .is_some_and(|(a,b)| a.into_iter().zip(b).all(|(a,b)| (a-b).abs() <= 1e-4)));
            check(errors, &key, matched, || format!("axis-swapped corners {actual:?}, expected {expected:?}"));
            json!({"actual":actual,"expected":expected})
        } else { Value::Null };
        let draw_order = layout.nodes.iter().filter_map(|node| {
            ["A","B"].into_iter().find(|name| nodes[*name] == node.entity)
        }).collect::<Vec<_>>();
        if phase.case == "CPS-02" {
            let expected = if phase.name == "shared-reversed" { ["B","A"] } else { ["A","B"] };
            check(errors, &key, draw_order == expected, || format!("draw order {draw_order:?}, expected {expected:?}"));
        }
        let canvas = *game.world().get::<UiCanvas>(nodes["Canvas"]).ok_or("Canvas root missing")?;
        let mask_enabled = game.world().get::<RectMask2D>(nodes["M"]).ok_or("mask missing")?.enabled;
        let clicks = phase_clicks(game, &nodes, &phase.clicks, &key, phase.case == "CPS-02", errors)?;
        if phase.name == "diagonal-off" {
            let (previous, previous_clicks) = diagonal.take().ok_or("missing diagonal on observation")?;
            check(errors, &key, rotation_image(&image) == previous && clicks == previous_clicks, || "45-degree image or input changed with Pixel Perfect".into());
        }
        if matches!(phase.name.as_str(), "on" | "clip-on") {
            on_hashes.insert(phase.name.as_str(), blake3::hash(image.as_raw()));
        }
        if let Some(on) = match phase.name.as_str() { "off" => Some("on"), "clip-off" => Some("clip-on"), _ => None }
            && game.history(false)? {
            let on = target.phases.iter().find(|phase| phase.name == on).ok_or("missing undo truth")?;
            game.refresh()?;
            let undo = game.capture()?;
            check(errors, &key, on_hashes.get(on.name.as_str()) == Some(&blake3::hash(undo.as_raw())),
                || "undo did not restore the complete on frame".into());
            let undo_clicks = phase_clicks(game, &nodes, &on.clicks, &format!("{key}-undo"), false, errors)?;
            check(errors, &key, game.world().get::<UiCanvas>(nodes["Canvas"]).is_some_and(|canvas| canvas.pixel_perfect), || "undo did not restore Pixel Perfect".into());
            if !game.history(true)? { return Err("Editor redo did not run".into()); }
            game.refresh()?;
            let redo = game.capture()?;
            let redo_clicks = phase_clicks(game, &nodes, &phase.clicks, &format!("{key}-redo"), false, errors)?;
            check(errors, &key, redo == image && redo_clicks == clicks, || "redo did not restore the complete off frame and input".into());
            for (operation, image, events) in [("undo", undo, undo_clicks), ("redo", redo, redo_clicks)] {
                let key = format!("{key}-{operation}");
                cases.push(json!({"key":key,"case":"CPS-04","image":write_image(output,&key,&image)?,"clicks":events}));
            }
        }
        let artifact = write_image(output, &key, &image)?;
        if phase.name == "diagonal" { diagonal = Some((rotation_image(&image), clicks.clone())); }
        cases.push(json!({"key":key,"case":phase.case,"pixel_perfect":canvas.pixel_perfect,"mask_enabled":mask_enabled,"viewport":view,"logical_size":logical_size,"image":artifact,"pixels":pixels,"edges":edges,
            "corners":corners,"draw_order":draw_order,"clicks":clicks}));
    }
    Ok(())
}

fn legacy<H: Host>(project: &Path, target: &Target, output: &Path, build: &mut impl FnMut(&Path, &str, [u32;2]) -> Result<H>,
    cases: &mut Vec<Value>, errors: &mut Vec<String>) -> Result {
    for (scene, snap) in [("LegacyDefault", Some(true)), ("LegacyOff", Some(false)), ("LegacyEmpty", None)] {
        let mut game = build(project, scene, target.size)?;
        game.world().init_resource::<CanvasA11yCallbackTrace>();
        let nodes = entities(game.world());
        let world = game.world();
        let flags = world.query::<&UiCanvas>().iter(world).map(|canvas| canvas.pixel_perfect).collect::<Vec<_>>();
        let key = format!("CPS-06-{}-{scene}", target.size[0]);
        check(errors, &key, flags == snap.into_iter().collect::<Vec<_>>(), || format!("loaded Canvas flags {flags:?}, expected {snap:?}"));
        game.refresh()?;
        let image = game.capture()?;
        let view = viewport(&mut game, target.size, &key, errors)?;
        let clicks = match snap {
            Some(value) => {
                let name = if value { "on" } else { "off" };
                let expected = &target.phases.iter().find(|phase| phase.name == name).ok_or("missing CPS-04 truth")?.clicks;
                phase_clicks(&mut game, &nodes, expected, &key, false, errors)?
            }
            None => phase_clicks(&mut game, &nodes, &[(24.25, 30.5, None)], &key, false, errors)?,
        };
        cases.push(json!({"key":key,"case":"CPS-06","flags":flags,"viewport":view,"clicks":clicks,"image":write_image(output,&key,&image)?}));
    }
    Ok(())
}

fn compare_image(root: &Path, frozen: &Value, image: &RgbaImage, key: &str, errors: &mut Vec<String>) -> Result<usize> {
    let file = frozen["file"].as_str().ok_or("frozen image file missing")?;
    if Path::new(file).file_name().and_then(|name| name.to_str()) != Some(file) { return Err("invalid frozen image filename".into()); }
    let bytes = fs::read(root.join(file))?;
    if frozen["size"] != json!([image.width(), image.height()]) || bytes.len() != image.as_raw().len()
        || frozen["blake3"] != blake3::hash(&bytes).to_hex().as_str() {
        return Err(format!("{key}: frozen RGBA dimensions or hash invalid").into());
    }
    let diff = bytes.chunks_exact(4).zip(image.as_raw().chunks_exact(4)).filter(|(a,b)| a != b).count();
    check(errors, key, diff == 0, || format!("{diff} RGBA pixels differ"));
    Ok(diff)
}

fn regression(game: &mut impl Host, size: [u32; 2], output: &Path, baseline: Option<&(PathBuf, Value)>,
    cases: &mut Vec<Value>, errors: &mut Vec<String>) -> Result {
    let nodes = entities(game.world());
    let scale = size[0] as f32 / 640.0;
    let probes = REGRESSION_PROBES.map(|[x,y]| [x*scale,y*scale]);
    let mut world_on = None;
    for (name, mode, snap) in [
        ("camera-on",CanvasRenderMode::ScreenSpaceCamera,true), ("camera-off",CanvasRenderMode::ScreenSpaceCamera,false),
        ("world-on",CanvasRenderMode::WorldSpace,true), ("world-off",CanvasRenderMode::WorldSpace,false),
        ("overlay-scene-on",CanvasRenderMode::ScreenSpaceOverlay,true), ("overlay-scene-off",CanvasRenderMode::ScreenSpaceOverlay,false),
    ] {
        configure(game.world(), &nodes, "", mode);
        game.world().get_mut::<UiCanvas>(nodes["Canvas"]).ok_or("Canvas missing")?.pixel_perfect = snap;
        game.refresh()?;
        let key = format!("CPS-09-{}-{name}", size[0]);
        let mut preview = Value::Null;
        let image = if mode == CanvasRenderMode::ScreenSpaceOverlay {
            let Some((image, projections)) = game.scene_preview(&probes)? else { continue };
            preview = projections;
            // The Scene editor uses authoring input. Clicks below go to the matching Game slot.
            game.refresh()?;
            game.capture()?;
            image
        } else { game.capture()? };
        let view = viewport(game, size, &key, errors)?;
        check(errors, &key, image.dimensions() == (size[0],size[1]), || format!("capture size {:?}", image.dimensions()));
        check(errors, &key, image.pixels().any(|pixel| matches!(pixel.0, [255,0,0,255] | [0,255,0,255])), || "fixture color missing from capture".into());
        let clicks = probes.into_iter().map(|pos| sample_click(game,&nodes,pos)).collect::<Result<Vec<_>>>()?;
        check(errors, &key, clicks.iter().any(|row| !row["callbacks"].as_array().is_none_or(Vec::is_empty))
            && clicks.iter().any(|row| row["callbacks"] == json!([]) && row["hit"].is_null()),
            || "reference input did not exercise both an actual Click and an empty hit".into());
        let mut compared = Value::Null;
        if let Some((root, frozen)) = baseline {
            let row = frozen["cases"].as_array().and_then(|rows| rows.iter().find(|row| row["key"] == key)).ok_or_else(|| format!("{key}: frozen case missing"))?;
            let diff = compare_image(root, &row["image"], &image, &key, errors)?;
            check(errors, &key, row["clicks"] == json!(clicks) && row["preview"] == preview && row["viewport"] == view,
                || "window mapping, hit, Click sequence or Scene projection differs from freeze".into());
            compared = json!(diff);
        }
        let artifact = write_image(output, &key, &image)?;
        if name == "world-off" {
            let (first, inputs): (RgbaImage, Vec<Value>) = world_on.take().ok_or("missing World Space on observation")?;
            check(errors, &key, first == image && inputs == clicks, || "World Space image or input changed with the retained value".into());
        }
        if name == "world-on" { world_on = Some((image, clicks.clone())); }
        cases.push(json!({"key":key,"case":"CPS-09","viewport":view,"preview":preview,"clicks":clicks,"image":artifact,"frozen_pixel_diff":compared}));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_snap_frozen_projection_preserves_exact_coordinates() -> Result {
        let preview = json!({"nodes":{"A":[245.25_f32.next_up(), 147.5], "Negative":[239.75, 192.0_f32.next_down()]}});
        let frozen: Value = serde_json::from_slice(&serde_json::to_vec_pretty(&preview)?)?;
        assert_eq!(frozen, preview);
        Ok(())
    }

    #[test]
    fn pixel_snap_fixture() -> Result {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(PROJECT);
        let paths = ["Main", "LegacyDefault", "LegacyOff", "LegacyEmpty"];
        let scenes = me_project::Project::open(&root)?.scene_list()?;
        assert!(scenes.issues.is_empty(), "{:?}", scenes.issues);
        assert_eq!(scenes.catalog.enabled().iter().map(|scene| scene.short_name.as_str()).collect::<Vec<_>>(), paths);
        let textures = me_asset::color_texture::ColorTextureIndex::scan(&root)?;
        for (name, snap) in paths.into_iter().zip([Some(true),Some(true),Some(false),None]) {
            let path = root.join(format!("assets/scenes/{name}.mscene.ron"));
            let scene = me_scene_importer::format::load_scene_ron(&path)?;
            let flags = scene.entities.iter().filter_map(|row| row.ui_canvas.map(|canvas| canvas.pixel_perfect)).collect::<Vec<_>>();
            assert_eq!(flags, snap.into_iter().collect::<Vec<_>>(), "{name}");
            if let Some(raw) = scene.entities.iter().find_map(|entity| entity.ui_raw_image.as_ref()) {
                let source = textures.resolve(raw.texture.guid, &raw.texture.path)?;
                assert_eq!(image::open(&source.path)?.to_rgba8().get_pixel(0,0).0, [0,255,0,255]);
            }
        }
        let targets: Vec<Target> = serde_json::from_str(TRUTH)?;
        assert_eq!(targets.iter().map(|t| t.size).collect::<Vec<_>>(), [[640,360],[480,270]]);
        for target in targets {
            assert_eq!(target.phases.len(), 14);
            for phase in target.phases {
                assert!(phase.pixels.iter().all(|&(x,y,_)| x < target.size[0] && y < target.size[1]));
            }
        }
        Ok(())
    }
}
