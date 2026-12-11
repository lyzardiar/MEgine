//! NL3 authoring replay through the window layout and editor input controller.
use super::{Editor, EditorInputController, EditorKeyInput, KeyCode, Result, Status as PathStatus, Tab, UiTree,
    WindowCapture, bottom, center, dock, frame_station, layout, rect, require, right, scene_rect};
use crate::{nav_actions::link::{self, End, FOLD, MENU, overlay}, state::FocusPanel};
use me_asset::{AssetMeta, ImporterKind};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneRecordId};
use me_nav::{BakedNavMesh3D, NavMeshArchiveV1, NavPoly3D, encode_navmesh};
use me_scene::{NavLinkDirection3D as Direction, NavMesh3D, NavMeshAssetStatus3D as Asset, NavMeshLink3D, NavMeshLinkStatus3D as Status,
    NavMeshRegistry3D, NavMeshSurface3D, TransactionLog};
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton}, keyboard::ModifiersState};

const S: [f32; 3] = [2.0, 0.0, 0.0];
const T: [f32; 3] = [10.0, 0.0, 0.0];
const L30: NavMeshLink3D = NavMeshLink3D { enabled: true, start: [4.0, 0.0, 0.0], end: [8.0, 0.0, 0.0], bidirectional: true, cost_multiplier: 1.0 };
const ISLANDS: [[f32; 3]; 3] = [[0.0, 4.0, 0.0], [8.0, 12.0, 0.0], [16.0, 20.0, 0.0]];

pub(in super::super) fn verify(editor: &mut Editor, stage: &Path, mut capture: Option<WindowCapture<'_>>) -> Result {
    let fixture = Fixture::new(editor, stage)?;
    let report = stage.join("nav-link-3d-authoring.txt");
    let mut results = String::new();
    let mut failures = 0;
    let cases: [fn(&mut Replay<'_>, Option<&mut WindowCapture<'_>>) -> Result; 7] = [
        |r, _| layout_and_focus(r), |r, _| transform_drag(r), |r, _| cancel_drag(r), directions, faults,
        |r, _| history(r), |r, _| round_trip(r),
    ];
    for (i, case) in cases.into_iter().enumerate() {
        let id = format!("NL3-U{:02}", i + 1);
        let result: Result = (|| {
            let mut replay = Replay::new(editor, &fixture)?;
            case(&mut replay, capture.as_mut())?;
            if let Some(capture) = &mut capture {
                let tree = layout(replay.editor);
                capture.save(replay.editor, &tree, scene_rect(&tree)?, &format!("{}.png", id.to_lowercase()))?;
            }
            Ok(())
        })();
        let row = match result {
            Ok(()) => format!("{id} PASS\n"),
            Err(error) => { failures += 1; format!("{id} FAIL {error}\n") }
        };
        print!("{row}");
        results.push_str(&row);
        fs::write(&report, &results)?;
    }
    require(failures == 0, format!("{failures} of 7 authoring cases failed. See {}", report.display()))
}

struct Fixture { scene: PathBuf, mesh: PathBuf }

impl Fixture {
    fn new(editor: &mut Editor, stage: &Path) -> Result<Self> {
        let rel = "assets/NavLinkReplay.navmesh.bin";
        let mesh = editor.state.project_root.join(rel);
        let meta = AssetMeta::for_path(rel, ImporterKind::NavMesh3D);
        fs::write(&mesh, encode_navmesh(&NavMeshArchiveV1::from_baked(mesh_data(ISLANDS), [0; 32]))?)?;
        meta.write(&mesh)?;
        let mut document = me_scene::capture_scene_document(&mut editor.app.world, "NavLinkReplay");
        document.entities.clear();
        for (id, name) in [(1, "Surface"), (20, "Other"), (30, "L30")] {
            let record: me_scene::format::EntityRecord = ron::from_str(&format!("(stable_id: {id}, name: {name:?}, tag: \"\", parent_id: None, translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"))?;
            document.entities.push(record);
        }
        document.entities[0].navmesh_surface_3d = Some(NavMeshSurface3D { asset_guid: Some(meta.guid), asset_path: rel.into(), ..Default::default() });
        document.entities[2].navmesh_link_3d = Some(L30);
        let scene = editor.state.project_root.join("assets/NavLinkReplay.mscene.ron");
        me_scene::format::save_scene_ron(&scene, &document)?;
        require(stage.join("project").is_dir(), "isolated stage unavailable")?;
        Ok(Self { scene, mesh })
    }
}

