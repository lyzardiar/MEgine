use super::*;
use super::super::{apply, fields, focus};
use me_ecs::ParentEntity;
use me_scene::{CanvasGroup, CanvasScaleMode, CanvasScaler, PrefabAsset, PrefabSourceRef, RectTransform, SceneName, UiCanvas, UiImage, UiMask, UiSlider};

#[path = "inspector_prefab_canvas_tests/canvas_assets.rs"]
mod canvas_assets;

fn pair(components: impl me_ecs::Bundle) -> (Inspector, Entity, Entity) {
    let mut project = Project::stage_fixture(ASSETS, &[]);
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.project_root = project.root.clone();
    state.assets_root = project.root.join("assets");
    state.current_dir = state.assets_root.clone();
    fs::create_dir_all(&state.assets_root).unwrap();
    state.new_2d_scene(&mut app);
    let canvas = app.world.spawn((SceneName("Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
    let host = app.world.spawn((SceneName("Host".into()), LocalTransform::IDENTITY, ParentEntity(canvas), RectTransform::default(), components)).id();
    let scene = me_scene::capture_scene_document(&mut app.world, "Canvas");
    let entities = [canvas, host].map(|e| {
        let id = me_scene::scene_record_id(&app.world, e).unwrap();
        scene.entities.iter().find(|record| record.stable_id == id).unwrap().clone()
    });
    let prefab = PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Canvas".into(), entities: entities.to_vec() };
    let path = project.asset("Canvas.prefab.ron");
    let asset = me_asset::create_prefab_asset(&project.root, &state.rel_path(&path), ron::to_string(&prefab).unwrap().as_bytes()).unwrap();
    project.files.extend([path.clone(), me_asset::AssetMeta::sidecar_path(&path)]);
    let source = PrefabSourceRef::from(&asset);
    let [left, right] = [0, 1].map(|_| me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap()[1]);
    state.select_entity(Some(left), &app);
    state.focus_panel = FocusPanel::Inspector;
    (Inspector { project, app, state, input: EditorInputController::default() }, left, right)
}

fn changed(editor: &Inspector, entity: Entity) -> Vec<&str> {
    editor.app.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.iter().map(String::as_str).collect()
}

fn roots() -> (Inspector, Entity, Entity) {
    let (mut editor, a, b) = pair(UiImage::default());
    let [left, right] = [a, b].map(|e| editor.app.world.get::<PrefabInstanceNode>(e).unwrap().instance_root);
    editor.state.select_entity(Some(left), &editor.app);
    (editor, left, right)
}

#[test]
fn canvas_root_and_standalone_scale_fields_follow_their_own_keys() {
    for width in [200.0, 320.0, 440.0] {
        for (root, prefix) in [(true, "ui_canvas"), (false, "canvas_scaler")] {
            let (mut editor, left, right) = if root { roots() } else { pair(CanvasScaler::default()) };
            let resolution = format!("{prefix}.reference_resolution");
            let balance = format!("{prefix}.match_width_or_height");
            let mode = format!("{prefix}.scale_mode");
            let factor = format!("{prefix}.scale_factor");
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, &resolution, &[1280.0_f32, 720.0]));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, &balance, &0.25_f32));
            click(&mut editor, width, "Fold_CanvasScaler", MouseButton::Left);
            let tree = editor.tree(width);
            assert!(find_rect(&tree, "Fold_CanvasScaler::ovr_bar").is_some());
            assert!(find_rect(&tree, "Fold_Canvas::ovr_bar").is_none());
            assert!(find_rect(&tree, "CanvasEdit_RefResX").is_none());
            click(&mut editor, width, "PrefabOverridesBtn", MouseButton::Left);
            let row = super::super::inspector_prefab_popup::item_id(&editor.app, left, &resolution);
            click(&mut editor, width, &row, MouseButton::Left);
            let tree = editor.tree(width);
            assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("CanvasEdit_RefResX"));
            let revert = format!("RevertField_{resolution}");
            if width >= 260.0 { hit_row(&tree, &["CanvasEdit_RefResX", "CanvasEdit_RefResY", &revert]); }
            else { hit_row(&tree, &["CanvasEdit_RefResX", &revert]); }
            click(&mut editor, width, "CanvasEdit_RefResY", MouseButton::Right);
            assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(resolution.as_str()));
            click(&mut editor, width, "FieldCtx_RevertField", MouseButton::Left);
            assert_eq!(changed(&editor, left), [balance.as_str()]);
            let scaler = |editor: &Inspector| *editor.app.world.get::<CanvasScaler>(left).unwrap();
            assert_eq!(scaler(&editor), CanvasScaler { match_width_or_height: 0.25, ..Default::default() });
            click(&mut editor, width, &format!("RevertField_{balance}"), MouseButton::Left);
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, &mode, &CanvasScaleMode::ConstantPixelSize));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, &factor, &1.75_f32));
            click(&mut editor, width, &format!("RevertField_{factor}"), MouseButton::Left);
            click(&mut editor, width, &format!("RevertField_{mode}"), MouseButton::Left);
            assert_eq!(scaler(&editor), CanvasScaler::default());
            assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
        }
    }
}

