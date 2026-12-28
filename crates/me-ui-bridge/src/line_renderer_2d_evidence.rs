use std::{collections::HashMap, ffi::OsString, fs, path::{Path, PathBuf}};

use me_ecs::{Entity, SceneRecordId, World, WorldTransform};
use me_gpu::GpuDevice;
use me_render::{FrameCaptureReport, LineRenderer2D};
use me_scene::{SceneAsset, format::{save_scene_bin, save_scene_ron}};
use me_scene_importer::format::{load_scene_bin, load_scene_ron};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod fixtures;

const LEGACY_RON: &str = "crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.ron";
const LEGACY_BIN: &str = "crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.bin";
const LEGACY_SCRIPT: &str = "assets/canvas-drag-drop/scripts/DragDropFixtureController.js";

pub const SIZE: [u32; 2] = [256, 256];
pub const FLAG: &str = "--verify-line-renderer-2d";
type Result<T = ()> = std::result::Result<T, String>;
type Authoring = fn(&Path) -> Result<Vec<Value>>;

#[derive(Clone, Copy)]
pub enum Input<'a> { Scene(&'a SceneAsset), BeforeSave(&'a SceneAsset), Document(&'a Path) }

#[derive(Serialize, Deserialize)]
pub struct Capture {
    pub rgba: Vec<u8>,
    pub report: FrameCaptureReport,
    ids: HashMap<u64, u64>,
    lines: HashMap<u64, (LineRenderer2D, f32)>,
    document: Option<SceneAsset>,
}

impl Capture {
    pub fn new(rgba: Vec<u8>, report: FrameCaptureReport, world: &mut World, input: Input<'_>) -> Self {
        let mut ids = HashMap::new();
        let mut lines = HashMap::new();
        for (entity, &SceneRecordId(id), line, transform) in world.query::<(Entity, &SceneRecordId, Option<&LineRenderer2D>, Option<&WorldTransform>)>().iter(world) {
            ids.insert(entity.to_bits(), id);
            if let (Some(line), Some(transform)) = (line, transform) {
                lines.insert(id, (line.clone(), transform.translation().z));
            }
        }
        let document = match input {
            Input::BeforeSave(scene) => Some(me_scene::format::capture_scene_document(world, &scene.name)),
            _ => None,
        };
        Self { rgba, report, ids, lines, document }
    }
}

pub fn configure_pipeline(world: &mut World) {
    let mut pipeline = world.resource_mut::<me_render::RenderPipelineAsset>();
    pipeline.render_scale = 1.0;
    pipeline.hdr_enabled = false;
    pipeline.anti_aliasing = me_render::AntiAliasingMode::Disabled;
}

pub fn run_if_requested(args: &[OsString], host: &'static str, capture: for<'a> fn(&GpuDeviceHandle, &Path, Input<'a>) -> Result<Capture>, authoring: Option<Authoring>) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let out = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or_else(|| format!("{FLAG} requires an output directory"))?;
        let headless = args.iter().any(|arg| arg == "--nographics");
        let repo = std::env::current_dir().map_err(display)?;
        std::thread::Builder::new().name(format!("line-renderer-2d-{host}")).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&out, &repo, host, headless, capture, authoring)).map_err(display)?
            .join().map_err(|_| "Line Renderer 2D verifier panicked")?
    })())
}

pub type GpuDeviceHandle = std::sync::Arc<GpuDevice>;
type CaptureFn = for<'a> fn(&GpuDeviceHandle, &Path, Input<'a>) -> Result<Capture>;

