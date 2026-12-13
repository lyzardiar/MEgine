//! Offscreen Project and Inspector replay through the production pointer, key and transaction routes.
use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::FocusedInput, workspace::find_rect};
use me_asset::{AssetMeta, ImporterKind};
use me_base::PhysicsMaterialCombine2D;
use me_ecs::LocalTransform;
use me_physics::RigidBody2D;
use me_scene::{SceneName, TransactionLog};
use me_ui::{FlexDir, UiStyle, WidgetKind};
use std::{fs, time::{SystemTime, UNIX_EPOCH}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

struct Editor {
    state: EditorState,
    input: EditorInputController,
    app: App,
    owner: Entity,
    root: PathBuf,
}

impl Editor {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/material-ui")
            .join(format!("{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(root.join("assets")).unwrap();
        let root = root.canonicalize().unwrap();
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        state.project_root = root.clone();
        state.assets_root = root.join("assets");
        state.current_dir = state.assets_root.clone();
        state.project_two_column = false;
        state.project_zoom = 32.0;
        let owner = app.world.spawn((SceneName("Surface owner".into()), LocalTransform::IDENTITY, RigidBody2D::default(),
            Collider2D { friction: 0.73, restitution: 0.35, ..Default::default() },
            TilemapCollider2D { friction: 0.65, restitution: 0.25, ..Default::default() })).id();
        state.select_entity(Some(owner), &app);
        Self { state, input: EditorInputController::default(), app, root, owner }
    }

    fn asset(&mut self, file: &str, name: &str, friction: f32) -> (PathBuf, AssetGuid) {
        let rel = format!("assets/{file}.pmat2d.ron");
        let path = self.root.join(&rel);
        let asset = PhysicsMaterial2DAsset { name: name.into(), friction, restitution: 1.0,
            restitution_combine: PhysicsMaterialCombine2D::Maximum, ..Default::default() };
        fs::write(&path, me_asset::physics_material_2d::encode(&asset).unwrap()).unwrap();
        let meta = AssetMeta::for_path(&rel, ImporterKind::PhysicsMaterial2D);
        meta.write(&path).unwrap();
        self.state.refresh_assets();
        crate::physics_material_2d::invalidate_index(&self.state);
        (path, meta.guid)
    }

    fn tree(&mut self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let height = 4000.0;
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(900.0), height: Some(height),
            direction: FlexDir::Row, ..Default::default() });
        tree.set_root(root);
        let inspector = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, height);
        tree.add_child(root, inspector);
        let project = crate::project_panel::build_project_body(&mut tree, &self.state, 380.0, 420.0);
        tree.add_child(root, project);
        tree.compute_layout(900.0, height);
        if picker::is_open(&self.state) {
            crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, 900.0, height);
            tree.compute_layout(900.0, height);
        }
        tree
    }

    fn point(&mut self, tree: &UiTree, id: &str) {
        let r = find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}"));
        let [x, y] = [r.x + r.width / 2.0, r.y + r.height / 2.0];
        assert_eq!(crate::controls_ctx::hover_name(tree, x, y), id);
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn mouse(&mut self, tree: &UiTree, phase: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, phase, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree(200.0);
        self.point(&tree, id);
        self.mouse(&tree, ElementState::Pressed);
        self.mouse(&tree, ElementState::Released);
    }

    fn key(&mut self, code: KeyCode, value: Option<&str>) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: value }, &mut self.state, &mut self.app, None);
        }
    }

    fn drag(&mut self, path: &Path, target: &str, valid: bool) {
        let tree = self.tree(320.0);
        let row = tree.iter().find(|(_, n)| n.name.starts_with("ProjItem_") && !n.name.contains("::")
            && crate::canvas_ops::project_drag_asset(&self.state, &n.name).is_some_and(|e| e.path == path)).unwrap().1.name.clone();
        self.point(&tree, &row);
        self.mouse(&tree, ElementState::Pressed);
        assert_eq!(self.state.inspected_entity(), Some(self.owner));
        let tree = self.tree(320.0);
        self.point(&tree, target);
        assert_eq!(self.state.physics_ui.material_hover, Some((self.owner, target == TILEMAP_PICK, valid)));
        self.mouse(&tree, ElementState::Released);
    }

    fn count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }

    fn slot(&self, tilemap: bool) -> Slot<'_> { Slot::read(&self.app.world, self.owner, tilemap).unwrap() }

    fn refresh(&mut self) {
        self.state.refresh_assets();
        crate::physics_material_2d::invalidate_index(&self.state);
        let index = crate::physics_material_2d::index(&self.state);
        me_scene::physics_material_2d::refresh_from_index(&mut self.app.world, index.as_ref().unwrap());
    }
}

