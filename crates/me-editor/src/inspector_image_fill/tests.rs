use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::hover_name;
use crate::keyboard::EditorKeyInput;
use crate::rect_tool_layout::GuideProjection;
use crate::state::{FocusPanel, FocusedInput};
use crate::workspace::find_rect;
use me_app::App;
use me_base::{ImageFillConfig, ImageFillMethod, Vec2};
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_scene::{RectTransform, SceneName, TransactionLog, UiCanvas};
use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

struct Fixture { app: App, state: EditorState, input: EditorInputController, canvas: Entity, owner: Entity }

impl Fixture {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        let canvas = app.world.spawn((SceneName("Image Fill Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
        let owner = app.world.spawn((SceneName("Fill Probe".into()), LocalTransform::IDENTITY, ParentEntity(canvas),
            RectTransform { size_delta: [240.0, 80.0], ..Default::default() },
            UiImage { draw_mode: SpriteDrawMode::Filled, clip_children: true,
                fill: ImageFillConfig { origin: 3, amount: 0.375, clockwise: false, ..ImageFillConfig::DEFAULT }, ..Default::default() })).id();
        state.select_entity(Some(owner), &app);
        state.focus_panel = FocusPanel::Inspector;
        Self { app, state, input: EditorInputController::default(), canvas, owner }
    }

    fn form(&self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 1600.0);
        tree.set_root(root);
        tree.compute_layout(width, 1600.0);
        tree
    }

    fn image(&self) -> &UiImage { self.app.world.get::<UiImage>(self.owner).unwrap() }
    fn tx(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn key(&mut self, code: KeyCode, text: Option<&str>) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: pressed.then_some(text).flatten() }, &mut self.state, &mut self.app, None);
        }
    }

    fn button(&mut self, tree: &UiTree, [x, y]: [f32; 2], pressed: bool) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, if pressed { ElementState::Pressed } else { ElementState::Released },
            tree, &mut self.state, &mut self.app, None);
    }

    fn drag_at(&mut self, tree: &UiTree, fraction: f32, pressed: bool) {
        let rect = find_rect(tree, actions::SLIDER).unwrap();
        self.button(tree, [rect.x + 6.0 + (rect.width - 12.0) * fraction, rect.y + rect.height * 0.5], pressed);
    }
}

fn node<'a>(tree: &'a UiTree, name: &str) -> &'a me_ui::UiNode {
    tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing {name}")).1
}

fn text<'a>(tree: &'a UiTree, name: &str) -> &'a str {
    match &node(tree, name).kind { WidgetKind::Label { text, .. } => text, _ => panic!("{name} is not a label") }
}

#[test]
fn image_fill_layout_tokens_and_mode_visibility() {
    let mut f = Fixture::new();
    for width in [200.0, 259.0, 260.0, 400.0] {
        let tree = f.form(width);
        checks::validate_layout(&tree, width).unwrap();
        for id in [actions::NUMBER, actions::SLIDER, actions::METHOD, actions::ORIGIN, actions::CLOCKWISE, SPRITE, LOCATE, actions::DRAW_MODE] {
            let rect = find_rect(&tree, id).unwrap();
            assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
        }
        assert_eq!(node(&tree, "UiImgFillAmountSlider::Content").style.height, Some(18.0));
        let track = node(&tree, "UiImgFillAmountSlider::Track");
        assert_eq!((track.style.height, track.style.corner_radius, track.style.fill_color), (Some(4.0), 0.0, pk::INPUT_BORDER));
        let fill = node(&tree, "UiImgFillAmountSlider::Fill");
        assert_eq!((fill.style.height, fill.style.corner_radius, fill.style.fill_color), (Some(4.0), 0.0, pk::PINK));
        let handle = node(&tree, "UiImgFillAmountSlider::Handle");
        assert_eq!((handle.style.width, handle.style.height, handle.style.fill_color), (Some(12.0), Some(12.0), pk::HI));
        assert_eq!(text(&tree, "CanvasEdit_UiImgFillAmount::Value"), "0.38");
        assert!(find_rect(&tree, "UiImgFilledClipHint").is_some());
        assert!(find_rect(&tree, ASPECT).is_none() && find_rect(&tree, "CanvasEdit_UiImageRadius").is_none());
    }
    f.command("CanvasPick_UiImgDrawModePickBtn_0");
    let simple = f.form(200.0);
    assert!(find_rect(&simple, "CanvasEdit_UiImageRadius").is_some() && find_rect(&simple, actions::METHOD).is_none());
    assert_eq!(f.image().fill.amount, 0.375);
    f.command("CanvasPick_UiImgDrawModePickBtn_3");
    f.command("CanvasPick_UiImgFillMethodPickBtn_0");
    let bar = f.form(200.0);
    assert!(find_rect(&bar, actions::CLOCKWISE).is_none());
    assert_eq!(f.image().fill.origin, 1);
    assert!(!f.image().fill.clockwise);
    assert_eq!(f.state.undo(&mut f.app).as_deref(), Some(actions::EDIT_LABEL));
    assert_eq!((f.image().fill.method, f.image().fill.origin), (ImageFillMethod::Radial360, 3));
}

