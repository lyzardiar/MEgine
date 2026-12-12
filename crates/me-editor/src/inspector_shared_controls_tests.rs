use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, SplitAxis, UiNode, UiRect, UiTree, WidgetKind};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

struct Probe {
    app: App,
    state: EditorState,
    input: EditorInputController,
    size: [f32; 2],
    entity: Entity,
}

impl Probe {
    fn new(width: f32, name: &str, scene: Option<&str>) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let mut state = EditorState::for_project(root.clone(), me_project::asset_mount(&root));
        let mut app = crate::build_editor_app(true);
        if let Some(scene) = scene { state.open_scene_document(&root.join(scene), &mut app).unwrap(); }
        state.select_by_name(&mut app, name);
        let entity = state.selected.expect(name);
        state.focus_panel = FocusPanel::Inspector;
        state.show_activity_bar = false;
        state.scene_dirty = false;
        let size = [if width == 200.0 { 873.0 } else { 1600.0 }, 900.0];
        let span = size[0] - crate::dock_host::DOCK_SPLIT_PX;
        let pane = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - width + 0.25) / span,
            first: pane("scene_view"), second: pane("inspector") };
        state.dock.maximized = None;
        app.tick_edit_only();
        Self { app, state, input: EditorInputController::default(), size, entity }
    }

    fn tree(&mut self) -> UiTree {
        let [w, h] = self.size;
        crate::workspace::layout_published_workspace(&mut self.app, &self.state, w, h)
    }

    fn click(&mut self, name: &str) {
        let mut tree = self.tree();
        let viewport = rect(&tree, "InspectorBody");
        let target = rect(&tree, name);
        if target.y < viewport.y || bottom(target) > bottom(viewport) {
            self.state.insp_scroll = (self.state.insp_scroll + target.y - viewport.y - 20.0).max(0.0);
            tree = self.tree();
        }
        self.click_point(&tree, center(rect(&tree, name)), name);
    }

    fn click_point(&mut self, tree: &UiTree, point: [f32; 2], expected: &str) {
        if !expected.is_empty() { assert_eq!(hover_name(tree, point[0], point[1]), expected); }
        self.input.cursor_px = point;
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn tap(&mut self, code: KeyCode) { self.key(code, ModifiersState::empty(), None); }

    fn replace_number(&mut self, draft: &str) {
        self.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
        self.key(KeyCode::Digit9, ModifiersState::empty(), Some(draft));
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn sprite(&self) -> &me_render::SpriteRenderer { self.app.world.get(self.entity).unwrap() }
    fn particle(&self) -> &me_vfx::ParticleSystem2D { self.app.world.get(self.entity).unwrap() }
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a UiNode {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing {id}"))
}

fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }
fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
fn near(a: f32, b: f32) { assert!((a - b).abs() <= 1.0, "{a} vs {b}"); }

const CANVAS: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";

#[path = "inspector_shared_controls_tests/textures.rs"]
mod textures;

#[test]
fn canvas_inspector_geometry_and_text() {
    for width in [200.0, 368.0, 424.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let tree = p.tree();
        let x = rect(&tree, "CanvasEdit_RectLeft");
        let y = rect(&tree, "CanvasEdit_RectTop");
        near(x.y, y.y);
        near(x.x, rect(&tree, "CanvasEdit_RectRight").x);
        near(y.x, rect(&tree, "CanvasEdit_RectBottom").x);
        assert!(x.width >= 60.0 && x.x + x.width <= y.x);
        assert!(rect(&tree, "CanvasEdit_UiText").width >= width - 32.0);
        assert!(crate::workspace::find_rect(&tree, "VirtualCamera2D_Section").is_none());
        assert!(crate::workspace::find_rect(&tree, "CanvasEdit_AnchorMinX").is_none());
        p.click("Fold_RectAnchors");
        let tree = p.tree();
        for name in ["AnchorMinX", "AnchorMinY", "AnchorMaxX", "AnchorMaxY", "PivotX", "PivotY"] {
            assert!(rect(&tree, &format!("CanvasEdit_{name}")).width >= 64.0);
        }
        p.click("Fold_RectAnchors");
        let before = p.app.world.get::<me_scene::UiText>(p.entity).unwrap().clone();
        p.click("CanvasPick_UiAlignHPickBtn_2");
        p.click("CanvasPick_UiAlignVPickBtn_2");
        p.click("UiTextRichToggle");
        let text = p.app.world.get::<me_scene::UiText>(p.entity).unwrap();
        assert_eq!(text.h_align, me_scene::UiTextAlignH::Right);
        assert_eq!(text.v_align, me_scene::UiTextAlignV::Bottom);
        assert_ne!(text.rich_text, before.rich_text);
    }
}

#[test]
fn canvas_inspector_sprite_search_bind_clear() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let image = p.tree();
    near(rect(&image, "CanvasEdit_RectPosX").y, rect(&image, "CanvasEdit_RectPosY").y);
    near(rect(&image, "CanvasEdit_RectWidth").y, rect(&image, "CanvasEdit_RectHeight").y);
    near(rect(&image, "OpenColor_UiImage").x, rect(&image, "UiImgSpritePickBtn").x);
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyH, ModifiersState::empty(), Some("hero_sentinel"));
    let node = p.tree();
    let name = node.iter().find(|(_, n)| n.accessible_label.as_deref() == Some("hero_sentinel.png")).unwrap().1.name.clone();
    p.click(&name);
    assert!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_path.ends_with("hero_sentinel.png"));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyN, ModifiersState::empty(), Some("none"));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_path.is_empty());
}

#[test]
fn sprite_browser_native_search_selection_composition_and_grid_focus() {
    use winit::event::Ime;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    p.state.game_window_focus(&mut p.app, true);
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("old query"));
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::selection").is_some());
    p.state.sync_replay_ime(&mut p.app);
    p.state.route_native_ime(&mut p.app, Ime::Preedit("猫".into(), Some((3, 3))));
    p.tap(KeyCode::Enter);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::preedit").is_some());
    p.state.route_native_ime(&mut p.app, Ime::Commit("猫xy".into()));
    p.tap(KeyCode::Home);
    p.tap(KeyCode::Delete);
    p.key(KeyCode::ArrowRight, ModifiersState::SHIFT, None);
    p.key(KeyCode::KeyB, ModifiersState::empty(), Some("熊"));
    assert!(matches!(&node(&p.tree(), "SpriteBrowserSearch::value").kind, WidgetKind::TextInput {value, ..} if value == "熊y"));
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowser::empty").is_some());
    p.tap(KeyCode::Tab);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::caret").is_none());
    p.tap(KeyCode::Delete);
    p.tap(KeyCode::Escape);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
}