fn mesh_data(islands: [[f32; 3]; 3]) -> BakedNavMesh3D {
    let mut mesh = BakedNavMesh3D::empty(Default::default());
    mesh.bounds_min = [islands[0][0], 0.0, -2.0];
    mesh.bounds_max = [islands[2][1], islands.iter().map(|row| row[2]).fold(0.0, f32::max), 2.0];
    mesh.island_count = 3;
    for (id, [min, max, y]) in islands.into_iter().enumerate() {
        let id = id as u32;
        let [a, b, c, d] = [0, 1, 2, 3].map(|i| id * 4 + i);
        mesh.vertices.extend([[min, y, -2.0], [min, y, 2.0], [max, y, 2.0], [max, y, -2.0]]);
        mesh.polygons.push(NavPoly3D { vertex_indices: vec![a, b, c, d], neighbors: vec![None; 4], island_id: id,
            area_m2: (max - min) * 4.0, aabb_min: [min, y, -2.0], aabb_max: [max, y, 2.0] });
        mesh.triangles.extend([[a, b, c], [a, c, d]]);
        mesh.triangle_poly_ids.extend([id; 2]);
    }
    mesh
}

struct Replay<'a> { editor: &'a mut Editor, fixture: &'a Fixture, controls: EditorInputController, owner: Entity }

impl<'a> Replay<'a> {
    fn new(editor: &'a mut Editor, fixture: &'a Fixture) -> Result<Self> {
        *editor = Editor::open_scene(&editor.state.project_root, &fixture.scene)?;
        let owner = editor.entity(30)?;
        editor.state.select_entity(Some(owner), &editor.app);
        editor.state.focus_panel = FocusPanel::Inspector;
        editor.state.canvas_fields_folded.remove(FOLD);
        editor.state.snap_enabled = false;
        editor.state.nav.enabled = false;
        editor.state.nav.mesh = false;
        editor.state.nav.islands = false;
        editor.state.nav.path = false;
        dock(editor, true);
        frame_station(editor, [6.0, 0.0, 0.0], 13.0);
        require(editor.query(S, T, Default::default()).status == PathStatus::Complete, "three-island fixture did not publish L30")?;
        Ok(Self { editor, fixture, controls: EditorInputController::default(), owner })
    }

    fn id(&self, name: &str) -> String { format!("{name}@{}", self.owner.to_bits()) }
    fn saved(&self) -> NavMeshLink3D { *self.editor.app.world.get(self.owner).unwrap() }
    fn history(&self) -> (usize, usize, bool) {
        let log = self.editor.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len(), self.editor.state.scene_dirty)
    }
    fn command(&mut self, name: &str) -> Result {
        let id = self.id(name);
        require(crate::control_actions::handle_unity_command(&id, &mut self.editor.state, &mut self.editor.app, None), format!("unknown control {id}"))
    }
    fn key(&mut self, code: Option<KeyCode>, text: Option<&str>, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code, pressed, repeat: false, text: text.filter(|_| pressed) }, &mut self.editor.state, &mut self.editor.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
    }
    fn text(&mut self, value: &str) { self.key(None, Some(value), ModifiersState::empty()); }
    fn press(&mut self, code: KeyCode) { self.key(Some(code), None, ModifiersState::empty()); }
    fn tree(&mut self) -> UiTree { layout(self.editor) }
    fn capture(&mut self, capture: Option<&mut WindowCapture<'_>>, tree: &UiTree, file: &str) -> Result {
        if let Some(capture) = capture { capture.save(self.editor, tree, scene_rect(tree)?, file)?; }
        Ok(())
    }
    fn diag(&mut self) -> overlay::Diagnosis {
        self.editor.state.nav.link.diagnosis.borrow_mut().take();
        overlay::diagnosis(&self.editor.app, &self.editor.state, self.owner).unwrap()
    }
    fn mouse(&mut self, tree: &UiTree, [x, y]: [f32; 2], edge: ElementState) {
        self.controls.handle_cursor_moved(x, y, Some(tree), &mut self.editor.state, &mut self.editor.app);
        self.controls.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.editor.state, &mut self.editor.app, None);
    }
    fn begin(&mut self, end: End, delta: f32) -> Result<(UiTree, [f32; 2])> {
        self.command(&format!("NavLinkEdit{}", end.name()))?;
        let tree = self.tree();
        let view = scene_rect(&tree)?;
        let origin = link::world_matrix(&self.editor.app, self.owner).ok_or("missing world transform")?.transform_point3(end.point(&self.saved()).into());
        let camera = self.editor.state.build_scene_camera((view.width / view.height).max(0.25));
        let project = |point: Vec3| {
            let p = (camera.proj * camera.view).project_point3(point);
            [view.x + (p.x + 1.0) * view.width * 0.5, view.y + (1.0 - p.y) * view.height * 0.5]
        };
        let point = origin + Vec3::X * crate::gizmo_drag::gizmo_scale_at(&self.editor.state, origin) * 0.8;
        let cursor = project(point);
        let hit = crate::controls_ctx::hover_name(&tree, cursor[0], cursor[1]);
        require(hit == "scene_view", format!("{} axis click reached {hit:?} instead of Scene", end.name()))?;
        self.mouse(&tree, cursor, ElementState::Pressed);
        require(self.editor.state.nav.link.drag.is_some(), format!("{} axis missed its editor input hit", end.name()))?;
        let target = project(point + Vec3::X * delta);
        self.controls.handle_cursor_moved(target[0], target[1], Some(&tree), &mut self.editor.state, &mut self.editor.app);
        Ok((tree, target))
    }
}