#[test]
fn canvas_root_component_commands_keep_scaling_and_navigation_separate() {
    for width in [200.0, 320.0, 440.0] {
        let (mut editor, left, right) = roots();
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_canvas.render_mode", &me_scene::CanvasRenderMode::ScreenSpaceCamera));
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_canvas.plane_distance", &3.5_f32));
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_canvas.match_width_or_height", &0.8_f32));
        click(&mut editor, width, "CanvasSendNavToggle", MouseButton::Left);
        click(&mut editor, width, "CanvasEdit_PlaneDistance", MouseButton::Right);
        assert_eq!(editor.state.prefab_ui.target.as_deref(), Some("ui_canvas.plane_distance"));
        click(&mut editor, width, "FieldCtx_RevertField", MouseButton::Left);
        click(&mut editor, width, "CompMenu_CanvasScaler", MouseButton::Left);
        click(&mut editor, width, "CompCtx_RevertComp", MouseButton::Left);
        assert_eq!(changed(&editor, left), ["ui_canvas.render_mode", "ui_canvas.send_navigation_events"]);
        editor.state.undo(&mut editor.app).unwrap();
        click(&mut editor, width, "CompMenu_Canvas", MouseButton::Left);
        click(&mut editor, width, "CompCtx_RevertComp", MouseButton::Left);
        assert_eq!(changed(&editor, left), ["ui_canvas.match_width_or_height"]);
        assert_eq!(editor.app.world.get::<UiCanvas>(left), Some(&UiCanvas::default()));
        assert_eq!(editor.app.world.get::<CanvasScaler>(left).unwrap().match_width_or_height, 0.8);
        assert!(changed(&editor, right).is_empty());
    }
}

fn command(editor: &mut Inspector, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None), "{id}");
}

fn click(editor: &mut Inspector, width: f32, id: &str, button: MouseButton) {
    if editor.state.open_menu == OpenMenu::None { focus(&mut editor.state, id.into()); }
    let tree = editor.tree(width);
    let r = rect(&tree, id);
    let left = if editor.state.open_menu == OpenMenu::None { 880.0 - width } else { 0.0 };
    assert!(r.x >= left - 0.01 && r.x + r.width <= 880.01 && r.width >= 12.0 && r.y >= 0.0 && r.y + r.height <= 640.01, "{id} {r:?} at {width}");
    editor.click(&tree, id, button);
}