#[test]
fn sprite_browser_scene_sprite_swap_shows_only_the_referenced_slice() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let path = "sprite-atlas-pixel-perfect/Textures/Panel.png";
    let index = p.state.asset_index.iter().position(|entry| entry.path.ends_with(path)).unwrap();
    let sprite = me_scene::CanvasSpriteRef { guid: None, path: p.state.rel_path(&p.state.asset_index[index].path), slice_id: 3 };
    let mut button = me_scene::UiButton::default();
    button.sprites.hovered = Some(sprite.clone());
    p.app.world.spawn((LocalTransform::default(), button));
    let transient = me_scene::UiText { inline_sprite_bindings: vec![me_scene::InlineSpriteBinding {
        key: "transient".into(), sprite: me_scene::InlineSpriteRef { slice_id: 0, ..sprite.clone() }, ..Default::default()
    }], ..Default::default() };
    let inline_owner = p.app.world.spawn((LocalTransform::default(), me_scene::TransientSceneEntity, transient)).id();
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    let name = format!("CanvasPick_UiImgSpritePickBtn_{index}-3::thumbnail");
    let tree = p.tree();
    let thumb = rect(&tree, &name);
    let ids: Vec<_> = tree.iter().filter_map(|(_, n)| match &n.kind {
        WidgetKind::ViewportSlot { view_id, .. } if crate::inspector_2d::sprite_browser::slot(*view_id) => Some(*view_id),
        _ => None,
    }).collect();
    assert_eq!(ids.len(), 1);
    let reference = crate::inspector_2d::sprite_browser::reference(&p.state, ids[0]).unwrap();
    assert_eq!((reference.path, reference.slice_id), (sprite.path, 3));
    p.click("SpriteBrowserZoom");
    assert!(rect(&p.tree(), &name).width > thumb.width);
    p.click("SpriteBrowserZoomOut");
    near(rect(&p.tree(), &name).width, thumb.width);
    p.tap(KeyCode::Escape);
    p.app.world.entity_mut(inline_owner).remove::<me_scene::TransientSceneEntity>();
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, &format!("CanvasPick_UiImgSpritePickBtn_{index}::thumbnail")).is_some());
    assert!(crate::workspace::find_rect(&tree, &name).is_some());
}

fn isolated_identity_sprite(p: &mut Probe) -> (me_project::StagingDir, std::path::PathBuf) {
    let scratch = p.state.project_root.join("tmp/docs-artifacts/sprite-picker-identity");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    p.state.project_root = project.path().to_owned();
    p.state.assets_root = assets.clone();
    p.state.current_dir = assets.clone();
    let path = assets.join("sprite.png");
    image::RgbaImage::new(16, 16).save(&path).unwrap();
    (project, path)
}

#[test]
fn sprite_browser_identity_stale_clicks_and_enter_preserve_image_and_history() {
    use me_asset::{AssetMeta, ImporterKind, SpriteMode};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let mut meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice = meta.sprite.add_slice("Corner".into(), [0, 0, 8, 8]).unwrap();
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    let index = p.state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    let whole = format!("CanvasPick_UiImgSpritePickBtn_{index}");
    let cell = format!("{whole}-{slice}");
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    let old = p.tree();
    meta.guid = me_base::AssetGuid::from_hash(b"external replacement");
    meta.write(&path).unwrap();
    // No refresh yet: the old index still agrees, the sidecar does not.
    p.click_point(&old, center(rect(&old, &whole)), &whole);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    let current = p.tree();
    p.click_point(&old, center(rect(&old, &cell)), &cell);
    assert_eq!(p.history(), history);
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    meta.sprite.slices[0].rect_px = [8, 8, 8, 8];
    meta.write(&path).unwrap();
    p.click_point(&current, center(rect(&current, &cell)), &cell);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
    // The same slice ID and name survived; a new pivot constitutes a changed region.
    meta.sprite.slices[0].pivot = Some([0.25, 0.75]);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
    p.state.refresh_assets(); // An unchanged identity survives an unrelated refresh.
    p.tap(KeyCode::Enter);
    let assigned = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert_eq!((assigned.sprite_guid, assigned.sprite_slice_id), (Some(meta.guid), slice));
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
}

#[test]
fn sprite_browser_identity_missing_known_meta_is_not_recreated_but_first_import_is_allowed() {
    use me_asset::{AssetMeta, ImporterKind};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.write(&path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    p.state.refresh_assets();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    std::fs::remove_file(&sidecar).unwrap();
    p.tap(KeyCode::Enter);
    assert!(!sidecar.exists());
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    p.tap(KeyCode::Enter);
    assert_eq!(AssetMeta::read(&path, "assets/sprite.png", ImporterKind::Sprite).unwrap().guid, meta.guid);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_guid, Some(meta.guid));
    assert_eq!(p.history().0, history.0 + 1);
}

#[test]
fn canvas_image_sprite_picker_keeps_only_unique_nonempty_regions_and_regular_sources() {
    use me_asset::{AssetMeta, ImporterKind, SpriteMode};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let assets = path.parent().unwrap();
    let mut meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let keep = meta.sprite.add_slice("Keep".into(), [0, 0, 8, 8]).unwrap();
    let duplicate = meta.sprite.add_slice("First".into(), [8, 0, 8, 8]).unwrap();
    for (name, rect) in [("Also first", [0, 8, 8, 8]), ("Empty", [0, 8, 0, 8]), ("Wrap", [u32::MAX, 0, 8, 8])] {
        meta.sprite.add_slice(name.into(), [8, 8, 8, 8]).unwrap();
        let slice = meta.sprite.slices.last_mut().unwrap();
        if name == "Also first" { slice.id = duplicate; }
        slice.rect_px = rect;
    }
    let sidecar = AssetMeta::sidecar_path(&path);
    let raw = ron::to_string(&meta).unwrap();
    std::fs::write(&sidecar, &raw).unwrap();
    // A lone directory masquerading as a sidecar must not enable first import.
    let folder = assets.join("Broken");
    std::fs::create_dir(&folder).unwrap();
    let broken = folder.join("other.png");
    std::fs::copy(&path, &broken).unwrap();
    std::fs::create_dir(AssetMeta::sidecar_path(&broken)).unwrap();
    p.state.refresh_assets();
    let choices = crate::inspector_2d_actions::sprite_choices(&p.state);
    assert_eq!(choices.iter().map(|row| row.1).collect::<Vec<_>>(), [0, keep]);
    assert_eq!(std::fs::read_to_string(sidecar).unwrap(), raw);
    let copy = assets.join("Duplicate.png");
    std::fs::copy(&path, &copy).unwrap();
    std::fs::write(AssetMeta::sidecar_path(&copy), raw).unwrap();
    p.state.refresh_assets();
    assert!(crate::inspector_2d_actions::sprite_choices(&p.state).is_empty());
}

#[test]
fn canvas_image_sprite_picker_excludes_texture_imports_and_invalid_sidecars() {
    use me_asset::{AssetMeta, ImporterKind};

    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, sprite) = isolated_identity_sprite(&mut p);
    let assets = sprite.parent().unwrap();
    let sprite_meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    sprite_meta.write(&sprite).unwrap();
    for (name, importer) in [
        ("raw-image.png", ImporterKind::TextureColor),
        ("normal.png", ImporterKind::TextureNormal),
    ] {
        let path = assets.join(name);
        std::fs::copy(&sprite, &path).unwrap();
        AssetMeta::for_path(&p.state.rel_path(&path), importer).write(&path).unwrap();
    }
    let broken = assets.join("broken.png");
    std::fs::copy(&sprite, &broken).unwrap();
    std::fs::write(AssetMeta::sidecar_path(&broken), b"invalid sidecar").unwrap();
    let first_import = assets.join("unimported.png");
    std::fs::copy(&sprite, &first_import).unwrap();

    p.state.refresh_assets();
    let mut names: Vec<_> = crate::inspector_2d_actions::sprite_choices(&p.state)
        .into_iter().map(|(index, _, _)| p.state.asset_index[index].name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["sprite.png", "unimported.png"]);

    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyR, ModifiersState::empty(), Some("raw-image"));
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowser::empty").is_some());
    p.tap(KeyCode::Enter);
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.close_menus();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    p.tap(KeyCode::Enter);
    let assigned = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert_eq!((assigned.sprite_guid, assigned.sprite_path.as_str()), (Some(sprite_meta.guid), "assets/sprite.png"));
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));

    let sidecar = AssetMeta::sidecar_path(&first_import);
    assert!(!sidecar.exists());
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyU, ModifiersState::empty(), Some("unimported"));
    p.tap(KeyCode::Enter);
    let expected = AssetMeta::for_path("assets/unimported.png", ImporterKind::Sprite);
    let imported = AssetMeta::read(&first_import, "assets/unimported.png", ImporterKind::TextureColor).unwrap();
    assert_eq!((imported.guid, imported.importer), (expected.guid, ImporterKind::Sprite));
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_guid, Some(expected.guid));
    assert_eq!(p.history().0, history.0 + 1);
}

