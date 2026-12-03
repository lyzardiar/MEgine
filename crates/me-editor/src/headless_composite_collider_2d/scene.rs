//! CO-03 through CO-06 offscreen evidence from the production Scene and its Edit publication.

mod cases;

use super::{Editor, INSPECTOR_WIDTH, Result, SIZE, message, require, sha256, write_json};
use super::input::{Probe, clipped_rect, node_rect, rect_json, scene_strokes};
use super::runtime::{Fixture, sample::publication};
use crate::physics_2d::composite::{SOURCE_REASON, SOURCE_STATUS};
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, SceneRecordId};
use me_physics::{PhysicsWorld2D, QueryFilter2D};
use me_scene::scene_record_id;
use me_ui::{UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

const GROUP: u64 = 100;
const MAIN: [u32; 2] = [1280, 720];
const MAIN_INSPECTOR: f32 = 320.0;
const EPS: f32 = 1e-4;

pub(super) fn verify(output: &Path, capture: bool, args: &[String]) -> Result {
    let scene = output.join("scene");
    let project = scene.join("project");
    let executable = std::env::current_exe().map_err(message)?;
    let executable_sha256 = hash(&executable)?;
    let mut cases = Vec::new();
    let mut fixtures = HashMap::new();
    let setup = (|| -> Result {
        fs::create_dir(&scene).map_err(message)?;
        fs::create_dir_all(project.join("assets")).map_err(message)?;
        for (size, width, checks) in [(MAIN, MAIN_INSPECTOR, cases::MAIN_CASES), (SIZE, INSPECTOR_WIDTH, cases::NARROW_CASES)] {
            let editor = Editor::new(&project, &scene, size, capture)?;
            let mut probe = SceneProbe { probe: Probe::with_layout(editor, capture, size[0], width), capture, size, width, project: &project, output: &scene,
                fixtures: &mut fixtures, fixture: String::new(), frames: Vec::new(), previous: Vec::new() };
            for &(id, run) in checks {
                let result = run(&mut probe);
                cases.push(json!({"id": id, "passed": result.is_ok(), "error": result.err(), "frames": std::mem::take(&mut probe.frames)}));
            }
        }
        Ok(())
    })();
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed + usize::from(setup.is_err());
    let report = output.join("editor-scene-receipt.json");
    write_json(&report, &json!({"schema_version": 1, "host": "editor", "debug_assertions": cfg!(debug_assertions), "capture": capture,
        "exit_code": u8::from(failed != 0), "passed": passed, "failed": failed, "cases": cases, "setup_error": setup.err(),
        "fixture_sha256": fixtures, "executable": {"path": executable, "sha256": executable_sha256}, "repro": {"executable": executable, "args": args}}))?;
    for case in &cases {
        if let Some(error) = case["error"].as_str() { eprintln!("Composite Scene {}: {error}", case["id"]); }
    }
    println!("Composite Collider 2D Scene: {passed} passed, {failed} failed; {}", report.display());
    require(failed == 0, || format!("see {}", report.display()))
}

fn hash(path: &Path) -> Result<String> { sha256(fs::File::open(path).map_err(message)?) }

type HandleCheck = Box<dyn FnOnce(&PhysicsWorld2D) -> Value>;
type Point<'a> = (Vec2, &'a [u64]);

struct SceneProbe<'a> {
    probe: Probe,
    capture: bool,
    size: [u32; 2],
    width: f32,
    project: &'a Path,
    output: &'a Path,
    fixtures: &'a mut HashMap<String, Value>,
    fixture: String,
    frames: Vec<Value>,
    previous: Vec<HandleCheck>,
}

#[derive(Default)]
struct Expected<'a> {
    rings: [usize; 2],
    strokes: &'a [&'a str],
    labels: &'a [&'a str],
    boundary_labels: &'a [&'a str],
    shared_ring_vertex: Option<Vec2>,
    points: &'a [Point<'a>],
    rays: &'a [Ray],
    reason: Option<&'a str>,
    source: Option<SourceInspector<'a>>,
    grayscale: bool,
}

#[derive(Clone, Copy)]
struct SourceInspector<'a> {
    id: u64,
    status: &'a str,
    reason: Option<(&'a str, &'a str)>,
}