#[test]
fn canvas_root_apply_writes_only_the_selected_component_and_keeps_instance_overrides() {
    for (menu, scaling) in [("CompMenu_CanvasScaler", true), ("CompMenu_Canvas", false)] {
        let (mut editor, left, right) = roots();
        let source = editor.project.asset("Canvas.prefab.ron");
        let path = me_asset::AssetMeta::sidecar_path(&source);
        let meta = fs::read(&path).unwrap();
        let ids = [left, right].map(|e| me_scene::scene_record_id(&editor.app.world, e).unwrap());
        for (e, value) in [(left, 0.25_f32), (right, 0.8)] {
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, e, "ui_canvas.match_width_or_height", &value));
        }
        click(&mut editor, 200.0, "CanvasSendNavToggle", MouseButton::Left);
        click(&mut editor, 200.0, menu, MouseButton::Left);
        click(&mut editor, 200.0, apply::COMPONENT, MouseButton::Left);
        click(&mut editor, 200.0, apply::CONFIRM, MouseButton::Left);
        assert!(apply::writing(&editor.state));
        apply::finish_write(&mut editor.state, &mut editor.app);
        let prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&source).unwrap()).unwrap();
        let stored = prefab.entities[0].ui_canvas.unwrap();
        assert_eq!(stored.match_width_or_height, if scaling { 0.25 } else { 0.5 });
        assert_eq!(stored.send_navigation_events, scaling);
        assert!(prefab.entities[0].canvas_scaler.is_none());
        assert_eq!(fs::read(&path).unwrap(), meta);
        let scene = editor.project.asset("Scale.mscene.ron");
        editor.project.files.extend([scene.clone(), me_asset::AssetMeta::sidecar_path(&scene)]);
        me_scene::save_scene_ron(&scene, &me_scene::capture_scene_document(&mut editor.app.world, "Scale")).unwrap();
        editor.state.open_scene_document(&scene, &mut editor.app).unwrap();
        let [left, right] = ids.map(|id| editor.entity(id));
        assert_eq!(changed(&editor, left), [if scaling { "ui_canvas.send_navigation_events" } else { "ui_canvas.match_width_or_height" }]);
        assert_eq!(changed(&editor, right), ["ui_canvas.match_width_or_height"]);
        assert_eq!(editor.app.world.get::<CanvasScaler>(right).unwrap().match_width_or_height, 0.8);
        assert_eq!(editor.app.world.get::<UiCanvas>(right).unwrap().send_navigation_events, scaling);
    }
}

#[test]
fn canvas_group_field_and_component_revert_are_local_and_undoable() {
    for width in [200.0, 320.0, 440.0] {
        let (mut editor, left, right) = pair(CanvasGroup::default());
        let value = |editor: &Inspector, e| *editor.app.world.get::<CanvasGroup>(e).unwrap();
        for id in ["CanvasGroupInteractableToggle", "CanvasGroupBlocksRaycastsToggle", "CanvasGroupIgnoreParentToggle"] {
            click(&mut editor, width, id, MouseButton::Left);
        }
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_canvas_group.alpha", &0.25_f32));
        assert_eq!(changed(&editor, left), ["ui_canvas_group.alpha", "ui_canvas_group.blocks_raycasts", "ui_canvas_group.ignore_parent_groups", "ui_canvas_group.interactable"]);
        let edited = CanvasGroup { alpha: 0.25, interactable: false, blocks_raycasts: false, ignore_parent_groups: true };
        assert_eq!(value(&editor, left), edited);
        let history = editor.undo_len();
        click(&mut editor, width, "RevertField_ui_canvas_group.alpha", MouseButton::Left);
        assert_eq!(editor.undo_len(), history + 1);
        assert_eq!(value(&editor, left), CanvasGroup { alpha: 1.0, ..edited });
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(value(&editor, left), edited);
        editor.state.redo(&mut editor.app).unwrap();
        assert!(!changed(&editor, left).contains(&"ui_canvas_group.alpha"));
        click(&mut editor, width, "CompMenu_CanvasGroup", MouseButton::Left);
        click(&mut editor, width, "CompCtx_RevertComp", MouseButton::Left);
        assert_eq!(value(&editor, left), CanvasGroup::default());
        assert!(changed(&editor, left).is_empty());
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(value(&editor, left), CanvasGroup { alpha: 1.0, ..edited });
        assert_eq!(value(&editor, right), CanvasGroup::default());
        assert!(changed(&editor, right).is_empty());
    }
}

