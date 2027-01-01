//! Exercise real editor layout and GPU paint at three dock widths.
use super::{Verification, auto_layout::{click, key, node, redo, reveal, undo}, component_inspectors_extended::inspector_width, find_named_rect, run_on_worker, save_cropped_panel};
use me_ui::{UiRect, UiTree};
use std::path::{Path, PathBuf};
use winit::keyboard::{KeyCode, ModifiersState};

mod materials;
use materials::{texture_roundtrip, verify_timeline};

fn output_dir() -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INSPECTOR_OUTPUT").map(PathBuf::from).unwrap_or_else(|| root.join("tmp/docs-artifacts/inspector-all/components"));
    std::fs::create_dir_all(&output).unwrap();
    (root, output)
}

fn rect_of(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }

fn assert_in_panel(tree: &UiTree, panel: UiRect, ids: &[&str], min_w: f32, ctx: &str) {
    for id in ids {
        let r = rect_of(tree, id);
        assert!(r.width >= min_w && r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{ctx} {id}: {r:?}");
    }
}

fn assert_stacked(tree: &UiTree, ids: &[&str], ctx: &str) {
    for pair in ids.windows(2) {
        let [top, next] = [pair[0], pair[1]].map(|id| rect_of(tree, id));
        assert!(top.y + top.height <= next.y, "{ctx} {pair:?} {top:?} {next:?}");
    }
}

fn capture_panel(editor: &mut Verification, tree: &UiTree, panel: UiRect, output: &Path, stem: &str) -> image::RgbaImage {
    let image = editor.capture_tree(tree, None, &output.join(format!("{stem}.png"))).unwrap();
    save_cropped_panel(&image, panel, 1.0, &output.join(format!("{stem}-panel.png")));
    image
}

fn commit_text(editor: &mut Verification, id: &str, text: &str) {
    click(editor, id);
    editor.controls.handle_ime_commit(text, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn spawn_canvas_pair<T: me_ecs::bevy_ecs::prelude::Bundle>(world: &mut me_ecs::World, f: impl Fn(bool) -> T) -> [me_ecs::Entity; 2] {
    [false, true].map(|v| world.spawn((me_ecs::LocalTransform::IDENTITY, f(v))).id())
}

#[test]
#[ignore = "offscreen component Inspector screenshots require a GPU"]
fn component_inspectors_offscreen() { run_on_worker("component-inspectors", verify_component_inspectors); }

fn verify_component_inspectors() {
    use me_scene::*;
    let (root, output) = output_dir();
    let mut editor = Verification::new(&root).unwrap();
    let (mesh, cube) = (editor.entity("HeroSphere"), editor.entity("AccentCube"));
    let world = &mut editor.app.world;
    let pose = me_ecs::LocalTransform::IDENTITY;
    let light = world.spawn((pose, me_render::PointLight::default())).id();
    let spot = world.spawn((pose, me_render::SpotLight::default())).id();
    let timeline = world.spawn((pose, me_anim::TimelinePlayer { duration: 4.0, time: 1.25, looping: true, ..Default::default() })).id();
    let camera = world.spawn((pose, me_render::Camera3D::default())).id();
    let audio = world.spawn((pose, me_audio::AudioSource::default(), me_audio::AudioListener::default())).id();
    let sprite = world.spawn((pose, me_render::SpriteRenderer::default())).id();
    let alternate = world.spawn((pose, me_render::SpriteRenderer { flip_x: true, order_in_layer: 7, ..Default::default() })).id();
    let [group_a, group_b] = spawn_canvas_pair(world, |v| CanvasGroup { alpha: if v { 0.25 } else { 1.0 }, interactable: v, blocks_raycasts: v, ignore_parent_groups: !v });
    let [stencil_a, stencil_b] = spawn_canvas_pair(world, |v| UiMask { enabled: v, show_mask_graphic: v, alpha_cutoff: if v { 0.25 } else { 0.75 } });
    let effect_canvas = world.spawn((pose, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
    let [fx_a, fx_b] = spawn_canvas_pair(world, |v| {
        let color = if v { [0.4, 0.2, 0.8, 0.6] } else { [0.1, 0.2, 0.4, 1.0] };
        (me_ecs::ParentEntity(effect_canvas), RectTransform::default(),
            UiShadow { enabled: v, color, offset: [if v { 8.0 } else { -2.0 }, 3.25], ..Default::default() },
            UiOutline { enabled: v, color, width: if v { 1.0 } else { 4.0 } })
    });
    world.entity_mut(fx_a).insert(UiImage::default());
    world.entity_mut(fx_b).insert(UiText::default());
    let [element_a, element_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiLayoutElement { min_width: v.then_some(40.0), preferred_width: Some(if v { 120.0 } else { 160.0 }), flexible_height: Some(1.0), ..Default::default() }));
    let [linear_a, linear_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiLayoutGroup { enabled: v, kind: LayoutGroupKind::Horizontal(LinearLayout { child_control_width: v, spacing: if v { 12.0 } else { 6.0 }, ..Default::default() }), ..Default::default() }));
    let [grid_a, grid_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiLayoutGroup { kind: LayoutGroupKind::Grid(GridLayout { cell_size: [if v { 120.0 } else { 160.0 }, 96.0], constraint: GridConstraint::FixedColumnCount(if v { 3 } else { 4 }), ..Default::default() }), ..Default::default() }));
    let [fit_a, fit_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), ContentSizeFitter { enabled: true, horizontal_fit: if v { ContentFitMode::MinSize } else { ContentFitMode::Unconstrained }, vertical_fit: ContentFitMode::PreferredSize }));
    let [aspect_a, aspect_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), AspectRatioFitter { mode: if v { AspectRatioFitMode::FitInParent } else { AspectRatioFitMode::WidthControlsHeight }, aspect_ratio: if v { 1.5 } else { 2.0 } }));
    let [mask_a, mask_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), RectMask2D { enabled: v, padding: [4.0, 8.0, if v { 2.0 } else { 8.0 }, 0.0], softness: [u32::from(v), 12] }));
    let [input_a, input_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiInputField {
        interactable: v, read_only: !v, text: "示例密码".into(), character_limit: if v { 12 } else { 24 },
        content_type: if v { InputContentType::Standard } else { InputContentType::Password },
        on_value_changed: InputTextBinding::SyncText { target_name: "Status".into(), prefix: "Name ".into() },
        on_submit: InputTextBinding::ScriptCallback { fn_name: "submitName".into() }, ..Default::default()
    }));
    let [slider_a, slider_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiSlider {
        pressed_color: [if v { 0.1 } else { 0.5 }, 0.3, 0.7, 1.0],
        on_value_changed: FloatValueBinding::SyncText { target_name: "Volume".into(), prefix: "Volume ".into(), decimals: u8::from(v) },
        whole_numbers: v, interactable: v, value: if v { 5.0 } else { 50.0 }, max_value: if v { 10.0 } else { 100.0 }, ..Default::default()
    }));
    let [bar_a, bar_b] = spawn_canvas_pair(world, |v| (RectTransform::default(), UiScrollbar { interactable: v, size: if v { 0.2 } else { 0.5 }, value: 0.375, ..Default::default() }));
    let [toggle_a, toggle_b] = spawn_canvas_pair(world, |v| UiToggle { interactable: v, is_on: v, on_value_changed: BoolValueBinding::SetEntityActive { target_name: "Panel".into(), invert: v }, ..Default::default() });
    let [swap_a, swap_b] = spawn_canvas_pair(world, |v| UiToggle { interactable: v, is_on: v, transition: SelectableTransition::SpriteSwap, ..Default::default() });
    let [tg_a, tg_b] = spawn_canvas_pair(world, |v| UiToggleGroup { enabled: v, allow_switch_off: v });
    let [dd_a, dd_b] = spawn_canvas_pair(world, |v| UiDropdown {
        interactable: v, item_height: if v { 25.0 } else { 32.0 }, placeholder_text: "Select a difficulty".into(),
        on_value_changed: IntValueBinding::SyncText { target_name: "Level".into(), prefix: String::new(), use_option_text: v },
        options: vec![DropdownOption { text: "Normal".into(), interactable: v, ..Default::default() }], ..Default::default()
    });
    let [raw_a, raw_b] = spawn_canvas_pair(world, |v| UiRawImage {
        uv_rect: [if v { 0.5 } else { 0.0 }, 0.0, 0.5, 1.0], raycast_target: v, tint: [if v { 0.5 } else { 0.0 }, 0.2, 0.4, 1.0],
        texture: RawImageTexture { path: if v { "assets/Texture.png".into() } else { String::new() }, guid: None },
        ..Default::default()
    });
    let [canvas_a, canvas_b] = spawn_canvas_pair(world, |v| (
        UiImage { corner_radius: if v { 12.0 } else { 0.0 }, raycast_target: v, ..Default::default() },
        UiText { text: if v { "标题".into() } else { "Label".into() }, font_size: if v { 36.0 } else { 24.0 }, wrap: v, ..Default::default() },
        UiButton { interactable: v, transition: SelectableTransition::SpriteSwap, ..Default::default() },
    ));
    let [filled_a, filled_b] = spawn_canvas_pair(world, |v| UiImage { draw_mode: me_base::SpriteDrawMode::Filled, fill: me_base::ImageFillConfig { amount: if v { 0.35 } else { 0.8 }, clockwise: v, origin: u8::from(v), ..Default::default() }, ..Default::default() });
    let [event_a, event_b] = spawn_canvas_pair(world, |v| UiButton {
        on_click: ButtonClickBinding::SetCanvasGroupState { target_name: if v { "HUD".into() } else { "Panel".into() }, alpha: Some(if v { 0.25 } else { 0.75 }), interactable: Some(v), blocks_raycasts: Some(!v), ignore_parent_groups: v.then_some(true) },
        ..Default::default()
    });
    let [font_a, font_b] = spawn_canvas_pair(world, |v| {
        let font = |file: &str| me_base::FontAssetRef { path: format!("assets/{file}.ttf"), guid: None };
        UiText { text: "Label".into(), font: v.then(|| font("Heading")), fallback_fonts: if v { vec![font("Han")] } else { vec![font("Latin"), font("Symbols")] }, ..Default::default() }
    });
    let body = world.spawn((pose, me_physics::RigidBody3D::default(), me_physics::Collider3D::default())).id();
    let body2d = world.spawn((pose, me_physics::RigidBody2D::default(), me_physics::Collider2D::default())).id();
    let effects = world.spawn((pose, me_vfx::ParticleSystem3D::default())).id();
    let scripts = me_script::ScriptComponents { slots: vec![me_script::ScriptSlot { slot_id: 1, ..Default::default() }], next_slot_id: 2 };
    let actor = world.spawn((pose, me_anim::AnimatorController::default_locomotion(), scripts)).id();
    let other = world.spawn((me_ecs::LocalTransform { translation: [3.0, 0.0, 1.0], scale: [1.0, 2.0, 1.0], ..pose },
        SceneName("Mixed".into()), SceneStatic(true), SceneTag("Player".into()), SceneActive(false))).id();
    let mut second = me_anim::AnimatorController::default_locomotion();
    second.parameters.reverse();
    world.entity_mut(other).insert((
        me_render::PointLight { intensity: 12.5, range: 27.0, ..Default::default() },
        me_physics::RigidBody3D { linear_velocity: [0.0, 2.5, 0.0], lock_rotation: [true, false, false], ..Default::default() },
        me_physics::Collider3D::default(), me_audio::AudioSource { volume: 0.25, priority: 32, looping: true, ..Default::default() },
        me_anim::TimelinePlayer { duration: 6.0, ..Default::default() }, second,
    ));
    let [scroll_a, scroll_b] = [false, true].map(|horizontal| {
        editor.state.select_entity(None, &editor.app);
        assert!(crate::control_actions::handle_unity_command("Menu_CreateUiScrollView", &mut editor.state, &mut editor.app, None));
        let e = editor.state.selected.unwrap();
        editor.app.world.get_mut::<ScrollRect>(e).unwrap().horizontal = horizontal;
        e
    });
    editor.state.select_entity(None, &editor.app);
    let cases = [("Mesh", mesh), ("Light", light), ("Spot", spot), ("Timeline", timeline), ("Camera", camera), ("Audio", audio), ("Sprite", sprite),
        ("Physics", body), ("Physics2D", body2d), ("Particles", effects), ("Actor", actor)];
    for (name, entity) in cases {
        if entity != mesh { editor.app.world.entity_mut(entity).insert(SceneName(name.into())); }
    }
    let shared_cases: &[(&str, me_ecs::Entity, me_ecs::Entity, &[&str])] = &[
        ("Physics", other, body, &["MultiBodyLockX::mixed", "Scrub_Multi_Input_Rb3dLinVelX_Val", "Scrub_Multi_Input_Rb3dLinVelY_Val", "Scrub_Multi_Input_Rb3dLinVelZ_Val"]),
        ("Material", cube, mesh, &["MaterialPickBtn", "AlbedoTexPickBtn", "NormalTexPickBtn", "OrmTexPickBtn", "EmissionTexPickBtn", "Scrub_UvTile_X", "Scrub_UvOff_Y"]),
        ("Audio", other, audio, &["MultiSourceLoop::mixed", "Slider_MultiPriority", "Slider_MultiPriority_Val", "Slider_MultiVolume", "Slider_MultiVolume_Val", "Slider_MultiMaxDistance_Val"]),
        ("Animation", other, actor, &["AnimatorPickBtn", "Slider_CtrlFloat_0_Val"]),
        ("Timeline", other, timeline, &["TimelinePickBtn", "Slider_TlTime", "Slider_TlTime_Val", "Slider_TlDur_Val"]),
        ("Sprite", alternate, sprite, &["SpriteAssetPickBtn", "SpriteFlipXToggle::mixed", "SortingLayerPickBtn", "CanvasEdit_OrderInLayer"]),
        ("Group", group_a, group_b, &["Slider_MultiGroupAlpha", "Slider_MultiGroupAlpha_Val", "CanvasGroupInteractableToggle::mixed", "CanvasGroupBlocksRaycastsToggle::mixed", "CanvasGroupIgnoreParentToggle::mixed"]),
        ("UiMask", stencil_a, stencil_b, &["Chk_UiMaskEnabled::mixed", "Chk_UiMaskShowGraphic::mixed", "Slider_MultiMaskCutoff", "Slider_MultiMaskCutoff_Val"]),
        ("Effects", fx_a, fx_b, &["UiShadowEnabled::mixed", "OpenColor_UiShadow", "CgeOffsetX", "CgeOffsetY", "UiOutlineEnabled::mixed", "OpenColor_UiOutline", "CgeWidth"]),
        ("LayoutElement", element_a, element_b, &["LayoutElemIgnoreToggle", "LayoutElemMinWToggle::mixed", "CanvasEdit_LayoutMinW", "CanvasEdit_LayoutPrefW", "CanvasEdit_LayoutFlexH"]),
        ("Linear", linear_a, linear_b, &["LayoutGroupEnableToggle::mixed", "LayoutKindPickBtn", "CanvasEdit_LayoutPadRight", "CanvasEdit_LayoutSpacing", "LayoutAlign_8", "LayoutCtrlWidthToggle::mixed", "LayoutExpandHeightToggle"]),
        ("Grid", grid_a, grid_b, &["LayoutKindPickBtn", "CanvasEdit_LayoutCellX", "CanvasEdit_LayoutCellY", "LayoutStartCornerPickBtn", "LayoutStartAxisPickBtn", "LayoutConstraintPickBtn", "CanvasEdit_LayoutConstraintCount"]),
        ("ContentFit", fit_a, fit_b, &["FitterEnableToggle", "FitterHorizPickBtn", "FitterVertPickBtn"]),
        ("Aspect", aspect_a, aspect_b, &["CanvasPick_AspectMode", "CanvasEdit_AspectRatio"]),
        ("Mask", mask_a, mask_b, &["Chk_RectMaskEnabled::mixed", "Input_MaskPadLeft", "Input_MaskPadRight", "Btn_MaskPadReset", "Input_MaskSoftnessX", "Input_MaskSoftnessY"]),
        ("Scroll", scroll_a, scroll_b, &["Chk_ScrollHorizontal::mixed", "Chk_ScrollVertical", "Drop_ScrollMovementType", "Input_ScrollSensitivity", "Input_ScrollDragThreshold", "Input_ScrollNormX", "Input_ScrollNormY", "Btn_ScrollJumpBottom"]),
        ("Input", input_a, input_b, &["Chk_InputInteractable::mixed", "Chk_InputReadOnly::mixed", "Input_FieldInitialText", "Input_FieldCharLimit", "Drop_FieldLineType", "Drop_FieldContentType", "Color_InputNormal", "Color_InputFocused", "Color_InputDisabled", "List_InputOnValueChanged", "Input_InputEventChanged_Target", "Input_InputEventChanged_Prefix", "List_InputOnSubmit", "Input_InputEventSubmit_Function"]),
        ("Slider", slider_a, slider_b, &["Chk_SliderHeaderInteractable::mixed", "Drop_SliderDirection", "Scrub_Multi_SliderMin_Val", "Scrub_Multi_SliderMax_Val", "Chk_SliderWholeNumbers::mixed", "Slider_MultiSliderValue", "Slider_MultiSliderValue_Val", "Scrub_Multi_SliderStep_Val", "Color_SliderPressed", "Drop_SliderOnChanged", "Input_SliderDecimals"]),
        ("Scrollbar", bar_a, bar_b, &["Chk_ScrollbarHeaderInteractable::mixed", "Drop_ScrollbarAxis", "Slider_MultiScrollbarValue", "Slider_MultiScrollbarValue_Val", "Slider_MultiScrollbarSize", "Slider_MultiScrollbarSize_Val"]),
        ("Toggle", toggle_a, toggle_b, &["Chk_ToggleHeaderInteractable::mixed", "Chk_ToggleIsOn::mixed", "SwapToggleMode", "Color_ToggleNormal", "Drop_ToggleOnChanged", "Chk_ToggleInvert::mixed"]),
        ("ToggleSwap", swap_a, swap_b, &["SwapToggleMode", "SwapToggleSlot0", "SwapToggleSlot4", "SwapToggleSlot5", "SwapToggleSlot9"]),
        ("ToggleGroup", tg_a, tg_b, &["Chk_ToggleGroupEnabled::mixed", "Chk_ToggleGroupAllowOff::mixed"]),
        ("Dropdown", dd_a, dd_b, &["Chk_DropdownHeaderInteractable::mixed", "Drop_DropdownValue", "Input_DropdownPlaceholder", "Input_DropdownMaxVisible", "Input_DropdownItemHeight", "Chk_DropdownOptInteractable_0::mixed", "Input_DropdownOptText_0", "Pick_DropdownOptSprite_0", "Pick_DropdownOptLocKey_0", "Color_DropdownDisabled", "Drop_DropdownOnChanged", "Chk_DropdownSyncUseText::mixed"]),
        ("Raw", raw_a, raw_b, &["RawImageTexturePick::lbl", "RawImageTextureClear", "CanvasEdit_RawUvX", "CanvasEdit_RawUvY", "CanvasEdit_RawUvW", "CanvasEdit_RawUvH", "RawImageResetUv", "OpenColor_UiRawImage::lbl", "RawImageRaycast::mixed"]),
        ("Image", canvas_a, canvas_b, &["UiImgSpritePickBtn", "UiImgRaycastToggle::mixed", "UiImgDrawModePickBtn", "CanvasEdit_UiImageRadius"]),
        ("Text", canvas_a, canvas_b, &["CanvasEdit_UiText", "CanvasEdit_UiFontSize", "UiTextWrapToggle::mixed", "UiTextOverflowPickBtn"]),
        ("Button", canvas_a, canvas_b, &["UiBtnInteractableToggle::mixed", "SwapButtonMode", "SwapButtonSlot0", "SwapButtonSlot4"]),
        ("Fill", filled_a, filled_b, &["UiImgFillMethodPickBtn", "UiImgFillOriginPickBtn", "UiImgFillAmountSlider", "CanvasEdit_UiImgFillAmount", "UiImgFillClockwiseToggle::mixed"]),
        ("Event", event_a, event_b, &["UiBtnActionPickBtn", "CanvasEdit_ActionTarget", "CanvasEdit_ActionCgAlpha", "UiBtnCgInteractableToggle::mixed", "UiBtnCgBlocksToggle::mixed", "UiBtnCgOverrideIgnoreToggle::mixed"]),
        ("Font", font_a, font_b, &["UiTextFontPickBtn", "UiTextFontResetBtn", "UiTextFbPick_0", "UiTextFbAddBtn", "UiTextFbClearAllBtn", "CanvasEdit_UiFontSize"]),
    ];
    editor.state.show_activity_bar = false;
    editor.state.show_material_preview = false;
    editor.state.dock.maximized = None;
    editor.state.focus_panel = crate::state::FocusPanel::Inspector;
    for width in [200.0, 320.0, 440.0] {
        inspector_width(&mut editor, width);
        for (name, entity) in cases {
            editor.state.selected = Some(entity);
            editor.state.insp_scroll = 0.0;
            let tree = editor.tree();
            let panel = find_named_rect(&tree, "InspectorBody").unwrap_or_else(|| panic!("{name}: missing InspectorBody"));
            assert!((panel.width - width).abs() <= 1.0, "{name}: {panel:?}");
            assert_in_panel(&tree, panel, &["InspEntityName", "InspTagPick", "Fold_Transform", "Scrub_Pos_X", "Scrub_Scale_Z", "OpenAddCompBtn"], 20.0, name);
            if name == "Light" {
                let [thumb, slider] = ["SliderFill::thumb", "Slider_LightIntensity"].map(|id| rect_of(&tree, id));
                assert!(thumb.width >= 12.0 && thumb.x >= slider.x && thumb.x + thumb.width <= slider.x + slider.width + 1.0);
            }
            for (_, n) in tree.iter().filter(|(_, n)| n.name.starts_with("Slider_") && n.name.ends_with("_Val")) {
                let (value, slider) = (n.computed_rect, rect_of(&tree, n.name.trim_end_matches("_Val")));
                assert!(slider.width >= 25.0 && value.width >= 48.0 && slider.x >= panel.x && slider.x + slider.width <= value.x + 0.5 && value.x + value.width <= panel.x + panel.width + 0.5, "{name}: {} {slider:?} {value:?}", n.name);
            }
            let headers = tree.iter().filter(|(_, n)| n.children.first().and_then(|id| tree.get(*id)).is_some_and(|c| c.name.ends_with("::chev")) && n.style.fill_color == crate::inspector_style::HEADER).count();
            assert!(headers >= 2, "{name}: missing component header");
            capture_panel(&mut editor, &tree, panel, &output, &format!("{name}-{width}"));
        }
        editor.state.select_entities(crate::selection::Selection::group(vec![light, other]), &editor.app);
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        let panel = rect_of(&tree, "InspectorBody");
        assert_in_panel(&tree, panel, &["InspSelectionCount", "InspActiveToggle::mixed", "InspStaticToggle::mixed", "InspTagPick", "InspLayerPick", "Scrub_Pos_X", "Scrub_Scale_Z", "PointLightType", "Slider_LightRange", "Slider_LightIntensity_Val"], 0.01, "Selection");
        let image = capture_panel(&mut editor, &tree, panel, &output, &format!("Selection-{width}"));
        for id in ["InspActiveToggle::mixed", "InspStaticToggle::mixed"] {
            let r = rect_of(&tree, id);
            let y = (r.y + r.height * 0.5).floor() as u32;
            let visible = (r.x.ceil() as u32..(r.x + r.width).floor() as u32).filter(|&x| image.get_pixel(x, y).0[0] >= 160).count();
            assert!(visible >= 7, "{width}px {id} mixed line only {visible} pixels at {r:?}");
        }
        for &(name, first, target, fields) in shared_cases {
            editor.state.select_entities(crate::selection::Selection::group(vec![first, target]), &editor.app);
            editor.state.insp_scroll = 0.0;
            let tree = reveal(&mut editor, fields.last().unwrap());
            let panel = rect_of(&tree, "InspectorBody");
            assert_in_panel(&tree, panel, fields, 0.01, name);
            check_shared_case(name, width, &tree, panel, fields);
            let image = capture_panel(&mut editor, &tree, panel, &output, &format!("Shared{name}-{width}"));
            if name == "Fill" {
                let track = rect_of(&tree, "UiImgFillAmountSlider::Track");
                let (x, y) = ((track.x + track.width * 0.5) as u32, (track.y + track.height * 0.5) as u32);
                let contrast = image.get_pixel(x, y).0[0].abs_diff(image.get_pixel(x, y - 6).0[0]);
                assert!(contrast >= 14, "{width}px mixed slider contrast {contrast} at {track:?}");
            }
        }
        editor.state.select_entity(Some(mesh), &editor.app);
        editor.state.insp_scroll = 0.0;
        click(&mut editor, "Slider_Metallic_Val");
        assert_eq!(editor.state.numeric_field.as_deref(), Some("Slider_Metallic_Val"));
        let tree = reveal(&mut editor, "Scrub_UvOff_X");
        let (panel, field) = (rect_of(&tree, "InspectorBody"), rect_of(&tree, "Slider_Metallic_Val::inp"));
        assert!(field.y >= panel.y && field.y + field.height <= panel.y + panel.height);
        capture_panel(&mut editor, &tree, panel, &output, &format!("MaterialEdit-{width}"));
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
        click(&mut editor, "OpenAddCompBtn");
        editor.controls.handle_ime_commit("light", &mut editor.state);
        let tree = editor.tree();
        let [menu, input, spot] = ["ActivePopoverMenu", crate::component_search::INPUT, "AddComp_SpotLight"].map(|id| rect_of(&tree, id));
        assert!(menu.x >= 0.0 && menu.x + menu.width <= editor.dimensions[0] as f32 && spot.y >= input.y + input.height && spot.y + spot.height <= menu.y + menu.height + 0.5);
        editor.capture_tree(&tree, None, &output.join(format!("AddComponent-{width}.png"))).unwrap();
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    }
    verify_animator(&mut editor, actor, &output);
    verify_timeline(&mut editor, mesh, &output);
    editor.state.select_entity(Some(mesh), &editor.app);
    for (_, entity) in cases { if entity != mesh { editor.app.world.despawn(entity); } }
    for entity in [alternate, group_a, group_b, slider_a, slider_b, bar_a, bar_b, toggle_a, toggle_b, tg_a, tg_b, dd_a, dd_b, raw_a, raw_b, canvas_a, canvas_b, filled_a, filled_b, event_a, event_b, font_a, font_b] { editor.app.world.despawn(entity); }
    texture_roundtrip(editor, &output);
}