fn count(tree: &UiTree, id: &str) -> usize { tree.iter().filter(|(_, node)| node.name == id).count() }
fn contains(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text: value, .. } if value.contains(text)))
}
fn near(a: [f32; 3], b: [f32; 3]) -> bool { a.into_iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-5) }

fn layout_and_focus(r: &mut Replay<'_>) -> Result {
    r.editor.app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = None;
    let mut tree = r.tree();
    let viewport = rect(&tree, "InspectorBody")?;
    require((viewport.width - 200.0).abs() < 0.5, format!("Inspector width is {}", viewport.width))?;
    let names = [FOLD, "NavLinkEnabledToggle", "NavLinkStart_X", "NavLinkStart_Y", "NavLinkStart_Z", "NavLinkEditStart",
        "NavLinkEnd_X", "NavLinkEnd_Y", "NavLinkEnd_Z", "NavLinkEditEnd", "NavLinkDirection", "NavLinkCost", MENU];
    let ids = names.map(|name| if matches!(name, FOLD | MENU) { name.into() } else { r.id(name) });
    for id in &ids {
        let field = rect(&tree, id)?;
        require(field.x >= viewport.x - 0.1 && right(field) <= right(viewport) + 0.1 && field.width >= 20.0, format!("{id} exceeds the narrow column or is under 20 px"))?;
    }
    for triple in [&ids[2..5], &ids[6..9]] {
        let fields = [rect(&tree, &triple[0])?, rect(&tree, &triple[1])?, rect(&tree, &triple[2])?];
        require(bottom(fields[0]) <= fields[1].y && bottom(fields[1]) <= fields[2].y, "XYZ rows overlap")?;
    }
    require(contains(&tree, "No NavMesh loaded"), "missing mesh repair copy")?;
    for id in &ids {
        r.press(KeyCode::Tab);
        tree = r.tree();
        require(r.editor.state.nav.link.focus.as_ref() == Some(id), format!("Tab did not reach {id}"))?;
        let field = rect(&tree, id)?;
        require(field.y >= viewport.y - 0.1 && bottom(field) <= bottom(viewport) + 0.1, format!("{id} focus not scrolled into view"))?;
        require(tree.iter().any(|(_, node)| node.name == *id && node.style.border_color == crate::theme_ext::pk::PINK && node.style.border_width == 1.0),
            format!("{id} is missing its focus outline"))?;
    }
    for id in ids.iter().rev().skip(1) {
        r.key(Some(KeyCode::Tab), None, ModifiersState::SHIFT);
        r.tree();
        require(r.editor.state.nav.link.focus.as_ref() == Some(id), format!("Shift+Tab did not reach {id}"))?;
    }
    let selected = r.editor.state.selected;
    let mode = r.editor.state.gizmo_mode;
    r.command("NavLinkStart_X")?;
    for code in [KeyCode::Delete, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR] { r.press(code); }
    require(r.editor.state.selected == selected && r.editor.state.gizmo_mode == mode && r.history() == (0, 0, false), "numeric focus leaked a Scene shortcut")?;
    r.press(KeyCode::Escape);
    r.command("NavLinkDirection")?;
    r.press(KeyCode::ArrowUp);
    require(r.editor.state.nav.link.direction == Some(false), "direction dropdown ignored ArrowUp")?;
    r.press(KeyCode::Escape);
    require(r.saved() == L30, "closing the dropdown edited Direction")?;
    r.editor.state.nav.link.focus = None;
    r.press(KeyCode::Tab);
    r.press(KeyCode::Enter);
    r.tree();
    require(r.editor.state.nav.link.order.borrow().len() == 3, "folded body remained tabbable")
}

