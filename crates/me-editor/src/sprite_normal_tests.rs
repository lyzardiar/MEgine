use crate::{controls::{EditorInputController, hover_name}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, workspace::find_rect};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, TileAsset};
use me_render::{Light2D, Light2DKind, SpriteRenderer};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let unique = format!("sprite-normal-{name}-{}", std::process::id());
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(unique);
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn sprite(&self, name: &str, srgb: bool) -> (PathBuf, AssetMeta) {
        let relative = format!("assets/{name}");
        let path = self.0.join(&relative);
        image::RgbaImage::from_pixel(8, 8, image::Rgba([190, 128, 238, 255])).save(&path).unwrap();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
        meta.sprite.srgb = srgb;
        meta.write(&path).unwrap();
        (path, meta)
    }

    fn load(&self, path: &Path) -> AssetMeta { AssetMeta::read(path, "", ImporterKind::Sprite).unwrap() }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new(project: &Project) -> Self {
        let mut state = EditorState::for_project(project.0.clone(), project.0.join("assets"));
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        state.refresh_assets();
        Self { app, state, input: EditorInputController::default() }
    }

    fn asset(&mut self, path: &Path) {
        self.state.select_entity(None, &self.app);
        self.state.focus_panel = FocusPanel::Project;
        crate::control_actions::inspect_asset(&mut self.state, path.to_owned());
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn set_number(&mut self, tree: &UiTree, id: &str, value: &str) {
        self.click(tree, id);
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
        self.key(KeyCode::Enter, ModifiersState::empty());
    }

    fn workspace(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn toolbar(&mut self, id: &str) {
        let tree = self.workspace();
        self.click(&tree, id);
    }

    fn pointer(&mut self, tree: &UiTree, at: [f32; 2]) {
        self.input.handle_cursor_moved(at[0], at[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, event: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, event, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, id: &str) {
        let at = point(rect(tree, id), 0.5);
        assert_eq!(hover_name(tree, at[0], at[1]), id);
        self.pointer(tree, at);
        self.button(tree, ElementState::Pressed);
        self.button(tree, ElementState::Released);
    }

    fn drag(&mut self, tree: &UiTree, id: &str) {
        let bounds = rect(tree, id);
        let at = point(bounds, 0.25);
        assert_eq!(hover_name(tree, at[0], at[1]), id);
        self.pointer(tree, at);
        self.button(tree, ElementState::Pressed);
        for t in [0.4, 0.6, 0.85] { self.pointer(tree, point(bounds, t)); }
    }

    fn importer(&self, path: &Path) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::sprite_importer::build(&mut tree, &self.state, path, 200.0, 1000.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 1000.0);
        tree
    }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn point(r: UiRect, t: f32) -> [f32; 2] { [r.x + r.width * t, r.y + r.height * 0.5] }
fn text(tree: &UiTree, part: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(part)))
}

#[test]
fn sprite_normal_importer_binding_repair_and_preview_controls() {
    use crate::sprite_importer::normal_map::{self as normal, PreviewMode};
    let project = Project::new("importer");
    let (albedo, initial) = project.sprite("albedo.png", true);
    let (normal_path, normal_meta) = project.sprite("surface.png", true);
    let mut editor = Editor::new(&project);
    editor.asset(&albedo);
    let history = editor.history();
    editor.state.scene_dirty = false;

    let tree = editor.importer(&albedo);
    let picker = rect(&tree, normal::PICK);
    assert!(rect(&tree, "SpriteNormalMapLabel").y < picker.y);
    assert!(rect(&tree, "SpriteSrgbToggle").y < picker.y && rect(&tree, "SpriteImportRevertBtn").y > picker.y);
    assert!((picker.width - 184.0).abs() < 1.0);
    let workspace = editor.workspace();
    editor.click(&workspace, normal::PICK);
    assert!(normal::picker_open(&editor.state));
    let index = editor.state.asset_index.iter().position(|entry| entry.path == normal_path).unwrap();
    let choice = normal::choice_name(&editor.state, index);
    let menu = editor.workspace();
    assert!(find_rect(&menu, "SpriteNormalChoice_none").is_some());
    let self_index = editor.state.asset_index.iter().position(|entry| entry.path == albedo).unwrap();
    assert!(find_rect(&menu, &normal::choice_name(&editor.state, self_index)).is_none());
    editor.click(&menu, &choice);
    let draft_guid = |editor: &Editor| editor.state.sprite_import.as_ref().unwrap().settings.normal_map_guid;
    assert_eq!(draft_guid(&editor), Some(normal_meta.guid));
    assert!(project.load(&albedo).sprite.normal_map_guid.is_none());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(draft_guid(&editor), None);
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(draft_guid(&editor), Some(normal_meta.guid));

    let tree = editor.importer(&albedo);
    let fix = rect(&tree, "Btn_SpriteNormalFixLinear");
    assert_eq!(fix.height, 24.0);
    assert!(fix.width >= picker.width - 13.0 && fix.x + fix.width <= 200.0);
    for id in ["SpriteNormalPingBtn", "SpriteNormalClearBtn"] {
        let bounds = rect(&tree, id);
        assert!(bounds.y >= picker.y + picker.height && bounds.width >= 22.0 && bounds.height >= 22.0);
    }
    editor.click(&tree, "Btn_SpriteNormalFixLinear");
    let fixed = project.load(&normal_path);
    assert_eq!((fixed.guid, fixed.importer, fixed.sprite.srgb), (normal_meta.guid, ImporterKind::Sprite, false));
    assert_eq!(editor.history(), history);
    assert!(!editor.state.scene_dirty);
    editor.click(&editor.importer(&albedo), "SpriteImportApplyBtn");
    let applied = project.load(&albedo);
    assert_eq!((applied.guid, applied.sprite.normal_map_guid), (initial.guid, Some(normal_meta.guid)));

    let moved = normal_path.with_file_name("renamed.png");
    fs::rename(&normal_path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&normal_path), AssetMeta::sidecar_path(&moved)).unwrap();
    editor.state.refresh_assets();
    assert!(text(&editor.importer(&albedo), "renamed.png"));
    editor.click(&editor.importer(&albedo), "SpriteImportApplyBtn");
    assert_eq!(project.load(&albedo).sprite.normal_map_path, "assets/renamed.png");

    image::RgbaImage::new(4, 8).save(&moved).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(260));
    assert!(find_rect(&editor.importer(&albedo), "SpriteNormalSizeWarn").is_some());
    image::RgbaImage::from_pixel(8, 8, image::Rgba([190, 128, 238, 255])).save(&moved).unwrap();
    editor.toolbar("Menu_Assets");
    editor.toolbar("AssetReimportBtn");
    assert!(find_rect(&editor.importer(&albedo), "SpriteNormalSizeWarn").is_none());

    editor.click(&editor.importer(&albedo), "Seg_SpritePreviewMode_Normal");
    assert!(editor.state.sprite_normal_preview.mode == PreviewMode::Normal);
    editor.click(&editor.importer(&albedo), "Seg_SpritePreviewMode_LitOrbit");
    let tree = editor.importer(&albedo);
    assert!(editor.state.sprite_normal_preview.mode == PreviewMode::LitOrbit);
    editor.drag(&tree, normal::HEIGHT);
    editor.button(&tree, ElementState::Released);
    assert!(editor.state.sprite_normal_preview.height > 1.5);
    let preview = rect(&tree, "SpritePreviewBox");
    let center = point(preview, 0.5);
    editor.pointer(&tree, center);
    editor.button(&tree, ElementState::Pressed);
    editor.pointer(&tree, [center[0], center[1] - 30.0]);
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.state.sprite_normal_preview.angle, 90.0);
    editor.click(&editor.importer(&albedo), normal::RESET);
    assert_eq!((editor.state.sprite_normal_preview.angle, editor.state.sprite_normal_preview.height), (35.0, 1.5));
    editor.click(&editor.importer(&albedo), "SpriteNormalPingBtn");
    assert_eq!(editor.state.selected_asset.as_deref(), Some(albedo.as_path()));
    assert_eq!(editor.state.tile_palette.project_reveal().as_deref(), Some(moved.as_path()));
    editor.click(&editor.importer(&albedo), "SpriteNormalClearBtn");
    assert!(draft_guid(&editor).is_none());
    editor.click(&editor.importer(&albedo), "SpriteImportApplyBtn");
    assert!(project.load(&albedo).sprite.is_normal_unpaired());
    assert!(!fs::read_to_string(AssetMeta::sidecar_path(&albedo)).unwrap().contains("normal_map_"));
    assert_eq!(editor.history(), history);
    assert!(!editor.state.scene_dirty);
}