fn lines(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter(|(_, n)| n.name.starts_with(prefix)).filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn physics_material_2d_picker_escape_and_empty_return_never_change_binding_or_file() {
    let mut e = Editor::new();
    let (path, ice) = e.asset("ice", "Ice Sheet", 0.1);
    let _ = e.asset("stone", "Rock", 0.8);
    let source = fs::read(&path).unwrap();
    let sidecar = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    e.click(COLLIDER_PICK);
    e.input.handle_ime_commit("ice", &mut e.state);
    e.key(KeyCode::Enter, None);
    assert_eq!(e.slot(false).guid, Some(ice));
    assert_eq!(e.count(), 1);
    e.click(COLLIDER_PICK);
    e.input.handle_ime_commit("找不到的材质", &mut e.state);
    e.key(KeyCode::Enter, None);
    assert!(picker::is_open(&e.state));
    assert_eq!(e.slot(false).guid, Some(ice));
    e.key(KeyCode::Escape, None);
    assert!(!picker::is_open(&e.state));
    assert_ne!(e.state.focused_input, FocusedInput::PhysicsMaterialSearch);
    e.click(COLLIDER_PICK);
    e.input.handle_ime_commit("rock", &mut e.state);
    e.key(KeyCode::Escape, None);
    assert_eq!(e.count(), 1);
    assert_eq!(e.slot(false).guid, Some(ice));
    assert_eq!(fs::read(&path).unwrap(), source);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), sidecar);
}

#[test]
fn physics_material_2d_inspector_picker_drag_and_history_keep_inline_bits() {
    let mut e = Editor::new();
    let (_, ice) = e.asset("ice", "Skating", 0.0);
    let (rubber_path, rubber) = e.asset("pad", "SuperBounce", 0.4);
    e.click(COLLIDER_PICK);
    e.input.handle_ime_commit("bOuNcE", &mut e.state);
    e.key(KeyCode::KeyW, Some("w"));
    e.key(KeyCode::Backspace, None);
    let tree = e.tree(200.0);
    assert!(find_rect(&tree, &format!("P2MatPick_{rubber}")).is_some());
    assert!(find_rect(&tree, &format!("P2MatPick_{ice}")).is_none());
    e.key(KeyCode::Enter, None);
    assert_eq!(e.slot(false).guid, Some(rubber));
    assert_eq!(e.slot(false).hint, "assets/pad.pmat2d.ron");
    assert_eq!(e.count(), 1);
    e.drag(&rubber_path, COLLIDER_PICK, true);
    assert_eq!(e.count(), 1);
    let ice_path = e.root.join("assets/ice.pmat2d.ron");
    e.drag(&ice_path, COLLIDER_PICK, true);
    e.drag(&rubber_path, TILEMAP_PICK, true);
    assert_eq!(e.count(), 3);
    assert_eq!(e.slot(false).guid, Some(ice));
    assert_eq!(e.slot(true).guid, Some(rubber));
    let tree = e.tree(200.0);
    assert!(lines(&tree, "P2ColliderEffCard::source").contains("Shared Material"));
    assert!(lines(&tree, "P2TilemapEffCard::values").contains("Maximum"));
    assert!(find_rect(&tree, "CanvasEdit_P2_Density_0").is_some());
    assert!(find_rect(&tree, "CanvasEdit_P2_Friction_0").is_none());
    assert!(find_rect(&tree, "CanvasEdit_P2_TileFriction_0").is_none());
    e.click("P2TilemapMatClear");
    assert_eq!(e.slot(true).guid, None);
    assert_eq!(e.slot(true).hint, "");
    assert_eq!(e.slot(true).friction.to_bits(), 0.65f32.to_bits());
    assert_eq!(e.slot(true).restitution.to_bits(), 0.25f32.to_bits());
    e.click("P2ColliderMatClear");
    assert_eq!(e.slot(false).friction.to_bits(), 0.73f32.to_bits());
    assert_eq!(e.slot(false).restitution.to_bits(), 0.35f32.to_bits());
    assert_eq!(e.count(), 5);
    for expected in ["Clear", "Clear", "Assign", "Assign", "Assign"] {
        assert!(e.state.undo(&mut e.app).unwrap().starts_with(expected));
    }
    assert_eq!(e.slot(false).guid, None);
    for _ in 0..3 { e.state.redo(&mut e.app).unwrap(); }
    assert_eq!(e.slot(false).guid, Some(ice));
    assert_eq!(e.slot(true).guid, Some(rubber));
}