fn transform_drag(r: &mut Replay<'_>) -> Result {
    let parent = r.editor.entity(20)?;
    r.editor.app.world.entity_mut(parent).insert(LocalTransform::from_trs(Vec3::new(4.0, 0.0, 0.0), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::splat(2.0)));
    r.editor.app.world.entity_mut(r.owner).insert((ParentEntity(parent), NavMeshLink3D { start: [0.0; 3], end: [0.0, 0.0, 2.0], ..L30 }));
    me_scene::rebind_navmesh_editor_surface_3d(&mut r.editor.app.world);
    let before = r.saved();
    let query = r.editor.query(S, T, Default::default());
    // Reprojecting cursor coordinates can round across the closed search boundary.
    // U05 checks the exact boundary directly in world coordinates.
    let (tree, target) = r.begin(End::Start, 0.249995)?;
    let diag = r.diag();
    let hit = diag.projection(End::Start).ok_or("valid Start draft lost projection")?;
    require(diag.preview && near(diag.world(End::Start).ok_or("missing Start")?.to_array(), [4.25, 0.0, 0.0])
        && hit.poly_id == 0 && near(hit.position.to_array(), L30.start)
        && diag.projection(End::End).is_some_and(|hit| near(hit.position.to_array(), L30.end)), "world inverse or endpoint projections are wrong")?;
    require(r.saved() == before && r.history() == (0, 0, false) && r.editor.query(S, T, Default::default()).link_spans == query.link_spans, "draft changed the committed graph or history")?;
    r.mouse(&tree, target, ElementState::Released);
    require(near(r.saved().start, [0.0, 0.0, 0.125]) && r.saved().end == before.end && r.history() == (1, 0, true), "release did not commit one inverse-affine edit")?;
    r.editor.app.world.get_mut::<LocalTransform>(parent).unwrap().scale[0] = 0.0;
    link::reconcile(&mut r.editor.state, &r.editor.app);
    let tree = r.tree();
    require(contains(&tree, "Fix object scale to drag") && count(&tree, "NavLinkHandle") == 0
        && r.editor.state.nav.link.order.borrow().iter().any(|(id, _)| id == &r.id("NavLinkStart_X")), "singular transform removed numeric editing or left the handle")
}

fn cancel_drag(r: &mut Replay<'_>) -> Result {
    r.command("NavLinkDirection")?;
    r.command("NavLinkOneWay")?;
    r.editor.state.undo(&mut r.editor.app);
    r.editor.state.scene_dirty = false;
    let starting = r.history();
    let route = r.editor.query(S, T, Default::default());
    let other = r.editor.entity(20)?;
    for cancel in 0..3 {
        r.editor.state.select_entity(Some(r.owner), &r.editor.app);
        r.editor.state.nav.link.mode = None;
        let (tree, target) = r.begin(End::Start, 0.30)?;
        let diagnostic = r.diag();
        require(diagnostic.preview && diagnostic.result.status == Status::InvalidStartEndpoint && r.saved() == L30, "invalid draft was not isolated")?;
        match cancel {
            0 => r.press(KeyCode::Escape),
            1 => r.controls.handle_window_cursor_left(&mut r.editor.state, &mut r.editor.app),
            _ => r.editor.state.select_entity(Some(other), &r.editor.app),
        }
        r.mouse(&tree, target, ElementState::Released);
        require(r.editor.state.nav.link.drag.is_none() && r.saved() == L30 && r.history() == starting && r.diag().result.status == Status::Ready
            && r.editor.query(S, T, Default::default()).link_spans == route.link_spans, "cancel changed author values, projection, effective edges, or either history stack")?;
    }
    let tree = r.tree();
    require(count(&tree, "NavLinkEndpointLetter") == 0 && count(&tree, "NavLinkHandle") == 0, "old selection still owns Scene markers")
}

