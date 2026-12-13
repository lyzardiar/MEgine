use super::*;
use crate::{controls::{EditorInputController, hover_name}, game_input::{GamePixelStatus, live_game_pixel_status},
    keyboard::EditorKeyInput, state::{EditorLayout, GameAspect}, workspace::{build_editor_ui_tree, find_rect, layout_inspector_focus}};
use me_ecs::{LocalTransform, SceneRecordId};
use me_render::{CameraClearFlags, ExtractedScene};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiRect, UiTree};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

struct Inspector {
    app: App,
    state: EditorState,
    input: EditorInputController,
    owner: Entity,
}

impl Inspector {
    fn new() -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let camera = Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default() };
        let pose = LocalTransform { translation: [0.0, 0.0, 10.0], ..LocalTransform::IDENTITY };
        let owner = app.world.spawn((SceneName("Pixel Camera".into()), SceneRecordId(9010), pose, me_ecs::WorldTransform::IDENTITY, camera)).id();
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.game_aspect = GameAspect::Free;
        state.select_entity(Some(owner), &app);
        let mut inspector = Self { app, state, owner, input: Default::default() };
        inspector.refresh_game();
        inspector
    }

    fn refresh_game(&mut self) {
        self.app.tick_edit_only();
        self.state.sync_game_slot(&mut self.app, UiRect { width: 960.0, height: 600.0, ..Default::default() });
    }

    fn tree(&mut self) -> UiTree {
        let theme = crate::theme_ext::build_ide_theme();
        layout_inspector_focus(&mut self.app, &mut self.state,
            |app, state| build_editor_ui_tree(&theme, app, state, 1480.0, 1100.0))
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, x, y), id);
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state, &mut self.app, None);
        }
    }

    fn text(&mut self, text: &str) {
        self.input.modifiers = ModifiersState::empty();
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) },
            &mut self.state, &mut self.app, None);
    }

    fn settings(&self) -> PixelPerfectCamera2D {
        self.app.world.get::<Camera3D>(self.owner).unwrap().pixel_perfect_2d.unwrap()
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

#[test]
fn pixel_perfect_inspector_inputs_validate_and_update_game_projection() {
    let mut editor = Inspector::new();
    let original = editor.settings();
    assert_eq!(editor.history(), 0);

    editor.click("CanvasEdit_CamPixelRefX");
    editor.text("0");
    assert!(find_rect(&editor.tree(), "CamPixelFieldError").is_some());
    for key in [KeyCode::Enter, KeyCode::Tab] {
        editor.key(key, ModifiersState::empty());
        assert_eq!(editor.state.focused_input, crate::state::FocusedInput::InspectorCanvas);
        assert_eq!(editor.state.numeric_field.as_deref(), Some("CamPixelRefX"));
        assert_eq!(editor.state.numeric_draft, "0");
        assert_eq!(editor.settings(), original);
        assert_eq!(editor.history(), 0);
    }
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(find_rect(&editor.tree(), "CamPixelFieldError").is_none());

    let final_settings = PixelPerfectCamera2D { reference_resolution: [480, 300], assets_pixels_per_unit: 24 };
    let cases = [
        ("CamPixelRefX", "0", "480", PixelPerfectCamera2D { reference_resolution: [480, 180], ..original }),
        ("CamPixelRefY", "4097", "300", PixelPerfectCamera2D { reference_resolution: [480, 300], ..original }),
        ("CamPixelPpu", "1.5", "24", final_settings),
    ];
    for (index, (field, invalid, value, expected)) in cases.into_iter().enumerate() {
        let before = editor.settings();
        editor.click(&format!("CanvasEdit_{field}"));
        editor.text(invalid);
        editor.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(editor.settings(), before);
        assert_eq!(editor.history(), index);
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        editor.text(value);
        editor.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(editor.settings(), expected);
        assert_eq!(editor.history(), index + 1);
    }

    let verify_output = |editor: &mut Inspector, reference, scale, world_extent: [f32; 2]| {
        editor.refresh_game();
        let status = live_game_pixel_status(&editor.app.world);
        let GamePixelStatus::Active(layout) = status else { panic!("expected active Game Pixel Perfect, got {status:?}"); };
        assert_eq!((layout.reference_resolution, layout.scale), (reference, scale));
        let scene = editor.app.world.resource::<ExtractedScene>();
        assert_eq!(scene.active_camera, Some(editor.owner));
        let [bottom_left, _, top_right, _] = scene.pixel_perfect_world_frame(4096).unwrap();
        let actual = (top_right - bottom_left).truncate().to_array();
        for (actual, expected) in actual.into_iter().zip(world_extent) {
            assert!((actual - expected).abs() < 1e-5, "expected {expected}, got {actual}");
        }
    };
    verify_output(&mut editor, [480, 300], 2, [20.0, 12.5]);
    for _ in 0..3 { editor.state.undo(&mut editor.app).unwrap(); }
    assert_eq!(editor.settings(), original);
    verify_output(&mut editor, [320, 180], 3, [10.0, 5.625]);
    for _ in 0..3 { editor.state.redo(&mut editor.app).unwrap(); }
    verify_output(&mut editor, [480, 300], 2, [20.0, 12.5]);

    let doc = me_scene::capture_scene_document(&mut editor.app.world, "Pixel camera");
    let path = Path::new("Pixel camera.mscene.ron");
    let data = me_scene::format::prepare_scene_ron_save(path, &doc).unwrap().unwrap();
    let (doc, _) = me_scene::format::load_scene_ron_bytes_with_diagnostics(path, data.as_bytes()).unwrap();
    let mut reopened = crate::build_editor_shell_app(true);
    let restored = me_scene::restore_scene_snapshot(&mut reopened.world, &doc);
    let camera = reopened.world.get::<Camera3D>(restored[&9010]).unwrap();
    assert_eq!(camera.pixel_perfect_2d, Some(final_settings));
}