#[test]
fn physics_material_2d_inspector_fault_recovery_readonly_and_stale_draft() {
    let mut e = Editor::new();
    let (path, guid) = e.asset("ice", "Ice", 0.0);
    assert!(crate::physics_2d::begin_field("CanvasEdit_P2_Friction_0", &mut e.state, &e.app));
    e.state.numeric_draft = "73.0".into();
    assert!(drop_asset(&mut e.state, &mut e.app, COLLIDER_PICK, &path));
    crate::physics_2d::commit_field(&mut e.state, &mut e.app, true);
    assert_eq!(e.slot(false).friction.to_bits(), 0.73f32.to_bits());
    let bytes = fs::read(&path).unwrap();
    for source in [None, Some("(schema_version: 1, restitution: 4)"), Some("(schema_version: 9)")] {
        if let Some(source) = source { fs::write(&path, source).unwrap(); } else { fs::remove_file(&path).unwrap(); }
        e.refresh();
        let tree = e.tree(200.0);
        assert_eq!(e.slot(false).guid, Some(guid));
        assert_eq!(e.slot(false).hint, "assets/ice.pmat2d.ron");
        assert!(lines(&tree, "P2ColliderEffCard::source").contains("Fallback to Inline"));
        assert!(lines(&tree, "P2ColliderEffCard::values").contains("0.73"));
        assert!(find_rect(&tree, "CanvasEdit_P2_Friction_0").is_none());
        for id in ["P2ColliderMatRebind", "P2ColliderMatClear"] {
            let rect = find_rect(&tree, id).unwrap();
            assert!(rect.width > 120.0 && rect.x + rect.width <= 200.0);
            e.point(&tree, id);
        }
        if source.is_some() { e.drag(&path, TILEMAP_PICK, false); }
        assert_eq!(e.count(), 1);
    }
    fs::write(&path, bytes).unwrap();
    e.refresh();
    assert!(lines(&e.tree(200.0), "P2ColliderEffCard::source").contains("Shared Material"));
    for play in [false, true] {
        e.state.is_playing = play;
        if !play { e.state.locked_entities.insert(e.owner.to_bits()); }
        let tree = e.tree(200.0);
        assert!(find_rect(&tree, COLLIDER_PICK).is_none());
        assert!(command("P2ColliderMatClear", &mut e.state, &mut e.app));
        assert_eq!(e.slot(false).guid, Some(guid));
        assert_eq!(e.count(), 1);
        e.state.locked_entities.clear();
    }
    e.state.is_playing = false;
    e.click(TILEMAP_PICK);
    e.key(KeyCode::Delete, None);
    e.key(KeyCode::Space, Some(" "));
    e.key(KeyCode::Escape, None);
    assert_eq!(e.state.focused_input, FocusedInput::None);
    assert_eq!(e.state.inspected_entity(), Some(e.owner));
    assert_eq!(e.count(), 1);
}