#[test]
fn canvas_group_apply_and_reopen_keep_per_instance_overrides_and_source_guid() {
    let (mut editor, left, right) = pair(CanvasGroup::default());
    let source = editor.project.asset("Canvas.prefab.ron");
    let meta = me_asset::AssetMeta::sidecar_path(&source);
    let sidecar = fs::read(&meta).unwrap();
    let ids = [left, right].map(|e| me_scene::scene_record_id(&editor.app.world, e).unwrap());
    for (entity, alpha) in [(left, 0.25_f32), (right, 0.75)] {
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_canvas_group.alpha", &alpha));
    }
    click(&mut editor, 200.0, "CanvasGroupInteractableToggle", MouseButton::Left);
    click(&mut editor, 200.0, "CanvasEdit_CanvasGroupAlpha", MouseButton::Right);
    click(&mut editor, 200.0, "FieldCtx_ApplyField", MouseButton::Left);
    click(&mut editor, 200.0, apply::CONFIRM, MouseButton::Left);
    assert!(apply::writing(&editor.state));
    apply::finish_write(&mut editor.state, &mut editor.app);
    let prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&source).unwrap()).unwrap();
    assert_eq!(prefab.entities[1].ui_canvas_group, Some(CanvasGroup { alpha: 0.25, ..Default::default() }));
    assert_eq!(fs::read(&meta).unwrap(), sidecar);
    let scene = editor.project.asset("Canvas.mscene.ron");
    editor.project.files.extend([scene.clone(), me_asset::AssetMeta::sidecar_path(&scene)]);
    me_scene::save_scene_ron(&scene, &me_scene::capture_scene_document(&mut editor.app.world, "Canvas")).unwrap();
    editor.state.open_scene_document(&scene, &mut editor.app).unwrap();
    let [left, right] = ids.map(|id| editor.entity(id));
    assert_eq!(changed(&editor, left), ["ui_canvas_group.interactable"]);
    assert_eq!(changed(&editor, right), ["ui_canvas_group.alpha"]);
    assert_eq!(editor.app.world.get::<CanvasGroup>(left), Some(&CanvasGroup { alpha: 0.25, interactable: false, ..Default::default() }));
    assert_eq!(editor.app.world.get::<CanvasGroup>(right), Some(&CanvasGroup { alpha: 0.75, ..Default::default() }));
}

#[test]
fn canvas_group_added_and_removed_overrides_survive_history() {
    let (mut editor, left, right) = pair(UiImage::default());
    command(&mut editor, "Add2D_CanvasGroup");
    assert_eq!(changed(&editor, left), ["ui_canvas_group"]);
    let tree = editor.tree(320.0);
    rect(&tree, "Fold_CanvasGroup::added_badge");
    assert!(find_rect(&tree, "PrefabRemovedComp_ui_canvas_group").is_none());
    click(&mut editor, 320.0, "CompMenu_CanvasGroup", MouseButton::Left);
    click(&mut editor, 320.0, "CompCtx_RemoveAddedComp", MouseButton::Left);
    assert!(editor.app.world.get::<CanvasGroup>(left).is_none());
    assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(changed(&editor, left), ["ui_canvas_group"]);

    let original = CanvasGroup { alpha: 0.75, ..Default::default() };
    let (mut editor, left, right) = pair(original);
    click(&mut editor, 320.0, "CompMenu_CanvasGroup", MouseButton::Left);
    click(&mut editor, 320.0, "Remove2D_CanvasGroup", MouseButton::Left);
    assert!(editor.app.world.get::<CanvasGroup>(left).is_none());
    assert_eq!(changed(&editor, left), ["ui_canvas_group"]);
    click(&mut editor, 320.0, "RevertRemovedComp_ui_canvas_group", MouseButton::Left);
    assert_eq!(editor.app.world.get::<CanvasGroup>(left), Some(&original));
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get::<CanvasGroup>(left).is_none());
    assert_eq!(editor.app.world.get::<CanvasGroup>(right), Some(&original));
}