fn component_tree(editor: &Editor, entity: me_ecs::Entity) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(1000.0), ..Default::default() });
    if let Some(sprite) = editor.app.world.get::<SpriteRenderer>(entity) {
        crate::inspector_lighting_2d::renderer_mode(&mut tree, &editor.app, &editor.state, root, entity, sprite);
    }
    crate::inspector_lighting_2d::build(&mut tree, &editor.app, &editor.state, root, entity);
    tree.set_root(root);
    tree.compute_layout(200.0, 1000.0);
    tree
}

#[test]
fn sprite_normal_slider_transactions_and_play_stop() {
    let project = Project::new("transactions");
    let mut editor = Editor::new(&project);
    let named = || (me_scene::SceneActive(true), me_ecs::LocalTransform::IDENTITY);
    let sprite = editor.app.world.spawn((SceneName("Normal sprite".into()), SpriteRenderer::default(), named())).id();
    let point = editor.app.world.spawn((SceneName("Height light".into()), Light2D { kind: Light2DKind::Point, ..Default::default() }, named())).id();
    editor.app.tick_edit_only();
    editor.state.scene_dirty = false;
    let (sprite, point) = play_stop(&mut editor, sprite, point);
    for (entity, id, value_id, typed, expected, value) in [
        (sprite, "Slider_SpriteNormalScale", "Input_SpriteNormalScale", "1.25", 1.25, (|app: &App, e| app.world.get::<SpriteRenderer>(e).unwrap().normal_scale) as fn(&App, _) -> _),
        (point, "Slider_Light2dHeight", "Input_Light2dHeight", "120", 120.0, |app: &App, e| app.world.get::<Light2D>(e).unwrap().height),
    ] {
        editor.state.select_entity(Some(entity), &editor.app);
        editor.state.focus_panel = FocusPanel::Inspector;
        let tree = component_tree(&editor, entity);
        assert_eq!(rect(&tree, value_id).width, 52.0);
        let before = value(&editor.app, entity);
        let history = editor.history();
        editor.set_number(&tree, value_id, typed);
        assert_eq!((value(&editor.app, entity), editor.history()), (expected, (history.0 + 1, 0)));
        editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(value(&editor.app, entity), before);
        let history = editor.history();
        let dirty = editor.state.scene_dirty;
        for escape in [true, false] {
            editor.drag(&tree, id);
            assert_ne!(value(&editor.app, entity), before);
            if escape { editor.key(KeyCode::Escape, ModifiersState::empty()); }
            else { editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app); }
            editor.button(&tree, ElementState::Released);
            assert_eq!((value(&editor.app, entity), editor.history(), editor.state.scene_dirty), (before, history, dirty));
        }
        editor.drag(&tree, id);
        editor.button(&tree, ElementState::Released);
        let after = value(&editor.app, entity);
        assert_ne!(after, before);
        assert_eq!(editor.history(), (history.0 + 1, 0));
        editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!((value(&editor.app, entity), editor.history()), (before, (history.0, 1)));
        editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
        assert_eq!(value(&editor.app, entity), after);
    }

    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.state.scene_dirty && editor.history().1 > 0);
    let (_, point) = play_stop(&mut editor, sprite, point);
    editor.state.select_entity(Some(point), &editor.app);
    editor.app.world.get_mut::<Light2D>(point).unwrap().height = 0.0;
    let tree = component_tree(&editor, point);
    assert!(find_rect(&tree, "Light2dDiagnostic").is_some());
    let history = editor.history();
    editor.click(&tree, "Btn_Light2dRepair");
    assert_eq!((editor.app.world.get::<Light2D>(point).unwrap().height, editor.history()), (1.0, (history.0 + 1, 0)));
}

