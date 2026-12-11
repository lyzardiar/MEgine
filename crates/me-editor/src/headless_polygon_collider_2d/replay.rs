use super::{CROSSING, OTHER_ID, POLYGON_ID, U};
use crate::{compositor::EditorCompositor, controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput,
    polygon_vertices::VertexError, state::EditorState, workspace};
use crate::headless_physics_3d::evidence::{Result, require};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_physics::{Collider2D, ColliderShape2D, QueryFilter2D, polygon2d::PolygonError,
    sync_bodies_and_colliders_2d, world2d::{PhysicsRayProbe2D, PhysicsStepSample2D, sample_physics_2d}};
use me_scene::{TransactionLog, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

mod scenarios;
mod snapshot;
mod edge_cases;
pub(crate) use edge_cases::run_edge_author_cases;

pub(super) const CASES: &[(&str, fn(&mut Editor) -> Result)] = &[
    ("PC-03", scenarios::repair),
    ("PC-06.transaction", scenarios::transactions),
    ("PC-06.cancel", scenarios::cancel),
    ("PC-06.handles", scenarios::handles),
    ("PC-06.overlap", scenarios::overlap),
    ("PC-07", scenarios::restore),
];
const EPS: f32 = 1e-4;
const EDIT_VERTICES: &str = snapshot::EDIT_VERTICES;

struct Capture { gpu: Arc<GpuDevice>, target: OffscreenCaptureTarget, compositor: EditorCompositor }

pub(crate) struct Editor {
    pub(crate) app: App,
    pub(crate) state: EditorState,
    pub(crate) input: EditorInputController,
    capture: Option<Capture>,
    output: PathBuf,
    size: [u32; 2],
    inspector_width: Option<f32>,
    cursor: [f32; 2],
    event: Value,
    pub(super) steps: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Author { collider: Collider2D, dirty: bool, undo: usize, redo: usize }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
enum Handle { Vertex(usize), Midpoint(usize) }

#[derive(Clone, Debug, Default, Serialize)]
struct View {
    active: bool,
    captured: bool,
    hovered: Option<Handle>,
    hit: Option<Handle>,
    selected: Option<usize>,
    projected: Vec<(Handle, [f32; 2])>,
    screen_outline: Vec<Option<[f32; 2]>>,
    rejected_outline: Option<Vec<[f32; 2]>>,
    draft: Option<Vec<[f32; 2]>>,
    #[serde(skip)]
    error: Option<VertexError>,
    degenerate: bool,
    text: Vec<String>,
    inspector_text: Vec<String>,
}

struct Observation { author: Author, view: View }

impl Author {
    fn points(&self) -> &[[f32; 2]] {
        match &self.collider.shape {
            ColliderShape2D::Polygon { vertices } | ColliderShape2D::Edge { vertices } => vertices,
            _ => unreachable!("snapshot requires authored vertices"),
        }
    }

    fn expect(&self, points: &[[f32; 2]], dirty: bool, undo: usize, redo: usize) -> Result {
        same_points(self.points(), points)?;
        require(self.dirty == dirty && self.undo == undo && self.redo == redo,
            || format!("expected dirty={dirty} undo={undo} redo={redo}, got dirty={} undo={} redo={}", self.dirty, self.undo, self.redo))
    }
}

fn same_points(actual: &[[f32; 2]], expected: &[[f32; 2]]) -> Result {
    require(actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, b)| Vec2::from_array(*a).distance(Vec2::from_array(*b)) <= EPS),
        || format!("expected ordered points {expected:?}, got {actual:?}"))
}

#[test]
fn polygon_pc03_closing_edge_and_transform_restore() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(capture_pc03_replay).unwrap().join().unwrap();
}