#[test]
fn canvas_inspector_sprite_slice_round_trip() {
    let path = "sprite-atlas-pixel-perfect/Textures/Panel.png";
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let index = p.state.asset_index.iter().position(|entry| entry.path.ends_with(path)).unwrap();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    p.click(&format!("CanvasPick_UiImgSpritePickBtn_{index}-3"));
    let image = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert!(image.sprite_path.ends_with(path));
    assert!(image.sprite_guid.is_some());
    assert_eq!(image.sprite_slice_id, 3);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));

    let mut p = Probe::new(200.0, "GemWest_FlipX", Some("assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron"));
    let before = p.sprite().clone();
    p.click("SpriteAssetPickBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    p.tap(KeyCode::Tab);
    p.tap(KeyCode::ArrowRight);
    p.tap(KeyCode::Enter);
    assert_eq!(p.sprite().sprite_slice_id, 3);
    assert!(p.sprite().sprite_path.ends_with(path));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.sprite(), &before);
}

#[test]
fn canvas_inspector_color_wheel_transactions() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let before = color(&p);
    let history = p.history();
    p.click("OpenColor_UiImage");
    let tree = p.tree();
    let wheel = rect(&tree, "ColorWheel");
    let [x, y] = center(wheel);
    p.click_point(&tree, [x, y - 0.44 * wheel.height], "ColorWheel");
    assert_eq!(color(&p), before);
    p.input.cursor_px = [x, y];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    p.input.handle_cursor_moved(x + 0.2 * wheel.width, y, Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.history(), history);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
    let [r,g,b,_] = color(&p);
    assert!(g > r && r > b && (g - 0.5).abs() < 0.01, "{r} {g} {b}");
    assert_eq!(p.history().0, history.0 + 1);
    p.click("ColorHex");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("#11223380"));
    p.tap(KeyCode::Enter);
    let expected = [17.,34.,51.,128.].map(|v| v / 255.);
    assert_eq!(color(&p), expected);
    p.click("ColorValueG");
    p.key(KeyCode::Digit9, ModifiersState::empty(), Some("999"));
    p.tap(KeyCode::Enter);
    assert_eq!(color(&p), expected);
    p.tap(KeyCode::Escape);
    p.click("ColorHex");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("AABBCC"));
    p.tap(KeyCode::Enter);
    assert_eq!(color(&p), [170.,187.,204.,128.].map(|v| v / 255.));
    let checkpoint = p.history();
    let tree = p.tree();
    p.input.cursor_px = center(rect(&tree, "Slider_ColorR"));
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    assert!((color(&p)[0] - 0.5).abs() < 0.01);
    p.tap(KeyCode::Escape);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
    assert_eq!(color(&p), [170.,187.,204.,128.].map(|v| v / 255.));
    assert_eq!(p.history(), checkpoint);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), expected);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), [r,g,b,1.0]);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), before);
}

#[test]
fn canvas_inspector_color_numeric_edit_uses_the_caret_and_commits_once() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let before = color(&p);
    let history = p.history();
    let draft = |p: &mut Probe, expected: &str| {
        assert!(matches!(&node(&p.tree(), "ColorValueR").kind,
            WidgetKind::TextInput { value, focused: true, .. } if value == expected));
    };
    p.click("OpenColor_UiImage");
    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    p.tap(KeyCode::Home);
    p.tap(KeyCode::Delete);
    draft(&mut p, "23");
    let tree = p.tree();
    near(rect(&tree, "ColorValueR::caret").x, rect(&tree, "ColorValueR::editor").x);
    assert_eq!((color(&p), p.history()), (before, history));
    p.tap(KeyCode::Enter);
    let mut committed = before;
    committed[0] = 23.0 / 255.0;
    assert_eq!(color(&p), committed);
    assert_eq!(p.history().0, history.0 + 1);

    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    p.tap(KeyCode::Home);
    p.key(KeyCode::ArrowRight, ModifiersState::SHIFT, None);
    let tree = p.tree();
    let selection = rect(&tree, "ColorValueR::selection");
    let editor = rect(&tree, "ColorValueR::editor");
    near(selection.x, editor.x);
    assert!(selection.width > 0.0);
    near(selection.x + selection.width, rect(&tree, "ColorValueR::caret").x);
    p.key(KeyCode::Digit2, ModifiersState::empty(), Some("2"));
    draft(&mut p, "223");
    let tree = p.tree();
    let caret = rect(&tree, "ColorValueR::caret");
    p.tap(KeyCode::End);
    let tree = p.tree();
    p.click_point(&tree, [caret.x, center(caret)[1]], "ColorValueR");
    p.tap(KeyCode::Backspace);
    draft(&mut p, "23");
    p.tap(KeyCode::End);
    p.tap(KeyCode::Backspace);
    draft(&mut p, "2");
    p.tap(KeyCode::Escape);
    assert_eq!(color(&p), committed);
    assert_eq!(p.history().0, history.0 + 1);

    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    let tree = p.tree();
    p.click_point(&tree, [10.0, 72.0], "");
    assert!(p.state.open_menu == crate::state::OpenMenu::None);
    assert_eq!(color(&p)[0], 123.0 / 255.0);
    assert_eq!(p.history().0, history.0 + 2);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), committed);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), before);
}

#[test]
fn canvas_inspector_color_wheel_modes_retain_invalid_input_and_undo() {
    let mut p = Probe::new(200.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let edit = |p: &mut Probe, field: &str, text: &str| {
        p.click(field);
        p.replace_number(text);
        p.tap(KeyCode::Enter);
    };
    p.click("OpenColor_UiImage");
    edit(&mut p, "ColorHex", "00000080");
    p.click("ColorModeFloat");
    edit(&mut p, "ColorValueR", "0.125");
    let rgba = [0.125, 0.0, 0.0, 128.0 / 255.0];
    assert_eq!(color(&p), rgba);

    let checkpoint = p.history();
    for (id, invalid, error) in [
        ("ColorValueR", "-0.1", "0 to 1"),
        ("ColorValueG", "1.01", "0 to 1"),
        ("ColorValueB", "NaN", "0 to 1"),
        ("ColorValueA", "inf", "0 to 1"),
        ("ColorHex", "F0ZXAAT", "6 or 8"),
    ] {
        edit(&mut p, id, invalid);
        p.tap(KeyCode::Tab);
        p.click("ColorClose");
        let tree = p.tree();
        p.click_point(&tree, [10.0, 72.0], "");
        let tree = p.tree();
        let input = node(&tree, id);
        assert!(matches!(&input.kind, WidgetKind::TextInput { value, focused: true, .. } if value == invalid));
        assert_eq!(input.style.border_color, pk::ERR);
        assert!(matches!(&node(&tree, "ColorPicker::notice").kind, WidgetKind::Label { text, .. } if text.contains(error)));
        assert_eq!((color(&p), p.history()), (rgba, checkpoint));
        p.tap(KeyCode::Escape);
    }
    edit(&mut p, "ColorHex", "000000");
    p.click("ColorModeHsv");
    let before_hsv = p.history();
    edit(&mut p, "ColorValueR", "120");
    edit(&mut p, "ColorValueG", "100");
    assert_eq!(p.history(), before_hsv, "editing the stored hue and saturation of black keeps its RGBA unchanged");
    edit(&mut p, "ColorValueB", "75");
    let green = [0.0, 0.75, 0.0, rgba[3]];
    assert_eq!(color(&p), green);
    edit(&mut p, "ColorValueA", "25");
    assert_eq!(color(&p), [0.0, 0.75, 0.0, 0.25]);
    assert_eq!(p.history().0, before_hsv.0 + 2);
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(color(&p), green);
    p.key(KeyCode::KeyY, ModifiersState::CONTROL, None);
    assert_eq!(color(&p), [0.0, 0.75, 0.0, 0.25]);
}

#[test]
fn canvas_inspector_color_swatches_apply_and_multi_delete() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    p.click("OpenColor_UiImage");
    for hex in ["33669940", "BB884480"] {
        p.click("ColorHex");
        p.replace_number(hex);
        p.tap(KeyCode::Enter);
        let previous = p.history();
        p.click("ColorSwatchAdd");
        assert_eq!(p.history(), previous);
    }
    p.click("ColorClose");
    p.click("OpenColor_UiImage");
    assert!(crate::workspace::find_rect(&p.tree(), "ColorUserSwatch_1").is_some());
    let before_recall = p.history();
    p.click("ColorUserSwatch_0");
    let recalled = [51., 102., 153., 64.].map(|value| value / 255.);
    assert_eq!(color(&p), recalled);
    assert_eq!(p.history().0, before_recall.0 + 1);
    p.input.modifiers = ModifiersState::CONTROL;
    p.click("ColorUserSwatch_1");
    p.input.modifiers = ModifiersState::empty();
    p.click("ColorSwatchRemove");
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, "ColorUserSwatch_0").is_none());
    assert!(crate::workspace::find_rect(&tree, "ColorUserSwatch_1").is_none());
    assert_eq!(color(&p), recalled);
    assert_eq!(p.history().0, before_recall.0 + 1);
}