fn run(out: &Path, repo: &Path, host: &str, headless: bool, capture: CaptureFn, authoring: Option<Authoring>) -> Result {
    fs::create_dir_all(out).map_err(display)?;
    let mut cases = Vec::new();
    write_report(out, host, &cases, "running")?;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result {
        ensure(headless, format!("{FLAG} requires --nographics"))?;
        let project = fixtures::project(repo, out)?;
        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).map_err(display)?;
        let mut driver = Driver { out, host, capture, gpu: &gpu, project: &project, cases: &mut cases, frames: HashMap::new(), document: None };
        for state in fixtures::states() {
            let result = state.scene().and_then(|scene| driver.capture_state(Input::Scene(&scene), &state));
            driver.record(state.id, state.label, result, json!({}))?;
        }
        driver.archive(repo)?;
        if let Some(authoring) = authoring {
            match authoring(out) {
                Ok(evidence) if !evidence.is_empty() => {
                    for (index, mut state) in evidence.into_iter().enumerate() {
                        let label = state["label"].as_str().map(str::to_owned).unwrap_or_else(|| format!("authoring-{index:02}"));
                        let label = state["tag"].as_str().map_or(label.clone(), |tag| format!("{tag}-{label}"));
                        let mut passed = state["passed"] == true;
                        let size = match state["scene_png"].as_str() {
                            Some(path) => match image::image_dimensions(out.join(path)) {
                                Ok((width, height)) => json!([width, height]),
                                Err(error) => {
                                    passed = false;
                                    state["png_error"] = json!(error.to_string());
                                    Value::Null
                                }
                            },
                            None => Value::Null,
                        };
                        if let Some(object) = state.as_object_mut() {
                            object.insert("id".into(), json!("LR-05"));
                            object.insert("state".into(), json!(label));
                            object.insert("passed".into(), json!(passed));
                            object.insert("target".into(), json!("Scene"));
                            object.insert("size".into(), size);
                            object.entry("adapter").or_insert(json!(gpu.caps.adapter_name));
                            object.entry("backend").or_insert(json!(format!("{:?}", gpu.caps.backend)));
                        } else {
                            state = json!({"id":"LR-05","state":label,"passed":false,"error":"author evidence is not an object"});
                        }
                        driver.cases.push(state);
                    }
                    write_report(out, host, driver.cases, "running")?;
                }
                Ok(_) => driver.record("LR-05", "authoring", Err("authoring verifier returned no evidence".into()), json!({}))?,
                Err(error) => driver.record("LR-05", "authoring", Err(error), json!({}))?,
            }
        }
        Ok(())
    })).unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|msg| (*msg).into())).unwrap_or_else(|| "unknown verifier panic".into())));
    if let Err(error) = result {
        cases.push(json!({"id":"suite","state":"execution","passed":false,"error":error}));
    }
    let failures: Vec<_> = cases.iter().filter(|case| case["passed"] != true).map(|case| format!("{}/{}", case["id"].as_str().unwrap_or("?"), case["state"].as_str().unwrap_or("?"))).collect();
    write_report(out, host, &cases, if failures.is_empty() { "passed" } else { "failed" })?;
    ensure(failures.is_empty(), format!("{} failed; see {}", failures.join(", "), out.join("report.json").display()))?;
    println!("Line Renderer 2D {host}: {} states -> {}", cases.len(), out.display());
    Ok(())
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn ensure(passed: bool, message: impl Into<String>) -> Result {
    if passed { Ok(()) } else { Err(message.into()) }
}

fn write_report(out: &Path, host: &str, cases: &[Value], status: &str) -> Result {
    let report = json!({"schema_version": 1, "host": host, "status": status, "size": SIZE, "command": ["--nographics", FLAG, &out.to_string_lossy()], "cases":cases});
    fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).map_err(display)?).map_err(display)
}

struct Driver<'a> {
    out: &'a Path,
    host: &'a str,
    capture: CaptureFn,
    gpu: &'a GpuDeviceHandle,
    project: &'a Path,
    cases: &'a mut Vec<Value>,
    frames: HashMap<&'static str, Vec<u8>>,
    document: Option<SceneAsset>,
}