impl SourceInspector<'_> {
    fn evidence(self, labels: &[Value], selected: Option<u64>, members: &[Value], scroll: f32) -> Value {
        let status = inspector_text(labels, SOURCE_STATUS, Some(self.status), 1);
        let reason = inspector_text(labels, SOURCE_REASON, self.reason.map(|(text, _)| text), usize::from(self.reason.is_some()));
        let member = members.iter().find(|row| row["stable_id"] == self.id);
        let binding_passed = selected == Some(self.id) && member.is_some_and(|row| row["binding"]["stable_id"] == GROUP
            && match self.reason {
                Some((_, issue)) => row["status"] == "Fallback" && row["issue"]["kind"] == issue && row["independent_registered"] == true,
                None => row["status"] == "Consumed" && row["group_stable_id"] == GROUP && row["issue"].is_null() && row["independent_registered"] == false,
            });
        json!({"source_stable_id": self.id, "scroll_offset": scroll, "binding_passed": binding_passed,
            "passed": binding_passed && scroll > 0.0 && status["passed"] == true && reason["passed"] == true, "status": status, "reason": reason})
    }
}

struct Ray {
    origin: Vec2,
    direction: Vec2,
    max_toi: f32,
    solid: bool,
    expected: Option<(u64, f32, Vec2)>,
}

impl Ray {
    fn new(origin: Vec2, direction: Vec2, max_toi: f32, expected: Option<(u64, f32, Vec2)>) -> Self {
        Self { origin, direction, max_toi, solid: true, expected }
    }

    fn shot(&self, physics: &PhysicsWorld2D, ids: &HashMap<Entity, u64>) -> (Value, bool) {
        let hits = physics.raycast_all(self.origin, self.direction, self.max_toi, self.solid, solids());
        let valid = match (self.expected, hits.as_slice()) {
            (None, []) => true,
            (Some((owner, toi, normal)), [hit]) => ids.get(&hit.entity) == Some(&owner) && (hit.toi - toi).abs() <= EPS
                && hit.point.distance(self.origin + self.direction * toi) <= EPS && hit.normal.dot(normal) >= 0.99 && !hit.is_sensor,
            _ => false,
        };
        let actual: Vec<_> = hits.iter().map(|hit| json!({"stable_id": ids.get(&hit.entity), "toi": hit.toi, "point": hit.point.to_array(),
            "normal": hit.normal.to_array(), "is_sensor": hit.is_sensor})).collect();
        (json!({"origin": self.origin.to_array(), "direction": self.direction.to_array(), "max_toi": self.max_toi, "solid": self.solid,
            "hits": actual, "passed": valid}), valid)
    }
}

fn solids() -> QueryFilter2D { QueryFilter2D { include_sensors: false, ..QueryFilter2D::default() } }