#[test]
fn canvas_inspector_color_numeric_controls_fit_short_window() {
    let mut p = Probe::new(200.0, "TopRight_BadgeIcon", Some(CANVAS));
    p.click("OpenColor_UiImage");
    p.size[1] = 310.0;
    let tree = p.tree();
    let pop = rect(&tree, "ColorPickerPopover");
    assert!(pop.y >= 0.0 && bottom(pop) <= p.size[1]);
    assert!(crate::workspace::find_rect(&tree, "ColorWheel").is_none());
    for id in ["ColorModeByte", "ColorModeFloat", "ColorModeHsv", "ColorHex", "Slider_ColorA", "ColorSwatchAdd"] {
        let target = rect(&tree, id);
        let [x, y] = center(target);
        assert_eq!(hover_name(&tree, x, y), id);
        assert!(target.x >= pop.x && target.x + target.width <= pop.x + pop.width);
        assert!(target.y >= pop.y && bottom(target) <= bottom(pop));
    }
}

fn label_fits(tree: &UiTree, id: &str) {
    let label = node(tree, id);
    let WidgetKind::Label { text, font_size } = &label.kind else { panic!("{id} is not text"); };
    let width = crate::kit::measure(text, *font_size, label.style.font);
    assert!(width <= label.computed_rect.width + 0.1, "{id}: {text} takes {width}px in {}px", label.computed_rect.width);
}

#[test]
fn inspector_shared_controls_transform() {
    for width in [368.0, 200.0] {
        let mut p = Probe::new(width, "HeroSphere", None);
        let tree = p.tree();
        let body = rect(&tree, "InspectorBody");
        near(body.width, width);
        let mut rows = Vec::new();
        for prefix in ["Pos", "Rot", "Scale"] {
            let axes = ["X", "Y", "Z"].map(|axis| {
                let id = format!("Scrub_{prefix}_{axis}");
                let axis_rect = rect(&tree, &id);
                let [x, y] = center(axis_rect);
                assert_eq!(hover_name(&tree, x, y), id);
                assert!(axis_rect.width >= 54.0 && axis_rect.x >= body.x + 7.9
                    && axis_rect.x + axis_rect.width <= body.x + body.width - 7.9, "{id}: {axis_rect:?} in {body:?}");
                near(axis_rect.height, 24.0);
                label_fits(&tree, &format!("{id}::v"));
                axis_rect
            });
            for pair in axes.windows(2) { assert!(pair[1].x - pair[0].x - pair[0].width >= 3.9); }
            label_fits(&tree, &format!("{prefix}_Row::lbl"));
            let label = rect(&tree, &format!("{prefix}_Row::lbl"));
            if width == 200.0 { near(axes[0].y - label.y, 19.0); } else { near(axes[0].y + 3.0, label.y); }
            rows.push(axes);
        }
        for pair in rows.windows(2) {
            for axis in 0..3 { near(pair[0][axis].x, pair[1][axis].x); }
            near(pair[1][0].y - bottom(pair[0][0]), if width == 200.0 { 25.0 } else { 5.0 });
        }
        let before = *p.app.world.get::<LocalTransform>(p.entity).unwrap();
        let history = p.history();
        p.click("Scrub_Pos_X");
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_Y"));
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
        p.replace_number("-");
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
        assert_eq!(p.state.numeric_draft, "-");
        let tree = p.tree();
        assert_eq!(node(&tree, "Scrub_Pos_X").style.border_color, pk::ERR);
        assert!(matches!(node(&tree, "Scrub_Pos_X::inp").kind, WidgetKind::TextInput { focused: true, .. }));
        label_fits(&tree, "Pos_Error");
        assert_eq!(p.history(), history);
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation, before.translation);
        assert!(!p.state.scene_dirty);
        p.tap(KeyCode::Escape);
        assert!(crate::workspace::find_rect(&p.tree(), "Pos_Error").is_none());
        p.click("Scrub_Pos_X");
        p.replace_number("4");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (history.0 + 1, 0));
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation[0], 4.0);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation, before.translation);
        p.state.redo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation[0], 4.0);
        p.click("Scrub_Pos_X");
        p.click("Fold_Transform");
        let tree = p.tree();
        assert!(crate::workspace::find_rect(&tree, "Scrub_Pos_X").is_none());
        assert!(node(&tree, "Fold_Transform").style.border_width >= 2.0);
        assert!(!p.state.canvas_tab_order.borrow().1.iter().any(|(id, _)| id == "Scrub_Pos_X"));
        p.tap(KeyCode::Space);
        p.tree();
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("CompMenu_Transform"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
    }
}

#[test]
fn locked_transform_edits_and_history_follow_the_inspector() {
    let mut p = Probe::new(368.0, "HeroSphere", None);
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "Sun");
    let selected = p.state.selected.unwrap();
    assert_ne!(owner, selected);
    assert_eq!(p.state.inspected_entity(), Some(owner));
    let local = |p: &Probe, e| *p.app.world.get::<LocalTransform>(e).unwrap();
    let initial = local(&p, owner);
    let other = local(&p, selected);
    let history = p.history().0;

    p.click("Scrub_Pos_X");
    p.replace_number("37");
    p.tap(KeyCode::Enter);
    let typed = local(&p, owner);
    assert_eq!(typed.translation[0], 37.0);
    assert_eq!(local(&p, selected), other);
    assert_eq!(p.history(), (history + 1, 0));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(local(&p, owner), initial);
    assert_eq!(local(&p, selected), other);
    p.state.redo(&mut p.app).unwrap();
    assert_eq!(local(&p, owner), typed);

    let tree = p.tree();
    let [x, y] = center(rect(&tree, "Scrub_Pos_Y"));
    for commit in [false, true] {
        p.input.cursor_px = [x, y];
        p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
        p.input.handle_cursor_moved(x + 25.0, y, Some(&tree), &mut p.state, &mut p.app);
        let preview = local(&p, owner);
        assert_eq!(preview.translation[1], typed.translation[1] + 0.5);
        assert_eq!(local(&p, selected), other);
        assert_eq!(p.history(), (history + 1, 0));
        if !commit { p.input.handle_window_focus_lost(&mut p.state, &mut p.app); }
        p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
        if commit {
            assert_eq!(local(&p, owner), preview);
            assert_eq!(p.history(), (history + 2, 0));
            p.state.undo(&mut p.app).unwrap();
        }
        assert_eq!(local(&p, owner), typed);
        assert_eq!(local(&p, selected), other);
        assert_eq!(p.state.selected, Some(selected));
    }

    p.click("Scrub_Pos_Z");
    p.replace_number("19");
    p.state.inspector_locked = false;
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    assert_eq!(p.history(), (history + 1, 1));
    assert_eq!(local(&p, owner), typed);
    assert_eq!(local(&p, selected), other);
}