#[cfg(test)]
fn capture_pc03_replay() {
    let capture_dir = std::env::var_os("ME_EDITOR_PC03_CAPTURE_DIR").map(PathBuf::from);
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let output = capture_dir.as_deref().unwrap_or(stage.path());
    let binary_blake3 = capture_dir.as_ref().map(|_| {
        let binary = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
        blake3::Hasher::new().update_reader(binary).unwrap().finalize().to_hex().to_string()
    });
    std::fs::create_dir_all(output).unwrap();
    for (label, size) in [("main", super::MAIN), ("narrow", super::NARROW)] {
        let folder = output.join(label);
        let project = folder.join("project");
        let assets = project.join("assets");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir_all(&assets).unwrap();
        let fixture = super::fixture_ron("crossing", &CROSSING, 1.);
        std::fs::write(assets.join("crossing.mscene.ron"), &fixture).unwrap();
        let mut editor = Editor::new(&project, &folder, size, capture_dir.is_some()).unwrap();
        let result = scenarios::repair(&mut editor);
        if capture_dir.is_some() {
            super::write_json(&folder.join("pc03-receipt.json"), &json!({"size": size, "fixture_blake3": blake3::hash(fixture.as_bytes()).to_hex().as_str(),
                "binary_blake3": binary_blake3, "result": result, "steps": editor.steps})).unwrap();
        }
        result.unwrap_or_else(|error| panic!("{label}: {error}"));
    }
}

impl Editor {
    pub(crate) fn new(project: &Path, output: &Path, size: [u32; 2], capture: bool) -> Result<Self> {
        let mut state = EditorState::for_project(project.to_path_buf(), project.join("assets"));
        state.show_activity_bar = false;
        state.show_grid = false;
        state.game_maximize_on_play = false;
        let mut app = crate::build_editor_app(true);
        let capture = if capture {
            let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
            let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
            let compositor = EditorCompositor::new(gpu.clone(), target.format);
            app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
            Some(Capture { gpu, target, compositor })
        } else { None };
        let mut editor = Self { app, state, input: EditorInputController::default(), capture,
            output: output.to_path_buf(), size, inspector_width: None, cursor: [0.; 2], event: Value::Null, steps: Vec::new() };
        editor.layout();
        Ok(editor)
    }