#[test]
fn image_fill_origin_sequence_and_world_sprite_mode_menu() {
    let mut f = Fixture::new();
    use ImageFillMethod::*;
    assert_eq!(actions::origin_names(Horizontal), ["Left", "Right"]);
    assert_eq!(actions::origin_names(Vertical), ["Bottom", "Top"]);
    assert_eq!(actions::origin_names(Radial90), ["Bottom Left", "Top Left", "Top Right", "Bottom Right"]);
    assert_eq!(actions::origin_names(Radial180), ["Bottom", "Left", "Top", "Right"]);
    assert_eq!(actions::origin_names(Radial360), ["Bottom", "Right", "Top", "Left"]);
    f.state.canvas_picker = Some("SpriteDrawModePickBtn".into());
    assert_eq!(crate::inspector_2d_actions::picker_entries(&f.state, &f.app).len(), 3);
    f.state.canvas_picker = Some(actions::DRAW_MODE.into());
    assert_eq!(crate::inspector_2d_actions::picker_entries(&f.state, &f.app).len(), 4);
    f.state.canvas_controls.focus = Some(actions::METHOD.into());
    f.key(KeyCode::Space, None);
    assert_eq!(f.state.open_menu, OpenMenu::CanvasPicker);
    f.key(KeyCode::Home, None);
    f.key(KeyCode::Enter, None);
    assert_eq!((f.image().fill.method, f.image().fill.origin), (Horizontal, 1));
}

#[test]
fn image_fill_drag_cancels_and_commits_once_with_live_views_and_play_restore() {
    let mut f = Fixture::new();
    let mut views: Vec<_> = [0, 2].map(|id| {
        let mut runtime = CanvasRuntime::default();
        let view = CanvasView::new(id, CanvasViewport::from_target(640, 480, 1.0), None);
        runtime.layout_frame(&mut f.app.world, view);
        runtime
    }).into();
    let before = f.image().clone();
    let count = f.tx();
    f.state.scene_dirty = false;
    let tree = f.form(200.0);
    f.input.modifiers = ModifiersState::SHIFT;
    f.drag_at(&tree, 0.372, true);
    assert!(f.input.image_fill_drag(&f.state));
    assert_eq!(f.image().fill.amount, 0.35);
    assert_eq!(f.tx(), count);
    assert!(!f.state.scene_dirty);
    for view in &mut views {
        let draw = view.draw_commands(&f.app.world, |_, _, _| None);
        let sectors = draw.iter().find(|draw| draw.entity == f.owner).unwrap().sectors.unwrap();
        assert_eq!(ImageFillConfig { amount: 0.35, ..before.fill }.build_geometry(), me_base::ImageFillGeometry::Radial(sectors));
    }
    f.input.modifiers = ModifiersState::CONTROL;
    f.key(KeyCode::KeyZ, None);
    assert_eq!(f.image(), &before);
    assert_eq!(f.tx(), count);
    f.input.modifiers = ModifiersState::empty();
    f.drag_at(&tree, 0.27, true);
    f.key(KeyCode::Escape, None);
    assert_eq!(f.image(), &before);
    f.drag_at(&tree, 0.27, true);
    f.input.handle_window_focus_lost(&mut f.state, &mut f.app);
    assert_eq!(f.image(), &before);
    f.drag_at(&tree, 0.27, true);
    f.state.select_entity(Some(f.canvas), &f.app);
    actions::cancel_if_stale(&f.state, &mut f.app);
    assert_eq!(f.image(), &before);
    f.state.select_entity(Some(f.owner), &f.app);

    f.input.modifiers = ModifiersState::SHIFT;
    f.drag_at(&tree, 0.41, true);
    f.drag_at(&tree, 0.62, false);
    assert_eq!(f.image().fill.amount, 0.6);
    assert_eq!(f.tx(), count + 1);
    assert_eq!(f.state.undo(&mut f.app).as_deref(), Some(actions::EDIT_LABEL));
    assert_eq!(f.image(), &before);
    assert_eq!(f.state.redo(&mut f.app).as_deref(), Some(actions::EDIT_LABEL));
    assert_eq!(f.image().fill.amount, 0.6);

    f.drag_at(&tree, 0.20, true);
    let dirty = f.state.scene_dirty;
    f.state.enter_play_mode(&mut f.app);
    assert_eq!(f.image().fill.amount, 0.6);
    f.input.cancel_canvas_field_drag(&mut f.state, &mut f.app);
    f.drag_at(&tree, 0.25, true);
    f.drag_at(&tree, 0.25, false);
    assert_eq!(f.image().fill.amount, 0.25);
    assert_eq!(f.tx(), 0);
    assert_eq!(f.state.scene_dirty, dirty);
    f.state.exit_play_mode(&mut f.app);
    f.state.select_by_name(&mut f.app, "Fill Probe");
    f.owner = f.state.selected.unwrap();
    assert_eq!(f.image().fill.amount, 0.6);
    assert_eq!(f.tx(), count + 1);
    assert_eq!(f.state.scene_dirty, dirty);
}