impl SceneProbe<'_> {
    fn open(&mut self, fixture: Fixture, target: Vec2, distance: f32) -> Result {
        self.previous.clear();
        self.probe.steps.clear();
        let path = fixture.write(self.project)?;
        let relative = path.strip_prefix(self.output).map_err(message)?;
        self.fixtures.insert(fixture.name.clone(), json!({"path": relative, "sha256": hash(&path)?}));
        self.fixture = fixture.name;
        self.probe.open(&path)?;
        self.camera(target, distance);
        self.probe.select(GROUP)
    }

    fn camera(&mut self, target: Vec2, distance: f32) {
        self.probe.editor.state.cam_target = Vec3::new(target.x, target.y, 0.);
        self.probe.editor.state.cam_distance = distance;
    }

    fn zoom_out(&mut self) -> Result {
        let editor = &mut self.probe.editor;
        let viewport = node_rect(&editor.tree(), "scene_view")?;
        editor.move_to([viewport.x + viewport.width * 0.5, viewport.y + viewport.height * 0.5]);
        let old = editor.state.cam_distance;
        editor.wheel(-1.0);
        let new = editor.state.cam_distance;
        self.probe.steps.push(json!({"input": "scene-wheel", "lines": -1, "distance_before": old, "distance_after": new}));
        require(new > old, || "Scene did not zoom out by one wheel step".into())
    }

    fn retire(&mut self, owner: u64) -> Result {
        let entity = self.probe.entity(owner)?;
        let physics = crate::composite_scene::frame(&self.probe.editor.app, &self.probe.editor.state).ok_or("missing Edit publication before handle transition")?;
        let handles: Vec<_> = physics.collider_handles(entity).collect();
        require(!handles.is_empty() && handles.iter().all(|&h| physics.collider_handle_is_live(h) && physics.collider_entity(h) == Some(entity)),
            || format!("#{owner} did not own live handles before transition"))?;
        let previous_publication = physics.composite_publication();
        let previous_generation = physics.composite_snapshot(entity).map(|group| group.generation);
        self.previous.push(Box::new(move |physics| {
            let current: Vec<_> = physics.collider_handles(entity).collect();
            let previous: Vec<_> = handles.into_iter().map(|handle| {
                let (index, generation) = handle.into_raw_parts();
                json!({"index": index, "generation": generation, "live": physics.collider_handle_is_live(handle),
                    "reverse_resolves": physics.collider_entity(handle).is_some(), "owner_still_lists_handle": current.contains(&handle)})
            }).collect();
            let retired = previous.iter().all(|h| h["live"] == false && h["reverse_resolves"] == false && h["owner_still_lists_handle"] == false);
            json!({"owner_stable_id": owner, "previous_publication": previous_publication, "previous_generation": previous_generation, "previous": previous,
                "current_count": current.len(), "retired": retired && physics.composite_publication() > previous_publication})
        }));
        Ok(())
    }

    fn frame(&mut self, id: &str, expected: &Expected<'_>) -> Result {
        let editor = &mut self.probe.editor;
        // Building the UI publishes exactly the preview used by both panels. Keep this tree for painting.
        let tree = editor.tree();
        let scene = node_rect(&tree, "scene_view")?;
        let inspector = node_rect(&tree, "InspectorBody")?;
        let state = &editor.state;
        let viewport_2d = state.scene_is_2d && !state.scene_is_iso && !state.is_playing;
        let camera = json!({"projection": "orthographic_2d", "target": state.cam_target.to_array(), "distance": state.cam_distance});
        let window_selected = state.selected.and_then(|entity| scene_record_id(&editor.app.world, entity));
        let ids: HashMap<_, _> = editor.app.world.query::<(Entity, &SceneRecordId)>().iter(&editor.app.world).map(|(entity, id)| (entity, id.0)).collect();
        let physics = crate::composite_scene::frame(&editor.app, state).ok_or("missing Edit publication for Scene frame")?;
        let group = ids.iter().find_map(|(&entity, &id)| (id == GROUP).then_some(entity));
        let (groups, members) = publication(&editor.app.world, &physics, &ids, group.as_slice());
        let sequence = physics.composite_publication();
        let snapshot = group.and_then(|entity| physics.composite_snapshot(entity));
        let live_group_handles = snapshot.is_none_or(|snapshot| !snapshot.handles.is_empty()
            && snapshot.handles.iter().all(|&h| physics.collider_handle_is_live(h) && physics.collider_entity(h) == group));
        let generation = snapshot.map(|group| group.generation);
        let holes = snapshot.into_iter().flat_map(|group| &group.rings).filter(|ring| ring.is_hole).count();
        let rings = [snapshot.map_or(0, |group| group.rings.len()) - holes, holes];
        let shared_vertex = expected.shared_ring_vertex.map(|point| {
            let matching = snapshot.into_iter().flat_map(|group| &group.rings).filter(|ring| !ring.is_hole && ring.vertices.iter()
                .any(|&vertex| point.distance(Vec2::from_array(vertex)) <= EPS)).count();
            json!({"point": point.to_array(), "outer_rings": matching, "passed": matching == expected.rings[0]})
        });
        let handles = std::mem::take(&mut self.previous).into_iter().map(|check| check(&physics)).collect::<Vec<_>>();
        let mut queries_passed = true;
        let points: Vec<_> = expected.points.iter().map(|&(point, owners)| {
            let hits: Vec<_> = physics.intersect_point(point, solids()).into_iter().map(|e| ids.get(&e).copied()).collect();
            let valid = hits.iter().copied().eq(owners.iter().copied().map(Some));
            queries_passed &= valid;
            json!({"point": point.to_array(), "hits": hits, "passed": valid})
        }).collect();
        let rays: Vec<_> = expected.rays.iter().map(|ray| {
            let (row, valid) = ray.shot(&physics, &ids);
            queries_passed &= valid;
            row
        }).collect();
        drop(physics);
        let strokes = scene_strokes(&tree);
        let (labels, inspector_labels) = frame_labels(&tree);
        let build_error = groups.first().and_then(|group| group["issue"]["detail"].as_str());
        let reason = expected.reason.map(|prefix| inspector_text(&inspector_labels, prefix, build_error, 2));
        let source = expected.source.map(|source| source.evidence(&inspector_labels, window_selected, &members, state.insp_scroll));
        let mut row = json!({"id": id, "fixture": self.fixture, "viewport": self.size, "scene_rect": rect_json(scene), "inspector_rect": rect_json(inspector),
            "camera": camera, "grayscale": expected.grayscale, "selected_stable_id": window_selected, "group_stable_id": GROUP,
            "publication_kind": "edit_preview", "publication": sequence, "generation": generation, "groups": groups, "members": members, "rings": rings,
            "shared_ring_vertex": shared_vertex, "scene_strokes": strokes,
            "scene_labels": labels, "inspector_labels": inspector_labels, "wrap": reason, "source_inspector": source, "points": points, "rays": rays, "retired_handles": handles,
            "query_filter": "solids", "input": std::mem::take(&mut self.probe.steps)});
        let result = (|| {
            if self.capture {
                let filename = format!("{id}.png");
                editor.capture_tree_with_grayscale(&tree, &filename, expected.grayscale)?;
                row["frame"] = json!(PathBuf::from("scene").join(&filename));
                row["frame_sha256"] = json!(hash(&self.output.join(filename))?);
                require(crate::composite_scene::frame(&editor.app, &editor.state).is_some_and(|frame| frame.composite_publication() == sequence),
                    || "Scene publication changed during frame capture".into())?;
            }
            require(viewport_2d && (inspector.width - self.width).abs() < 0.01, || format!("expected 2D viewport and {}px Inspector, got {inspector:?}", self.width))?;
            require(rings == expected.rings, || format!("expected rings {:?}, got {rings:?}", expected.rings))?;
            require(shared_vertex.is_none_or(|row| row["passed"] == true), || "outer rings are missing the specified contact vertex".into())?;
            require(queries_passed, || "point or ray ownership, TOI or normal mismatch".into())?;
            require(live_group_handles, || "published group has missing or incorrectly owned collider handles".into())?;
            require(handles.iter().all(|row| row["retired"] == true), || "an old collider handle still resolves".into())?;
            require(strokes.len() == expected.strokes.len() && expected.strokes.iter().all(|stroke| strokes.contains_key(*stroke)),
                || format!("expected Scene strokes {:?}, got {strokes:?}", expected.strokes))?;
            require(expected.labels.iter().all(|label| labels.iter().any(|row| row["text"] == *label && row["clip"].is_array())),
                || format!("Scene is missing a visible label from {:?}", expected.labels))?;
            require(expected.boundary_labels.iter().all(|label| labels.iter().any(|row| row["text"] == *label && row["clip"].is_array()
                && row["parent"].as_str().is_some_and(|parent| parent.starts_with("scene_view::composite_label::")))),
                || format!("Scene is missing a visible boundary label from {:?}", expected.boundary_labels))?;
            require(source.as_ref().is_none_or(|row| row["passed"] == true), || format!("source Inspector binding, status or reason mismatch: {source:?}"))?;
            require(reason.is_none_or(|row| row["passed"] == true), || "long reason does not wrap into visible inert Inspector lines".into())
        })();
        row["passed"] = json!(result.is_ok());
        row["error"] = json!(result.as_ref().err());
        self.frames.push(row);
        result.map_err(|error| format!("{id}: {error}"))
    }
}

