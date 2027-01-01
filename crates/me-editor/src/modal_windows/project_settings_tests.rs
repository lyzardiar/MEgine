use crate::{
    controls::{ActiveDrag, EditorInputController},
    controls_ctx::{hover_name, region_at},
    keyboard::EditorKeyInput,
    physics_2d,
    state::{ActiveModal, EditorState, FocusedInput, SettingsCategory},
    workspace::{build_editor_ui_tree, find_rect},
};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_physics::{BodyKind, PhysicsWorld2D, RigidBody2D};
use me_project::StagingDir;
use me_render::{CameraProjection, GizmoAxis};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiRect, UiTree};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

mod physics_layers;
mod player;
mod quality;
mod script_order;

struct Editor {
    state: EditorState,
    app: App,
    input: EditorInputController,
    size: [f32; 2],
    _project: StagingDir,
}

impl Editor {
    fn new(size: [f32; 2]) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/project-settings");
        fs::create_dir_all(&base).unwrap();
        let project = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = project.path();
        let assets = root.join("assets");
        fs::create_dir_all(assets.join("scenes")).unwrap();
        fs::write(
            root.join(me_project::PROJECT_FILE),
            r#"(schema_version:1,name:"Settings probe",engine_version:"2.0.0",startup_scene:"assets/scenes/Gravity-A.mscene.ron")"#,
        ).unwrap();
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::for_project(root.to_owned(), assets);
        state.new_2d_scene(&mut app);
        Self { state, app, input: EditorInputController::default(), size, _project: project }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(
            &crate::theme_ext::build_ide_theme(),
            &mut self.app,
            &self.state,
            self.size[0],
            self.size[1],
        )
    }

    fn move_pointer(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, edge: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn click_tree(&mut self, tree: &UiTree, point: [f32; 2]) {
        self.move_pointer(tree, point);
        self.button(tree, ElementState::Pressed);
        self.button(tree, ElementState::Released);
    }

    fn click(&mut self, name: &str) {
        let tree = self.tree();
        self.click_tree(&tree, hit(&tree, name, None, 0.5));
    }

    fn settings(&mut self, category: &str) {
        self.click("Menu_Edit");
        self.click("OpenProjectSettingsBtn");
        assert_eq!(self.state.active_modal, ActiveModal::ProjectSettings);
        self.click(category);
    }

    fn text(&mut self, value: &str) {
        self.input.handle_ime_commit(value, &mut self.state);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state,
                &mut self.app,
                None,
            );
        }
    }

    fn spawn_dynamic(&mut self) -> Entity {
        self.click("Menu_GameObject");
        self.click("MenuSub_go-2d");
        self.click("P2SpawnDynamic");
        self.dynamic()
    }

    fn dynamic(&mut self) -> Entity {
        self.app.world.query::<(Entity, &SceneName, &RigidBody2D)>().iter(&self.app.world)
            .find_map(|(entity, name, body)| (name.0 == "Physics Dynamic Sprite" && body.kind == BodyKind::Dynamic).then_some(entity))
            .expect("dynamic 2D body")
    }

    fn translation(&self, entity: Entity) -> [f32; 3] {
        self.app.world.get::<LocalTransform>(entity).unwrap().translation
    }

    fn save_as(&mut self, name: &str) -> PathBuf {
        self.click("Menu_File");
        self.click("SaveSceneAsBtn");
        self.text(name);
        self.click("SceneSaveAsCreate");
        let path = self.state.assets_root.join("scenes").join(format!("{name}.mscene.ron"));
        assert_eq!(self.state.active_scene_path.as_deref(), Some(path.as_path()));
        assert!(!self.state.scene_dirty);
        path
    }

    fn reopen(&mut self, name: &str, path: &Path) {
        self.click("Menu_File");
        self.click("OpenSceneBtn");
        self.text(name);
        self.click("SceneOpenConfirm");
        assert_eq!(self.state.active_scene_path.as_deref(), Some(path));
    }

    fn gravity(&self) -> [f32; 2] {
        let gravity = physics_2d::settings(&self.app.world).gravity;
        assert_eq!(self.app.world.resource::<PhysicsWorld2D>().gravity.to_array(), gravity);
        gravity
    }

    fn history(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }
}