    fn layout(&mut self) {
        let tabs = |id, title| DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 };
        let split = |ratio, first, second| DockNode::Split { axis: SplitAxis::Horizontal, ratio, first: Box::new(first), second: Box::new(second) };
        let width = self.size[0] as f32;
        let [hierarchy, inspector] = if self.size[0] < 1000 { [150., 210.] } else { [190., 330.] };
        let (outer, inner) = if let Some(inspector) = self.inspector_width {
            let split_px = crate::dock_host::DOCK_SPLIT_PX;
            let outer_span = width - split_px;
            let inner_span = outer_span - hierarchy - split_px;
            // Dock floors the first pane, so target the middle of the desired pixel.
            ((hierarchy + 0.5) / outer_span, (inner_span - inspector + 0.5) / inner_span)
        } else { (hierarchy / width, 1. - inspector / (width - hierarchy)) };
        self.state.dock.main = split(outer, tabs("hierarchy", "Hierarchy"), split(inner, tabs("scene_view", "Scene"), tabs("inspector", "Inspector")));
        self.state.dock.maximized = None;
    }

    pub(crate) fn set_inspector_width(&mut self, width: f32) {
        self.inspector_width = Some(width);
        self.layout();
    }

    fn scene_path(&self, name: &str) -> PathBuf { self.state.project_root.join("assets").join(format!("{name}.mscene.ron")) }

    fn open(&mut self, name: &str) -> Result {
        let path = self.scene_path(name);
        self.open_path(&path)?;
        self.event = json!({"kind": "open", "scene": name});
        Ok(())
    }

    pub(crate) fn open_path(&mut self, path: &Path) -> Result {
        self.state.open_scene_document(path, &mut self.app)?;
        require(self.state.active_scene_path.as_deref() == Some(path), || format!("Open did not activate {}", path.display()))
    }

    fn fresh(&mut self, name: &str) -> Result {
        self.open(name)?;
        self.layout();
        self.state.frame_2d_scene();
        self.state.rect_tool = false;
        self.state.cam_target = Vec3::new(2., 2., 0.);
        self.state.cam_distance = 10.;
        self.select(POLYGON_ID)?;
        self.event = json!({"kind": "open_and_select", "scene": name, "selection": self.event});
        Ok(())
    }

    pub(crate) fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = &mut self.app.world;
        world.query::<Entity>().iter(world).find(|&e| scene_record_id(world, e) == Some(id)).ok_or_else(|| format!("missing stable entity {id}"))
    }

    fn select(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.click(&format!("EntityRow_{}", entity.to_bits()))?;
        require(self.state.selected == Some(entity), || format!("Hierarchy did not select stable entity {id}"))
    }

    pub(crate) fn tree(&mut self) -> UiTree {
        workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0] as f32, self.size[1] as f32)
    }

    pub(crate) fn click(&mut self, id: &str) -> Result {
        let tree = self.tree();
        let rect = workspace::find_rect(&tree, id).ok_or_else(|| format!("missing UI control {id}"))?;
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        let hit = hover_name(&tree, x, y);
        require(hit == id, || format!("control {id} hit {hit:?} at ({x:.1}, {y:.1})"))?;
        self.move_to([x, y]);
        self.edge(ElementState::Pressed);
        self.edge(ElementState::Released);
        self.event = json!({"kind": "click", "control": id, "screen": [x, y]});
        Ok(())
    }

    pub(crate) fn move_to(&mut self, [x, y]: [f32; 2]) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        self.cursor = [x, y];
        self.event = json!({"kind": "move", "screen": self.cursor});
    }

    pub(crate) fn edge(&mut self, edge: ElementState) {
        let tree = self.tree();
        let renderer = self.capture.as_mut().map(|capture| &mut capture.compositor.scene_renderer);
        self.input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, renderer);
        self.state.flush_game_input(&mut self.app);
        self.event = json!({"kind": if edge.is_pressed() { "press" } else { "release" }, "button": "left", "screen": self.cursor});
    }

    pub(crate) fn key(&mut self, code: KeyCode, mods: ModifiersState) {
        self.input.modifiers = mods;
        for pressed in [true, false] {
            let renderer = self.capture.as_mut().map(|capture| &mut capture.compositor.scene_renderer);
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, renderer);
        }
        self.input.modifiers = ModifiersState::empty();
        self.event = json!({"kind": "keys", "key": format!("{code:?}"), "modifiers": format!("{mods:?}")});
    }

    pub(crate) fn text(&mut self, text: &str) { self.input.handle_ime_commit(text, &mut self.state); }

    pub(crate) fn wheel(&mut self, lines: f32) {
        let tree = self.tree();
        crate::controls_ctx::route_wheel_scroll(self.cursor, MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut self.state, &mut self.app);
    }

    pub(crate) fn blur(&mut self) {
        self.input.handle_window_focus_lost(&mut self.state, &mut self.app);
        self.event = json!({"kind": "window_focus_lost"});
    }

    fn save(&mut self) { self.key(KeyCode::KeyS, ModifiersState::CONTROL); }

    pub(crate) fn project(&mut self, [x, y]: [f32; 2]) -> Result<[f32; 2]> {
        let viewport = self.scene_rect()?;
        let camera = self.state.build_scene_camera((viewport.width / viewport.height.max(1.)).max(0.25));
        let clip = camera.proj * camera.view * Vec3::new(x, y, 0.).extend(1.);
        Ok([viewport.x + (1. + clip.x / clip.w) * viewport.width * 0.5, viewport.y + (1. - clip.y / clip.w) * viewport.height * 0.5])
    }

    fn scene_rect(&mut self) -> Result<UiRect> {
        workspace::find_rect(&self.tree(), "scene_view").ok_or_else(|| "Scene viewport is missing from the laid-out tree".into())
    }

    fn hover_handle(&mut self, handle: Handle, local: [f32; 2]) -> Result {
        let view = self.view();
        let point = view.projected.iter().find_map(|&(id, p)| (id == handle).then_some(p)).ok_or_else(|| format!("missing projected {handle:?}"))?;
        let expected = self.project(local)?;
        require(Vec2::from_array(point).distance(Vec2::from_array(expected)) <= 0.05,
            || format!("{handle:?} projected {point:?}, expected {expected:?}"))?;
        self.move_to(point);
        Ok(())
    }

    fn move_local(&mut self, local: [f32; 2]) -> Result {
        let point = self.project(local)?;
        self.move_to(point);
        self.event["target_local"] = json!(local);
        Ok(())
    }

    fn author(&mut self) -> Result<Author> {
        let e = self.entity(POLYGON_ID)?;
        let collider = self.app.world.get::<Collider2D>(e).filter(|collider| matches!(collider.shape, ColliderShape2D::Polygon { .. } | ColliderShape2D::Edge { .. })).ok_or("missing authored vertices")?.clone();
        let log = self.app.world.resource::<TransactionLog>();
        Ok(Author { collider, dirty: self.state.scene_dirty, undo: log.undo_len(), redo: log.redo_len() })
    }

    fn view(&mut self) -> View {
        let tree = self.tree();
        snapshot::read(&self.state, &self.app, &tree, self.cursor)
    }

    fn record(&mut self, name: &str, frame: bool) -> Result<Observation> {
        let author = self.author()?;
        let view = self.view();
        let selected = self.state.selected.and_then(|entity| scene_record_id(&self.app.world, entity));
        let screenshot = (frame && self.capture.is_some()).then(|| format!("{name}.png"));
        let first_error = view.error.map(|error| match error {
            VertexError::Edge(error) => edge_cases::error_record(error),
            VertexError::Polygon(error) => {
                let indices = match error {
                    PolygonError::IntersectingEdges { edges } => json!({"edges": edges}),
                    PolygonError::DuplicateVertices { vertices } => json!({"vertices": vertices}),
                    PolygonError::ShortEdge { edge } => json!({"edge": edge}),
                    PolygonError::NonFiniteVertex { vertex } => json!({"vertex": vertex}),
                    PolygonError::VertexCount { count } => json!({"count": count}),
                    _ => Value::Null,
                };
                json!({"code": error.code(), "indices": indices})
            }
        });
        self.steps.push(json!({"id": name, "event": self.event, "cursor": self.cursor, "author_points": author.points(), "author": author,
            "view": view, "first_error": first_error, "selected_entity": selected, "playing": self.state.is_playing, "paused": self.state.is_paused}));
        if let Some(filename) = screenshot {
            self.frame(&filename)?;
            self.steps.last_mut().unwrap()["frame"] = json!(filename);
        }
        Ok(Observation { author, view })
    }

    fn frame(&mut self, filename: &str) -> Result {
        let tree = self.tree();
        self.capture_tree(&tree, filename)
    }

    pub(crate) fn capture_tree(&mut self, tree: &UiTree, filename: &str) -> Result {
        self.capture_tree_with_grayscale(tree, filename, false)
    }

    /// Read back three passes of one prepared Scene, masking only named collider stroke nodes.
    pub(crate) fn capture_scene_strokes(&mut self, mut tree: UiTree, expected_stroke: &str) -> Result<(me_render::ExtractedCamera, [image::RgbaImage; 3])> {
        let Capture { gpu, target, compositor } = self.capture.as_mut().ok_or("Scene capture unavailable")?;
        let paint = compositor.collect_ui_paint(&tree);
        let (scene, _, _) = compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene, w, h) = scene.ok_or("Scene viewport unavailable")?;
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        let ids: Vec<_> = tree.iter().filter(|(_, node)| node.name == expected_stroke).map(|(id, _)| id).collect();
        for id in ids { tree.get_mut(id).unwrap().style.fill_color = [0.0; 4]; }
        let without_expected = compositor.collect_ui_paint(&tree);
        let ids: Vec<_> = tree.iter().filter(|(_, node)| node.name == "scene_view::physics_outline"
            || node.name.strip_prefix(crate::composite_scene::STROKE_PREFIX).is_some_and(|kind| kind != "legend")).map(|(id, _)| id).collect();
        for id in ids { tree.get_mut(id).unwrap().style.fill_color = [0.0; 4]; }
        let without_strokes = compositor.collect_ui_paint(&tree);
        let mut render = |paint: &_| {
            compositor.render_frame(&[(0, &scene, w, h)], overlay.clone(), false, paint, &target.view, self.size);
            let rgba = target.readback_rgba8(gpu).map_err(|error| error.to_string())?;
            image::RgbaImage::from_raw(self.size[0], self.size[1], rgba).ok_or_else(|| "unexpected Scene frame byte count".to_owned())
        };
        Ok((scene.camera.clone(), [render(&paint)?, render(&without_expected)?, render(&without_strokes)?]))
    }

    pub(crate) fn capture_tree_with_grayscale(&mut self, tree: &UiTree, filename: &str, grayscale: bool) -> Result {
        let Some(Capture { gpu, target, compositor }) = &mut self.capture else { return Ok(()); };
        let paint = compositor.collect_ui_paint(tree);
        let (scene, preview, game) = compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        compositor.render_frame(&views, crate::overlay_cfg(&self.app, &self.state), false, &paint, &target.view, self.size);
        let rgba = target.readback_rgba8(gpu).map_err(|error| error.to_string())?;
        let mut image = image::RgbaImage::from_raw(self.size[0], self.size[1], rgba).ok_or("unexpected Editor frame byte count")?;
        if grayscale {
            for pixel in image.pixels_mut() {
                let [r, g, b, _] = pixel.0;
                // Rec.709 luma on the rendered sRGB bytes; preserve the alpha channel.
                let y = ((2126 * u32::from(r) + 7152 * u32::from(g) + 722 * u32::from(b) + 5000) / 10_000) as u8;
                pixel.0[..3].fill(y);
            }
        }
        image.save(self.output.join(filename)).map_err(|error| error.to_string())
    }

    fn physics(&mut self, origin: [f32; 2], point: [f32; 2], max_toi: f32) -> Result<PhysicsStepSample2D> {
        sync_bodies_and_colliders_2d(&mut self.app.world);
        let ray = PhysicsRayProbe2D { origin: origin.into(), direction: Vec2::NEG_Y, max_toi, solid: false, filter: QueryFilter2D::default() };
        let sample = sample_physics_2d(&self.app.world, &[ray], &[(point.into(), QueryFilter2D::default())], &[]);
        let candidate = self.entity(POLYGON_ID)?;
        let hits: Vec<_> = sample.rays[0].iter().map(|hit| json!({"stable_id": scene_record_id(&self.app.world, hit.entity), "toi": hit.toi,
            "point": hit.point.to_array(), "normal": hit.normal.to_array(), "is_sensor": hit.is_sensor})).collect();
        let diagnostics: Vec<_> = sample.polygon_diagnostics.iter().filter_map(|(entity, item)| (*entity == candidate)
            .then(|| json!({"issue": format!("{:?}", item.issue), "occurrences": item.occurrences}))).collect();
        let row = self.steps.last_mut().ok_or("sample requires a recorded checkpoint")?;
        if row["physics"].is_null() { row["physics"] = json!([]); }
        row["physics"].as_array_mut().unwrap().push(json!({"origin": origin, "max_toi": max_toi, "point": point,
            "fixed_step": sample.fixed_step, "fixed_dt": sample.fixed_dt, "editor_play_steps": self.state.is_playing.then_some(self.state.play_step_count),
            "ray_hits": hits, "point_hit": sample.points[0].contains(&candidate), "diagnostics": diagnostics}));
        Ok(sample)
    }
}