#[test]
fn image_fill_draft_cursor_errors_key_focus_and_stepping() {
    let mut f = Fixture::new();
    let count = f.tx();
    f.command(actions::NUMBER);
    assert_eq!(f.state.numeric_draft, "0.375");
    assert!(f.state.canvas_replace_draft);
    f.key(KeyCode::KeyW, Some("NaN"));
    assert_eq!(node(&f.form(200.0), actions::NUMBER).style.border_color, pk::ERR);
    f.key(KeyCode::Enter, None);
    assert!(find_rect(&f.form(200.0), "UiImgFillAmountError").is_some());
    assert_eq!(f.state.focused_input, FocusedInput::InspectorCanvas);
    f.key(KeyCode::Delete, None);
    assert!(f.app.world.get_entity(f.owner).is_ok());
    f.key(KeyCode::Escape, None);
    assert_eq!(f.tx(), count);
    assert_eq!(f.image().fill.amount, 0.375);
    f.command(actions::NUMBER);
    crate::keyboard::push_text(&mut f.state, "0.35");
    f.key(KeyCode::Home, None);
    f.key(KeyCode::ArrowRight, None);
    f.key(KeyCode::ArrowRight, None);
    f.key(KeyCode::Digit9, Some("9"));
    assert_eq!(f.state.numeric_draft, "0.935");
    f.key(KeyCode::Enter, None);
    assert_eq!(f.image().fill.amount, 0.935);
    f.command(actions::NUMBER);
    crate::keyboard::push_text(&mut f.state, "Inf");
    f.input.handle_window_focus_lost(&mut f.state, &mut f.app);
    assert_eq!(f.image().fill.amount, 0.935);
    assert_eq!(f.tx(), count + 1);

    f.state.canvas_controls.focus = Some(actions::SLIDER.into());
    f.key(KeyCode::Home, None);
    f.key(KeyCode::ArrowRight, None);
    assert_eq!(f.image().fill.amount, 0.01);
    f.input.modifiers = ModifiersState::SHIFT;
    f.key(KeyCode::ArrowRight, None);
    assert_eq!(f.image().fill.amount, 0.11);
    f.input.modifiers = ModifiersState::empty();
    f.key(KeyCode::End, None);
    f.key(KeyCode::Delete, None);
    assert_eq!(f.image().fill.amount, 1.0);
}