fn rect(tree: &UiTree, name: &str) -> UiRect {
    find_rect(tree, name).unwrap_or_else(|| panic!("Missing {name}"))
}

fn hit(tree: &UiTree, name: &str, region: Option<&str>, fraction: f32) -> [f32; 2] {
    tree.iter().filter(|(_, node)| node.name == name).find_map(|(_, node)| {
        let rect = node.computed_rect;
        let [x, y] = [rect.x + fraction * rect.width, rect.y + 0.5 * rect.height];
        (hover_name(tree, x, y) == name
            && region.is_none_or(|region| region_at(tree, x, y, &[region]).as_deref() == Some(region)))
            .then_some([x, y])
    }).unwrap_or_else(|| panic!("Cannot hit {name} in {region:?}"))
}

#[test]
fn quality_pointer_only_commits_main_light_shadows_on_explicit_save() {
    use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectEnvironmentSettings};
    use me_render::{RenderPipelineAsset, ShadowResolution};
    let mut editor = Editor::new([1000.0, 700.0]);
    crate::preview_lighting::restore(&mut editor.state, &mut editor.app);
    let root = editor.state.project_root.clone();
    let path = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    let history = editor.history();
    editor.settings("SettingsCat_Quality");
    editor.click("UrpTier_Low");
    editor.click("UrpShadow_2048");
    editor.click("UrpSoftShadowsBtn");
    let tree = editor.tree();
    editor.click_tree(&tree, hit(&tree, "Slider_UrpShadowSoftness", Some("SettingsPane"), 0.75));
    let preview = *editor.app.world.resource::<RenderPipelineAsset>();
    assert_eq!(preview.main_light_shadow_resolution, ShadowResolution::Res2048);
    assert!(preview.soft_shadows && (preview.shadow_softness - 1.55).abs() < 1e-5);
    editor.click("RenderPreviewUndo");
    assert_eq!(editor.app.world.resource::<RenderPipelineAsset>().shadow_softness, 0.45);
    editor.click("RenderPreviewRedo");
    assert_eq!(*editor.app.world.resource::<RenderPipelineAsset>(), preview);
    assert!(!path.exists());
    editor.click("SaveProjectShadows");
    let saved = fs::read(&path).unwrap();
    let shadows = ProjectEnvironmentSettings::load(&root).unwrap().main_light_shadows.unwrap();
    assert_eq!((shadows.resolution, shadows.soft_shadows, shadows.softness), (2048, true, preview.shadow_softness));
    editor.click("UrpShadow_4096");
    assert_eq!(editor.app.world.resource::<RenderPipelineAsset>().main_light_shadow_resolution, ShadowResolution::Res4096);
    editor.click("ReloadProjectShadows");
    assert_eq!(*editor.app.world.resource::<RenderPipelineAsset>(), preview);
    editor.click("RenderPreviewUndo");
    assert_eq!(editor.app.world.resource::<RenderPipelineAsset>().main_light_shadow_resolution, ShadowResolution::Res4096);
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(editor.history(), history);
}

#[test]
fn quality_short_pane_scroll_reaches_shadow_actions_and_last_row() {
    use winit::event::MouseScrollDelta;
    let mut editor = Editor::new([1000.0, 700.0]);
    crate::preview_lighting::restore(&mut editor.state, &mut editor.app);
    editor.settings("SettingsCat_Quality");
    editor.size = [600.0, 335.0];
    for id in ["UrpShadow_4096", "Slider_UrpShadowSoftness", "SaveProjectShadows", "UrpAniso_8x", "UrpTier_Low"] {
        let tree = editor.tree();
        let pane = rect(&tree, "SettingsPane");
        let center = [pane.x + 0.5 * pane.width, pane.y + 0.5 * pane.height];
        let target = rect(&tree, id);
        let lines = (center[1] - target.y - 0.5 * target.height) / 32.0;
        editor.move_pointer(&tree, center);
        editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut editor.state, &mut editor.app);
        let tree = editor.tree();
        let button = rect(&tree, id);
        assert!(pane.contains(button.x + 0.5, button.y + 0.5) && pane.contains(button.x + button.width - 0.5, button.y + button.height - 0.5), "{id}: {button:?} clipped by {pane:?}");
        editor.click_tree(&tree, hit(&tree, id, Some("SettingsPane"), 0.5));
    }
    let saved = me_project::ProjectEnvironmentSettings::load(&editor.state.project_root).unwrap().main_light_shadows.unwrap();
    assert_eq!(saved.resolution, 4096);
    assert!((saved.softness - 1.1).abs() < 1e-5);

    // Exercise the top boundary from a nonzero offset after the click checks.
    let tree = editor.tree();
    let pane = rect(&tree, "SettingsPane");
    editor.move_pointer(&tree, [pane.x + 0.5 * pane.width, pane.y + 0.5 * pane.height]);
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut editor.state, &mut editor.app);
    let offset = editor.state.preview_lighting.quality_scroll.get();
    assert!(offset > 0.0);
    let tree = editor.tree();
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, offset / 32.0 + 1.0), Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.preview_lighting.quality_scroll.get(), 0.0);
}