fn directions(r: &mut Replay<'_>, mut capture: Option<&mut WindowCapture<'_>>) -> Result {
    let tree = r.tree();
    require(count(&tree, "NavLinkAuthorStartToEnd") == 1 && count(&tree, "NavLinkAuthorEndToStart") == 1, "double direction arrows missing")?;
    r.capture(capture.as_deref_mut(), &tree, "nl3-u04-both-ways.png")?;
    r.command("NavLinkOneWay")?;
    let tree = r.tree();
    require(count(&tree, "NavLinkAuthorStartToEnd") == 1 && count(&tree, "NavLinkAuthorEndToStart") == 0
        && r.editor.query(T, S, Default::default()).status == PathStatus::Unreachable, "one-way arrows or reverse traversal were incorrect")?;
    r.capture(capture.as_deref_mut(), &tree, "nl3-u04-one-way.png")?;
    require(r.editor.query(S, T, Default::default()).link_spans.first().is_some_and(|span| span.link_id == 30 && span.direction == Direction::StartToEnd), "forward span was not L30")?;
    r.command("NavLinkBothWays")?;
    dock(r.editor, false);
    r.editor.state.nav.tab = Tab::PathPreview;
    r.editor.state.nav.enabled = true;
    r.editor.state.nav.path = true;
    r.editor.state.nav.start = T.into();
    r.editor.state.nav.goal = S.into();
    let query = r.editor.query(T, S, Default::default());
    require(query.status == PathStatus::Complete && query.link_spans.first().is_some_and(|span| span.direction == Direction::EndToStart)
        && r.saved() == L30, "reverse query or restored direction changed author endpoints")?;
    let tree = r.tree();
    for id in ["NavLinkQueryEndToStart", "NavLinkQueryEntry", "NavLinkQueryExit"] {
        require(count(&tree, id) == 1, format!("expected one {id}"))?;
    }
    require(count(&tree, "NavLinkAuthorStartToEnd") == 0, "author arrow obscured the overlapping query")?;
    r.capture(capture.as_deref_mut(), &tree, "nl3-u04-reverse-query.png")?;
    r.editor.state.scene_is_2d = true;
    let tree = r.tree();
    require(count(&tree, "NavLinkSceneStatus") == 0 && count(&tree, "NavLinkQuerySpan") == 0, "Scene 2D leaked navigation link geometry")?;
    r.editor.state.scene_is_2d = false;
    r.editor.state.game_show_gizmos = true;
    r.editor.state.dock.maximized = Some(me_ui::DockTab::new("game_view", "Game", true));
    let tree = r.tree();
    require(rect(&tree, "game_view").is_ok() && count(&tree, "NavLinkSceneStatus") == 0 && count(&tree, "NavLinkQuerySpan") == 0,
        "Game with Gizmos leaked navigation link geometry")?;
    dock(r.editor, true);
    r.editor.state.nav.path = false;
    frame_station(r.editor, [6.0, 0.0, 0.0], 160.0);
    let tree = r.tree();
    require(count(&tree, "NavLinkDirectionLabel") == 1 && contains(&tree, "S ↔ E"), "short projected span did not retain direction text")?;
    r.capture(capture, &tree, "nl3-u04-short-span.png")?;
    frame_station(r.editor, [6.0, 0.0, 0.0], 13.0);
    r.command("NavLinkEditStart")?;
    r.editor.app.world.entity_mut(r.owner).insert(me_render::MeshRenderer::default());
    let tree = r.tree();
    let preview = rect(&tree, "MaterialPreviewViewport")?;
    let (node, _) = tree.iter().find(|(_, node)| node.name == "MaterialPreviewViewport").ok_or("missing Preview3D slot")?;
    require(count(&tree, "NavLinkSceneStatus") == 1 && count(&tree, "NavLinkHandle") > 0
        && !tree.iter().any(|(_, child)| child.name.starts_with("NavLink") && super::belongs(&tree, node, child.parent)),
        "Preview3D leaked navigation link geometry")?;
    r.mouse(&tree, center(preview), ElementState::Pressed);
    r.mouse(&tree, center(preview), ElementState::Released);
    require(r.editor.state.nav.link.drag.is_none(), "Preview3D acquired a Scene link handle")?;
    Ok(())
}