#[test]
fn inspector_shared_controls_sprite() {
    let scene = "assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron";
    for width in [368.0, 200.0] {
        let mut p = Probe::new(width, "GemWest_FlipX", Some(scene));
        let tree = p.tree();
        near(rect(&tree, "InspectorBody").width, width);
        for id in ["SortingLayerPickBtnRow::lbl", "OrderInLayerRow::lbl"] { label_fits(&tree, id); }
        let order = rect(&tree, "CanvasEdit_OrderInLayer");
        let dec = rect(&tree, "OrderDecBtn");
        let inc = rect(&tree, "OrderIncBtn");
        let sprite = rect(&tree, "SpriteAssetPickBtn");
        let locate = rect(&tree, "SpritePingAssetBtn");
        assert!(order.width >= 64.0 && order.x + order.width <= dec.x && dec.x + dec.width <= inc.x);
        assert!(sprite.x + sprite.width <= locate.x);
        for button in [dec, inc, locate] { assert!(button.width >= 20.0 && button.height >= 20.0); }
        if width == 368.0 {
            near(sprite.x, rect(&tree, "OpenColor_Sprite").x);
            near(order.x, rect(&tree, "SortingLayerPickBtn").x);
            near(order.y - rect(&tree, "SortingLayerPickBtn").y, 29.0);
        } else {
            assert!(order.y >= bottom(rect(&tree, "OrderInLayerRow::lbl")));
        }
        let original = p.sprite().clone();
        let history = p.history();
        p.click("CanvasEdit_OrderInLayer");
        p.replace_number("999999999999");
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_field.as_deref(), Some("OrderInLayer"));
        assert_eq!(p.state.numeric_draft, "999999999999");
        assert_eq!(p.sprite().order_in_layer, original.order_in_layer);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
        label_fits(&p.tree(), "OrderInLayerError");
        p.tap(KeyCode::Escape);
        p.tree();
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("SortingLayerPickBtn"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("OrderInLayer"));
        p.click("Fold_Sprite");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_OrderInLayer").is_none());
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("Fold_Sprite"));
        p.tap(KeyCode::Enter);
        p.click("SpriteEnableToggle");
        assert_eq!(p.sprite().enabled, !original.enabled);
        p.click("CanvasEdit_OrderInLayer");
        p.replace_number("37");
        let history = p.history();
        p.tap(KeyCode::Enter);
        assert_eq!(p.sprite().order_in_layer, 37);
        assert_eq!(p.history(), (history.0 + 1, 0));

        let mut missing = original.clone();
        missing.sprite_guid = None;
        missing.sprite_path = "assets/missing/LongSpriteNameForInspectorSelection.png".into();
        p.app.world.entity_mut(p.entity).insert(missing);
        label_fits(&p.tree(), "SpriteAssetError");
        assert!(crate::inspector_2d::sprite_reference_tip(&p.app, &p.state, "SpriteAssetPickBtn").unwrap().contains("LongSpriteNameForInspectorSelection.png"));
        p.click("SpriteAssetPickBtn");
        assert_eq!(p.state.canvas_picker.as_deref(), Some("SpriteAssetPickBtn"));
        p.click("CanvasPick_SpriteAssetPickBtn_none");
        assert!(p.sprite().sprite_path.is_empty() && p.sprite().sprite_guid.is_none());
        assert!(crate::workspace::find_rect(&p.tree(), "SpriteAssetError").is_none());
        p.app.world.entity_mut(p.entity).insert(original);
        assert!(crate::workspace::find_rect(&p.tree(), "SpriteAssetError").is_none());
    }
}

#[test]
fn inspector_shared_controls_particles() {
    let scene = "assets/particles-2d/scenes/Main.mscene.ron";
    for width in [368.0, 200.0] {
        const LOOP: &str = "Particle2DLoop";
        const PREWARM: &str = "Particle2DPrewarm";
        const AWAKE: &str = "Particle2DAwake";
        const TIME: &str = "Particle2DField_bursts[0].time_seconds";
        const COUNT: &str = "Particle2DField_bursts[0].count";
        let mut p = Probe::new(width, "MainEmitter", Some(scene));
        let tree = p.tree();
        near(rect(&tree, "InspectorBody").width, width);
        label_fits(&tree, "Particle2DFoldComponent::lbl");
        if crate::workspace::find_rect(&tree, LOOP).is_none() { p.click("Particle2DFoldComponent"); }
        let tree = p.tree();
        if crate::workspace::find_rect(&tree, LOOP).is_none() { p.click("Particle2DFoldMain"); }
        let mut authored = p.particle().clone();
        authored.looping = true;
        authored.prewarm = true;
        p.app.world.entity_mut(p.entity).insert(authored.clone());
        let tree = p.tree();
        let check = rect(&tree, PREWARM);
        assert!(check.width >= 20.0 && check.height >= 20.0 && rect(&tree, LOOP).y < check.y && check.y < rect(&tree, AWAKE).y);
        let enabled = node(&tree, "Particle2DPrewarm::mark").style.fill_color;
        p.click(LOOP);
        let history = p.history();
        let disabled = p.tree();
        assert_ne!(node(&disabled, "Particle2DPrewarm::mark").style.fill_color, enabled);
        assert!(node(&disabled, PREWARM).style.hit_test_transparent);
        p.tap(KeyCode::Tab);
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some(AWAKE));
        p.click_point(&disabled, center(rect(&disabled, PREWARM)), "");
        assert!(p.particle().prewarm);
        assert_eq!(p.history(), history);
        assert!(!p.particle().looping);
        p.click(LOOP);
        p.tree();
        p.tap(KeyCode::Tab);
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some(PREWARM));
        let history = p.history();
        p.app.world.get_mut::<me_vfx::ParticleSystem2D>(p.entity).unwrap().trigger_only = true;
        p.tap(KeyCode::Space);
        assert!(p.particle().prewarm && p.particle().looping);
        assert_eq!(p.history(), history);
        {
            let mut particle = p.app.world.get_mut::<me_vfx::ParticleSystem2D>(p.entity).unwrap();
            particle.trigger_only = false;
        }

        let tree = p.tree();
        if crate::workspace::find_rect(&tree, TIME).is_none() { p.click("Particle2DFoldEmission"); }
        let current = p.particle().clone();
        p.state.scene_dirty = false;
        p.click(TIME);
        p.key(KeyCode::Digit9, ModifiersState::empty(), Some("999"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_draft, "999");
        assert_eq!(p.particle(), &current);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
        let tree = p.tree();
        let time = rect(&tree, TIME);
        let count = rect(&tree, COUNT);
        if width == 200.0 { near(count.y - bottom(time), 5.0); near(count.x, time.x); }
        else { near(count.y, time.y); }
        label_fits(&tree, "Particle2D::note-bursts[0].time_seconds-issue::text-0");
        p.tap(KeyCode::Escape);
        p.click(TIME);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some(COUNT));
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some(TIME));
        p.replace_number("0.02");
        p.tap(KeyCode::Enter);
        assert_eq!(p.particle().bursts[0].time_seconds, 0.02);
        assert_eq!(p.history(), (history.0 + 1, 0));
        assert!(crate::workspace::find_rect(&p.tree(), "Particle2D::note-bursts[0].time_seconds-issue::text-0").is_none());
        p.click(TIME);
        p.click("Particle2DFoldEmission");
        assert!(crate::workspace::find_rect(&p.tree(), TIME).is_none());
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some("Particle2DFoldEmission"));
        p.tap(KeyCode::Space);
        assert!(crate::workspace::find_rect(&p.tree(), TIME).is_some());
    }
}