#[test]
fn standard_picker_has_one_menu_and_reverts_without_touching_the_other_instance() {
    for width in [200.0, 320.0, 440.0] {
        let (mut editor, left, right) = pair(UiSlider::default());
        click(&mut editor, width, "Chk_SliderWholeNumbers", MouseButton::Left);
        assert_eq!(changed(&editor, left), ["ui_slider.whole_numbers"]);
        let tree = editor.tree(width);
        assert!(find_rect(&tree, "CompMenu_UiSlider").is_none());
        rect(&tree, "Fold_UiSlider::ovr_bar");
        click(&mut editor, width, "Menu_UiSlider", MouseButton::Left);
        assert_eq!(super::super::component_context_key(&editor.state).as_deref(), Some("ui_slider"));
        click(&mut editor, width, apply::COMPONENT, MouseButton::Left);
        assert!(editor.state.prefab_ui.apply.session.as_ref().unwrap().preview.is_some());
        editor.press(KeyCode::Escape);
        editor.tree(width);
        assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("Menu_UiSlider"));
        click(&mut editor, width, "Menu_UiSlider", MouseButton::Left);
        click(&mut editor, width, "CompCtx_RevertComp", MouseButton::Left);
        assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
        assert_eq!(editor.app.world.get::<UiSlider>(left), editor.app.world.get::<UiSlider>(right));
    }
}

#[test]
fn override_row_expands_a_collapsed_shadow_and_focuses_its_offset() {
    let (mut editor, left, right) = pair((UiImage::default(), me_scene::UiShadow::default()));
    assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_shadow.offset", &[3.0_f32, -3.5]));
    click(&mut editor, 200.0, "Fold_UiShadow", MouseButton::Left);
    assert!(find_rect(&editor.tree(200.0), "CgeOffsetX").is_none());
    click(&mut editor, 200.0, "PrefabOverridesBtn", MouseButton::Left);
    let row = super::super::inspector_prefab_popup::item_id(&editor.app, left, "ui_shadow.offset");
    click(&mut editor, 200.0, &row, MouseButton::Left);
    let tree = editor.tree(200.0);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("CgeOffsetX"));
    hit_row(&tree, &["CgeOffsetX", "RevertField_ui_shadow.offset"]);
    click(&mut editor, 200.0, "CgeOffsetY", MouseButton::Right);
    assert_eq!(editor.state.prefab_ui.target.as_deref(), Some("ui_shadow.offset"));
    click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
    assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
}

#[test]
fn image_toggles_and_corner_radius_use_the_visible_inspector_fields() {
    let (mut editor, left, right) = pair(UiImage { sprite_path: "assets/Sheet.png".into(), sprite_slice_id: 1, ..Default::default() });
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-image-mask/Textures");
    for suffix in ["png", "png.meta"] {
        let target = editor.state.assets_root.join(format!("Sheet.{suffix}"));
        fs::copy(fixture.join(format!("mask_sheet.{suffix}")), &target).unwrap();
        editor.project.files.push(target);
    }
    click(&mut editor, 200.0, "UiImgPreserveAspectToggle", MouseButton::Left);
    click(&mut editor, 200.0, "UiImgClipToggle", MouseButton::Left);
    assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_image.corner_radius", &6.0_f32));
    assert_eq!(changed(&editor, left), ["ui_image.clip_children", "ui_image.corner_radius", "ui_image.preserve_aspect"]);
    for (id, field) in [("UiImgPreserveAspectToggle", "ui_image.preserve_aspect"), ("UiImgClipToggle", "ui_image.clip_children"), ("CanvasEdit_UiImageRadius", "ui_image.corner_radius")] {
        click(&mut editor, 200.0, id, MouseButton::Right);
        assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(field));
        click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
        assert!(!changed(&editor, left).contains(&field));
    }
    assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
}