#[test]
fn physics_material_2d_inspector_new_picker_owner_and_play_override() {
    let mut e = Editor::new();
    e.click(TILEMAP_PICK);
    e.click("P2MatPickerCreateBtn");
    let guid = e.slot(true).guid.expect("new material assigned");
    let path = e.root.join(e.slot(true).hint);
    assert!(path.is_file() && AssetMeta::sidecar_path(&path).is_file());
    assert_eq!(e.state.inspected_entity(), Some(e.owner));
    assert_eq!(e.count(), 1);
    e.click("P2TilemapMatLocate");
    assert_eq!(e.state.inspected_entity(), Some(e.owner));
    assert_eq!(e.count(), 1);
    let other = e.app.world.spawn((SceneName("Other".into()), LocalTransform::IDENTITY, Collider2D::default())).id();
    e.click(COLLIDER_PICK);
    e.state.select_entity(Some(other), &e.app);
    assert!(!picker::is_open(&e.state));
    assert!(finish_drop(&mut e.state, &mut e.app, COLLIDER_PICK, &path, Some(e.owner)));
    assert_eq!(e.app.world.get::<Collider2D>(other).unwrap().material, None);
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(e.owner);
    e.app.world.get_mut::<Collider2D>(e.owner).unwrap().is_sensor = true;
    assert!(drop_asset(&mut e.state, &mut e.app, COLLIDER_PICK, &path));
    assert_eq!(e.slot(false).guid, Some(guid));
    assert_eq!(e.app.world.get::<Collider2D>(other).unwrap().material, None);
    e.state.is_playing = true;
    let clone = PhysicsMaterial2DData { restitution: 0.875, ..Default::default() };
    e.app.world.resource_mut::<PhysicsMaterial2DRegistry>().set_play_override(guid, clone).unwrap();
    let tree = e.tree(220.0);
    assert!(lines(&tree, "P2TilemapEffCard::source").contains("Runtime Material Override"));
    assert!(lines(&tree, "P2TilemapEffCard::values").contains("0.875"));
    assert!(find_rect(&tree, TILEMAP_PICK).is_none());
    assert_eq!(e.count(), 2);
}

#[test]
fn physics_material_2d_inspector_broken_file_follows_guid_and_rejects_duplicate() {
    let mut e = Editor::new();
    let (old, guid) = e.asset("old", "Original", 0.3);
    assert!(drop_asset(&mut e.state, &mut e.app, COLLIDER_PICK, &old));
    let moved = e.state.assets_root.join("moved.pmat2d.ron");
    fs::rename(&old, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&old), AssetMeta::sidecar_path(&moved)).unwrap();
    fs::write(&moved, "(schema_version: 9)").unwrap();
    fs::write(&old, me_asset::physics_material_2d::encode(&PhysicsMaterial2DAsset::default()).unwrap()).unwrap();
    let mut replacement = AssetMeta::for_path("assets/old.pmat2d.ron", ImporterKind::PhysicsMaterial2D);
    replacement.guid = AssetGuid::from_hash(b"replacement-at-old-path");
    replacement.write(&old).unwrap();
    e.refresh();
    assert_eq!(e.slot(false).guid, Some(guid));
    assert_eq!(e.slot(false).hint, "assets/old.pmat2d.ron");
    let tree = e.tree(200.0);
    let label = tree.iter().find(|(_, n)| n.name == COLLIDER_PICK).unwrap().1.accessible_label.as_deref().unwrap();
    assert!(label.contains("moved.pmat2d.ron"), "{label}");
    e.click("P2ColliderMatLocate");
    assert_eq!(e.state.selected_asset.as_ref(), Some(&moved));
    assert_eq!(e.count(), 1);

    e.state.selected_asset = None;
    e.state.select_entity(Some(e.owner), &e.app);
    let duplicate = e.state.assets_root.join("duplicate.pmat2d.ron");
    fs::copy(&moved, &duplicate).unwrap();
    fs::copy(AssetMeta::sidecar_path(&moved), AssetMeta::sidecar_path(&duplicate)).unwrap();
    e.refresh();
    let tree = e.tree(200.0);
    assert!(find_rect(&tree, "P2ColliderMatLocate").is_none());
    assert!(command("P2ColliderMatLocate", &mut e.state, &mut e.app));
    assert!(e.state.selected_asset.is_none());
    assert_eq!(e.slot(false).guid, Some(guid));
    assert_eq!(e.count(), 1);
}