#[test]
fn ui_text_whole_style_routes_source_draft_keyboard_spacing_and_undo() {
    use me_scene::UiText;
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let bits = p.entity.to_bits();
    let bold = format!("UiWholeTextBold_{bits}");
    let italic = format!("UiWholeTextItalic_{bits}");
    let spacing = format!("CanvasEdit_UiCharSpacing_{bits}");
    let literal = "价格 <b> ≠ & \\ </link>";
    p.app.world.get_mut::<UiText>(p.entity).unwrap().rich_text = false;
    p.click("CanvasEdit_UiText");
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(literal));
    p.click(&bold);
    let mut normal = p.app.world.get::<UiText>(p.entity).unwrap().clone();
    normal.text = literal.into();
    normal.rich_text = false;
    let source = me_ui::escape_rich_text(literal);
    let text = p.app.world.get::<UiText>(p.entity).unwrap();
    assert_eq!(text.text, format!("<b>{source}</b>"));
    let parsed = me_ui::parse_rich_text(&text.text);
    assert_eq!(parsed.text(), literal);
    assert!(text.rich_text && parsed.styles().iter().all(|run| run.style.bold));
    p.click(&italic);
    p.click(&spacing);
    p.replace_number("1.5");
    p.tap(KeyCode::Enter);
    let text = p.app.world.get::<UiText>(p.entity).unwrap();
    let parsed = me_ui::parse_rich_text(&text.text);
    assert!(parsed.diagnostics().is_empty() && !parsed.styles().is_empty());
    assert!(parsed.styles().iter().all(|r| r.style.bold && r.style.italic && r.style.spacing_px == Some(1.5)));
    p.click(&bold);
    let styled = &p.app.world.get::<UiText>(p.entity).unwrap().text;
    assert_eq!(styled, &format!("<cspace=1.5px><i>{source}</i></cspace>"));
    let depth = p.history().0;
    p.click(&spacing);
    p.replace_number("NaN");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history().0, depth);
    for _ in 0..4 { p.state.undo(&mut p.app).unwrap(); }
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&normal));
}

#[test]
fn text_lines_inspector_toggles_are_independent_without_rewriting_source() {
    use me_scene::UiText;
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let underline = format!("UiWholeTextUnderline_{}", p.entity.to_bits());
        let strike = format!("UiWholeTextStrikethrough_{}", p.entity.to_bits());
        let value = if width == 200.0 { "" } else { "plain <b> & <link=go>text</link>" };
        let original = UiText { text: value.into(), ..Default::default() };
        p.app.world.entity_mut(p.entity).insert(original.clone());
        let tree = p.tree();
        for id in [&underline, &strike] {
            let rule = node(&tree, &format!("{id}::rule"));
            assert_eq!(rule.computed_rect.height, 1.0);
            assert_eq!(rule.style.corner_radius, 0.0);
            assert!(rule.style.hit_test_transparent);
        }
        let before = p.history().0;
        p.click(&underline);
        p.click(&strike);
        let both = UiText { underline: true, strikethrough: true, ..original.clone() };
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&both));
        assert!(p.state.scene_dirty);
        assert_eq!(p.history().0, before + 2);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&UiText { underline: true, ..original.clone() }));
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
        p.state.redo(&mut p.app).unwrap();
        p.state.redo(&mut p.app).unwrap();
        p.state.locked_entities.insert(p.entity.to_bits());
        assert!(crate::inspector_2d_actions::handle_command(&underline, &mut p.state, &mut p.app));
        let other = p.app.world.spawn(UiText::default()).id();
        p.state.select_entity(Some(other), &p.app);
        assert!(crate::inspector_2d_actions::handle_command(&strike, &mut p.state, &mut p.app));
        assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&both));
    }
}

#[test]
fn ui_text_styles_refuse_driven_locked_or_retargeted_sources() {
    use me_scene::{ButtonClickBinding, LocalizedTextBinding, UiButton, UiInputField, UiText};
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    let name = format!("UiWholeTextBold_{}", p.entity.to_bits());
    let spacing = format!("CanvasEdit_UiCharSpacing_{}", p.entity.to_bits());
    let original = p.app.world.get::<UiText>(p.entity).unwrap().clone();
    let check = |p: &mut Probe| {
        assert!(crate::workspace::find_rect(&p.tree(), &name).is_none());
        assert!(crate::inspector_2d_actions::handle_command(&name, &mut p.state, &mut p.app));
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
    };
    p.state.locked_entities.insert(p.entity.to_bits());
    check(&mut p);
    p.state.locked_entities.remove(&p.entity.to_bits());
    p.app.world.entity_mut(p.entity).insert(LocalizedTextBinding { enabled: true, ..Default::default() });
    check(&mut p);
    p.app.world.entity_mut(p.entity).remove::<LocalizedTextBinding>();
    let control = p.app.world.spawn(UiButton { on_click: ButtonClickBinding::SetText {
        target_name: "Header_TitleText".into(), template: "frame {n}".into(),
    }, ..Default::default() }).id();
    check(&mut p);
    p.app.world.entity_mut(control).remove::<UiButton>();
    let input = UiInputField { on_value_changed: me_scene::InputTextBinding::SyncText { target_name: "Header_TitleText".into(), prefix: String::new() }, ..Default::default() };
    p.app.world.entity_mut(control).insert(input);
    check(&mut p);
    p.app.world.entity_mut(control).remove::<UiInputField>();
    p.click(&spacing);
    p.replace_number("12");
    let other = p.app.world.spawn(UiText::default()).id();
    p.state.select_entity(Some(other), &p.app);
    crate::inspector_2d_actions::commit_field(&mut p.state, &mut p.app);
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
    assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
    assert_eq!(p.history().0, 0);
}

#[test]
fn canvas_text_auto_size_toggle_bounds_and_undo_use_the_real_inspector() {
    use me_scene::UiText;
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let original = p.app.world.get::<UiText>(p.entity).unwrap().clone();
        let before = p.history().0;
        p.click("UiTextAutoSizeToggle");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_UiFontSize").is_none());
        for (field, draft) in [("UiAutoSizeMin", "9.5"), ("UiAutoSizeMax", "48"), ("UiAutoSizeMin", "50")] {
            p.click(&format!("CanvasEdit_{field}"));
            p.replace_number(draft);
            p.tap(KeyCode::Enter);
        }
        let edited = p.app.world.get::<UiText>(p.entity).unwrap().clone();
        assert!(edited.auto_size.enabled && p.state.scene_dirty);
        assert_eq!(edited.auto_size.bounds(), [9.5, 48.0]);
        assert_eq!(edited.font_size, original.font_size);
        assert_eq!(p.history().0, before + 3);
        for _ in 0..3 { p.state.undo(&mut p.app).unwrap(); }
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
        for _ in 0..3 { p.state.redo(&mut p.app).unwrap(); }
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&edited));
        p.click("UiTextAutoSizeToggle");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_UiFontSize").is_some());
        p.click("UiTextAutoSizeToggle");
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&edited));
    }
}

fn pinned_menu() -> (Probe, Entity) {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(p.entity);
    let target = p.app.world.spawn((me_scene::SceneName("Hierarchy Owner".into()), LocalTransform::IDENTITY)).id();
    p.state.select_entity(Some(target), &p.app);
    (p, target)
}