#[test]
fn filled_image_overrides_keep_their_label_slider_and_revert_targets() {
    use crate::inspector_image_fill_actions::{CLOCKWISE, METHOD, NUMBER, ORIGIN, SLIDER};
    use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
    let template = UiImage { sprite_path: "assets/Panel.png".into(), draw_mode: SpriteDrawMode::Filled, fill: ImageFillConfig { amount: 0.5, ..ImageFillConfig::DEFAULT }, ..Default::default() };
    let keys = [("ui_image.fill.amount", NUMBER, "UiImgFillAmountRow::Label"), ("ui_image.fill.method", METHOD, "UiImgFillMethodPickBtnRow::lbl"),
        ("ui_image.fill.origin", ORIGIN, "UiImgFillOriginPickBtnRow::lbl"), ("ui_image.fill.clockwise", CLOCKWISE, "UiImgFillClockwiseToggleRow::lbl")];
    for width in [200.0, 259.0, 260.0, 320.0, 440.0] {
        let (mut editor, left, right) = pair(template.clone());
        let value = |editor: &Inspector, e| editor.app.world.get::<UiImage>(e).unwrap().clone();
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, keys[0].0, &0.375_f32));
        let tree = editor.tree(width);
        assert_eq!(tree.iter().filter(|(_, n)| n.name.starts_with("UiImgFill") && n.name.ends_with("::ovr_bar")).count(), 1);
        let stripe = tree.iter().find(|(_, n)| n.name == "UiImgFillAmountRow::ovr_bar").unwrap().1;
        assert_eq!((stripe.style.width, stripe.style.fill_color), (Some(2.0), pk::IC_CANVAS));
        assert_eq!(tree.iter().find(|(_, n)| n.name == keys[0].2).unwrap().1.style.text_color, pk::HI);
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, keys[1].0, &ImageFillMethod::Radial180));
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, keys[2].0, &2_u8));
        click(&mut editor, width, CLOCKWISE, MouseButton::Left);
        let edited = value(&editor, left);
        assert_eq!(changed(&editor, left).len(), 4);
        focus(&mut editor.state, NUMBER.into());
        let tree = editor.tree(width);
        crate::inspector_image_fill::checks::validate_layout(&tree, width).unwrap();
        let label = rect(&tree, keys[0].2);
        assert!(label.width >= crate::kit::measure("Fill Amount", 12.0, me_ui::FontKind::SansSemibold), "{width}px {label:?}");
        hit_row(&tree, &[NUMBER, "RevertField_ui_image.fill.amount"]);
        for (key, id, name) in keys {
            let row = name.split_once("::").unwrap().0;
            let mark = format!("{row}::ovr_bar");
            let style = |id: &str| tree.iter().find(|(_, n)| n.name == id).unwrap_or_else(|| panic!("{width}px missing {id}")).1.style;
            assert_eq!((style(&mark).width, style(&mark).fill_color, style(&mark).corner_radius), (Some(2.0), pk::IC_CANVAS, 0.0), "{mark}");
            assert_eq!(style(name).text_color, pk::HI, "{name}");
            let history = editor.undo_len();
            click(&mut editor, width, &format!("RevertField_{key}"), MouseButton::Left);
            let mut expected = edited.clone();
            match id {
                NUMBER => expected.fill.amount = template.fill.amount,
                METHOD => expected.fill.method = template.fill.method,
                ORIGIN => expected.fill.origin = template.fill.origin,
                CLOCKWISE => expected.fill.clockwise = template.fill.clockwise,
                _ => unreachable!(),
            }
            assert_eq!(value(&editor, left), expected);
            assert_eq!(editor.undo_len(), history + 1);
            assert_eq!(changed(&editor, left).len(), 3);
            assert!(!changed(&editor, left).contains(&key));
            editor.state.undo(&mut editor.app).unwrap();
            assert_eq!(value(&editor, left), edited);
            assert_eq!(value(&editor, right), template);
            assert!(changed(&editor, right).is_empty());
        }
        click(&mut editor, width, SLIDER, MouseButton::Right);
        assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(keys[0].0));
        click(&mut editor, width, "FieldCtx_RevertField", MouseButton::Left);
        assert_eq!(value(&editor, left).fill.amount, template.fill.amount);
        assert_eq!(value(&editor, right), template);
    }
}