fn faults(r: &mut Replay<'_>, capture: Option<&mut WindowCapture<'_>>) -> Result {
    let mesh = r.editor.registry().loaded_mesh.clone().ok_or("mesh unavailable")?;
    let parent = r.editor.entity(20)?;
    r.editor.app.world.entity_mut(parent).insert(SceneActive(false));
    r.editor.app.world.entity_mut(r.owner).insert((ParentEntity(parent), NavMeshLink3D { enabled: false, cost_multiplier: f32::NAN,
        start: [f32::INFINITY, 0.0, 0.0], end: [8.3, 0.0, 0.0], ..L30 }));
    r.editor.app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = None;
    require(r.diag().message() == "Link disabled", "disabled did not take precedence")?;
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().enabled = true;
    require(r.diag().message() == "Object inactive in hierarchy", "ancestor inactivity was lost")?;
    r.editor.app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    require(r.diag().result.status == Status::MeshUnavailable, "mesh availability did not take precedence")?;
    r.editor.app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = Some(mesh.clone());
    require(r.diag().result.status == Status::InvalidCost, "invalid multiplier did not take precedence")?;
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().cost_multiplier = 1.0;
    let diag = r.diag();
    require(diag.feedback(End::Start) == "Endpoint is not finite" && diag.feedback(End::End) == "Projection not evaluated"
        && count(&r.tree(), "NavLinkEndpointLetter") == 1, "non-finite start entered geometry or failed to short-circuit")?;
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().start = [4.25, 0.0, 0.0];
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().end = [7.7, 0.0, 0.0];
    let diag = r.diag();
    require(diag.result.status == Status::InvalidEndEndpoint && diag.projection(End::Start).is_some_and(|p| p.poly_id == 0)
        && diag.projection(End::End).is_none(), "invalid End cleared the good Start or left an old End")?;
    let tree = r.tree();
    require(contains(&tree, "End cannot project") && count(&tree, "NavLinkArrowWing") == 0, "invalid End lost its status or retained arrow wings")?;
    r.capture(capture, &tree, "nl3-u05-invalid-end.png")?;
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().end = [3.0, 0.0, 0.0];
    require(r.diag().result.status == Status::SameIsland && count(&r.tree(), "NavLinkSameIsland") > 0, "same-island warning is missing")?;
    r.editor.app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = Some(Arc::new(NavMesh3D::from_baked(mesh_data([[0.0, 4.0, 0.0], [0.0, 4.0, 0.000005], ISLANDS[2]]))));
    r.editor.app.world.entity_mut(r.owner).insert(NavMeshLink3D { start: [2.0, -0.25, 0.0], end: [2.0, 0.25, 0.0], ..L30 });
    require(r.diag().result.status == Status::DegenerateSpan && count(&r.tree(), "NavLinkDegenerate") == 1, "short projected span did not warn")?;
    r.editor.app.world.get_mut::<NavMeshLink3D>(r.owner).unwrap().start = [2.0, 0.0, 0.0];
    require(r.diag().projection(End::Start).is_some_and(|p| p.poly_id == 0), "projection tie did not choose poly 0")?;
    let mut registry = r.editor.app.world.resource_mut::<NavMeshRegistry3D>();
    registry.loaded_mesh = Some(mesh);
    registry.status = Asset::StaleGeometry;
    r.editor.app.world.entity_mut(r.owner).insert(NavMeshLink3D { start: [4.25, 0.0, 0.0], ..L30 });
    let tree = r.tree();
    require(contains(&tree, "Out of Date") && count(&tree, "NavLinkAuthorStartToEnd") == 1 && r.diag().result.status == Status::Ready, "stale mesh lost its valid diagnostics")
}