#[test]
fn component_top_menu_pinned_inspector_pointer_and_keyboard_use_the_hierarchy_selection() {
    use me_render::{Light2D, ShadowCaster2D, SortingGroup, SpriteIk2D};
    use crate::state::OpenMenu;

    let (mut p, target) = pinned_menu();
    let pinned = p.entity;
    assert!(p.app.world.get::<me_scene::UiImage>(pinned).is_some());
    let before = p.history().0;
    p.click("Menu_Component");
    p.click("MenuSub_comp-ui");
    p.click("Add2D_Image");
    assert_eq!(p.state.open_menu, OpenMenu::None);
    assert!(p.app.world.get::<me_scene::UiImage>(target).is_some());
    assert_eq!(p.state.inspected_entity(), Some(pinned));
    assert_eq!(p.history().0, before + 1);
    assert!(p.state.undo(&mut p.app).is_some());
    assert!(p.app.world.get::<me_scene::UiImage>(target).is_none());
    assert!(p.app.world.get::<me_scene::UiImage>(pinned).is_some());

    macro_rules! add {
        ($id:expr, $component:ty, $key:expr) => {{
            p.click("Menu_Component");
            p.click("MenuSub_comp-render-2d");
            let tree = p.tree();
            let point = center(rect(&tree, $id));
            if $key {
                p.state.menu_navigation.focus = Some($id.into());
                p.tap(KeyCode::Enter);
            } else {
                p.click_point(&tree, point, $id);
            }
            assert!(p.app.world.get::<$component>(target).is_some(), "{}", $id);
            assert!(p.app.world.get::<$component>(pinned).is_none(), "{}", $id);
            assert_eq!(p.history().0, before + 1);
            assert_eq!(p.state.inspected_entity(), Some(pinned));
            assert!(p.state.undo(&mut p.app).is_some());
            assert!(p.app.world.get::<$component>(target).is_none());
        }};
    }
    add!("AddComp_Light2D", Light2D, false);
    add!("AddComp_ShadowCaster2D", ShadowCaster2D, true);
    add!("AddComp_SpriteIk2D", SpriteIk2D, true);
    add!("Add2D_SortingGroup", SortingGroup, false);

    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyL, ModifiersState::empty(), Some("Light 2D"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some("AddComp_Light2D"));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<Light2D>(pinned).is_some());
    assert!(p.app.world.get::<Light2D>(target).is_none());
    assert_eq!(p.state.inspected_entity(), Some(pinned));
}

#[test]
fn component_top_menu_script_picker_freezes_its_target_and_rechecks_the_lock() {
    use crate::state::OpenMenu;
    use me_script::ScriptComponents;

    let (mut p, target) = pinned_menu();
    let before = p.history();
    p.state.select_entity(None, &p.app);
    p.state.open_menu = OpenMenu::Component;
    assert!(crate::control_actions::handle_unity_command("AddComp_Light2D", &mut p.state, &mut p.app, None));
    assert!(p.app.world.get::<me_render::Light2D>(p.entity).is_none());
    assert_eq!(p.history(), before);
    p.state.select_entity(Some(target), &p.app);
    for locked in [true, false] {
        p.click("Menu_Component");
        p.click("ScriptAddMenu");
        assert_eq!(p.state.open_menu, OpenMenu::ScriptAssetPick);
        assert_eq!(p.state.inspected_entity(), Some(p.entity));
        if locked { p.state.locked_entities.insert(target.to_bits()); }
        p.click("AddScript_Empty");
        assert!(p.app.world.get::<ScriptComponents>(p.entity).is_none());
        if locked {
            assert!(p.app.world.get::<ScriptComponents>(target).is_none());
            assert_eq!(p.history(), before);
            p.state.locked_entities.remove(&target.to_bits());
        } else {
            assert_eq!(p.app.world.get::<ScriptComponents>(target).unwrap().slots.len(), 1);
            assert_eq!(p.history().0, before.0 + 1);
        }
    }
}

#[test]
fn component_top_menu_rejects_previous_tree_new_lock_and_reselected_object() {
    use me_render::Light2D;
    let (mut p, target) = pinned_menu();
    let other = p.app.world.spawn((me_scene::SceneName("Changed Selection".into()), LocalTransform::IDENTITY)).id();
    let history = p.history();
    let item = "AddComp_Light2D";
    p.click("Menu_Component");
    p.click("MenuSub_comp-render-2d");
    let old = p.tree();
    let point = center(rect(&old, item));
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.open_menu, crate::state::OpenMenu::None);
    p.click_point(&old, point, item);
    p.click("Menu_Component");
    p.click("MenuSub_comp-render-2d");
    p.click_point(&old, point, item);
    assert_eq!(p.history(), history);
    let latest = p.tree();
    p.state.locked_entities.insert(other.to_bits());
    p.click_point(&latest, center(rect(&latest, item)), item);
    for e in [target, other, p.entity] { assert!(p.app.world.get::<Light2D>(e).is_none()); }
    assert_eq!(p.history(), history);
    assert_eq!(p.state.inspected_entity(), Some(p.entity));
}

#[test]
fn event_trigger_component_search_click_and_enter_each_add_one_undoable_component() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    for keyboard in [true, false] {
        assert!(p.app.world.get::<me_scene::UiEventTrigger>(p.entity).is_none());
        let before = p.history().0;
        p.click("OpenAddCompBtn");
        p.key(KeyCode::KeyE, ModifiersState::empty(), Some("EventTrigger"));
        assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some("Add2D_EventTrigger"));
        if keyboard { p.tap(KeyCode::Enter); } else { p.click("Add2D_EventTrigger"); }
        assert_eq!(p.state.open_menu, crate::state::OpenMenu::None);
        assert!(p.app.world.get::<me_scene::UiEventTrigger>(p.entity).is_some());
        assert_eq!(p.history().0, before + 1);
        assert_eq!(p.state.undo(&mut p.app).as_deref(), Some("Add EventTrigger"));
    }
}

#[test]
fn add_component_native_search_ime_keyboard_and_mouse_share_results() {
    use winit::event::Ime;
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    p.state.game_window_focus(&mut p.app, true);
    p.click("OpenAddCompBtn");
    let tree = p.tree();
    assert!(rect(&tree, "ActivePopoverMenu").width <= rect(&tree, "InspectorBody").width);
    assert_eq!(rect(&tree, crate::component_search::INPUT).height, 24.0);
    p.key(KeyCode::KeyT, ModifiersState::empty(), Some("Trail"));
    p.state.sync_replay_ime(&mut p.app);
    p.state.route_native_ime(&mut p.app, Ime::Preedit(" Renderer 2D".into(), Some((5, 5))));
    p.tap(KeyCode::Enter);
    assert!(crate::workspace::find_rect(&p.tree(), "AddCompSearchInput::preedit").is_some());
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_none());
    p.state.route_native_ime(&mut p.app, Ime::Commit(" Renderer 2D!".into()));
    p.tap(KeyCode::Backspace);
    let tree = p.tree();
    assert!(matches!(&node(&tree, "AddCompSearchInput::value").kind,
        WidgetKind::TextInput { value, .. } if value == "Trail Renderer 2D"));
    assert!(rect(&tree, crate::inspector_panel::trail::ADD).width > 0.0);
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_some());
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_none());

    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyQ, ModifiersState::empty(), Some("old query"));
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert!(crate::workspace::find_rect(&p.tree(), "AddCompSearchInput::selection").is_some());
    p.key(KeyCode::KeyL, ModifiersState::empty(), Some("Line Renderer 2D"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some(crate::inspector_panel::line_renderer_2d::ADD));
    p.click(crate::inspector_panel::line_renderer_2d::ADD);
    assert_ne!(p.state.canvas_controls.focus.as_deref(), Some(crate::component_search::INPUT));
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_some());
}