fn play_stop(editor: &mut Editor, sprite: me_ecs::Entity, point: me_ecs::Entity) -> (me_ecs::Entity, me_ecs::Entity) {
    editor.state.select_entity(Some(point), &editor.app);
    editor.state.focus_panel = FocusPanel::Inspector;
    let history = editor.history();
    let dirty = editor.state.scene_dirty;
    let light = editor.app.world.get::<Light2D>(point).unwrap();
    let before = (light.height, light.enabled);
    let sprite_component = editor.app.world.get::<SpriteRenderer>(sprite).unwrap();
    let sprite_before = (sprite_component.normal_scale, sprite_component.flip_x);
    let tree = component_tree(editor, point);
    editor.drag(&tree, "Slider_Light2dHeight");
    editor.key(KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(editor.state.is_playing);
    assert_eq!(editor.app.world.get::<Light2D>(point).unwrap().height, before.0);
    editor.button(&tree, ElementState::Released);
    editor.app.world.get_mut::<Light2D>(point).unwrap().height = 42.0;
    editor.app.world.get_mut::<Light2D>(point).unwrap().enabled = !before.1;
    editor.toolbar("PauseButton");
    assert!(editor.state.is_paused);
    let mut runtime_sprite = editor.app.world.get_mut::<SpriteRenderer>(sprite).unwrap();
    runtime_sprite.normal_scale = 0.2;
    runtime_sprite.flip_x = !sprite_before.1;
    editor.toolbar("PlayButton");
    let (point, _, restored) = editor.app.world.query::<(me_ecs::Entity, &SceneName, &Light2D)>().iter(&editor.app.world).find(|(_, name, _)| name.0 == "Height light").unwrap();
    assert_eq!(((restored.height, restored.enabled), editor.history(), editor.state.scene_dirty), (before, history, dirty));
    let (sprite, _, restored) = editor.app.world.query::<(me_ecs::Entity, &SceneName, &SpriteRenderer)>().iter(&editor.app.world).find(|(_, name, _)| name.0 == "Normal sprite").unwrap();
    assert_eq!((restored.normal_scale, restored.flip_x), sprite_before);
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    (sprite, point)
}

#[test]
fn sprite_normal_atlas_pages_and_tile_asset_undo() {
    use me_asset::{SpriteAtlas, SpriteAtlasEntry, SpriteKey, SpriteMode};
    let project = Project::new("atlas");
    let (albedo, mut main) = project.sprite("albedo.png", true);
    let (_, normal) = project.sprite("surface.png", false);
    main.sprite.normal_map_guid = Some(normal.guid);
    main.sprite.normal_map_path = "assets/surface.png".into();
    main.sprite.mode = SpriteMode::Multiple;
    let slice_id = main.sprite.add_slice("Bevel".into(), [0, 0, 4, 8]).unwrap();
    main.write(&albedo).unwrap();

    let key = SpriteKey { guid: main.guid, slice_id };
    let atlas = project.0.join("assets/Lighting.spriteatlas.ron");
    SpriteAtlas { entries: vec![
        SpriteAtlasEntry::Sprite { guid: key.guid, slice_id, path: "assets/albedo.png".into() },
        SpriteAtlasEntry::Sprite { guid: normal.guid, slice_id: 0, path: "assets/surface.png".into() },
    ], ..Default::default() }.write(&atlas).unwrap();
    AssetMeta::for_path("assets/Lighting.spriteatlas.ron", ImporterKind::SpriteAtlas).write(&atlas).unwrap();
    let manifests = me_asset::bake_sprite_atlases(&project.0, false).unwrap();
    assert_eq!(manifests[0].pages.iter().map(|page| page.srgb).collect::<Vec<_>>(), [true, false]);
    assert_eq!(manifests[0].normal_summary.derived_slices, 1);

    let mut editor = Editor::new(&project);
    editor.asset(&atlas);
    crate::sprite_atlas_ui::inspect(&mut editor.state, &atlas);
    let atlas_tree = |editor: &Editor| {
        let mut tree = UiTree::new();
        let root = crate::sprite_atlas_ui::build(&mut tree, &editor.state, &atlas, 200.0, 1000.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 1000.0);
        tree
    };
    let tree = atlas_tree(&editor);
    assert!(text(&tree, "sRGB (Albedo") && text(&tree, "Auto-derived"));
    let scene_history = editor.history();
    let scene_dirty = editor.state.scene_dirty;
    editor.set_number(&tree, "CanvasEdit_AtlasPadding", "8");
    assert!(text(&atlas_tree(&editor), "Out of date"));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(!text(&atlas_tree(&editor), "Out of date"));
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(text(&atlas_tree(&editor), "Out of date"));
    editor.click(&atlas_tree(&editor), "SpriteAtlasRevertBtn");
    assert_eq!((editor.history(), editor.state.scene_dirty), (scene_history, scene_dirty));
    let tree = atlas_tree(&editor);
    editor.click(&tree, crate::sprite_atlas_ui::PAGE_NEXT);
    let linear = atlas_tree(&editor);
    assert!(text(&linear, "#8080FF"));
    editor.click(&linear, crate::sprite_atlas_ui::PAGE_PREV);
    assert!(text(&atlas_tree(&editor), "sRGB (Albedo"));
    editor.set_number(&atlas_tree(&editor), "CanvasEdit_AtlasPadding", "8");
    editor.click(&atlas_tree(&editor), "SpriteAtlasPackBtn");
    assert!(editor.state.sprite_atlas.as_ref().unwrap().packing());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while editor.state.sprite_atlas.as_ref().unwrap().packing() {
        assert!(std::time::Instant::now() < deadline, "Atlas Repack did not complete");
        crate::sprite_atlas_ui::poll_pack(&mut editor.state);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(SpriteAtlas::load(&atlas).unwrap().padding_px, 8);
    assert!(text(&atlas_tree(&editor), "Published"));
    editor.click(&atlas_tree(&editor), crate::sprite_atlas_ui::PAGE_NEXT);
    assert!(text(&atlas_tree(&editor), "#8080FF"));
    assert_eq!((editor.history(), editor.state.scene_dirty), (scene_history, scene_dirty));

    let tile = project.0.join("assets/Lighting.tile.ron");
    me_project::atomic_ron(&tile, &TileAsset::new(key, "assets/albedo.png"), true).unwrap();
    let sidecar = AssetMeta::for_path("assets/Lighting.tile.ron", ImporterKind::Tile);
    sidecar.write(&tile).unwrap();
    editor.state.refresh_assets();
    editor.asset(&tile);
    let tile_tree = |editor: &Editor| {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &editor.app, &editor.state, 200.0, 1000.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 1000.0);
        assert!(find_rect(&tree, "TileAnimAttachBtn").is_some(), "normal settings belong to the full Tile Inspector");
        tree
    };
    let can_apply = |tree: &UiTree| tree.iter().any(|(_, n)| n.name == "TileAssetApplyBtn" && matches!(&n.kind, WidgetKind::Button { .. }));
    let scene_history = editor.history();
    let authored_scale = || ron::from_str::<TileAsset>(&fs::read_to_string(&tile).unwrap()).unwrap().normal_scale;
    let tree = tile_tree(&editor);
    assert_eq!(rect(&tree, "TileNormalScaleInput").width, 52.0);
    editor.drag(&tree, "Slider_TileNormalScale");
    editor.key(KeyCode::Escape, ModifiersState::empty());
    editor.button(&tree, ElementState::Released);
    assert!(!can_apply(&tile_tree(&editor)));
    editor.drag(&tree, "Slider_TileNormalScale");
    editor.button(&tree, ElementState::Released);
    assert_eq!(authored_scale(), 1.0);
    assert!(can_apply(&tile_tree(&editor)), "drag should enable Apply");
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(!can_apply(&tile_tree(&editor)));
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(can_apply(&tile_tree(&editor)), "redo should restore normal scale");
    editor.click(&tile_tree(&editor), "TileAssetApplyBtn");
    assert!(authored_scale() > 1.0);
    assert_eq!(project.load(&tile).guid, sidecar.guid);
    assert_eq!(editor.history(), scene_history);

    let mut invalid = TileAsset::load(&tile).unwrap();
    invalid.normal_scale = f32::NAN;
    me_project::atomic_ron(&tile, &invalid, true).unwrap();
    editor.click(&tile_tree(&editor), "TileAssetRevertBtn");
    let tree = tile_tree(&editor);
    assert!(text(&tree, "must be finite") && !can_apply(&tree));
    editor.set_number(&tree, "TileNormalScaleInput", "0.75");
    assert!(can_apply(&tile_tree(&editor)), "repair should enable Apply");
    editor.click(&tile_tree(&editor), "TileAssetApplyBtn");
    assert_eq!((authored_scale(), editor.history(), editor.state.scene_dirty), (0.75, scene_history, scene_dirty));
}

#[test]
fn sprite_normal_live_sample_and_mixer_telemetry() {
    use me_asset::SpriteKey;
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    use me_render::sprite_normal_assets::SpriteNormalState;

    let project = Project::new("telemetry");
    let (albedo, mut main) = project.sprite("albedo.png", true);
    let (normal_path, mut normal) = project.sprite("normal.png", false);
    main.sprite.normal_map_guid = Some(normal.guid);
    main.sprite.normal_map_path = "assets/normal.png".into();
    main.write(&albedo).unwrap();
    let mut editor = Editor::new(&project);
    let sprite = editor.app.world.spawn(SpriteRenderer {
        sprite_guid: Some(main.guid), sprite_path: "assets/albedo.png".into(), ..Default::default()
    }).id();
    let point = editor.app.world.spawn((Light2D { kind: Light2DKind::Point, height: 1.5, ..Default::default() }, me_ecs::LocalTransform::from_translation(me_base::Vec3::X))).id();
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(sprite), &editor.app);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 96, 96);
    let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), target.format);
    let mut paint = me_ui::PaintOutput::default();
    let slot = UiRect { x: 0.0, y: 0.0, width: 96.0, height: 96.0 };
    paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: 2, rect: slot });
    let key = SpriteKey { guid: main.guid, slice_id: 0 };
    for (srgb, expected, stride, binding, mode) in [
        (false, SpriteNormalState::ScatterLinear, 4, "Scatter", "4×MRT Directional"),
        (true, SpriteNormalState::FlatFallback, 1, "sRGB", "1×Flat"),
    ] {
        normal.sprite.srgb = srgb;
        normal.write(&normal_path).unwrap();
        editor.state.refresh_assets();
        let (_, _, game) = compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let (game, w, h) = game.expect("2D scene Game view");
        let stats = compositor.render_frame(&[(2, &game, w, h)], Default::default(), false, &paint, &target.view, [96, 96]).unwrap();
        assert_eq!(editor.state.sprite_normal_runtime[&key].state, expected);
        assert_eq!(stats.lighting.lightmap_stride, stride);
        editor.state.lighting_stats = compositor.lighting_stats;
        assert!(text(&component_tree(&editor, sprite), binding));

        let mut mixer = UiTree::new();
        let root = mixer.spawn("Lighting", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
        crate::lighting_2d_panel::build(&mut mixer, root, &editor.app, &editor.state);
        mixer.set_root(root);
        mixer.compute_layout(320.0, 480.0);
        assert!(text(&mixer, mode) && text(&mixer, "H 1.50"));
        assert!(find_rect(&mixer, &format!("Light2dMixerLayers_{}", point.to_bits())).is_some());
    }

    editor.click(&component_tree(&editor, sprite), "Btn_SpriteOpenImporter");
    assert_eq!(editor.state.selected_asset.as_deref(), Some(albedo.as_path()));
    editor.click(&editor.importer(&albedo), "Btn_SpriteNormalFixLinear");
    editor.click(&editor.importer(&albedo), "Seg_SpritePreviewMode_LitOrbit");
    paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: crate::sprite_importer::VIEW_ID, rect: slot });
    compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let orbit = compositor.canvas.importer_lit_scene().expect("Lit Orbit viewport scene");
    assert_eq!(orbit.sprites.len(), 1);
    let stats = compositor.scene_renderer.render_frame_with_draws_lighting(orbit, me_render::FrameTarget {
        color: &target.view, depth: None, size: [96, 96], format: target.format,
    }, Default::default(), Default::default(), None);
    assert_eq!((stats.lighting.active_lights, stats.lighting.lightmap_stride), (2, 4));
}