#[test]
fn image_fill_missing_source_and_slice_and_prefab_marker() {
    let mut f = Fixture::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    f.state.assets_root = root.join("assets");
    f.state.project_root = root;
    let panel = "assets/sprite-atlas-pixel-perfect/Textures/Panel.png";
    {
        let mut image = f.app.world.get_mut::<UiImage>(f.owner).unwrap();
        image.sprite_path = "assets/absent.png".into();
        image.sprite_slice_id = 12345;
    }
    let missing = f.form(200.0);
    assert_eq!(node(&missing, SPRITE).style.border_color, pk::ERR);
    assert_eq!(text(&missing, "UiImgSpritePickBtn::lbl"), "Missing (absent.png)");
    assert!(find_rect(&missing, ASPECT).is_none());
    f.app.world.get_mut::<UiImage>(f.owner).unwrap().sprite_path = panel.into();
    let bad_slice = f.form(200.0);
    assert_eq!(text(&bad_slice, "UiImgSpritePickBtn::lbl"), "Missing Slice #12345 (Panel.png)");
    assert_eq!(f.image().sprite_slice_id, 12345);
    f.app.world.get_mut::<UiImage>(f.owner).unwrap().sprite_slice_id = 0;
    assert!(find_rect(&f.form(200.0), ASPECT).is_some());

    let mut tree = UiTree::new();
    let root = tree.spawn("PrefabImageInspector", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    let template = UiImage { fill: ImageFillConfig { amount: 0.5, ..f.image().fill }, ..f.image().clone() };
    build(&mut tree, &f.app, &f.state, root, f.owner, f.image(), Some(&template), None, false, false, f.image().color);
    let markers: Vec<_> = tree.iter().filter(|(_, node)| node.name == "UiImageFill::Override").collect();
    assert_eq!(markers.len(), 1);
    assert_eq!((markers[0].1.style.width, markers[0].1.style.fill_color), (Some(2.0), pk::IC_CANVAS));
    assert_eq!(node(&tree, "UiImgFillAmountRow::Label").style.text_color, pk::HI);
    assert!(actions::revert_from_source(&mut f.state, &mut f.app, f.owner, Some(&template),
        me_scene::prefab_image_fill::PrefabImageRevert::Field(Field::Amount)));
    assert_eq!(f.image().fill.amount, 0.5);
    assert_eq!(f.image().sprite_path, panel);
    assert_eq!(f.state.undo(&mut f.app).as_deref(), Some("Revert UI Image to Prefab"));
    assert_eq!(f.image().fill.amount, 0.375);
}

#[test]
fn image_fill_guides_are_scene_only_and_use_exact_radial_edges() {
    let mut f = Fixture::new();
    let config = ImageFillConfig { method: ImageFillMethod::Radial90, origin: 1, amount: 0.5, clockwise: true };
    assert_eq!(guide::guide_edges(config), Some([[Vec2::ZERO, Vec2::X], [Vec2::ZERO, Vec2::ONE]]));
    let viewport = CanvasViewport::from_target(640, 480, 1.0);
    let art = f.state.selected;
    for (id, play, amount, shown) in [(0, false, 0.5, true), (2, false, 0.5, false), (0, true, 0.5, false), (0, false, 0.0, false), (0, false, 1.0, false)] {
        f.state.scene_is_2d = true;
        f.state.is_playing = play;
        f.state.selected = art;
        f.app.world.get_mut::<UiImage>(f.owner).unwrap().fill = ImageFillConfig { amount, ..config };
        let mut runtime = CanvasRuntime::default();
        let frame = runtime.layout_frame(&mut f.app.world, CanvasView::new(id, viewport, None));
        let mut tree = UiTree::new();
        let parent = tree.spawn("Viewport", WidgetKind::ViewportSlot { view_id: id as u32, title: String::new() }, UiStyle::default());
        guide::draw(&mut tree, parent, &f.state, GuideProjection { frame, node: frame.node(f.owner).unwrap(), viewport: viewport.window_slot, camera_plane: None }, f.image());
        assert_eq!(tree.iter().any(|(_, node)| node.name == guide::START), shown);
        assert_eq!(tree.iter().any(|(_, node)| node.name == guide::FRONT), shown);
    }

    f.state.show_gizmos = true;
    f.state.set_rect_tool(true);
    f.app.world.get_mut::<UiImage>(f.owner).unwrap().fill.amount = 0.0;
    f.app.tick_edit_only();
    let mut tree = UiTree::new();
    let parent = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: String::new() }, UiStyle::default());
    crate::rect_tool::draw(&mut tree, parent, &mut f.app, &f.state, [640.0, 480.0]);
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::rect_resize"));
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with("scene_view::fill_guide::")));
}