fn frame_labels(tree: &UiTree) -> (Vec<Value>, Vec<Value>) {
    let mut scene = Vec::new();
    let mut inspector = Vec::new();
    for (id, node) in tree.iter() {
        let WidgetKind::Label { text, .. } = &node.kind else { continue };
        let target = if node.name == "scene_view::composite_text" { &mut scene }
            else if node.name.starts_with("P2Composite") { &mut inspector }
            else { continue };
        let rect = rect_json(node.computed_rect);
        let clip = clipped_rect(tree, id).map(rect_json);
        let parent = node.parent.and_then(|id| tree.get(id)).map(|parent| parent.name.as_str());
        target.push(json!({"id": node.name, "parent": parent, "text": text, "rect": rect, "clip": clip, "pointer_transparent": node.style.hit_test_transparent}));
    }
    (scene, inspector)
}

fn inspector_text(labels: &[Value], prefix: &str, expected: Option<&str>, min_lines: usize) -> Value {
    let display = format!("{prefix}::display");
    let mut lines: Vec<_> = labels.iter().filter(|row| row["parent"] == display).collect();
    lines.sort_by(|a, b| a["rect"][1].as_f64().unwrap().total_cmp(&b["rect"][1].as_f64().unwrap()));
    let text = lines.iter().filter_map(|row| row["text"].as_str()).collect::<Vec<_>>().join(" ");
    let passed = lines.len() >= min_lines && (if lines.is_empty() { None } else { Some(text.as_str()) }) == expected && lines.iter().all(|row| row["pointer_transparent"] == true
        && row["clip"].as_array().zip(row["rect"].as_array()).is_some_and(|(clip, rect)| clip.iter().zip(rect)
            .all(|(a, b)| (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 0.01)));
    json!({"prefix": prefix, "text": text, "expected": expected, "lines": lines, "passed": passed})
}

#[test]
fn composite_scene_capture() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let output = std::env::var_os("ME_EDITOR_COMPOSITE_SCENE_CAPTURE_DIR").map(PathBuf::from);
        if let Some(output) = &output { fs::create_dir_all(output).unwrap(); }
        verify(output.as_deref().unwrap_or(stage.path()), output.is_some(), &super::repro_args(false, true)).unwrap();
    }).unwrap().join().unwrap();
}