fn check_shared_case(name: &str, width: f32, tree: &UiTree, panel: UiRect, fields: &[&str]) {
    match name {
        "Effects" => {
            let [x, y, w] = ["CgeOffsetX", "CgeOffsetY", "CgeWidth"].map(|id| rect_of(tree, id));
            assert!(x.width >= 64.0 && x.x == y.x && y.x == w.x && x.y + x.height <= y.y && y.y + y.height <= w.y);
        }
        "Linear" => {
            let [header, check, menu] = ["Fold_LayoutGroup", "LayoutGroupEnableToggle", "CompMenu_LayoutGroup"].map(|id| rect_of(tree, id));
            assert!(check.y >= header.y && check.y + check.height <= header.y + header.height && check.x + check.width < menu.x, "{width} {header:?} {check:?} {menu:?}");
            if width == 200.0 {
                assert!(matches!(node(tree, "Fold_LayoutGroup::title").kind, me_ui::WidgetKind::Panel));
                let [first, second] = ["Fold_LayoutGroup::lbl", "Fold_LayoutGroup::lbl::line_1"].map(|id| rect_of(tree, id));
                assert!(first.height > 0.0 && first.y + first.height <= second.y && second.height > 0.0, "{first:?} {second:?}");
            }
        }
        "Grid" => {
            let label = node(tree, "LayoutConstraintCountRow::lbl");
            assert!(matches!(&label.kind, me_ui::WidgetKind::Label { text, .. } if text == "Constraint Count"));
            let (input, r) = (rect_of(tree, "CanvasEdit_LayoutConstraintCount"), label.computed_rect);
            assert!(r.y + r.height <= input.y || r.x + r.width <= input.x, "{width} {r:?} {input:?}");
        }
        "Aspect" => {
            let [mode, ratio] = ["CanvasPick_AspectMode", "CanvasEdit_AspectRatio"].map(|id| rect_of(tree, id));
            assert!((mode.x - ratio.x).abs() < 0.5 && (mode.width - ratio.width).abs() < 0.5 && mode.y + mode.height <= ratio.y, "{width} {mode:?} {ratio:?}");
        }
        "Scroll" => {
            assert_eq!(find_named_rect(tree, "Slider_CanvasScrollNorm1").is_some(), width > 260.0);
            assert!(find_named_rect(tree, "Slider_CanvasScrollNorm0").is_none());
        }
        "Input" => {
            assert!(matches!(&node(tree, "Input_FieldInitialText::Value").kind, me_ui::WidgetKind::Label { text, .. } if text == "••••"));
            assert!(find_named_rect(tree, "Btn_InputShowPassword").is_none());
            assert_stacked(tree, fields, name);
        }
        "Slider" | "Scrollbar" => {
            let id = format!("Slider_Multi{name}Value");
            let (track, input) = (rect_of(tree, &id), rect_of(tree, &format!("{id}_Val")));
            assert!(track.width >= 20.0 && track.x + track.width <= input.x && input.y == track.y);
            if name == "Slider" { assert_eq!(rect_of(tree, "Chk_SliderWholeNumbers").x, rect_of(tree, "Chk_SliderHeaderInteractable").x); }
        }
        "Group" => {
            let mut column = None;
            for id in ["CanvasGroupInteractableToggle", "CanvasGroupBlocksRaycastsToggle", "CanvasGroupIgnoreParentToggle"] {
                let (label, check) = (rect_of(tree, &format!("{id}Row::lbl")), rect_of(tree, id));
                assert!(label.x + label.width <= check.x && label.y < check.y + check.height && label.y + label.height > check.y);
                assert_eq!(*column.get_or_insert(check.x), check.x);
            }
        }
        "Raw" => {
            let [x, y, w, h] = ["RawUvX", "RawUvY", "RawUvW", "RawUvH"].map(|id| rect_of(tree, &format!("CanvasEdit_{id}")));
            assert!(x.y == y.y && w.y == h.y && x.y + x.height <= w.y && x.x == w.x && y.x == h.x && x.x + x.width <= y.x);
            let (raycast, tint) = (rect_of(tree, "RawImageRaycast"), rect_of(tree, "OpenColor_UiRawImage"));
            assert!(raycast.x >= tint.x && raycast.x < tint.x + tint.width * 0.5);
        }
        "Material" => for prefix in ["UvTile", "UvOff"] {
            let [x, y] = ["X", "Y"].map(|axis| rect_of(tree, &format!("Scrub_{prefix}_{axis}")));
            assert!(x.y == y.y && x.x + x.width <= y.x && y.x + y.width <= panel.x + panel.width + 0.5);
        },
        "Fill" => {
            let [slider, number, toggle] = ["UiImgFillAmountSlider", "CanvasEdit_UiImgFillAmount", "UiImgFillClockwiseToggle"].map(|id| rect_of(tree, id));
            assert!(slider.width >= 20.0 && number.width >= 48.0 && (slider.x + slider.width <= number.x || number.y + number.height <= slider.y));
            assert!(slider.y + slider.height <= toggle.y && number.y + number.height <= toggle.y);
            assert!(find_named_rect(tree, "UiImgFillAmountSlider::Handle").is_none());
        }
        "Font" => {
            let (reset, number) = (rect_of(tree, "UiTextFontResetBtn"), rect_of(tree, "CanvasEdit_UiFontSize"));
            assert!((reset.x + reset.width - number.x - number.width).abs() <= 0.5, "{width}px {reset:?} {number:?}");
            for (left, right) in [("UiTextFontPickBtn", "UiTextFontPingBtn"), ("UiTextFbAddBtn", "UiTextFbClearAllBtn")] {
                let [a, b] = [left, right].map(|id| rect_of(tree, id));
                assert!(a.width >= 50.0 && a.x + a.width <= b.x && a.y == b.y, "{name} {a:?} {b:?}");
            }
            assert!(find_named_rect(tree, "UiTextFbPick_1").is_none());
        }
        "Event" => { assert_stacked(tree, fields, name); assert!(find_named_rect(tree, "UiBtnCgIgnoreToggle").is_none()); }
        "Text" => assert!(rect_of(tree, "CanvasEdit_UiText").y + rect_of(tree, "CanvasEdit_UiText").height <= rect_of(tree, "CanvasEdit_UiFontSize").y),
        "Physics" => {
            let [x, y, z] = ["MultiBodyLockX", "MultiBodyLockY", "MultiBodyLockZ"].map(|id| rect_of(tree, id));
            assert!(x.y == y.y && y.y == z.y && x.x + x.width <= y.x && y.x + y.width <= z.x && z.x + z.width <= panel.x + panel.width);
        }
        _ => {}
    }
}