#[test]
fn quality_scroll_respects_the_new_viewport_after_resize() {
    let mut editor = Editor::new([1000.0, 700.0]);
    editor.settings("SettingsCat_Quality");
    editor.size = [600.0, 335.0];
    editor.state.preview_lighting.quality_scroll.set(10000.0);
    let small = editor.tree();
    let pane = rect(&small, "SettingsPane");
    let thumb = rect(&small, "SettingsQualityScroll");
    assert!((pane.y + pane.height - thumb.y - thumb.height - 6.0).abs() < 0.1);
    let small_offset = editor.state.preview_lighting.quality_scroll.get();
    assert!(small_offset > 0.0 && small_offset < 10000.0);
    hit(&small, "UrpPlatOverride_Ios_0", Some("SettingsPane"), 0.5);
    editor.size = [1000.0, 700.0];
    let large = editor.tree();
    let pane = rect(&large, "SettingsPane");
    let content = rect(&large, "SettingsQualityContent");
    let max = (content.height + 24.0 - pane.height).max(0.0);
    assert!(max < small_offset);
    assert_eq!(editor.state.preview_lighting.quality_scroll.get(), max);
    assert!((content.y - pane.y - 12.0 + max).abs() < 0.1);
    hit(&large, "UrpPlatOverride_Ios_0", Some("SettingsPane"), 0.5);
}

#[test]
fn project_settings_navigation_hits_each_page_at_standard_and_short_heights() {
    use SettingsCategory::{AudioMixer, InputActions, Localization, Physics, QualityUrp, Scenes, TagsLayers, TextFonts, Time};
    let categories = [
        ("SettingsCat_Player", SettingsCategory::Player, "Player::tabs"),
        ("SettingsCat_Physics", Physics, "SetPhys3d::hdr"),
        ("SettingsCat_Time", Time, "SetTime::hdr"),
        ("SettingsCat_Editor", SettingsCategory::Editor, "SetEd::hdr"),
        ("SettingsCat_Scenes", Scenes, "StartupBanner"),
        ("SettingsCat_Input", InputActions, "InputLegacyBanner"),
        ("SettingsCat_Tags", TagsLayers, "SetTL::hdr"),
        ("SettingsCat_AudioMixer", AudioMixer, "MixerTitle"),
        ("SettingsCat_Localization", Localization, "LocalizationSettingsContent::heading"),
        ("SettingsCat_TextFonts", TextFonts, "ProjFontHeader"),
        ("SettingsCat_Quality", QualityUrp, "SetUrp::hdr"),
    ];
    for height in [900.0, 335.0] {
        let mut editor = Editor::new([1000.0, 900.0]);
        editor.click("Menu_Edit");
        editor.click("OpenProjectSettingsBtn");
        editor.size[1] = height;
        for (button, category, marker) in categories {
            let tree = editor.tree();
            editor.click_tree(&tree, hit(&tree, button, Some("SettingsNav"), 0.5));
            assert_eq!(editor.state.active_modal, ActiveModal::ProjectSettings);
            assert_eq!(editor.state.settings_category, category);
            let tree = editor.tree();
            let marker = rect(&tree, marker);
            let pane = rect(&tree, "SettingsPane");
            assert!(marker.width > 0.0 && marker.height > 0.0, "{category:?}");
            assert!(pane.contains(marker.x + 0.5 * marker.width, marker.y + 0.5 * marker.height),
                "{category:?} at height {height}: {marker:?} outside {pane:?}");
        }
        editor.click("CloseModalBtn");
        assert_eq!(editor.state.active_modal, ActiveModal::None);
    }
}