#[test]
fn add_component_native_search_spot_undo_and_stale_target_guard() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    let other = p.state.selected.unwrap();
    assert_ne!(owner, other);
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("Spot Light"));
    let tree = p.tree();
    let spot = center(rect(&tree, "AddComp_SpotLight"));
    let history = p.history();
    p.state.locked_entities.insert(owner.to_bits());
    p.click_point(&tree, spot, "AddComp_SpotLight");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<me_render::SpotLight>(owner).is_none());
    p.state.locked_entities.remove(&owner.to_bits());
    p.state.inspector_locked = false;
    p.click_point(&tree, spot, "AddComp_SpotLight");
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<me_render::SpotLight>(other).is_none());
    p.state.inspector_locked = true;
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<me_render::SpotLight>(owner), Some(&me_render::SpotLight::default()));
    assert!(p.app.world.get::<me_render::SpotLight>(other).is_none());
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<me_render::SpotLight>(owner).is_none());
    p.state.redo(&mut p.app).unwrap();
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some("Point Light"));
    assert!(crate::component_search::focused(&p.state, &p.app).is_none());
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::PointLight>(owner).is_none());
}

#[test]
fn add_component_native_search_animation_read_only_and_top_menu_target() {
    use me_scene::animation_2d::AnimationPlayer2D;
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    let selected = p.state.selected.unwrap();
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("Animation Player 2D"));
    let tree = p.tree();
    let row = center(rect(&tree, "AddComp_AnimationPlayer2D"));
    let history = p.history();
    p.state.is_paused = true;
    p.click_point(&tree, row, "AddComp_AnimationPlayer2D");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    p.state.is_paused = false;
    p.state.is_playing = true;
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    p.state.is_playing = false;
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<AnimationPlayer2D>(owner).is_some());
    assert!(p.app.world.get::<AnimationPlayer2D>(selected).is_none());
    p.state.open_menu = crate::state::OpenMenu::Component;
    assert!(crate::control_actions::handle_unity_command("AddComp_AnimationPlayer2D", &mut p.state, &mut p.app, None));
    assert!(p.app.world.get::<AnimationPlayer2D>(selected).is_some());
}

#[test]
fn add_component_native_search_stale_highlight_does_not_choose_another_renderer() {
    use crate::inspector_panel::{line_renderer_2d as line, trail};
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    p.click("OpenAddCompBtn");
    p.key(KeyCode::KeyR, ModifiersState::empty(), Some("renderer 2d"));
    for _ in 0..24 {
        if crate::component_search::focused(&p.state, &p.app).as_deref() == Some(trail::ADD) { break; }
        p.tap(KeyCode::ArrowDown);
    }
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some(trail::ADD));
    let tree = p.tree();
    assert!(rect(&tree, trail::ADD).width > 0.0);
    p.app.world.entity_mut(p.entity).insert(me_render::TrailRenderer2D::default());
    let before = p.history();
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), before);
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_none());
    assert!(crate::workspace::find_rect(&p.tree(), line::ADD).is_some());
}

#[test]
fn canvas_color_owner_rejects_old_image_drag_and_tree_after_selection() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    let image = p.app.world.get::<me_scene::UiImage>(a).unwrap().clone();
    let b = p.app.world.spawn((me_scene::SceneName("Other Image".into()), LocalTransform::default(), image.clone())).id();
    let color = |p: &Probe, entity| p.app.world.get::<me_scene::UiImage>(entity).unwrap().color;
    let history = p.history();

    p.click("OpenColor_UiImage");
    let stale = p.tree();
    let [x, y] = center(rect(&stale, "Slider_ColorA"));
    p.input.cursor_px = [x, y];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &stale, &mut p.state, &mut p.app, None);
    p.input.handle_cursor_moved(x + 11.0, y, Some(&stale), &mut p.state, &mut p.app);
    assert_ne!(color(&p, a), image.color);

    p.state.select_entity(Some(b), &p.app);
    p.input.handle_cursor_moved(x + 20.0, y, Some(&stale), &mut p.state, &mut p.app);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &stale, &mut p.state, &mut p.app, None);
    assert_eq!(color(&p, a), image.color);
    assert_eq!(color(&p, b), image.color);
    assert_eq!(p.history(), history);
    assert!(!p.state.scene_dirty);

    assert!(crate::inspector_actions::handle_inspector_command("OpenColor_UiImage", &mut p.state, &mut p.app, None));
    p.click_point(&stale, center(rect(&stale, "ColorSwatch_3")), "ColorSwatch_3");
    assert_eq!(color(&p, b), image.color);
    assert_eq!(p.history(), history);

    let fresh = p.tree();
    p.click_point(&fresh, center(rect(&fresh, "ColorSwatch_3")), "ColorSwatch_3");
    assert_eq!(color(&p, a), image.color);
    assert_eq!(color(&p, b), crate::color_picker::SWATCHES[3]);
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p, b), image.color);
}

#[test]
fn canvas_color_owner_pins_input_to_locked_inspector_and_rolls_back_on_unlock() {
    use crate::canvas_color::CanvasColor::InputCaret;
    use crate::inspector_actions::handle_inspector_command;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    p.app.world.entity_mut(a).insert(me_scene::UiInputField::default());
    let b = p.app.world.spawn((LocalTransform::default(), me_scene::UiInputField::default())).id();
    let before = InputCaret.get(&p.app.world, a);
    let applied = [0.44, 0.25, 0.65, 1.0];
    let history = p.history();

    assert!(handle_inspector_command("InspLockBtn", &mut p.state, &mut p.app, None));
    assert!(handle_inspector_command(InputCaret.trigger(), &mut p.state, &mut p.app, None));
    p.state.select_entity(Some(b), &p.app);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, applied);
    assert_eq!(InputCaret.get(&p.app.world, a), applied);
    assert_eq!(InputCaret.get(&p.app.world, b), before);
    assert_eq!(p.history().0, history.0 + 1);

    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.2, 0.3, 0.4, 1.0]);
    assert!(handle_inspector_command("InspLockBtn", &mut p.state, &mut p.app, None));
    assert!(handle_inspector_command("ColorSwatch_0", &mut p.state, &mut p.app, None));
    assert_eq!(InputCaret.get(&p.app.world, a), applied);
    assert_eq!(InputCaret.get(&p.app.world, b), before);
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(InputCaret.get(&p.app.world, a), before);
    assert_eq!(p.app.world.get::<me_scene::UiInputField>(a).unwrap().edit_style, None);
}

#[test]
fn canvas_color_owner_does_not_write_through_deleted_or_replaced_text_host() {
    use crate::canvas_color::CanvasColor::Text;
    use crate::inspector_actions::handle_inspector_command;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    p.app.world.entity_mut(a).insert(me_scene::UiText::default());
    let b = p.app.world.spawn((LocalTransform::default(), me_scene::UiText::default())).id();
    let before = Text.get(&p.app.world, b);
    assert!(handle_inspector_command(Text.trigger(), &mut p.state, &mut p.app, None));
    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.2, 0.3, 0.4, 1.0]);
    assert_ne!(Text.get(&p.app.world, a), before);
    assert!(p.app.world.despawn(a));
    p.state.selected = Some(b);
    assert!(crate::color_picker::finish_input_color_drag(&mut p.app, &mut p.state, true));
    assert_eq!(Text.get(&p.app.world, b), before);
    assert_eq!(p.history(), (0, 0));

    assert!(handle_inspector_command(Text.trigger(), &mut p.state, &mut p.app, None));
    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.3, 0.4, 0.5, 1.0]);
    let scene = p.state.project_root.join(CANVAS);
    p.state.open_scene_document(&scene, &mut p.app).unwrap();
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    assert!(handle_inspector_command("ColorSwatch_4", &mut p.state, &mut p.app, None));
    assert!(p.state.canvas_color_owner.is_none());
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
}