#[test]
#[ignore = "linked Canvas Inspector screenshots require a GPU"]
fn prefab_canvas_inspectors_offscreen() { run_on_worker("prefab-inspectors", || verify_prefab_inspectors(false)); }

#[test]
#[ignore = "offscreen Canvas root Inspectors require a GPU"]
fn canvas_root_inspectors_offscreen() { run_on_worker("canvas-root-inspectors", || verify_prefab_inspectors(true)); }

fn verify_prefab_inspectors(roots: bool) {
    use me_ecs::{LocalTransform, ParentEntity};
    use me_scene::*;
    let (root, output) = output_dir();
    let mut editor = Verification::new(&root).unwrap();
    editor.state.new_2d_scene(&mut editor.app);
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
    let host = world.spawn((SceneName("Volume".into()), LocalTransform::IDENTITY, ParentEntity(canvas), RectTransform::default(), UiImage::default(),
        UiMask::default(), UiShadow::default(), UiOutline::default(), CanvasGroup::default(), UiSlider::default())).id();
    let scene = capture_scene_document(world, "Sound");
    let entities = [canvas, host].map(|e| { let id = scene_record_id(world, e).unwrap(); scene.entities.iter().find(|r| r.stable_id == id).unwrap().clone() });
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Sound".into(), entities: entities.to_vec() };
    let source = PrefabSourceRef { guid: Some(me_base::AssetGuid::from_hash(b"sound-ui")), path: "assets/Sound.prefab.ron".into() };
    let linked = instantiate_linked_prefab(world, &prefab, source, me_base::Vec3::ZERO).unwrap();
    let entity = linked[1];
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.show_activity_bar = false;
    editor.state.dock.maximized = None;
    editor.state.focus_panel = crate::state::FocusPanel::Inspector;
    if roots { return verify_canvas_roots(&mut editor, &output, canvas, linked[0]); }
    for (key, value) in [("ui_canvas_group.alpha", 0.62_f32), ("ui_mask.alpha_cutoff", 0.35), ("ui_outline.width", 3.5), ("ui_slider.value", 0.5), ("ui_image.corner_radius", 6.0)] {
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, key, &value));
    }
    for key in ["ui_canvas_group.blocks_raycasts", "ui_canvas_group.interactable", "ui_mask.show_mask_graphic", "ui_shadow.enabled"] {
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, key, &false));
    }
    assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_shadow.offset", &[3.0_f32, -3.5]));
    for (name, key, field) in [("Alpha", "ui_canvas_group.alpha", "CanvasEdit_CanvasGroupAlpha"), ("Mask", "ui_mask.alpha_cutoff", "CanvasEdit_UiMaskAlphaCutoff"),
        ("Effects", "ui_outline.width", "CgeWidth"), ("Slider", "ui_slider.value", "Input_SliderValue"), ("Image", "ui_image.corner_radius", "CanvasEdit_UiImageRadius"),
        ("Fill", "ui_image.fill.amount", crate::inspector_image_fill_actions::NUMBER)] {
        if name == "Fill" {
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_image.draw_mode", &me_base::SpriteDrawMode::Filled));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_image.fill.method", &me_base::ImageFillMethod::Radial180));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_image.fill.origin", &2_u8));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, key, &0.375_f32));
            assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "ui_image.fill.clockwise", &false));
        }
        for width in [200.0, 320.0, 440.0] {
            inspector_width(&mut editor, width);
            editor.state.insp_scroll = 0.0;
            let revert = format!("RevertField_{key}");
            let tree = reveal(&mut editor, &revert);
            if name == "Fill" { crate::inspector_image_fill::checks::validate_layout(&tree, width).unwrap(); }
            if width >= 260.0 {
                let start = rect_of(&tree, "UiImgDrawModePickBtn").x;
                for slider in ["CanvasGroupAlphaSlider", "UiMaskCutoffSlider", crate::inspector_image_fill_actions::SLIDER] {
                    if slider == crate::inspector_image_fill_actions::SLIDER && name != "Fill" { continue; }
                    let r = rect_of(&tree, slider);
                    assert!((r.x - start).abs() <= 1.0 && r.width >= 20.0, "{width}px {slider} {r:?} expected x={start}");
                }
            }
            let [panel, input, button] = ["InspectorBody", field, &revert].map(|id| rect_of(&tree, id));
            assert!(input.width >= 36.0 && button.width >= 18.0 && button.x >= panel.x && button.x + button.width <= panel.x + panel.width + 0.5, "{width}px {key} input {input:?} revert {button:?} panel {panel:?}");
            assert!(input.x + input.width <= button.x + 0.5 && (input.y + input.height * 0.5 - button.y - button.height * 0.5).abs() <= 1.0, "{width}px {key} {input:?} {button:?}");
            let cutoff = rect_of(&tree, "UiMaskCutoff::Label");
            assert!(cutoff.width >= crate::kit::measure("Alpha Cutoff", 11.0, me_ui::FontKind::SansSemibold), "{width}px {cutoff:?}");
            let show = rect_of(&tree, "Chk_UiMaskShowGraphic_Row::lbl");
            assert!(show.width >= crate::kit::measure("Show Mask Graphic", 12.0, me_ui::FontKind::SansSemibold) + 2.0, "{width}px {show:?}");
            assert!((rect_of(&tree, "CgeOffsetX").x - rect_of(&tree, "CgeOffsetY").x).abs() < 0.5);
            if width == 200.0 {
                for id in ["UiMaskShowGraphic::Hint", "UiMaskCutoff::AlphaSource", "UiMaskUnboundSpriteCard::Message"] {
                    let (first, next) = (rect_of(&tree, id), rect_of(&tree, &format!("{id}::line_1")));
                    assert!(next.y >= first.y + first.height - 0.1, "{id} {first:?} {next:?}");
                }
            }
            capture_panel(&mut editor, &tree, panel, &output, &format!("Prefab{name}-{width}"));
        }
    }
}