impl Driver<'_> {
    fn record(&mut self, id: &str, label: &str, result: Result<Value>, metadata: Value) -> Result {
        let case = match result {
            Ok(mut captured) => {
                captured["id"] = json!(id);
                captured["state"] = json!(label);
                captured["archive"] = metadata;
                captured
            }
            Err(error) => json!({"id":id,"state":label,"passed":false,"error":error,"archive":metadata,"adapter":self.gpu.caps.adapter_name,"backend":format!("{:?}", self.gpu.caps.backend),"size":SIZE,"png":null,"probes":[],"draws":[]}),
        };
        self.cases.push(case);
        write_report(self.out, self.host, self.cases, "running")
    }

    fn capture_state(&mut self, input: Input<'_>, state: &fixtures::State) -> Result<Value> {
        let capture = (self.capture)(self.gpu, self.project, input)?;
        let image = format!("{}.{}.png", state.id, state.label);
        let draws = write_image(self.out, &image, &capture)?;
        let mut errors = Vec::new();
        let probes: Vec<_> = state.probes.iter().map(|&(x, y, min, max)| {
            let offset = ((y * SIZE[0] + x) * 4) as usize;
            let actual: [u8; 4] = capture.rgba[offset..offset + 4].try_into().unwrap();
            let passed = (0..4).all(|c| (min[c]..=max[c]).contains(&actual[c]));
            if !passed { errors.push(format!("pixel ({x},{y}): {actual:?}, expected {min:?}..={max:?}")); }
            json!({"xy":[x,y],"rgba":actual,"min":min,"max":max,"passed":passed})
        }).collect();
        let order: Vec<_> = draws.iter().filter_map(|draw| draw["stable_id"].as_u64()).collect();
        let order: Vec<_> = order.into_iter().fold(Vec::new(), |mut order, id| {
            if order.last() != Some(&id) { order.push(id); }
            order
        });
        if !state.label.starts_with("legacy-") && order != state.order { errors.push(format!("WorldStream order {order:?}, expected {:?}", state.order)); }
        let line_draws: Vec<_> = draws.iter().filter(|draw| draw["kind"] == "LineRenderer2D").collect();
        let line_primitives: u64 = line_draws.iter().filter_map(|draw| draw["primitive_count"].as_u64()).sum();
        if state.triangles == 0 && !line_draws.is_empty() { errors.push("expected zero LineRenderer2D draws".into()); }
        if line_primitives != state.triangles { errors.push(format!("submitted line primitives {line_primitives}, expected {}", state.triangles)); }
        if state.line.is_some() && draws.iter().any(|draw| draw["stable_id"] == fixtures::LINE && draw["kind"] != "LineRenderer2D") {
            errors.push("line entity was submitted with another draw kind".into());
        }
        if matches!(state.label, "in-group" | "out-of-group") {
            let grouped = line_draws.iter().all(|draw| draw["sort_path"][0]["kind"] == "Group" && draw["sort_path"][0]["stable_id"] == 2);
            if grouped != (state.label == "in-group") {
                errors.push("submitted line sort path does not match group membership".into());
            }
        }
        let observed = capture.lines.get(&fixtures::LINE);
        if capture.lines.len() != usize::from(state.line.is_some()) || observed.map(|(line, _)| line) != state.line.as_ref() {
            errors.push("live line component differs from fixture fields or point order".into());
        }
        if let Some((_, z)) = observed && (*z - state.line_z).abs() > 0.00001 {
            errors.push(format!("line world Z {z}, expected {}", state.line_z));
        }
        let geometry = match observed.and_then(|(line, _)| line.geometry().ok()) {
            Some(geometry) => {
                let finite_nonzero = geometry.triangles.iter().all(|&[a, b, c]| [a, b, c].iter().all(|p| p.is_finite()) && (b - a).as_dvec2().perp_dot((c - a).as_dvec2()).abs() > 0.0);
                let bevels: Vec<_> = geometry.beveled_joins.iter().map(|join| {
                    let point = observed.unwrap().0.points[join.author_index];
                    let max_distance = join.vertices.iter().map(|v| (v.x - point[0]).hypot(v.y - point[1])).fold(0.0_f32, f32::max);
                    json!({"author_index":join.author_index,"vertices":join.vertices.map(|vertex| vertex.to_array()),"max_distance":max_distance})
                }).collect();
                if !finite_nonzero { errors.push("line geometry contains non-finite or zero-area triangles".into()); }
                if state.label == "bevel" && (bevels.len() != 1 || bevels[0]["author_index"] != 1 || bevels[0]["max_distance"].as_f64().is_none_or(|distance| distance > 0.50001)) {
                    errors.push("acute join at author index 1 must be beveled within 0.50001 world units".into());
                }
                if let Some(expected) = state.edges && geometry.edge_count != expected {
                    errors.push(format!("stroke has {} edges, expected {expected}", geometry.edge_count));
                }
                json!({"edge_count":geometry.edge_count,"triangle_count":geometry.triangles.len(),"finite_nonzero":finite_nonzero,"bevels":bevels})
            }
            None => {
                if observed.is_some() { errors.push("live line geometry could not be evaluated".into()); }
                Value::Null
            }
        };
        if let Some(reference) = state.same_as && self.frames.get(reference) != Some(&capture.rgba) {
            errors.push(format!("RGBA8 does not match {reference}"));
        }
        let rgba8_blake3 = blake3::hash(&capture.rgba).to_hex().to_string();
        if let Some(document) = capture.document { self.document = Some(document); }
        if matches!(state.label, "open" | "closed" | "before-transform" | "before-save" | "legacy-ron") {
            self.frames.insert(state.label, capture.rgba);
        }
        Ok(json!({"passed":errors.is_empty(),"errors":errors,"adapter":capture.report.adapter_name,"backend":capture.report.backend,
            "size":capture.report.target_size,"format":capture.report.target_format,"target":"Game","png":image,"rgba8_blake3":rgba8_blake3,"probes":probes,"draws":draws,
            "line_entity_count":capture.lines.len(),"line_draw_count":line_draws.len(),"line_primitive_count":line_primitives,
            "line":observed,"geometry":geometry,"same_as":state.same_as}))
    }

    fn archive(&mut self, repo: &Path) -> Result {
        let before = fixtures::archived("before-transform", false, None);
        let transformed = fixtures::archived("before-save", true, Some("before-transform"));
        for state in [&before, &transformed] {
            let captured = state.scene().and_then(|scene| {
                let input = if state.label == "before-save" { Input::BeforeSave(&scene) } else { Input::Scene(&scene) };
                self.capture_state(input, state)
            });
            self.record(state.id, state.label, captured, json!({}))?;
        }
        let archive = self.out.join("archive");
        let ron = archive.join("line.mscene.ron");
        let bin = archive.join("line.mscene.bin");
        let scene = self.document.take();
        for (label, path, relative, binary) in [("reopened", &ron, "archive/line.mscene.ron", false), ("binary-loaded", &bin, "archive/line.mscene.bin", true)] {
            let state = fixtures::archived(label, true, Some("before-save"));
            let result = (|| {
                let scene = scene.as_ref().ok_or("before-save Game capture did not produce a document")?;
                fs::create_dir_all(&archive).map_err(display)?;
                let decoded = if binary {
                    save_scene_bin(path, scene).map_err(display)?;
                    load_scene_bin(path)
                } else {
                    save_scene_ron(path, scene).map_err(display)?;
                    load_scene_ron(path)
                }.map_err(display)?;
                ensure(decoded == *scene, "saved and decoded archive fields differ")?;
                self.capture_state(Input::Document(path), &state)
            })();
            self.record("LR-06", label, result, json!({"path":relative}))?;
        }
        self.legacy(repo)
    }

    fn legacy(&mut self, repo: &Path) -> Result {
        let mut script_assets = Vec::new();
        for relative in [LEGACY_SCRIPT, &format!("{LEGACY_SCRIPT}.meta")] {
            // Preserve the original project-relative path and GUID from DD-06.
            let source = repo.join(relative);
            let target = self.project.join(relative);
            fs::create_dir_all(target.parent().unwrap()).map_err(display)?;
            let bytes = fs::read(source).map_err(display)?;
            fs::write(target, &bytes).map_err(display)?;
            script_assets.push(json!({"path":relative,"blake3":blake3::hash(&bytes).to_hex().to_string()}));
        }
        // Both the archive implementation parent and the mainline integration parent use schema 61.
        let matrix = [
            ("legacy-ron", LEGACY_RON, "legacy-v61.mscene.ron", None, "c0b81fd860e691d9d4039abf966fc3939971ca1b461d6b5e4fb6a79fbc603226"),
            ("legacy-v61", LEGACY_BIN, "legacy-v61.mscene.bin", Some(61), "5bacb3f431600af60121705f90148d28386f9d8287ce26914c1f4c362f7a9bc0"),
        ];
        let expected = load_scene_ron(&repo.join(LEGACY_RON)).map_err(display);
        let originals = fs::read_to_string(repo.join(LEGACY_RON)).map_err(display)
            .and_then(|raw| ron::from_str::<SceneAsset>(&raw).map_err(display));
        for (label, path, filename, version, fingerprint) in matrix {
            let relative = format!("scenes/{filename}");
            let mut metadata = json!({"path":path,"reference_ron":LEGACY_RON,"binary_version":version,"staged_document":relative,
                "source_commit":"6bf8a3eece9a5ed891de11951177e576213c6b72","source_case":"DD-06",
                "pre_line_commit":"2bcf5b9285101ab5b59ba96d8b920efe8ec6123c","pre_line_schema":61,"script_assets":script_assets});
            let result = (|| {
                let bytes = fs::read(repo.join(path)).map_err(display)?;
                let actual = blake3::hash(&bytes).to_hex();
                metadata["blake3"] = json!(actual.as_str());
                ensure(actual.as_str() == fingerprint, "legacy archive fingerprint does not match the original DD-06 input")?;
                let file = self.project.join(&relative);
                fs::create_dir_all(file.parent().unwrap()).map_err(display)?;
                fs::write(&file, bytes.as_slice()).map_err(display)?;
                let scene = if let Some(version) = version {
                    ensure(bytes.starts_with(format!("MSCENE{version}").as_bytes()), "legacy archive magic does not match")?;
                    load_scene_bin(&file).map_err(display)?
                } else {
                    load_scene_ron(&file).map_err(display)?
                };
                let originals = originals.as_ref().map_err(Clone::clone)?;
                ensure(originals.schema_version == 61 && scene.entities == originals.entities, "legacy scene differs from its original RON records")?;
                ensure(&scene == expected.as_ref().map_err(Clone::clone)?, "legacy documents restore different scene data")?;
                metadata["original_records_equal"] = json!(true);
                metadata["record_ids"] = json!(scene.entities.iter().map(|row| row.stable_id).collect::<Vec<_>>());
                ensure(scene.entities.iter().all(|row| row.line_renderer_2d.is_none()), "legacy scene gained a persisted line")?;
                let mut state = fixtures::State::legacy();
                state.label = label;
                state.same_as = version.map(|_| "legacy-ron");
                self.capture_state(Input::Document(&file), &state)
            })();
            self.record("LR-06", label, result, metadata)?;
        }
        Ok(())
    }
}