#[test]
fn raw_uv_inputs_revert_the_serialized_rect_as_one_change() {
    let (mut editor, left, right) = pair(me_scene::UiRawImage::default());
    for id in ["CanvasEdit_RawUvX", "CanvasEdit_RawUvY", "CanvasEdit_RawUvW", "CanvasEdit_RawUvH"] {
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_raw_image.uv_rect", &[0.1_f32, 0.2, 0.4, 0.5]));
        let history = editor.undo_len();
        click(&mut editor, 200.0, id, MouseButton::Right);
        assert_eq!(editor.state.prefab_ui.target.as_deref(), Some("ui_raw_image.uv_rect"));
        click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
        assert_eq!(editor.undo_len(), history + 1);
        assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
        assert_eq!(editor.app.world.get::<me_scene::UiRawImage>(left).unwrap().uv_rect, me_scene::UiRawImage::default().uv_rect);
    }
}

#[test]
fn mask_header_and_cutoff_have_independent_reverts_and_respect_locks() {
    let (mut editor, left, _) = pair((UiImage::default(), UiMask::default()));
    click(&mut editor, 200.0, "Chk_UiMaskEnabled", MouseButton::Left);
    assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, left, "ui_mask.alpha_cutoff", &0.3_f32));
    assert_eq!(changed(&editor, left), ["ui_mask.alpha_cutoff", "ui_mask.enabled"]);
    let history = editor.undo_len();
    for (paused, locked) in [(true, false), (false, true)] {
        editor.state.is_paused = paused;
        if locked { editor.state.locked_entities.insert(left.to_bits()); }
        editor.tree(200.0);
        assert!(prefab_ops::click("RevertField_ui_mask.alpha_cutoff", &mut editor.state, &mut editor.app));
        assert_eq!(editor.undo_len(), history);
    }
    editor.state.locked_entities.clear();
    click(&mut editor, 200.0, "Chk_UiMaskEnabled", MouseButton::Right);
    click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
    assert_eq!(changed(&editor, left), ["ui_mask.alpha_cutoff"]);
    click(&mut editor, 200.0, "RevertField_ui_mask.alpha_cutoff", MouseButton::Left);
    assert!(changed(&editor, left).is_empty());
}