fn verify_canvas_roots(editor: &mut Verification, output: &Path, other: me_ecs::Entity, root: me_ecs::Entity) {
    use crate::prefab_input::edit;
    use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, UiCanvas};
    editor.state.select_entity(Some(root), &editor.app);
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.reference_resolution", &[1280.0_f32, 720.0]));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.match_width_or_height", &0.7_f32));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.sorting_order", &-24_i32));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.send_navigation_events", &false));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.pixel_perfect", &false));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.render_mode", &CanvasRenderMode::ScreenSpaceCamera));
    assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.plane_distance", &12.0_f32));
    editor.app.world.get_mut::<UiCanvas>(other).unwrap().render_mode = CanvasRenderMode::ScreenSpaceCamera;
    for (part, scale) in [("Canvas", "CanvasMatch"), ("Scaler", "CanvasFactor")] {
        let constant = scale == "CanvasFactor";
        if constant {
            editor.state.select_entity(Some(root), &editor.app);
            assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.scale_mode", &CanvasScaleMode::ConstantPixelSize));
            assert!(edit(&mut editor.state, &mut editor.app, root, "ui_canvas.scale_factor", &2.5_f32));
            editor.app.world.get_mut::<CanvasScaler>(other).unwrap().scale_mode = CanvasScaleMode::ConstantPixelSize;
        }
        for shared in [false, true] {
            if shared { editor.state.select_entities(crate::selection::Selection::group(vec![root, other]), &editor.app); }
            let prefix = if shared { "Shared" } else { "Prefab" };
            for width in [200.0, 320.0, 440.0] {
                inspector_width(editor, width);
                editor.state.insp_scroll = 0.0;
                let field = format!("CanvasEdit_{scale}");
                let tree = reveal(editor, &field);
                let panel = rect_of(&tree, "InspectorBody");
                let mut fields = vec!["CanvasRenderModePickBtn", "CanvasCameraPickBtn", "CanvasEdit_PlaneDistance", "CanvasPixelPerfectToggle",
                    "CanvasEdit_CanvasSortOrder", "CanvasSendNavToggle", "CanvasScaleModePickBtn", field.as_str()];
                if !constant { fields.extend(["CanvasEdit_RefResX", "CanvasEdit_RefResY"]); }
                assert_in_panel(&tree, panel, &fields, 18.0, &format!("{prefix} {width}px"));
                for id in ["CanvasPixelPerfectToggle_Row::lbl", "CanvasSendNavToggleRow::lbl", "CanvasCameraPickBtn::lbl", "CanvasScaleModePickBtn::lbl", &format!("{scale}Row::lbl")] {
                    let label = node(&tree, id);
                    let me_ui::WidgetKind::Label { text, font_size } = &label.kind else { panic!("missing label {id}") };
                    let needed = crate::kit::measure(text, *font_size, label.style.font);
                    assert!(label.computed_rect.width + 0.1 >= needed, "{prefix} {width}px {id} needs {needed}px, got {:?}", label.computed_rect);
                }
                if shared {
                    assert_in_panel(&tree, panel, &["CanvasPixelPerfectToggle::mixed", "CanvasSendNavToggle::mixed", "CanvasFirstSelected::value", "CanvasBindFirstFocusableBtn", "CanvasClearFirstSelectedBtn"], 0.0, &format!("{width}px"));
                } else {
                    let scaled = if constant { ["scale_mode", "scale_factor"] } else { ["reference_resolution", "match_width_or_height"] };
                    for key in ["render_mode", "plane_distance", "sorting_order", "pixel_perfect", "send_navigation_events"].into_iter().chain(scaled) {
                        let r = rect_of(&tree, &format!("RevertField_ui_canvas.{key}"));
                        assert!(r.width >= 18.0 && r.x + r.width <= panel.x + panel.width + 0.5, "{width}px {key} {r:?}");
                    }
                }
                capture_panel(editor, &tree, panel, output, &format!("{prefix}{part}-{width}"));
            }
        }
    }
}