fn write_image(out: &Path, name: &str, capture: &Capture) -> Result<Vec<Value>> {
    ensure(capture.rgba.len() == (SIZE[0] * SIZE[1] * 4) as usize && capture.report.target_size == SIZE, "unexpected RGBA8 frame size")?;
    ensure(capture.report.target_format == "Rgba8UnormSrgb", format!("unexpected sRGB target format {}", capture.report.target_format))?;
    image::save_buffer_with_format(out.join(name), &capture.rgba, SIZE[0], SIZE[1], image::ColorType::Rgba8, image::ImageFormat::Png).map_err(display)?;
    let mut draws = Vec::new();
    for event in capture.report.events.iter().filter(|event| event.stage_tag == "world_sprite_batch") {
        for span in &event.quad_sources {
            let stable_id = capture.ids.get(&span.entity_bits).ok_or_else(|| format!("draw source {} has no stable scene ID", span.entity_bits))?;
            let sort_path = span.world_sort_path.iter().map(|step| {
                let stable_id = capture.ids.get(&step.entity_bits).ok_or_else(|| format!("sort source {} has no stable scene ID", step.entity_bits))?;
                Ok(json!({"stable_id":stable_id,"kind":step.kind,"key":step.key}))
            }).collect::<Result<Vec<_>>>()?;
            let kind = sort_path.last().map(|step| step["kind"].clone()).unwrap_or_else(|| json!(span.kind));
            draws.push(json!({"stable_id":stable_id,"kind":kind,"event_id":event.event_id,"submit_index":event.submit_index,
                "range":span.instances,"primitive_unit":if event.state.topology.as_deref() == Some("TriangleList") { "triangle" } else { "quad" },"primitive_count":span.instances.1.checked_sub(span.instances.0).ok_or("invalid WorldStream primitive range")?,"sort_path":sort_path}));
        }
    }
    Ok(draws)
}