#[test]
fn scroll_axes_revert_individually_and_a_locked_child_blocks_instance_commands() {
    let (mut editor, left, right) = pair(me_scene::ScrollRect::default());
    let root = editor.app.world.get::<PrefabInstanceNode>(left).unwrap().instance_root;
    for id in ["Chk_ScrollHorizontal", "Chk_ScrollVertical"] { click(&mut editor, 200.0, id, MouseButton::Left); }
    assert_eq!(changed(&editor, left), ["ui_scroll_rect.horizontal", "ui_scroll_rect.vertical"]);
    click(&mut editor, 200.0, "Chk_ScrollVertical", MouseButton::Right);
    assert_eq!(editor.state.prefab_ui.target.as_deref(), Some("ui_scroll_rect.vertical"));
    click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
    assert_eq!(changed(&editor, left), ["ui_scroll_rect.horizontal"]);
    click(&mut editor, 200.0, "Menu_ScrollRect", MouseButton::Left);
    let history = editor.undo_len();
    editor.state.select_entity(Some(root), &editor.app);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.state.locked_entities.insert(left.to_bits());
    for id in ["PrefabRevertAllBtn", "HierPrefabRevertAll", "HierPrefabUnpack", "PrefabUnpackBtn", "CompCtx_RevertComp"] {
        assert!(prefab_ops::click(id, &mut editor.state, &mut editor.app));
        assert_eq!(editor.undo_len(), history, "{id}");
    }
    assert_eq!(changed(&editor, left), ["ui_scroll_rect.horizontal"]);
    editor.state.locked_entities.clear();
    editor.state.select_entity(Some(left), &editor.app);
    click(&mut editor, 200.0, "Menu_ScrollRect", MouseButton::Left);
    click(&mut editor, 200.0, "CompCtx_RevertComp", MouseButton::Left);
    assert!(changed(&editor, left).is_empty() && changed(&editor, right).is_empty());
}

#[test]
fn layout_override_groups_revert_without_crossing_fields() {
    use me_scene::{LayoutGroupKind, UiLayoutElement, UiLayoutGroup};
    let group = UiLayoutGroup { kind: LayoutGroupKind::Horizontal(Default::default()), ..Default::default() };
    let (mut editor, left, _) = pair((group, UiLayoutElement::default()));
    for id in ["LayoutReverseToggle", "LayoutAlign_8", "LayoutElemMinWToggle"] { click(&mut editor, 200.0, id, MouseButton::Left); }
    assert_eq!(changed(&editor, left), ["layout_element.min_width", "layout_group.child_alignment", "layout_group.kind"]);
    click(&mut editor, 200.0, "LayoutReverseToggle", MouseButton::Right);
    assert_eq!(editor.state.prefab_ui.target.as_deref(), Some("layout_group.kind"));
    click(&mut editor, 200.0, "FieldCtx_RevertField", MouseButton::Left);
    assert_eq!(changed(&editor, left), ["layout_element.min_width", "layout_group.child_alignment"]);
    click(&mut editor, 200.0, "RevertField_layout_element.min_width", MouseButton::Left);
    assert_eq!(changed(&editor, left), ["layout_group.child_alignment"]);
    click(&mut editor, 200.0, "CompMenu_LayoutGroup", MouseButton::Left);
    click(&mut editor, 200.0, "CompCtx_RevertComp", MouseButton::Left);
    assert!(changed(&editor, left).is_empty());
    assert_eq!(editor.app.world.get::<UiLayoutGroup>(left), Some(&group));
}

#[test]
fn canvas_menu_and_field_ids_resolve_to_registered_scene_keys() {
    use crate::inspector_actions::comp_from_trigger;
    let mut state = EditorState::default();
    for &(key, suffix) in fields::COMPONENTS {
        let fold = format!("Fold_{suffix}");
        let Some(kind) = comp_from_trigger(&fold) else { continue; };
        state.open_menu = OpenMenu::CompContext;
        state.context_comp = Some(kind);
        assert_eq!(super::super::component_context_key(&state).as_deref(), Some(key), "{fold}");
        assert_eq!(fields::component_fold(key).as_deref(), Some(fold.as_str()));
    }
    let mut seen = std::collections::HashSet::new();
    for &(key, controls) in fields::FIELDS {
        let Some((component, _)) = key.split_once('.') else { continue; };
        if component != "canvas_scaler" && !component.starts_with("ui_") && !component.starts_with("layout_") && !component.ends_with("_fitter") { continue; }
        assert!(key.parse::<me_scene::prefab_diff::PrefabFieldId>().is_ok(), "{key}");
        assert!(seen.insert(key), "duplicate {key}");
        assert!(!controls.is_empty());
    }
}