fn verify_animator(editor: &mut Verification, actor: me_ecs::Entity, output: &Path) {
    use me_anim::{AnimatorController, AnimatorParamValue as Param};
    inspector_width(editor, 320.0);
    editor.state.select_entity(Some(actor), &editor.app);
    commit_text(editor, "Slider_CtrlFloat_0_Val", "1.5");
    click(editor, "CtrlBool_1");
    let ctrl = |e: &Verification| e.app.world.get::<AnimatorController>(actor).unwrap().clone();
    assert_eq!(ctrl(editor).current_state, "Run");
    click(editor, "CtrlOpenGraph");
    let tree = editor.tree();
    assert_eq!(editor.state.tools.anim_selected, crate::tool_state::AnimatorSelection::State(2));
    assert!(rect_of(&tree, "AnimatorBody").width >= 520.0);
    editor.capture_tree(&tree, None, &output.join("AnimatorGraph.png")).unwrap();
    let before = ctrl(editor);
    for (id, text) in [("Input_AnimGraphStateName", "冲刺"), ("Input_AnimGraphName_0", "移动速度"), ("Input_AnimGraphSpeed", "1.375")] { commit_text(editor, id, text); }
    let edited = ctrl(editor);
    assert_eq!((edited.current_state.as_str(), edited.transitions[2].to_state.as_str(), edited.transitions[0].condition.as_ref().unwrap().param.as_str(), edited.states[2].speed), ("冲刺", "冲刺", "移动速度", 1.375));
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("AnimatorRename.png")).unwrap();
    for _ in 0..3 { undo(editor); }
    assert_eq!(ctrl(editor), before);
    click(editor, "AnimTrans_0");
    commit_text(editor, "Input_AnimGraphThreshold", "0.125");
    assert_eq!(ctrl(editor).transitions[0].condition.as_ref().unwrap().threshold, 0.125);
    click(editor, "AnimTransExitToggle");
    commit_text(editor, "Input_AnimGraphExit", "2.5");
    assert_eq!(ctrl(editor).transitions[0].exit_time, 2.5);
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("AnimatorTransition.png")).unwrap();
    click(editor, "AnimGraphParameter");
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("AnimatorConditions.png")).unwrap();
    click(editor, "AnimGraphBind_2");
    assert_eq!(ctrl(editor).transitions[0].condition.as_ref().unwrap().param, "Jump");
    for _ in 0..4 { undo(editor); }
    assert_eq!(ctrl(editor).transitions, AnimatorController::default().transitions);
    click(editor, "AnimParamInc_3");
    assert_eq!(ctrl(editor).parameters[3].value, Param::Int(1));
    undo(editor);
    assert_eq!(ctrl(editor).parameters[3].value, Param::Int(0));
    redo(editor);
    assert_eq!(ctrl(editor).parameters[3].value, Param::Int(1));
    click(editor, "CtrlTrig_2");
    assert_eq!((ctrl(editor).current_state.as_str(), ctrl(editor).parameters[2].value.clone()), ("Jump", Param::Trigger(false)));
    undo(editor);
    assert_eq!(ctrl(editor).current_state, "Run");
    for _ in 0..3 { undo(editor); }
    assert_eq!(ctrl(editor), AnimatorController::default_locomotion());
    inspector_width(editor, 440.0);
    println!("Animator: numeric, toggle, live state, graph edit, trigger consumption and shared undo/redo verified");
}
