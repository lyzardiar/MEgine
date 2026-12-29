use super::{clear_frame, hierarchy_mark, place_focus, prefab_ops};
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::SpriteRenderer;
use me_scene::{PrefabInstanceNode, PrefabSourceState, TransactionLog};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[path = "inspector_prefab_apply_tests.rs"]
mod apply_checks;
#[path = "inspector_prefab_mesh_tests.rs"]
mod mesh_sections;
#[path = "inspector_prefab_tests/audio_routes.rs"]
mod audio_routes;
#[path = "inspector_prefab_canvas_tests.rs"]
mod canvas;

const ASSETS: &str = "assets/prefab-instance-overrides";
const SOURCE: &str = "Prefabs/BannerUnit.prefab.ron";
const SCENE: &str = "scenes/DualInstances.mscene.ron";
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

struct Project {
    root: PathBuf,
    assets: &'static str,
    files: Vec<PathBuf>,
}

impl Project {
    fn stage() -> Self {
        Self::stage_fixture(ASSETS, &[SOURCE, SCENE])
    }

    fn stage_fixture(assets: &'static str, names: &[&str]) -> Self {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let fixture = std::env::var_os("ME_PREFAB_FIXTURE_ROOT").map_or_else(|| repo.clone(), PathBuf::from);
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let root = repo.join("tmp/docs-artifacts").join(format!("prefab-ui-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)));
        let mut project = Self { root, assets, files: Vec::new() };
        for name in names.iter().flat_map(|name| [(*name).into(), format!("{name}.meta")]) {
            let relative = Path::new(assets).join(name);
            let file = project.root.join(&relative);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::copy(fixture.join(relative), &file).unwrap();
            project.files.push(file);
        }
        project
    }

    fn asset(&self, name: &str) -> PathBuf { self.root.join(self.assets).join(name) }
}

impl Drop for Project {
    fn drop(&mut self) {
        for file in &self.files { let _ = fs::remove_file(file); }
        for dir in [self.asset("Prefabs"), self.asset("scenes"), self.root.join(self.assets), self.root.join("assets"), self.root.clone()] {
            let _ = fs::remove_dir(dir);
        }
    }
}

struct Inspector {
    project: Project,
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Inspector {
    fn new() -> Self {
        Self::open(Project::stage(), SCENE)
    }

    fn open(project: Project, scene: &str) -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.project_root = project.root.clone();
        state.assets_root = project.root.join("assets");
        state.current_dir = state.assets_root.clone();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.open_scene_document(&project.asset(scene), &mut app).unwrap();
        state.focus_panel = FocusPanel::Inspector;
        Self { project, app, state, input: EditorInputController::default() }
    }

    fn entity(&self, id: u64) -> Entity {
        self.app.world.archetypes().iter().flat_map(|archetype| archetype.entities())
            .map(|entity| entity.id()).find(|&entity| me_scene::scene_record_id(&self.app.world, entity) == Some(id)).unwrap()
    }

    fn select(&mut self, id: u64) {
        self.state.select_entity(Some(self.entity(id)), &self.app);
        self.state.focus_panel = FocusPanel::Inspector;
    }

    fn field(&mut self, id: u64, key: &str, value: &impl serde::Serialize) {
        let entity = self.entity(id);
        assert!(crate::prefab_input::edit(&mut self.state, &mut self.app, entity, key, value));
    }

    fn tree(&mut self, width: f32) -> UiTree {
        clear_frame(&self.state);
        let mut tree = UiTree::new();
        let root = tree.spawn("TestWindow", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        let panel = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 640.0);
        tree.set_style(panel, UiStyle { absolute_pos: Some([880.0 - width, 0.0]), ..tree.get(panel).unwrap().style });
        tree.add_child(root, panel);
        let hierarchy = crate::panels::build_hierarchy_pane(&mut tree, &mut self.app, &self.state, 240.0, 640.0);
        tree.set_style(hierarchy, UiStyle { absolute_pos: Some([0.0, 0.0]), ..tree.get(hierarchy).unwrap().style });
        tree.add_child(root, hierarchy);
        tree.set_root(root);
        tree.compute_layout(880.0, 640.0);
        if place_focus(&mut tree, &self.app, &self.state) { tree.compute_layout(880.0, 640.0); }
        if self.state.open_menu != OpenMenu::None {
            crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, 880.0, 640.0);
        }
        tree.compute_layout(880.0, 640.0);
        tree
    }

    fn press(&mut self, code: KeyCode) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: false, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, id: &str, button: MouseButton) {
        let r = rect(tree, id);
        assert_eq!(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
        self.input.handle_cursor_moved(r.x + r.width * 0.5, r.y + r.height * 0.5, Some(tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn sprite(&self, id: u64) -> &SpriteRenderer { self.app.world.get(self.entity(id)).unwrap() }
    fn node(&self, id: u64) -> &PrefabInstanceNode { self.app.world.get(self.entity(id)).unwrap() }
    fn undo_len(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

fn has_text(tree: &UiTree, id: &str, part: &str) {
    let text = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text),
        _ => None,
    }).unwrap_or_else(|| panic!("missing label {id}"));
    assert!(text.contains(part), "{id}: expected {part:?}, got {text:?}");
}

fn hit_row(tree: &UiTree, ids: &[&str]) {
    let mut right = 0.0;
    for id in ids {
        let r = rect(tree, id);
        assert!(r.x + 0.01 >= right, "overlap at {id}: {:?} follows {right}", r);
        assert!(r.x + r.width <= 880.01, "{id} outside viewport");
        assert_eq!(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5), *id);
        right = r.x + r.width;
    }
}

fn changed_instances() -> Inspector {
    let mut inspector = Inspector::new();
    inspector.field(101, "sprite.color", &[1.0_f32, 0.0, 0.0, 1.0]);
    inspector.field(101, "sprite.order_in_layer", &5);
    inspector.field(100, "transform.scale", &[1.5_f32, 1.5, 1.0]);
    inspector.field(201, "sprite.color", &GREEN);
    inspector.field(201, "active", &false);
    inspector
}

#[test]
fn prefab_navigation_inspector_and_breadcrumb_follow_scene_leave() {
    let mut editor = Inspector::new();
    let host = editor.state.active_scene_path.clone();
    editor.select(101);
    for width in [200.0, 360.0] {
        let tree = editor.tree(width);
        let open = rect(&tree, "OpenInstancePrefabBtn");
        let select = rect(&tree, "PrefabSelectAssetBtn");
        assert!(open.y >= select.y + select.height - 0.01 || open.x >= select.x + select.width - 0.01);
        hit_row(&tree, &["OpenInstancePrefabBtn"]);
    }
    editor.field(101, "sprite.order_in_layer", &9);
    let tree = editor.tree(360.0);
    editor.click(&tree, "OpenInstancePrefabBtn", MouseButton::Left);
    assert!(editor.state.scene_document.prefab_document.is_none() && editor.state.scene_document.pending_scene_leave.is_some());
    crate::scene_leave::command("SceneLeaveCancel", &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.sprite(101).order_in_layer, 9);
    let tree = editor.tree(200.0);
    editor.click(&tree, "OpenInstancePrefabBtn", MouseButton::Left);
    crate::scene_leave::command("SceneLeaveSave", &mut editor.state, &mut editor.app, None);
    assert!(editor.state.scene_document.prefab_document.is_some());
    editor.state.scene_is_2d = true;
    for width in [240.0, 560.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("ScenePanel", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(72.0), ..Default::default() });
        let bar = crate::viewport_tabs::build_vp_breadcrumb(&mut tree, &editor.state, width);
        tree.add_child(root, bar);
        tree.set_root(root);
        tree.compute_layout(width, 72.0);
        for id in ["BackToHostSceneBtn", "SceneLocalePreviewBtn", "Btn_SceneToggleMaskClip", crate::viewport_tabs::canvas_image_mask_gizmos::TOGGLE] {
            let r = rect(&tree, id);
            assert!(r.x >= 0.0 && r.x + r.width <= width + 0.01);
            assert_eq!(hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
        }
        if width == 560.0 {
            editor.click(&tree, "BackToHostSceneBtn", MouseButton::Left);
        }
    }
    assert!(editor.state.scene_document.prefab_document.is_none());
    assert_eq!(editor.state.active_scene_path, host);
    assert_eq!(editor.sprite(101).order_in_layer, 9);
}

#[test]
fn prefab_navigation_rechecks_instance_source_identity_after_leave_prompt() {
    let mut editor = Inspector::new();
    editor.select(101);
    editor.field(101, "sprite.order_in_layer", &9);
    let tree = editor.tree(360.0);
    editor.click(&tree, "OpenInstancePrefabBtn", MouseButton::Left);
    assert!(editor.state.scene_document.pending_scene_leave.is_some());
    let path = editor.project.asset(SOURCE);
    let original = fs::read(&path).unwrap();
    let mut replacement = me_asset::AssetMeta::for_path(SOURCE, me_asset::ImporterKind::Prefab);
    replacement.guid = me_base::AssetGuid::from_hash(b"E515 same path replacement");
    fs::write(me_asset::AssetMeta::sidecar_path(&path), ron::to_string(&replacement).unwrap()).unwrap();
    crate::scene_leave::command("SceneLeaveDiscard", &mut editor.state, &mut editor.app, None);
    assert!(editor.state.scene_document.prefab_document.is_none());
    assert_eq!(editor.sprite(101).order_in_layer, 9);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn prefab_navigation_keeps_nested_member_in_its_specialized_inspector() {
    let scene = "scenes/TwoInstances.mscene.ron";
    let project = Project::stage_fixture("assets/prefab-nested-instances", &[scene, "Prefabs/P.prefab.ron", "Prefabs/C.prefab.ron"]);
    let mut editor = Inspector::open(project, scene);
    for id in [100, 120] {
        editor.select(id);
        let tree = editor.tree(200.0);
        assert!(find_rect(&tree, "OpenInstancePrefabBtn").is_none());
        assert!(find_rect(&tree, "PrefabSelectAssetBtn").is_some());
    }
}

#[test]
fn prefab_ordinary_instance_revert_menu_preserves_existing_scope() {
    for width in [200.0, 360.0] {
        let mut inspector = changed_instances();
        inspector.select(100);
        let root = inspector.entity(100);
        let placement = |inspector: &Inspector| inspector.app.world.get::<LocalTransform>(root).unwrap().translation;
        let name = |inspector: &Inspector| inspector.app.world.get::<me_scene::SceneName>(root).unwrap().0.clone();
        let tree = inspector.tree(width);
        inspector.click(&tree, "PrefabOverridesBtn", MouseButton::Left);
        let popup = inspector.tree(width);
        has_text(&popup, "PrefabPopupRevertAllBtn::lbl", "Revert All");
        assert!(find_rect(&popup, "PrefabOverridesPopup::revert_scope0").is_none());
        inspector.click(&popup, "PrefabPopupRevertAllBtn", MouseButton::Left);
        assert_eq!(name(&inspector), "Instance_Left");
        assert_eq!(placement(&inspector), [-2.0, 0.0, 0.0]);
        assert_eq!(inspector.sprite(101).color, BLUE);
        assert!(inspector.state.undo(&mut inspector.app).is_some());
        let tree = inspector.tree(width);
        inspector.click(&tree, "PrefabRevertMenuBtn", MouseButton::Left);
        let menu = inspector.tree(width);
        has_text(&menu, "ActivePopoverMenu_0::lbl", "Revert All + Reset Root Name & Origin");
        assert!(find_rect(&menu, "ActivePopoverMenu_0::key").is_none());
        inspector.click(&menu, "PrefabRevertWithOriginItem", MouseButton::Left);
        assert_eq!(name(&inspector), "BannerUnit");
        assert_eq!(placement(&inspector), [0.0, 0.0, 0.0]);
        assert_eq!(inspector.sprite(101).color, BLUE);
        assert_eq!(inspector.sprite(201).color, GREEN);
    }
}

#[test]
fn prefab_ui_fixture_headless_layout_and_selection() {
    let mut inspector = changed_instances();
    inspector.select(100);
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOverridesBtn::lbl", "Ovr (4)");
    assert_eq!(hierarchy_mark(&inspector.app, inspector.entity(100)).unwrap().1, pk::PREFAB_BLUE);
    assert_eq!(rect(&tree, "InspPrefabBanner").width, 200.0);
    hit_row(&tree, &["PrefabOverridesBtn", "PrefabRevertAllBtn", "PrefabRevertMenuBtn", "PrefabUnpackBtn"]);
    hit_row(&tree, &["Scrub_Pos_X", "Scrub_Pos_Y", "Scrub_Pos_Z"]);
    assert!(rect(&tree, "Scrub_Scale_X").width >= 58.0);
    assert!(rect(&tree, "Scrub_Scale_X").y > rect(&tree, "RevertField_transform.scale").y);
    rect(&tree, "Pos_Row::placement_pin");
    assert!(find_rect(&tree, "RevertField_transform.translation").is_none());
    inspector.click(&tree, "PrefabOverridesBtn", MouseButton::Left);
    let popup = inspector.tree(200.0);
    assert_eq!(rect(&popup, "PrefabOverridesPopup").width, 192.0);
    rect(&popup, "PrefabOvrPlacementNote");
    let item = "PrefabOvrItem_100_name";
    let r = rect(&popup, item);
    assert_eq!(hover_name(&popup, r.x + 8.0, r.y + 10.0), item);
    let restore = "PrefabOvrRevert_100_name";
    let r = rect(&popup, restore);
    assert_eq!(hover_name(&popup, r.x + 9.0, r.y + 9.0), restore);
    for (_, node) in popup.iter().filter(|(_, node)| node.name.ends_with("::ovr_bar") || node.name.ends_with("::scrollbar") || node.name.ends_with("::divider")) {
        assert_eq!(node.style.corner_radius, 0.0, "{}", node.name);
        assert!(node.computed_rect.width <= 4.0 || node.computed_rect.height <= 4.0, "{}", node.name);
    }
    inspector.press(KeyCode::Escape);
    assert_eq!(prefab_ops::keyboard_target(&inspector.state).as_deref(), Some("PrefabOverridesBtn"));
    inspector.press(KeyCode::Space);
    inspector.tree(200.0);
    inspector.press(KeyCode::ArrowDown);
    assert_eq!(inspector.state.prefab_ui.keyboard.as_deref(), Some("PrefabOvrItem_100_transform.scale"));
    let popup = inspector.tree(200.0);
    let right_row = format!("EntityRow_{}", inspector.entity(201).to_bits());
    inspector.click(&popup, &right_row, MouseButton::Left);
    assert_eq!(inspector.state.open_menu, OpenMenu::None);
    assert_eq!(inspector.state.prefab_ui.owner, None);
    let right = inspector.tree(200.0);
    has_text(&right, "PrefabMemberRow::lbl", "Instance_Right");
    has_text(&right, "PrefabOverridesBtn::lbl", "Ovr (3)");
    rect(&right, "RevertField_active");
    assert!(find_rect(&right, "RevertField_sprite.order_in_layer").is_none());
    let scene_focus = inspector.state.focus_panel;
    inspector.click(&right, "PrefabSelectAssetBtn", MouseButton::Left);
    assert_eq!(inspector.state.focus_panel, scene_focus);
    assert_eq!(inspector.state.inspected_entity(), Some(inspector.entity(201)));
    let source = inspector.project.asset(SOURCE);
    assert_eq!(inspector.state.selected_asset.as_deref(), Some(source.as_path()));
    assert!(inspector.state.expanded_dirs.contains(source.parent().unwrap()));

    inspector.select(101);
    inspector.state.focused_input = FocusedInput::InspectorCanvas;
    inspector.state.numeric_field = Some("OrderInLayer".into());
    inspector.state.numeric_draft = "9".into();
    let draft = inspector.tree(200.0);
    inspector.click(&draft, &right_row, MouseButton::Left);
    assert_eq!(inspector.sprite(101).order_in_layer, 9);
    assert_eq!(inspector.sprite(201).order_in_layer, 0);
    assert_eq!(inspector.state.focused_input, FocusedInput::None);
    assert!(inspector.state.numeric_field.is_none() && inspector.state.numeric_draft.is_empty());

    inspector.select(101);
    inspector.state.focused_input = FocusedInput::InspectorCanvas;
    inspector.state.numeric_field = Some("OrderInLayer".into());
    inspector.state.numeric_draft = "11".into();
    inspector.tree(200.0);
    inspector.press(KeyCode::Tab);
    assert_eq!(inspector.sprite(101).order_in_layer, 11);
    assert_eq!(inspector.sprite(201).order_in_layer, 0);
    assert_eq!(inspector.state.focused_input, FocusedInput::None);
    assert_eq!(prefab_ops::keyboard_target(&inspector.state).as_deref(), Some("OrderDecBtn"));
}

#[test]
fn prefab_ui_fixture_headless_local_reverts_and_focus() {
    let mut inspector = changed_instances();
    inspector.select(101);
    // A 200 px inspector stacks properties. Exercise the normal focus reveal
    // before testing the row, which can initially be below the scroll clip.
    let initial = inspector.tree(200.0);
    let field = rect(&initial, "CanvasEdit_OrderInLayer");
    let body = rect(&initial, "InspectorBody");
    eprintln!("narrow Inspector before reveal: field={field:?}, body={body:?}");
    super::focus(&mut inspector.state, "RevertField_sprite.order_in_layer".into());
    let left = inspector.tree(200.0);
    let field = rect(&left, "CanvasEdit_OrderInLayer");
    assert!(field.y >= body.y && field.y + field.height <= body.y + body.height, "{field:?} outside {body:?}");
    hit_row(&left, &["OpenColor_Sprite", "RevertField_sprite.color"]);
    assert!(rect(&left, "OpenColor_Sprite").width >= 102.0);
    // The override now sits in the heading above the input and the two steppers.
    let caption = rect(&left, "OrderInLayerRow::lbl");
    let revert = rect(&left, "RevertField_sprite.order_in_layer");
    let controls = rect(&left, "OrderInLayerRow::controls");
    assert!(caption.width > 0.0 && caption.x + caption.width <= revert.x + 0.01);
    assert!(revert.y >= body.y && revert.y + revert.height <= controls.y + 0.01);
    assert!(caption.y + caption.height <= controls.y + 0.01);
    hit_row(&left, &["RevertField_sprite.order_in_layer"]);
    hit_row(&left, &["CanvasEdit_OrderInLayer", "OrderDecBtn", "OrderIncBtn"]);
    assert_eq!(inspector.sprite(101).order_in_layer, 5);
    super::focus(&mut inspector.state, "RevertField_sprite.color".into());
    let history = inspector.undo_len();
    inspector.press(KeyCode::Enter);
    assert_eq!(inspector.undo_len(), history + 1);
    assert_eq!(inspector.sprite(101).color, BLUE);
    assert_eq!(inspector.sprite(101).order_in_layer, 5);
    assert_eq!(inspector.sprite(201).color, GREEN);
    let left = inspector.tree(200.0);
    assert!(find_rect(&left, "RevertField_sprite.color").is_none());
    assert_eq!(prefab_ops::keyboard_target(&inspector.state).as_deref(), Some("OpenColor_Sprite"));
    super::focus(&mut inspector.state, "CompMenu_Sprite".into());
    let left = inspector.tree(200.0);
    inspector.click(&left, "CompMenu_Sprite", MouseButton::Left);
    let menu = inspector.tree(200.0);
    inspector.click(&menu, "CompCtx_RevertComp", MouseButton::Left);
    assert_eq!(inspector.sprite(101).order_in_layer, 0);
    let history = inspector.undo_len();
    inspector.state.focus_panel = FocusPanel::Hierarchy;
    let menu = crate::context_menus::build_hierarchy_context_menu(&inspector.app, &inspector.state);
    for control in ["HierDelBtn", "HierCutBtn", "UnparentBtn", "HierMoveUpBtn", "HierMoveDownBtn"] {
        assert!(menu.iter().any(|item| matches!(item, crate::menu_engine::MenuEntry::Item { id, enabled: false, .. } if id == control)), "{control}");
    }
    inspector.press(KeyCode::Delete);
    assert_eq!(inspector.undo_len(), history);
    assert_eq!(inspector.state.status_message, super::TOP_LOCK);
    rect(&inspector.tree(200.0), "InspPrefabBanner::lock0");
    inspector.select(100);
    let root = inspector.tree(200.0);
    inspector.click(&root, "PrefabRevertAllBtn", MouseButton::Left);
    let root_pos = inspector.app.world.get::<LocalTransform>(inspector.entity(100)).unwrap().translation;
    assert_eq!(root_pos, [-2.0, 0.0, 0.0]);
    assert_eq!(inspector.sprite(201).color, GREEN);

    let path = inspector.project.asset(SOURCE);
    let mut source: me_scene::format::PrefabAsset = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    source.entities.iter_mut().find(|record| record.stable_id == 10).unwrap().translation = root_pos;
    fs::write(&path, ron::to_string(&source).unwrap()).unwrap();
    prefab_ops::rescan_sources(&mut inspector.state, &mut inspector.app);
    let root = inspector.tree(200.0);
    inspector.click(&root, "PrefabOverridesBtn", MouseButton::Left);
    assert!(find_rect(&inspector.tree(200.0), "PrefabOvrPlacementNote").is_none());
    inspector.press(KeyCode::Escape);
    inspector.field(100, "transform.translation", &[0.0f32; 3]);
    let root = inspector.tree(200.0);
    inspector.click(&root, "PrefabOverridesBtn", MouseButton::Left);
    rect(&inspector.tree(200.0), "PrefabOvrPlacementNote");
}

#[test]
fn prefab_ui_fixture_headless_source_recovery_and_play_gate() {
    let mut inspector = changed_instances();
    inspector.select(201);
    let instance = inspector.entity(201);
    let source = inspector.project.asset(SOURCE);
    let bytes = fs::read(&source).unwrap();
    let version = me_scene::format::SCENE_SCHEMA_VERSION + 1;
    fs::write(&source, format!("(schema_version: {version})")).unwrap();
    prefab_ops::rescan_sources(&mut inspector.state, &mut inspector.app);
    assert!(matches!(inspector.node(201).source_state, PrefabSourceState::UnsupportedVersion { found_version, .. } if found_version == version));
    let unsupported = inspector.tree(200.0);
    has_text(&unsupported, "PrefabSourceRow::lbl", "Newer Schema");
    assert!(find_rect(&unsupported, "PrefabRescanSourceBtn").is_none());
    rect(&unsupported, "PrefabUnpackBtn");

    for broken in [None, Some(b"(broken:".as_slice())] {
        if let Some(bytes) = broken { fs::write(&source, bytes).unwrap(); } else { fs::remove_file(&source).unwrap(); }
        prefab_ops::rescan_sources(&mut inspector.state, &mut inspector.app);
        let broken_ui = inspector.tree(200.0);
        has_text(&broken_ui, "PrefabOverridesBtn::lbl", "Stored (3)");
        hit_row(&broken_ui, &["PrefabOverridesBtn", "PrefabRescanSourceBtn", "PrefabUnpackBtn"]);
        let tint = if broken.is_none() {
            assert_eq!(inspector.node(201).source_state, PrefabSourceState::MissingAsset);
            pk::WARN
        } else {
            assert!(matches!(inspector.node(201).source_state, PrefabSourceState::InvalidAsset { .. }));
            pk::ERR
        };
        assert_eq!(hierarchy_mark(&inspector.app, inspector.entity(200)).unwrap().1, tint);
        let history = inspector.undo_len();
        inspector.click(&broken_ui, "RevertField_sprite.color", MouseButton::Left);
        assert_eq!(inspector.undo_len(), history);
        assert_eq!(inspector.sprite(201).color, GREEN);
    }
    fs::write(&source, bytes).unwrap();
    let broken_ui = inspector.tree(200.0);
    inspector.click(&broken_ui, "PrefabRescanSourceBtn", MouseButton::Left);
    let recovered = inspector.tree(200.0);
    has_text(&recovered, "PrefabOverridesBtn::lbl", "Ovr (3)");
    assert_eq!(inspector.entity(201), instance);
    assert_eq!(inspector.sprite(201).color, GREEN);
    inspector.state.is_playing = true;
    let playing = inspector.tree(200.0);
    let history = inspector.undo_len();
    for id in ["PrefabRevertAllBtn", "PrefabRevertMenuBtn", "PrefabUnpackBtn", "RevertField_sprite.color"] {
        inspector.click(&playing, id, MouseButton::Left);
        assert_eq!(inspector.undo_len(), history);
    }
    inspector.state.is_playing = false;
    let recovered = inspector.tree(200.0);
    inspector.click(&recovered, "RevertField_sprite.color", MouseButton::Left);
    assert_eq!(inspector.sprite(201).color, BLUE);
    let right = inspector.tree(200.0);
    inspector.click(&right, "PrefabUnpackBtn", MouseButton::Left);
    assert!(inspector.app.world.get::<PrefabInstanceNode>(instance).is_none());
    inspector.state.undo(&mut inspector.app).unwrap();
    assert!(inspector.app.world.get::<PrefabInstanceNode>(instance).is_some());
    assert_eq!(inspector.state.focused_input, FocusedInput::None);
}

#[test]
fn prefab_ui_fixture_headless_added_and_removed_components() {
    let mut inspector = Inspector::new();
    inspector.select(101);
    let entity = inspector.entity(101);
    assert!(crate::control_actions::handle_unity_command("P2AddBox", &mut inspector.state, &mut inspector.app, None));
    inspector.state.focus_panel = FocusPanel::Inspector;
    super::focus(&mut inspector.state, "P2ColliderMenu".into());
    let added = inspector.tree(200.0);
    has_text(&added, "P2FoldCollider::added_badge", "+ Added");
    inspector.click(&added, "P2ColliderMenu", MouseButton::Left);
    let menu = inspector.tree(200.0);
    inspector.click(&menu, "CompCtx_RemoveAddedComp", MouseButton::Left);
    assert!(!inspector.node(101).overridden_fields.contains("collider_2d"));
    assert!(find_rect(&inspector.tree(200.0), "P2FoldCollider").is_none());

    let remove = me_scene::SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: "sprite".into(), value: None };
    inspector.state.commit_tx(&mut inspector.app, me_scene::TransactionBatch { label: "Remove Sprite Renderer".into(), ops: vec![remove] }).unwrap();
    super::focus(&mut inspector.state, "RevertRemovedComp_sprite".into());
    let removed = inspector.tree(200.0);
    assert!(rect(&removed, "PrefabRemovedComp_sprite").y < rect(&removed, "OpenAddCompBtn").y);
    inspector.click(&removed, "RevertRemovedComp_sprite", MouseButton::Left);
    assert_eq!(inspector.sprite(101).color, BLUE);
    let restored = inspector.tree(200.0);
    assert!(find_rect(&restored, "PrefabRemovedComp_sprite").is_none());
    assert_eq!(prefab_ops::keyboard_target(&inspector.state).as_deref(), Some("Fold_Sprite"));
}

#[test]
fn prefab_member_select_root_keeps_an_inspector_lock_and_then_jumps_without_an_edit() {
    let mut inspector = changed_instances();
    inspector.select(101);
    let (root, member) = (inspector.entity(100), inspector.entity(101));
    let history = inspector.undo_len();
    inspector.state.inspector_locked = true;
    inspector.state.locked_entity = Some(member);
    let locked = inspector.tree(200.0);
    inspector.click(&locked, "PrefabSelectRootBtn", MouseButton::Left);
    assert_eq!(inspector.state.inspected_entity(), Some(member));
    assert!(inspector.state.status_message.contains("Unlock the Inspector"));
    inspector.state.inspector_locked = false;
    inspector.state.locked_entity = None;
    inspector.state.hierarchy_search = "test-filter".into();
    let tree = inspector.tree(200.0);
    inspector.click(&tree, "PrefabSelectRootBtn", MouseButton::Left);
    assert_eq!(inspector.state.selected, Some(root));
    assert_eq!(inspector.state.inspected_entity(), Some(root));
    assert!(inspector.state.hierarchy_search.is_empty());
    assert_eq!(inspector.undo_len(), history);
}

#[test]
fn prefab_variant_inspector_sources_and_recovery() {
    use me_scene::{CanvasEntityBinding, PrefabSourceRegistry, SerializedUiNavigation, UiImage, UiNavigation, prefab_diff::PrefabFieldValue, prefab_variant::{PrefabVariantDocument, PrefabVariantOp}, transaction::PrefabApplyScope};
    const B: &str = "Prefabs/B.prefab.ron";
    const V1: &str = "Prefabs/V1.prefab.ron";
    const V2: &str = "Prefabs/V2.prefab.ron";
    const SIX: &str = "scenes/SixInstances.mscene.ron";
    const COLOR: &str = "ui_image.color";
    let project = Project::stage_fixture("assets/prefab-variants", &[B, V1, V2, SIX]);
    let base = project.asset(B);
    let sidecar = project.asset("Prefabs/B.prefab.ron.meta");
    let original_base = fs::read_to_string(&base).unwrap();
    let original_meta = fs::read_to_string(&sidecar).unwrap();
    let v1 = project.asset(V1);
    let mut doc = PrefabVariantDocument::from_ron(&fs::read_to_string(&v1).unwrap()).unwrap();
    let requested_guid = doc.base.guid.unwrap();
    let pending = "ui_navigation.select_on_up";
    let navigation = PrefabFieldValue::new(&CanvasEntityBinding::Entity(11)).unwrap();
    doc.set_patch(11, &pending.parse().unwrap(), Some(PrefabVariantOp::set(&navigation).unwrap())).unwrap();
    fs::write(&v1, doc.to_ron().unwrap()).unwrap();
    let v2 = project.asset(V2);
    let mut doc = PrefabVariantDocument::from_ron(&fs::read_to_string(&v2).unwrap()).unwrap();
    doc.set_patch(12, &"ui_navigation".parse().unwrap(), Some(PrefabVariantOp::Remove)).unwrap();
    fs::write(v2, doc.to_ron().unwrap()).unwrap();

    let mut inspector = Inspector::open(project, SIX);
    let origin = |inspector: &Inspector, id, key| super::origin_label(&inspector.app, inspector.entity(id), key);
    let color = |inspector: &Inspector, id| inspector.app.world.get::<UiImage>(inspector.entity(id)).unwrap().color;
    let red = [1.0, 0.0, 0.0, 1.0];
    let yellow = [1.0, 1.0, 0.0, 1.0];
    let cyan = [0.0, 1.0, 1.0, 1.0];
    assert_eq!([origin(&inspector, 101, COLOR), origin(&inspector, 201, COLOR), origin(&inspector, 301, COLOR), origin(&inspector, 501, COLOR)], ["Base", "Variant", "Instance", "Base"]);
    assert_eq!(origin(&inspector, 501, "tag"), "Variant");
    assert_eq!([color(&inspector, 101), color(&inspector, 201), color(&inspector, 301)], [red, GREEN, yellow]);
    assert_eq!(inspector.node(201).source_entity_id, 11);
    inspector.select(201);
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOrigin_ui_image.color", "Variant");
    assert!(find_rect(&tree, "OpenInstancePrefabBtn").is_none());
    has_text(&tree, "PrefabOrigin_tag", "Base");
    has_text(&tree, "PrefabOrigin_pending_ui_navigation.select_on_up", "Variant Pending");
    inspector.state.hovered = "PrefabOrigin_ui_image.color".into();
    assert!(super::hover_status(&inspector.app, &inspector.state).unwrap().contains("Base: #FF0000 → Variant: #00FF00"));
    hit_row(&tree, &["PrefabSelectBaseBtn"]);
    assert_eq!(super::base_path(&inspector.app, &inspector.state, inspector.node(201)), Some(base.clone()));

    let set_base_color = |color| original_base.replace("color: (1.0, 0.0, 0.0, 1.0)", color);
    fs::write(&base, set_base_color("color: (0.0, 1.0, 0.0, 1.0)")).unwrap();
    prefab_ops::rescan_sources(&mut inspector.state, &mut inspector.app);
    assert_eq!(color(&inspector, 501), GREEN);
    assert_eq!(origin(&inspector, 201, COLOR), "Variant");
    assert!(super::hover_status(&inspector.app, &inspector.state).unwrap().contains("Base: #00FF00 → Variant: #00FF00"));
    assert_eq!(origin(&inspector, 501, COLOR), "Base");

    inspector.select(301);
    let revert = "RevertField_ui_image.color";
    super::focus(&mut inspector.state, revert.into());
    let tree = inspector.tree(200.0);
    inspector.click(&tree, revert, MouseButton::Left);
    assert_eq!(color(&inspector, 301), GREEN);
    assert_eq!(origin(&inspector, 301, COLOR), "Variant");
    inspector.state.undo(&mut inspector.app).unwrap();
    assert_eq!(color(&inspector, 301), yellow);
    assert_eq!(origin(&inspector, 301, COLOR), "Instance");
    inspector.state.redo(&mut inspector.app).unwrap();
    assert_eq!(color(&inspector, 301), GREEN);
    let entity = inspector.entity(301);
    let remove = me_scene::SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: "ui_image".into(), value: None };
    inspector.state.commit_tx(&mut inspector.app, me_scene::TransactionBatch { label: "Remove Image".into(), ops: vec![remove] }).unwrap();
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOrigin_ui_image", "Instance Removed");
    inspector.state.undo(&mut inspector.app).unwrap();
    assert_eq!(color(&inspector, 301), GREEN);

    inspector.select(502);
    assert!(inspector.app.world.get::<UiNavigation>(inspector.entity(502)).is_none());
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOrigin_ui_navigation", "Variant Removed");
    inspector.field(502, "ui_navigation", &SerializedUiNavigation::default());
    assert!(inspector.app.world.get::<UiNavigation>(inspector.entity(502)).is_some());
    assert_eq!(origin(&inspector, 502, "ui_navigation"), "Instance");
    assert_eq!(origin(&inspector, 502, pending), "Instance");

    fs::remove_file(&base).unwrap();
    fs::remove_file(&sidecar).unwrap();
    prefab_ops::rescan_sources(&mut inspector.state, &mut inspector.app);
    inspector.select(401);
    let entity = inspector.entity(401);
    assert_eq!(color(&inspector, 401), GREEN);
    assert_eq!(origin(&inspector, 401, COLOR), "Stored");
    inspector.field(401, COLOR, &cyan);
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOverridesBtn::lbl", "Stored (1)");
    has_text(&tree, "PrefabVariantIssue::0", "Base Prefab is missing");
    has_text(&tree, "PrefabBaseGuid::0", "Base GUID:");
    assert!(find_rect(&tree, "PrefabSelectBaseBtn").is_none());
    assert!(find_rect(&tree, "PrefabRevertAllBtn").is_none());
    assert!(!super::fields::enabled(revert, &inspector.app, &inspector.state, entity));
    assert_eq!(super::apply::scope_reason(&inspector.app, &inspector.state, entity, &PrefabApplyScope::Field(COLOR.parse().unwrap())), Some("Prefab source unresolved"));
    let banner = rect(&tree, "InspPrefabBanner");
    let path_rows = tree.iter().filter(|(_, node)| node.name.starts_with("PrefabBasePath::") && !node.name.ends_with("::row")).collect::<Vec<_>>();
    assert!(path_rows.len() > 1);
    for (_, row) in path_rows {
        assert!(row.computed_rect.x >= banner.x && row.computed_rect.x + row.computed_rect.width <= banner.x + banner.width);
    }
    let rescan = "PrefabRescanSourceBtn";
    assert_eq!(rect(&tree, rescan).height, 24.0);
    hit_row(&tree, &[rescan]);
    let different_guid = "(guid: ((1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)), importer: Prefab, schema_version: 2)";
    fs::write(&base, set_base_color("color: (0.0, 0.0, 1.0, 1.0)")).unwrap();
    fs::write(&sidecar, different_guid).unwrap();
    inspector.click(&tree, rescan, MouseButton::Left);
    assert!(!super::resolved(inspector.node(401)));
    assert_eq!(color(&inspector, 401), cyan);
    let registry = inspector.app.world.resource::<PrefabSourceRegistry>();
    assert_eq!(registry.get(&inspector.node(401).source).unwrap().variant_issue.as_ref().unwrap().base.guid, Some(requested_guid));
    let tree = inspector.tree(200.0);
    fs::write(&sidecar, original_meta).unwrap();
    inspector.click(&tree, rescan, MouseButton::Left);
    assert_eq!(inspector.entity(401), entity);
    assert!(inspector.node(401).overridden_fields.contains(COLOR));
    assert_eq!([color(&inspector, 201), color(&inspector, 401), color(&inspector, 501)], [GREEN, cyan, BLUE]);
    assert_eq!([origin(&inspector, 201, COLOR), origin(&inspector, 401, COLOR), origin(&inspector, 501, COLOR)], ["Variant", "Instance", "Base"]);
    let tree = inspector.tree(200.0);
    has_text(&tree, "PrefabOrigin_ui_image.color", "Instance");
    assert!(find_rect(&tree, "PrefabVariantIssue::0").is_none());
    hit_row(&tree, &["PrefabSelectBaseBtn"]);
}

#[test]
fn prefab_audio_added_headers_use_existing_component_menus() {
    let mut inspector = Inspector::new();
    inspector.select(101);
    let entity_bits = inspector.entity(101).to_bits();
    inspector.state.commit_tx(&mut inspector.app, me_scene::TransactionBatch {
        label: "Add linked audio".into(),
        ops: vec![
            me_scene::SceneOp::SetAudioSource { entity_bits, value: Some(Default::default()) },
            me_scene::SceneOp::SetAudioListener { entity_bits, present: true },
        ],
    }).unwrap();
    let tree = inspector.tree(340.0);
    for header in ["Fold_Audio", "Fold_AudioLst"] {
        has_text(&tree, &format!("{header}::added_badge"), "+ Added");
    }
    for id in ["CompMenu_AudioSrc", "CompMenu_AudioLst"] {
        assert_eq!(tree.iter().filter(|(_, item)| item.name == id).count(), 1);
    }
    assert!(find_rect(&tree, "CompMenu_Audio").is_none());
    assert!(find_rect(&tree, "PrefabRemovedComp_audio_source").is_none());
    for (key, fold, control) in [
        ("audio_source.routing", "Fold_Audio", "AudioOutputGroupPickBtn"),
        ("audio_source.volume", "Fold_Audio", "AudioEdit_Volume"),
        ("audio_listener.enabled", "Fold_AudioLst", "AudioLstEnabledToggle"),
    ] {
        assert_eq!(super::fields::destination_fold(key).as_deref(), Some(fold));
        assert!(super::fields::field_controls(key, inspector.entity(101)).iter().any(|name| name == control));
    }
}