#[test]
fn image_fill_tab_follows_slider_then_amount_in_the_registered_inspector() {
    let mut f = Fixture::new();
    let tree = crate::workspace::build_editor_ui_tree(&me_ui::Theme::default(), &mut f.app, &f.state, 880.0, 640.0);
    assert!(find_rect(&tree, actions::NUMBER).is_some());
    let fields: Vec<_> = f.state.canvas_tab_order.borrow().1.iter().map(|(name, _)| name.to_owned()).collect();
    let origin = fields.iter().position(|id| id == actions::ORIGIN).unwrap();
    assert_eq!(fields[origin..=origin + 3], [actions::ORIGIN, actions::SLIDER, actions::AMOUNT, actions::CLOCKWISE]);
    f.state.canvas_controls.focus = Some(actions::ORIGIN.into());
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.canvas_controls.focus.as_deref(), Some(actions::SLIDER));
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.numeric_field.as_deref(), Some(actions::AMOUNT));
    f.input.modifiers = ModifiersState::SHIFT;
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.canvas_controls.focus.as_deref(), Some(actions::SLIDER));
    assert_eq!(f.state.focused_input, FocusedInput::None);
}

#[test]
fn image_native_size_uses_the_slice_ppu_and_locked_inspector_target() {
    use super::native_size::{BUTTON, LABEL};
    use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};

    let mut f = Fixture::new();
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    f.state.project_root = project.path().to_path_buf();
    f.state.assets_root = project.path().join("assets");
    std::fs::create_dir(&f.state.assets_root).unwrap();

    let relative = "assets/badge.png";
    let path = project.path().join(relative);
    image::RgbaImage::new(64, 48).save(&path).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.pixels_per_unit = 200.0;
    meta.sprite.next_slice_id = 8;
    meta.sprite.slices.push(SpriteSlice {
        id: 7,
        name: "Badge".into(),
        rect_px: [11, 13, 18, 22],
        border: None,
        pivot: None,
    });
    meta.write(&path).unwrap();
    {
        let mut image = f.app.world.get_mut::<UiImage>(f.owner).unwrap();
        image.sprite_guid = Some(meta.guid);
        image.sprite_path = relative.into();
        image.sprite_slice_id = 7;
    }

    let before = RectTransform {
        anchor_min: [0.1, 0.25],
        anchor_max: [0.8, 0.75],
        pivot: [0.2, 0.75],
        anchored_position: [8.0, -3.0],
        size_delta: [-10.0, -4.0],
        rotation_degrees: 17.0,
    };
    *f.app.world.get_mut::<RectTransform>(f.owner).unwrap() = before;
    let peer = f
        .app
        .world
        .spawn((RectTransform::default(), UiImage::default()))
        .id();
    f.state.inspector_locked = true;
    f.state.locked_entity = Some(f.owner);
    f.state.select_entity(Some(peer), &f.app);
    assert_eq!(f.state.inspected_entity(), Some(f.owner));
    assert!(matches!(
        node(&f.form(300.0), BUTTON).kind,
        WidgetKind::Button { .. }
    ));

    let queued = f.tx();
    let image = f.image().clone();
    let expected = RectTransform {
        anchor_max: before.anchor_min,
        size_delta: [9.0, 11.0],
        ..before
    };
    f.state.canvas_controls.focus = Some(BUTTON.into());
    f.key(KeyCode::Enter, None);
    assert_eq!(f.app.world.get::<RectTransform>(f.owner), Some(&expected));
    assert_eq!(
        f.app.world.get::<RectTransform>(peer),
        Some(&RectTransform::default())
    );
    assert_eq!(f.image(), &image);
    assert_eq!(f.tx(), queued + 1);
    f.command(BUTTON);
    assert_eq!(f.tx(), queued + 1);
    assert_eq!(f.state.undo(&mut f.app).as_deref(), Some(LABEL));
    assert_eq!(f.app.world.get::<RectTransform>(f.owner), Some(&before));
    assert_eq!(f.state.redo(&mut f.app).as_deref(), Some(LABEL));
    assert_eq!(f.app.world.get::<RectTransform>(f.owner), Some(&expected));

    f.app
        .world
        .get_mut::<UiImage>(f.owner)
        .unwrap()
        .sprite_slice_id = 0;
    f.command(BUTTON);
    assert_eq!(
        f.app
            .world
            .get::<RectTransform>(f.owner)
            .unwrap()
            .size_delta,
        [32.0, 24.0]
    );
    f.app
        .world
        .get_mut::<UiImage>(f.owner)
        .unwrap()
        .sprite_slice_id = 99;
    let queued = f.tx();
    let tree = f.form(300.0);
    assert!(matches!(node(&tree, BUTTON).kind, WidgetKind::Panel));
    assert!(node(&tree, BUTTON).style.hit_test_transparent);
    f.command(BUTTON);
    assert_eq!(f.tx(), queued);
    assert_eq!(
        f.app
            .world
            .get::<RectTransform>(f.owner)
            .unwrap()
            .size_delta,
        [32.0, 24.0]
    );
}