#[test]
fn project_settings_gravity_2d_rejects_invalid_axes_and_preserves_two_scene_simulations() {
    const X: &str = "CanvasEdit_P2_Gravity_0";
    const Y: &str = "CanvasEdit_P2_Gravity_1";
    let mut editor = Editor::new([1600.0, 900.0]);
    editor.spawn_dynamic();
    editor.settings("SettingsCat_Physics");
    let default = editor.gravity();
    let history = editor.history();
    for invalid in ["NaN", "inf", "1e100", "north"] {
        editor.click(X);
        editor.text("2.5");
        editor.click(Y);
        editor.text(invalid);
        editor.key(KeyCode::Enter);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        let tree = editor.tree();
        let (_, field) = tree.iter().find(|(_, node)| node.name == Y).unwrap();
        assert_eq!(field.style.border_color, crate::theme_ext::pk::ERR);
        assert_eq!(editor.gravity(), default);
        assert_eq!(editor.history(), history);
        editor.key(KeyCode::Escape);
    }
    editor.click("P2ZeroGravity");
    assert_eq!(editor.gravity(), [0.0, 0.0]);
    assert_eq!(editor.history(), history + 1);
    let stale = editor.tree();
    let stale_reset = hit(&stale, "P2ResetEarth", Some("SettingsPane"), 0.5);
    let stale_axis = hit(&stale, Y, Some("SettingsPane"), 0.5);
    editor.click("SettingsCat_Time");
    editor.click_tree(&stale, stale_reset);
    editor.click_tree(&stale, stale_axis);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert_eq!(editor.gravity(), [0.0, 0.0]);

    editor.click("CloseModalBtn");
    let first = editor.save_as("Gravity-A");
    editor.click("Menu_File");
    editor.click("New2DSceneBtn");
    assert_eq!(editor.gravity(), default);
    editor.spawn_dynamic();
    editor.settings("SettingsCat_Physics");
    editor.click(Y);
    editor.text("-12");
    editor.key(KeyCode::Enter);
    assert_eq!(editor.gravity(), [0.0, -12.0]);
    editor.click("CloseModalBtn");
    let second = editor.save_as("Gravity-B");

    for (name, path, gravity) in [
        ("Gravity-A", &first, [0.0, 0.0]),
        ("Gravity-B", &second, [0.0, -12.0]),
        ("Gravity-A", &first, [0.0, 0.0]),
    ] {
        editor.reopen(name, path);
        assert_eq!(editor.gravity(), gravity);
        assert_eq!(me_scene::load_scene_ron(path).unwrap().physics_2d.gravity, gravity);
        let body = editor.dynamic();
        let initial = editor.translation(body);
        editor.click("PlayButton");
        assert!(editor.state.is_playing);
        for _ in 0..8 {
            editor.click("StepButton");
        }
        let moved = editor.translation(body);
        if gravity[1] == 0.0 {
            assert_eq!(moved, initial);
        } else {
            assert!(moved[1] < initial[1] - 0.07, "body did not fall: {initial:?} -> {moved:?}");
        }
        editor.settings("SettingsCat_Physics");
        let tree = editor.tree();
        assert!(find_rect(&tree, Y).is_none());
        assert!(find_rect(&tree, "P2Readonly::P2_Gravity_1").is_some());
        assert_eq!(editor.gravity(), gravity);
        editor.click("CloseModalBtn");
        editor.click("PlayButton");
        assert!(!editor.state.is_playing);
        let restored = editor.dynamic();
        assert_eq!(editor.translation(restored), initial);
        assert_eq!(editor.gravity(), gravity);
    }
}