fn history(r: &mut Replay<'_>) -> Result {
    r.tree();
    r.command("NavLinkStart_X")?;
    r.text("3.9");
    r.press(KeyCode::Tab);
    r.text("0.1");
    r.press(KeyCode::Tab);
    r.text("0.2");
    require(r.saved() == L30 && r.history().0 == 0, "Tab committed within XYZ")?;
    r.press(KeyCode::Enter);
    let first = r.saved();
    require(near(first.start, [3.9, 0.1, 0.2]) && r.history().0 == 1, "XYZ was not committed atomically")?;
    let (tree, target) = r.begin(End::End, 0.1)?;
    r.mouse(&tree, target, ElementState::Released);
    let second = r.saved();
    r.command("NavLinkOneWay")?;
    let third = r.saved();
    require(r.history() == (3, 0, true) && !third.bidirectional, "three edits did not produce three entries")?;
    for expected in [second, first, L30] {
        require(r.editor.state.undo(&mut r.editor.app).is_some() && r.saved() == expected && r.diag().result.status == Status::Ready, "undo failed or left stale diagnostics")?;
        require(r.editor.query(T, S, Default::default()).status == PathStatus::Complete && count(&r.tree(), "NavLinkAuthorEndToStart") == 1,
            "undo did not refresh the route or author arrow")?;
    }
    let (tree, target) = r.begin(End::Start, 0.0)?;
    r.mouse(&tree, target, ElementState::Released);
    r.command("NavLinkStart_X")?;
    r.text("1e80");
    r.press(KeyCode::Enter);
    require(r.editor.state.nav.link.draft.is_some() && r.editor.state.nav.link.error.is_some(), "invalid edit did not retain the failed field")?;
    r.press(KeyCode::Escape);
    r.command("NavLinkCost")?;
    r.text("0");
    r.press(KeyCode::Enter);
    require(r.editor.state.nav.link.error.as_ref().is_some_and(|(_, _, text)| *text == "Enter a value from 0.01 to 100"), "cost bounds validation missing")?;
    r.press(KeyCode::Escape);
    require(r.saved() == L30 && r.history().0 == 0 && r.history().1 == 3, "invalid/no-op input destroyed redo")?;
    for expected in [first, second, third] {
        require(r.editor.state.redo(&mut r.editor.app).is_some() && r.saved() == expected && r.diag().result.status == Status::Ready, "redo failed or left stale diagnostics")?;
        let reverse = if expected.bidirectional { PathStatus::Complete } else { PathStatus::Unreachable };
        require(r.editor.query(T, S, Default::default()).status == reverse && count(&r.tree(), "NavLinkAuthorEndToStart") == usize::from(expected.bidirectional),
            "redo did not refresh the route or author arrow")?;
    }
    Ok(())
}