#[test]
fn image_native_size_uses_bound_render_texture_dimensions() {
    use super::native_size::BUTTON;
    use me_asset::{AssetMeta, ImporterKind, RenderTextureAsset};

    let mut f = Fixture::new();
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    f.state.project_root = project.path().to_path_buf();
    f.state.assets_root = project.path().join("assets");
    std::fs::create_dir(&f.state.assets_root).unwrap();

    let relative = "assets/photo.rendertexture.ron";
    let path = project.path().join(relative);
    let meta = AssetMeta::for_path(relative, ImporterKind::RenderTexture);
    let descriptor = RenderTextureAsset {
        width: 125,
        height: 47,
        ..Default::default()
    };
    std::fs::write(&path, ron::to_string(&descriptor).unwrap()).unwrap();
    meta.write(&path).unwrap();
    crate::render_texture_actions::refresh(&mut f.state);
    {
        let mut image = f.app.world.get_mut::<UiImage>(f.owner).unwrap();
        image.sprite_path = "assets/missing.png".into();
        image.render_texture_path = relative.into();
        image.render_texture_guid = Some(meta.guid);
    }
    let queued = f.tx();
    f.state.locked_entities.insert(f.owner.to_bits());
    assert!(matches!(
        node(&f.form(300.0), BUTTON).kind,
        WidgetKind::Panel
    ));
    f.command(BUTTON);
    assert_eq!(f.tx(), queued);

    f.state.locked_entities.remove(&f.owner.to_bits());
    f.command(BUTTON);
    assert_eq!(f.tx(), queued + 1);
    assert_eq!(
        f.app
            .world
            .get::<RectTransform>(f.owner)
            .unwrap()
            .size_delta,
        [125.0, 47.0]
    );
}

#[test]
fn image_gradient_lock_rejects_open_picker_and_stale_color_confirmation() {
    use crate::inspector_image_fill::gradient;
    use crate::menu_engine::MenuEntry;
    let mut fx = Fixture::new();
    fx.command(gradient::ENABLE);
    let original = fx.image().linear_gradient.clone().unwrap();
    fx.command(gradient::START);
    gradient::stage(&mut fx.state, [0.1, 0.2, 0.3, 1.0]);
    assert!(fx.state.image_gradient_draft.is_some());
    let before = fx.tx();
    fx.state.locked_entities.insert(fx.owner.to_bits());
    let owner = fx.owner;
    gradient::with_scene_preview(&fx.state, &mut fx.app.world, |world| {
        assert_eq!(world.get::<UiImage>(owner).unwrap().linear_gradient.as_ref(), Some(&original));
    });
    fx.command("UiImageGradientConfirm");
    assert!(fx.state.image_gradient_draft.is_none());
    for picker in [gradient::DIRECTION, gradient::MENU] {
        let entries = gradient::picker_entries(&fx.state, &fx.app, picker).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|item| matches!(item, MenuEntry::Item { enabled: false, .. })));
    }
    for id in [gradient::ENABLE, gradient::END, "UiImageGradientVertical", "UiImageGradientReset", "UiImageGradientRevert"] {
        fx.command(id);
    }
    assert!(fx.state.image_gradient_draft.is_none());
    assert_eq!(fx.image().linear_gradient.as_ref(), Some(&original));
    assert_eq!(fx.tx(), before);
    fx.state.locked_entities.remove(&fx.owner.to_bits());
    fx.command(gradient::ENABLE);
    assert!(fx.image().linear_gradient.is_none());
    assert_eq!(fx.tx(), before + 1);
    assert!(fx.state.undo(&mut fx.app).is_some());
    assert_eq!(fx.image().linear_gradient.as_ref(), Some(&original));
}

#[cfg(test)]
#[path = "tests/direction_menu.rs"]
mod direction_menu;

#[path = "tests/slicing.rs"]
mod slicing;