#[test]
fn project_settings_custom_grid_drives_gizmo_and_fov_changes_scene_projection() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let aspect = 1.5;
    editor.click("Scene2DBtn");
    let previous = crate::build_viewport_scene(&editor.app, &editor.state, true, aspect).camera;
    let game = crate::build_viewport_scene(&editor.app, &editor.state, false, aspect).camera;
    assert_eq!(previous.projection, CameraProjection::Perspective);
    editor.settings("SettingsCat_Editor");
    let tree = editor.tree();
    let start = hit(&tree, "Slider_SceneFov", Some("SettingsPane"), 0.25);
    let end = hit(&tree, "Slider_SceneFov", Some("SettingsPane"), 0.75);
    editor.move_pointer(&tree, start);
    editor.button(&tree, ElementState::Pressed);
    editor.move_pointer(&tree, end);
    editor.button(&tree, ElementState::Released);
    assert!((editor.state.scene_cam_fov - 82.5).abs() < 0.1);
    let scene = crate::build_viewport_scene(&editor.app, &editor.state, true, aspect).camera;
    assert!(scene.proj.y_axis.y < previous.proj.y_axis.y);
    assert_eq!(scene.view, previous.view);
    assert_eq!(crate::build_viewport_scene(&editor.app, &editor.state, false, aspect).camera, game);

    editor.click("SettingsSnapStepEdit");
    editor.text("NaN");
    editor.key(KeyCode::Enter);
    assert_eq!(editor.state.snap_increment, 0.5);
    assert!(!editor.state.snap_enabled);
    let draft = editor.tree();
    assert!(draft.iter().any(|(_, node)| node.name == "SnapStepInput" && node.style.border_color == crate::theme_ext::pk::ERR));
    editor.text("0.375");
    editor.click("SnapStepApply");
    assert_eq!(editor.state.snap_increment, 0.375);
    assert!(editor.state.snap_enabled);
    let root = &editor.state.project_root;
    assert_eq!(EditorState::for_project(root.clone(), root.join("assets")).snap_increment, 0.375);

    for (id, enabled) in [
        ("ToggleGridBtn", editor.state.show_grid),
        ("ToggleGizmosBtn", editor.state.show_gizmos),
    ] {
        let tree = editor.tree();
        editor.click_tree(&tree, hit(&tree, id, Some("SettingsPane"), 0.5));
        let result = if id == "ToggleGridBtn" { editor.state.show_grid } else { editor.state.show_gizmos };
        assert_eq!(result, !enabled, "{id}");
        let tree = editor.tree();
        editor.click_tree(&tree, hit(&tree, id, Some("SettingsPane"), 0.5));
    }
    assert!(!editor.state.scene_dirty);
    editor.click("CloseModalBtn");
    let tree = editor.tree();
    let (_, step) = tree.iter().find(|(_, node)| node.name == "SnapStepBtn").unwrap();
    assert!(step.accessible_label.as_deref().is_some_and(|label| label.contains("0.375 m")));
    editor.click("Scene2DBtn");
    let entity = editor.spawn_dynamic();
    editor.click("GizmoMoveBtn");
    let initial = Vec3::from_array(editor.translation(entity));
    let origin = crate::gizmo_drag::gizmo_origin_for(&editor.state, &editor.app, entity).unwrap();
    let scale = crate::gizmo_drag::gizmo_scale_at(&editor.state, origin);
    let tree = editor.tree();
    let viewport = rect(&tree, "scene_view");
    let handle = origin + Vec3::X * (scale * 0.72);
    let start = crate::rect_tool::screen_at(&editor.state, handle, viewport).to_array();
    let end = crate::rect_tool::screen_at(&editor.state, handle + Vec3::X * 0.6, viewport).to_array();
    assert_eq!(hover_name(&tree, start[0], start[1]), "scene_view");
    editor.move_pointer(&tree, start);
    editor.button(&tree, ElementState::Pressed);
    assert!(matches!(&editor.input.active_drag, Some(ActiveDrag::Gizmo(drag)) if drag.axis == GizmoAxis::X));
    editor.move_pointer(&tree, end);
    editor.button(&tree, ElementState::Released);
    assert_eq!(Vec3::from_array(editor.translation(entity)) - initial, Vec3::X * 0.75);
}