fn round_trip(r: &mut Replay<'_>) -> Result {
    let mesh_before = fs::read(&r.fixture.mesh)?;
    r.owner = r.editor.entity(20)?;
    r.editor.state.select_entity(Some(r.owner), &r.editor.app);
    let mut value = NavMeshLink3D { start: [4.0, 0.25, 1.0], end: [8.0, 0.0, 1.0], bidirectional: false, cost_multiplier: 0.5, ..L30 };
    link::edit(&mut r.editor.state, &mut r.editor.app, r.owner, Some(value), "Author L20");
    let authored = r.history();
    r.editor.state.enter_play_mode(&mut r.editor.app);
    require(r.editor.state.is_playing, "Play mode failed to start")?;
    for phase in 0..3 {
        if phase == 1 { r.editor.state.is_paused = true; }
        if phase == 2 { r.editor.state.step_play_frame(&mut r.editor.app); }
        r.command("NavLinkEnabledToggle")?;
        let tree = r.tree();
        require(r.saved() == value && r.editor.state.nav.link.order.borrow().iter().all(|(id, _)| matches!(id.as_str(), FOLD | MENU))
            && count(&tree, "NavLinkHandle") == 0, "running Inspector controls were writable")?;
    }
    r.editor.state.exit_play_mode(&mut r.editor.app);
    r.owner = r.editor.entity(20)?;
    require(r.saved() == value && r.history() == authored, "Stop failed to restore author state or history")?;
    r.editor.state.select_entity(Some(r.owner), &r.editor.app);
    r.command("NavLinkEditStart")?;
    let document = me_scene::capture_scene_document(&mut r.editor.app.world, "Saved link");
    let ron = r.editor.state.project_root.join("assets/NavLinkSaved.mscene.ron");
    let bin = r.editor.state.project_root.join("assets/NavLinkSaved.mscene.bin");
    for (path, relative) in [(&ron, "assets/NavLinkSaved.mscene.ron"), (&bin, "assets/NavLinkSaved.mscene.bin")] {
        crate::scene_document::save_scene_document(path, relative, &document)?;
    }
    for path in [&ron, &bin] {
        r.editor.state.open_scene_document(path, &mut r.editor.app)?;
        r.editor.refresh();
        r.owner = r.editor.entity(20)?;
        let diag = r.diag();
        require(r.saved() == value && diag.result.link_id == Some(20) && diag.projection(End::Start).is_some_and(|hit| near(hit.position.to_array(), [4.0, 0.0, 1.0]))
            && r.editor.state.nav.link.mode.is_none() && !diag.preview && !r.editor.state.scene_dirty, "saved link did not round-trip or kept an edit draft")?;
    }
    let legacy = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/navmesh-link-baseline-v72.mscene.bin");
    let old = r.editor.state.project_root.join("assets/NavLinkLegacy.mscene.bin");
    fs::copy(&legacy, &old)?;
    require(fs::read(&old)?.starts_with(b"MSCENE72"), "expected the frozen v72 fixture")?;
    r.editor.state.open_scene_document(&old, &mut r.editor.app)?;
    r.owner = r.editor.entity(20)?;
    r.editor.state.select_entity(Some(r.owner), &r.editor.app);
    let tree = r.tree();
    require(rect(&tree, FOLD).is_err() && !r.editor.state.scene_dirty && fs::read(&r.fixture.mesh)? == mesh_before, "link-free scene changed or rewrote the bake")?;
    r.editor.command("NavAddLinkBtn")?;
    require(r.saved() == NavMeshLink3D::default() && r.history().0 == 1 && r.editor.app.world.get::<SceneRecordId>(r.owner).is_some_and(|id| id.0 == 20), "Add Component did not preserve identity and history")?;
    value.enabled = false;
    let prefab_source: me_scene::format::EntityRecord = document.entities.iter().find(|entity| entity.stable_id == 20).cloned().ok_or("missing L20 record")?;
    let prefab = me_scene::PrefabAsset { schema_version: document.schema_version, name: "Link".into(), entities: vec![prefab_source] };
    let source = me_scene::PrefabSourceRef { guid: None, path: "assets/ReplayLink.prefab.ron".into() };
    let instance = me_scene::instantiate_linked_prefab(&mut r.editor.app.world, &prefab, source, Vec3::ZERO)?[0];
    let instance_id = r.editor.app.world.get::<SceneRecordId>(instance).ok_or("prefab instance has no ID")?.0;
    link::edit(&mut r.editor.state, &mut r.editor.app, instance, Some(value), "Override link enabled");
    r.editor.state.select_entity(Some(instance), &r.editor.app);
    r.editor.command(MENU)?;
    require(crate::inspector_panel::prefab::component_context_key(&r.editor.state).as_deref() == Some("navmesh_link_3d"), "Prefab component menu lost the link override key")?;
    let instance_doc = me_scene::capture_scene_document(&mut r.editor.app.world, "Prefab link");
    me_scene::format::save_scene_bin(&bin, &instance_doc)?;
    me_scene::format::save_scene_ron(&ron, &instance_doc)?;
    for saved in [me_scene::format::load_scene_bin(&bin)?, me_scene::format::load_scene_ron(&ron)?] {
        let row = saved.entities.iter().find(|row| row.stable_id == instance_id).ok_or("prefab instance identity lost")?;
        require(row.navmesh_link_3d == Some(value) && row.prefab_link.as_ref().is_some_and(|link| link.overridden_fields.contains("navmesh_link_3d.enabled")),
            "prefab enabled override did not persist")?;
    }
    Ok(())
}
