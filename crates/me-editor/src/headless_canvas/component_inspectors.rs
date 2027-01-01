//! Exercise real editor layout and GPU paint at three dock widths.
use super::{Verification, auto_layout::{click, key, node, reveal}, component_inspectors_extended::inspector_width, find_named_rect};
use winit::keyboard::{KeyCode, ModifiersState};
use me_ui::{DockNode, DockTab, SplitAxis};

#[test]
#[ignore = "offscreen component Inspector screenshots require a GPU"]
fn component_inspectors_offscreen() {
    std::thread::Builder::new().name("component-inspectors".into()).stack_size(8 * 1024 * 1024)
        .spawn(verify_component_inspectors).unwrap().join().unwrap();
}

fn verify_component_inspectors() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INSPECTOR_OUTPUT").map(std::path::PathBuf::from).unwrap_or_else(|| root.join("tmp/docs-artifacts/inspector-all/components"));
    std::fs::create_dir_all(&output).unwrap();
    let mut editor = Verification::new(&root).unwrap();
    let mesh = editor.entity("HeroSphere");
    let cube = editor.entity("AccentCube");
    let world = &mut editor.app.world;
    let pose = me_ecs::LocalTransform::IDENTITY;
    let light = world.spawn((pose, me_render::PointLight::default())).id();
    let spot = world.spawn((pose, me_render::SpotLight::default())).id();
    let timeline = world.spawn((pose, me_anim::TimelinePlayer { duration: 4.0, time: 1.25, looping: true, ..Default::default() })).id();
    let camera = world.spawn((pose, me_render::Camera3D::default())).id();
    let audio = world.spawn((pose, me_audio::AudioSource::default(), me_audio::AudioListener::default())).id();
    let sprite = world.spawn((pose, me_render::SpriteRenderer::default())).id();
    let alternate = world.spawn((pose, me_render::SpriteRenderer { flip_x: true, order_in_layer: 7, ..Default::default() })).id();
    let [group_a, group_b] = [false, true].map(|v| world.spawn((pose, me_scene::CanvasGroup { alpha: if v { 0.25 } else { 1.0 }, interactable: v, blocks_raycasts: v, ignore_parent_groups: !v })).id());
    let [stencil_a, stencil_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiMask { enabled: v, show_mask_graphic: v, alpha_cutoff: if v { 0.25 } else { 0.75 } })).id());
    let effect_canvas = world.spawn((pose, crate::canvas_ops::stretch_rect(), me_scene::UiCanvas::default())).id();
    let [fx_a, fx_b] = [false, true].map(|enabled| {
        let color = if enabled { [0.4, 0.2, 0.8, 0.6] } else { [0.1, 0.2, 0.4, 1.0] };
        world.spawn((pose, me_ecs::ParentEntity(effect_canvas), me_scene::RectTransform::default(),
            me_scene::UiShadow { enabled, color, offset: [if enabled { 8.0 } else { -2.0 }, 3.25], ..Default::default() },
            me_scene::UiOutline { enabled, color, width: if enabled { 1.0 } else { 4.0 } })).id()
    });
    world.entity_mut(fx_a).insert(me_scene::UiImage::default());
    world.entity_mut(fx_b).insert(me_scene::UiText::default());
    let [element_a, element_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiLayoutElement {
        min_width: v.then_some(40.0), preferred_width: Some(if v { 120.0 } else { 160.0 }), flexible_height: Some(1.0), ..Default::default()
    })).id());
    let [linear_a, linear_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiLayoutGroup {
        enabled: v, kind: me_scene::LayoutGroupKind::Horizontal(me_scene::LinearLayout { child_control_width: v, spacing: if v { 12.0 } else { 6.0 }, ..Default::default() }), ..Default::default()
    })).id());
    let [grid_a, grid_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiLayoutGroup {
        kind: me_scene::LayoutGroupKind::Grid(me_scene::GridLayout { cell_size: [if v { 120.0 } else { 160.0 }, 96.0], constraint: me_scene::GridConstraint::FixedColumnCount(if v { 3 } else { 4 }), ..Default::default() }), ..Default::default()
    })).id());
    let [fit_a, fit_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::ContentSizeFitter {
        enabled: true, horizontal_fit: if v { me_scene::ContentFitMode::MinSize } else { me_scene::ContentFitMode::Unconstrained }, vertical_fit: me_scene::ContentFitMode::PreferredSize,
    })).id());
    let [aspect_a, aspect_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::AspectRatioFitter {
        mode: if v { me_scene::AspectRatioFitMode::FitInParent } else { me_scene::AspectRatioFitMode::WidthControlsHeight }, aspect_ratio: if v { 1.5 } else { 2.0 },
    })).id());
    let [mask_a, mask_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::RectMask2D {
        enabled: v, padding: [4.0, 8.0, if v { 2.0 } else { 8.0 }, 0.0], softness: [u32::from(v), 12],
    })).id());
    let [input_a, input_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiInputField {
        interactable: v, read_only: !v, text: "示例密码".into(), character_limit: if v { 12 } else { 24 },
        content_type: if v { me_scene::InputContentType::Standard } else { me_scene::InputContentType::Password },
        on_value_changed: me_scene::InputTextBinding::SyncText { target_name: "Status".into(), prefix: "Name ".into() },
        on_submit: me_scene::InputTextBinding::ScriptCallback { fn_name: "submitName".into() }, ..Default::default()
    })).id());
    let [slider_a, slider_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiSlider {
        pressed_color: [if v { 0.1 } else { 0.5 }, 0.3, 0.7, 1.0],
        on_value_changed: me_scene::FloatValueBinding::SyncText { target_name: "Volume".into(), prefix: "Volume ".into(), decimals: u8::from(v) },
        whole_numbers: v, interactable: v, value: if v { 5.0 } else { 50.0 }, max_value: if v { 10.0 } else { 100.0 }, ..Default::default()
    })).id());
    let [bar_a, bar_b] = [false, true].map(|v| world.spawn((pose, me_scene::RectTransform::default(), me_scene::UiScrollbar {
        interactable: v, size: if v { 0.2 } else { 0.5 }, value: 0.375, ..Default::default()
    })).id());
    let [toggle_a, toggle_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiToggle {
        interactable: v, is_on: v, on_value_changed: me_scene::BoolValueBinding::SetEntityActive { target_name: "Panel".into(), invert: v }, ..Default::default()
    })).id());
    let [swap_a, swap_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiToggle {
        interactable: v, is_on: v, transition: me_scene::SelectableTransition::SpriteSwap, ..Default::default()
    })).id());
    let [tg_a, tg_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiToggleGroup { enabled: v, allow_switch_off: v })).id());
    let [dd_a, dd_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiDropdown {
        interactable: v, item_height: if v { 25.0 } else { 32.0 }, placeholder_text: "Select a difficulty".into(),
        on_value_changed: me_scene::IntValueBinding::SyncText { target_name: "Level".into(), prefix: String::new(), use_option_text: v },
        options: vec![me_scene::DropdownOption { text: "Normal".into(), interactable: v, ..Default::default() }], ..Default::default()
    })).id());
    let [raw_a, raw_b] = [false, true].map(|v| world.spawn((pose, me_scene::UiRawImage {
        uv_rect: [if v { 0.5 } else { 0.0 }, 0.0, 0.5, 1.0], raycast_target: v, tint: [if v { 0.5 } else { 0.0 }, 0.2, 0.4, 1.0],
        texture: me_scene::RawImageTexture { path: if v { "assets/Texture.png".into() } else { String::new() }, guid: None },
    })).id());
    let [canvas_a, canvas_b] = [false, true].map(|variant| world.spawn((pose,
        me_scene::UiImage { corner_radius: if variant { 12.0 } else { 0.0 }, raycast_target: variant, ..Default::default() },
        me_scene::UiText { text: if variant { "标题".into() } else { "Label".into() }, font_size: if variant { 36.0 } else { 24.0 }, wrap: variant, ..Default::default() },
        me_scene::UiButton { interactable: variant, transition: me_scene::SelectableTransition::SpriteSwap, ..Default::default() })).id());
    let [filled_a, filled_b] = [false, true].map(|variant| world.spawn((pose,
        me_scene::UiImage { draw_mode: me_base::SpriteDrawMode::Filled, fill: me_base::ImageFillConfig {
            amount: if variant { 0.35 } else { 0.8 }, clockwise: variant, origin: u8::from(variant), ..Default::default() }, ..Default::default() })).id());
    let [event_a, event_b] = [false, true].map(|variant| world.spawn((pose, me_scene::UiButton {
        on_click: me_scene::ButtonClickBinding::SetCanvasGroupState { target_name: if variant { "HUD".into() } else { "Panel".into() },
            alpha: Some(if variant { 0.25 } else { 0.75 }), interactable: Some(variant), blocks_raycasts: Some(!variant), ignore_parent_groups: variant.then_some(true) },
        ..Default::default() })).id());
    let [font_a, font_b] = [false, true].map(|variant| {
        let font = |file: &str| me_base::FontAssetRef { path: format!("assets/{file}.ttf"), guid: None };
        world.spawn((pose, me_scene::UiText { text: "Label".into(), font: variant.then(|| font("Heading")),
            fallback_fonts: if variant { vec![font("Han")] } else { vec![font("Latin"), font("Symbols")] }, ..Default::default() })).id()
    });
    let body = world.spawn((pose, me_physics::RigidBody3D::default(), me_physics::Collider3D::default())).id();
    let body2d = world.spawn((pose, me_physics::RigidBody2D::default(), me_physics::Collider2D::default())).id();
    let effects = world.spawn((pose, me_vfx::ParticleSystem3D::default())).id();
    let scripts = me_script::ScriptComponents { slots: vec![me_script::ScriptSlot { slot_id: 1, ..Default::default() }], next_slot_id: 2 };
    let actor = world.spawn((pose, me_anim::AnimatorController::default_locomotion(), scripts)).id();
    let other = world.spawn((me_ecs::LocalTransform { translation: [3.0, 0.0, 1.0], scale: [1.0, 2.0, 1.0], ..pose },
        me_scene::SceneName("Mixed".into()), me_scene::SceneStatic(true), me_scene::SceneTag("Player".into()), me_scene::SceneActive(false))).id();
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
        editor.app.world.get_mut::<me_scene::ScrollRect>(e).unwrap().horizontal = horizontal;
        e
    });
    editor.state.select_entity(None, &editor.app);
    let cases = [("Mesh", mesh), ("Light", light), ("Spot", spot), ("Timeline", timeline), ("Camera", camera), ("Audio", audio), ("Sprite", sprite),
        ("Physics", body), ("Physics2D", body2d), ("Particles", effects), ("Actor", actor)];
    for (name, entity) in cases {
        if entity != mesh { editor.app.world.entity_mut(entity).insert(me_scene::SceneName(name.into())); }
    }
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
            let rect = |id| find_named_rect(&tree, id).unwrap_or_else(|| panic!("{name}: missing {id}"));
            let body = rect("InspectorBody");
            assert!((body.width - width).abs() <= 1.0, "{name}: {body:?}");
            for id in ["InspEntityName", "InspTagPick", "Fold_Transform", "Scrub_Pos_X", "Scrub_Scale_Z", "OpenAddCompBtn"] {
                let r = rect(id);
                assert!(r.width >= 20.0 && r.x >= body.x && r.x + r.width <= body.x + body.width + 0.5, "{name} {id}: {r:?}");
            }
            if name == "Light" {
                let thumb = rect("SliderFill::thumb");
                let slider = rect("Slider_LightIntensity");
                assert!(thumb.width >= 12.0 && thumb.x >= slider.x && thumb.x + thumb.width <= slider.x + slider.width + 1.0);
            }
            for (_, n) in tree.iter().filter(|(_, n)| n.name.starts_with("Slider_") && n.name.ends_with("_Val")) {
                let value = n.computed_rect;
                let slider = rect(n.name.trim_end_matches("_Val"));
                assert!(slider.width >= 25.0 && value.width >= 48.0 && slider.x >= body.x && slider.x + slider.width <= value.x + 0.5
                    && value.x + value.width <= body.x + body.width + 0.5, "{name}: {} {slider:?} {value:?}", n.name);
            }
            let headers = tree.iter().filter(|(_, n)| n.children.first().and_then(|id| tree.get(*id)).is_some_and(|c| c.name.ends_with("::chev")) && n.style.fill_color == crate::inspector_style::HEADER).count();
            assert!(headers >= 2, "{name}: missing component header");
            let image = editor.capture_tree(&tree, None, &output.join(format!("{name}-{width}.png"))).unwrap();
            image::imageops::crop_imm(&image, body.x.round() as u32, 0, body.width.round() as u32, image.height()).to_image()
                .save(output.join(format!("{name}-{width}-panel.png"))).unwrap();
        }
        editor.state.select_entities(crate::selection::Selection::group(vec![light, other]), &editor.app);
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        let panel = node(&tree, "InspectorBody").computed_rect;
        for id in ["InspSelectionCount", "InspActiveToggle::mixed", "InspStaticToggle::mixed", "InspTagPick", "InspLayerPick", "Scrub_Pos_X", "Scrub_Scale_Z", "PointLightType", "Slider_LightRange", "Slider_LightIntensity_Val"] {
            let rect = node(&tree, id).computed_rect;
            assert!(rect.width > 0.0 && rect.x >= panel.x && rect.x + rect.width <= panel.x + panel.width + 0.5, "{id} {rect:?}");
        }
        let image = editor.capture_tree(&tree, None, &output.join(format!("Selection-{width}.png"))).unwrap();
        for id in ["InspActiveToggle::mixed", "InspStaticToggle::mixed"] {
            let r = node(&tree, id).computed_rect;
            let y = (r.y + r.height * 0.5).floor() as u32;
            let visible = (r.x.ceil() as u32..(r.x + r.width).floor() as u32).filter(|&x| image.get_pixel(x, y).0[0] >= 160).count();
            assert!(visible >= 7, "{width}px {id} mixed line only {visible} pixels at {r:?}");
        }
        image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
            .save(output.join(format!("Selection-{width}-panel.png"))).unwrap();
        for (name, first, target, fields) in [
            ("Physics", other, body, &["MultiBodyLockX::mixed", "Scrub_Multi_Input_Rb3dLinVelX_Val", "Scrub_Multi_Input_Rb3dLinVelY_Val", "Scrub_Multi_Input_Rb3dLinVelZ_Val"][..]),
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
        ] {
            editor.state.select_entities(crate::selection::Selection::group(vec![first, target]), &editor.app);
            editor.state.insp_scroll = 0.0;
            let tree = reveal(&mut editor, fields.last().unwrap());
            let panel = node(&tree, "InspectorBody").computed_rect;
            for id in fields {
                let r = node(&tree, id).computed_rect;
                assert!(r.width > 0.0 && r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{name} {id} {r:?}");
            }
            if name == "Effects" {
                let [x, y, w] = ["CgeOffsetX", "CgeOffsetY", "CgeWidth"].map(|id| node(&tree, id).computed_rect);
                assert!(x.width >= 64.0 && x.x == y.x && y.x == w.x && x.y + x.height <= y.y && y.y + y.height <= w.y);
            }
            if name == "Linear" {
                let [header, check, menu] = ["Fold_LayoutGroup", "LayoutGroupEnableToggle", "CompMenu_LayoutGroup"].map(|id| node(&tree, id).computed_rect);
                assert!(check.y >= header.y && check.y + check.height <= header.y + header.height && check.x + check.width < menu.x, "{width} {header:?} {check:?} {menu:?}");
            }
            if name == "Linear" && width == 200.0 {
                let title = node(&tree, "Fold_LayoutGroup::title");
                assert!(matches!(title.kind, me_ui::WidgetKind::Panel));
                let [first, second] = ["Fold_LayoutGroup::lbl", "Fold_LayoutGroup::lbl::line_1"].map(|id| node(&tree, id).computed_rect);
                assert!(first.height > 0.0 && first.y + first.height <= second.y && second.height > 0.0, "{first:?} {second:?}");
            }
            if name == "Grid" {
                let label = node(&tree, "LayoutConstraintCountRow::lbl");
                assert!(matches!(&label.kind, me_ui::WidgetKind::Label { text, .. } if text == "Constraint Count"));
                let input = node(&tree, "CanvasEdit_LayoutConstraintCount").computed_rect;
                let r = label.computed_rect;
                assert!(r.y + r.height <= input.y || r.x + r.width <= input.x, "{width} {r:?} {input:?}");
            }
            if name == "Aspect" {
                let [mode, ratio] = ["CanvasPick_AspectMode", "CanvasEdit_AspectRatio"].map(|id| node(&tree, id).computed_rect);
                assert!((mode.x - ratio.x).abs() < 0.5 && (mode.width - ratio.width).abs() < 0.5 && mode.y + mode.height <= ratio.y, "{width} {mode:?} {ratio:?}");
            }
            if name == "Scroll" {
                assert_eq!(find_named_rect(&tree, "Slider_CanvasScrollNorm1").is_some(), width > 260.0);
                assert!(find_named_rect(&tree, "Slider_CanvasScrollNorm0").is_none());
            }
            if name == "Input" {
                let value = &node(&tree, "Input_FieldInitialText::Value").kind;
                assert!(matches!(value, me_ui::WidgetKind::Label { text, .. } if text == "••••"));
                assert!(find_named_rect(&tree, "Btn_InputShowPassword").is_none());
                for pair in fields.windows(2) {
                    let top = node(&tree, pair[0]).computed_rect;
                    let next = node(&tree, pair[1]).computed_rect;
                    assert!(top.y + top.height <= next.y, "{name} {pair:?} {top:?} {next:?}");
                }
            }
            if name == "Slider" || name == "Scrollbar" {
                let id = format!("Slider_Multi{name}Value");
                let track = node(&tree, &id).computed_rect;
                let input = node(&tree, &format!("{id}_Val")).computed_rect;
                assert!(track.width >= 20.0 && track.x + track.width <= input.x && input.y == track.y);
                if name == "Slider" {
                    let x = node(&tree, "Chk_SliderWholeNumbers").computed_rect.x;
                    assert_eq!(x, node(&tree, "Chk_SliderHeaderInteractable").computed_rect.x);
                }
            }
            if name == "Group" {
                let mut column = None;
                for id in ["CanvasGroupInteractableToggle", "CanvasGroupBlocksRaycastsToggle", "CanvasGroupIgnoreParentToggle"] {
                    let label = node(&tree, &format!("{id}Row::lbl")).computed_rect;
                    let check = node(&tree, id).computed_rect;
                    assert!(label.x + label.width <= check.x && label.y < check.y + check.height && label.y + label.height > check.y);
                    assert_eq!(*column.get_or_insert(check.x), check.x);
                }
            }
            if name == "Raw" {
                let [x, y, w, h] = ["RawUvX", "RawUvY", "RawUvW", "RawUvH"].map(|id| node(&tree, &format!("CanvasEdit_{id}")).computed_rect);
                assert!(x.y == y.y && w.y == h.y && x.y + x.height <= w.y && x.x == w.x && y.x == h.x && x.x + x.width <= y.x);
                let raycast = node(&tree, "RawImageRaycast").computed_rect;
                let tint = node(&tree, "OpenColor_UiRawImage").computed_rect;
                assert!(raycast.x >= tint.x && raycast.x < tint.x + tint.width * 0.5);
            }
            if name == "Material" {
                for prefix in ["UvTile", "UvOff"] {
                    let [x, y] = ["X", "Y"].map(|axis| node(&tree, &format!("Scrub_{prefix}_{axis}")).computed_rect);
                    assert!(x.y == y.y && x.x + x.width <= y.x && y.x + y.width <= panel.x + panel.width + 0.5);
                }
            }
            if name == "Fill" {
                let [slider, number, toggle] = ["UiImgFillAmountSlider", "CanvasEdit_UiImgFillAmount", "UiImgFillClockwiseToggle"].map(|id| node(&tree, id).computed_rect);
                assert!(slider.width >= 20.0 && number.width >= 48.0 && (slider.x + slider.width <= number.x || number.y + number.height <= slider.y));
                assert!(slider.y + slider.height <= toggle.y && number.y + number.height <= toggle.y);
                assert!(find_named_rect(&tree, "UiImgFillAmountSlider::Handle").is_none());
            }
            if name == "Font" {
                let reset = node(&tree, "UiTextFontResetBtn").computed_rect;
                let number = node(&tree, "CanvasEdit_UiFontSize").computed_rect;
                assert!((reset.x + reset.width - number.x - number.width).abs() <= 0.5, "{width}px {reset:?} {number:?}");
                for (left, right) in [("UiTextFontPickBtn", "UiTextFontPingBtn"), ("UiTextFbAddBtn", "UiTextFbClearAllBtn")] {
                    let [a, b] = [left, right].map(|id| node(&tree, id).computed_rect);
                    assert!(a.width >= 50.0 && a.x + a.width <= b.x && a.y == b.y, "{name} {a:?} {b:?}");
                }
                assert!(find_named_rect(&tree, "UiTextFbPick_1").is_none());
            }
            if name == "Event" {
                for (a, b) in fields.iter().zip(fields.iter().skip(1)) {
                    let [top, next] = [a, b].map(|id| node(&tree, id).computed_rect);
                    assert!(top.y + top.height <= next.y, "{a} {b}: {top:?} {next:?}");
                }
                assert!(find_named_rect(&tree, "UiBtnCgIgnoreToggle").is_none());
            }
            if name == "Text" {
                let input = node(&tree, "CanvasEdit_UiText").computed_rect;
                assert!(input.y + input.height <= node(&tree, "CanvasEdit_UiFontSize").computed_rect.y);
            }
            if name == "Physics" {
                let [x, y, z] = ["MultiBodyLockX", "MultiBodyLockY", "MultiBodyLockZ"].map(|id| node(&tree, id).computed_rect);
                assert!(x.y == y.y && y.y == z.y && x.x + x.width <= y.x && y.x + y.width <= z.x && z.x + z.width <= panel.x + panel.width);
            }
            let image = editor.capture_tree(&tree, None, &output.join(format!("Shared{name}-{width}.png"))).unwrap();
            if name == "Fill" {
                let track = node(&tree, "UiImgFillAmountSlider::Track").computed_rect;
                let x = (track.x + track.width * 0.5) as u32;
                let y = (track.y + track.height * 0.5) as u32;
                let contrast = image.get_pixel(x, y).0[0].abs_diff(image.get_pixel(x, y - 6).0[0]);
                assert!(contrast >= 14, "{width}px mixed slider contrast {contrast} at {track:?}");
            }
            image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
                .save(output.join(format!("Shared{name}-{width}-panel.png"))).unwrap();
        }
        editor.state.select_entity(Some(mesh), &editor.app);
        editor.state.insp_scroll = 0.0;
        click(&mut editor, "Slider_Metallic_Val");
        assert_eq!(editor.state.numeric_field.as_deref(), Some("Slider_Metallic_Val"));
        let tree = reveal(&mut editor, "Scrub_UvOff_X");
        let panel = node(&tree, "InspectorBody").computed_rect;
        let field = node(&tree, "Slider_Metallic_Val::inp").computed_rect;
        assert!(field.y >= panel.y && field.y + field.height <= panel.y + panel.height);
        let image = editor.capture_tree(&tree, None, &output.join(format!("MaterialEdit-{width}.png"))).unwrap();
        image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
            .save(output.join(format!("MaterialEdit-{width}-panel.png"))).unwrap();
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
        click(&mut editor, "OpenAddCompBtn");
        editor.controls.handle_ime_commit("light", &mut editor.state);
        let tree = editor.tree();
        let menu = node(&tree, "ActivePopoverMenu").computed_rect;
        let input = node(&tree, crate::component_search::INPUT).computed_rect;
        let spot = node(&tree, "AddComp_SpotLight").computed_rect;
        assert!(menu.x >= 0.0 && menu.x + menu.width <= editor.dimensions[0] as f32 && spot.y >= input.y + input.height
            && spot.y + spot.height <= menu.y + menu.height + 0.5);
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

#[test]
#[ignore = "linked Canvas Inspector screenshots require a GPU"]
fn prefab_canvas_inspectors_offscreen() {
    std::thread::Builder::new().name("prefab-inspectors".into()).stack_size(8 * 1024 * 1024)
        .spawn(|| verify_prefab_inspectors(false)).unwrap().join().unwrap();
}

#[test]
#[ignore = "offscreen Canvas root Inspectors require a GPU"]
fn canvas_root_inspectors_offscreen() {
    std::thread::Builder::new().name("canvas-root-inspectors".into()).stack_size(8 * 1024 * 1024)
        .spawn(|| verify_prefab_inspectors(true)).unwrap().join().unwrap();
}

fn verify_prefab_inspectors(roots: bool) {
    use me_ecs::{LocalTransform, ParentEntity};
    use me_scene::{CanvasGroup, PrefabAsset, PrefabSourceRef, RectTransform, SceneName, UiCanvas, UiImage, UiMask, UiOutline, UiShadow, UiSlider};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INSPECTOR_OUTPUT").map(std::path::PathBuf::from).unwrap_or_else(|| root.join("tmp/docs-artifacts/inspector-all/components"));
    std::fs::create_dir_all(&output).unwrap();
    let mut editor = Verification::new(&root).unwrap();
    editor.state.new_2d_scene(&mut editor.app);
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
    let host = world.spawn((SceneName("Volume".into()), LocalTransform::IDENTITY, ParentEntity(canvas), RectTransform::default(), UiImage::default(),
        UiMask::default(), UiShadow::default(), UiOutline::default(), CanvasGroup::default(), UiSlider::default())).id();
    let scene = me_scene::capture_scene_document(world, "Sound");
    let entities = [canvas, host].map(|e| {
        let id = me_scene::scene_record_id(world, e).unwrap();
        scene.entities.iter().find(|record| record.stable_id == id).unwrap().clone()
    });
    let prefab = PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Sound".into(), entities: entities.to_vec() };
    let source = PrefabSourceRef { guid: Some(me_base::AssetGuid::from_hash(b"sound-ui")), path: "assets/Sound.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(world, &prefab, source, me_base::Vec3::ZERO).unwrap();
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
                let start = node(&tree, "UiImgDrawModePickBtn").computed_rect.x;
                for slider in ["CanvasGroupAlphaSlider", "UiMaskCutoffSlider", crate::inspector_image_fill_actions::SLIDER] {
                    if slider == crate::inspector_image_fill_actions::SLIDER && name != "Fill" { continue; }
                    let r = node(&tree, slider).computed_rect;
                    assert!((r.x - start).abs() <= 1.0 && r.width >= 20.0, "{width}px {slider} {r:?} expected x={start}");
                }
            }
            let [panel, input, button] = ["InspectorBody", field, &revert].map(|id| node(&tree, id).computed_rect);
            assert!(input.width >= 36.0 && button.width >= 18.0 && button.x >= panel.x && button.x + button.width <= panel.x + panel.width + 0.5,
                "{width}px {key} input {input:?} revert {button:?} panel {panel:?}");
            assert!(input.x + input.width <= button.x + 0.5 && (input.y + input.height * 0.5 - button.y - button.height * 0.5).abs() <= 1.0,
                "{width}px {key} {input:?} {button:?}");
            let cutoff = node(&tree, "UiMaskCutoff::Label");
            assert!(cutoff.computed_rect.width >= crate::kit::measure("Alpha Cutoff", 11.0, me_ui::FontKind::SansSemibold), "{width}px {:?}", cutoff.computed_rect);
            let show = node(&tree, "Chk_UiMaskShowGraphic_Row::lbl").computed_rect;
            assert!(show.width >= crate::kit::measure("Show Mask Graphic", 12.0, me_ui::FontKind::SansSemibold) + 2.0, "{width}px {show:?}");
            assert!((node(&tree, "CgeOffsetX").computed_rect.x - node(&tree, "CgeOffsetY").computed_rect.x).abs() < 0.5);
            if width == 200.0 {
                for id in ["UiMaskShowGraphic::Hint", "UiMaskCutoff::AlphaSource", "UiMaskUnboundSpriteCard::Message"] {
                    let first = node(&tree, id).computed_rect;
                    let next = node(&tree, &format!("{id}::line_1")).computed_rect;
                    assert!(next.y >= first.y + first.height - 0.1, "{id} {first:?} {next:?}");
                }
            }
            let image = editor.capture_tree(&tree, None, &output.join(format!("Prefab{name}-{width}.png"))).unwrap();
            image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
                .save(output.join(format!("Prefab{name}-{width}-panel.png"))).unwrap();
        }
    }
}

fn verify_canvas_roots(editor: &mut Verification, output: &std::path::Path, other: me_ecs::Entity, root: me_ecs::Entity) {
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
                let panel = node(&tree, "InspectorBody").computed_rect;
                let fields = ["CanvasRenderModePickBtn", "CanvasCameraPickBtn", "CanvasEdit_PlaneDistance", "CanvasPixelPerfectToggle",
                    "CanvasEdit_CanvasSortOrder", "CanvasSendNavToggle", "CanvasScaleModePickBtn", &field];
                let resolution = ["CanvasEdit_RefResX", "CanvasEdit_RefResY"];
                for id in fields.into_iter().chain(resolution.into_iter().filter(|_| !constant)) {
                    let r = node(&tree, id).computed_rect;
                    assert!(r.width >= 18.0 && r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{prefix} {width}px {id} {r:?}");
                }
                for id in ["CanvasPixelPerfectToggle_Row::lbl", "CanvasSendNavToggleRow::lbl", "CanvasCameraPickBtn::lbl", "CanvasScaleModePickBtn::lbl", &format!("{scale}Row::lbl")] {
                    let label = node(&tree, id);
                    let me_ui::WidgetKind::Label { text, font_size } = &label.kind else { panic!("missing label {id}") };
                    let needed = crate::kit::measure(text, *font_size, label.style.font);
                    assert!(label.computed_rect.width + 0.1 >= needed, "{prefix} {width}px {id} needs {needed}px, got {:?}", label.computed_rect);
                }
                if shared {
                    for id in ["CanvasPixelPerfectToggle::mixed", "CanvasSendNavToggle::mixed", "CanvasFirstSelected::value", "CanvasBindFirstFocusableBtn", "CanvasClearFirstSelectedBtn"] {
                        let r = node(&tree, id).computed_rect;
                        assert!(r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{width}px {id} {r:?}");
                    }
                } else {
                    let scaled = if constant { ["scale_mode", "scale_factor"] } else { ["reference_resolution", "match_width_or_height"] };
                    for key in ["render_mode", "plane_distance", "sorting_order", "pixel_perfect", "send_navigation_events"].into_iter().chain(scaled) {
                        let r = node(&tree, &format!("RevertField_ui_canvas.{key}")).computed_rect;
                        assert!(r.width >= 18.0 && r.x + r.width <= panel.x + panel.width + 0.5, "{width}px {key} {r:?}");
                    }
                }
                let image = editor.capture_tree(&tree, None, &output.join(format!("{prefix}{part}-{width}.png"))).unwrap();
                image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
                    .save(output.join(format!("{prefix}{part}-{width}-panel.png"))).unwrap();
            }
        }
    }
}

fn verify_animator(editor: &mut Verification, actor: me_ecs::Entity, output: &std::path::Path) {
    use super::auto_layout::{undo, redo};
    use me_anim::{AnimatorController, AnimatorParamValue as Param};
    inspector_width(editor, 320.0);
    editor.state.select_entity(Some(actor), &editor.app);
    click(editor, "Slider_CtrlFloat_0_Val");
    editor.controls.handle_ime_commit("1.5", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    click(editor, "CtrlBool_1");
    let ctrl = |editor: &Verification| editor.app.world.get::<AnimatorController>(actor).unwrap().clone();
    assert_eq!(ctrl(editor).current_state, "Run");
    click(editor, "CtrlOpenGraph");
    let tree = editor.tree();
    assert_eq!(editor.state.tools.anim_selected, crate::tool_state::AnimatorSelection::State(2));
    assert!(node(&tree, "AnimatorBody").computed_rect.width >= 520.0);
    editor.capture_tree(&tree, None, &output.join("AnimatorGraph.png")).unwrap();
    let before = ctrl(editor);
    for (id, text) in [("Input_AnimGraphStateName", "冲刺"), ("Input_AnimGraphName_0", "移动速度"), ("Input_AnimGraphSpeed", "1.375")] {
        click(editor, id);
        editor.controls.handle_ime_commit(text, &mut editor.state);
        key(editor, KeyCode::Enter, ModifiersState::empty());
    }
    let edited = ctrl(editor);
    assert_eq!(edited.current_state, "冲刺");
    assert_eq!(edited.transitions[2].to_state, "冲刺");
    assert_eq!(edited.transitions[0].condition.as_ref().unwrap().param, "移动速度");
    assert_eq!(edited.states[2].speed, 1.375);
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("AnimatorRename.png")).unwrap();
    for _ in 0..3 { undo(editor); }
    assert_eq!(ctrl(editor), before);
    click(editor, "AnimTrans_0");
    click(editor, "Input_AnimGraphThreshold");
    editor.controls.handle_ime_commit("0.125", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(ctrl(editor).transitions[0].condition.as_ref().unwrap().threshold, 0.125);
    click(editor, "AnimTransExitToggle");
    click(editor, "Input_AnimGraphExit");
    editor.controls.handle_ime_commit("2.5", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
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
    assert_eq!(ctrl(editor).current_state, "Jump");
    assert_eq!(ctrl(editor).parameters[2].value, Param::Trigger(false));
    undo(editor);
    assert_eq!(ctrl(editor).current_state, "Run");
    for _ in 0..3 { undo(editor); }
    assert_eq!(ctrl(editor), AnimatorController::default_locomotion());
    inspector_width(editor, 440.0);
    println!("Animator: numeric, toggle, live state, graph edit, trigger consumption and shared undo/redo verified");
}

fn texture_roundtrip(mut editor: Verification, output: &std::path::Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi};
    use me_asset::{AssetMeta, ImporterKind};
    use me_render::MeshRenderer;
    let project = output.canonicalize().unwrap().join("texture-project");
    let source = project.join("assets/Stone/Surface.png");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 160, 224, 255])).save(&source).unwrap();
    AssetMeta::for_path("assets/Stone/Surface.png", ImporterKind::TextureColor).write(&source).unwrap();
    editor.state.project_root = project.clone();
    editor.state.open_project_assets_dir(project.join("assets"));
    let entity = editor.state.selected.unwrap();
    save_texture_scene(&mut editor, &project, "Control.mscene.ron");
    for map in MaterialMap::ALL {
        click(&mut editor, map.button());
        editor.controls.handle_ime_commit("stone surface", &mut editor.state);
        if map == MaterialMap::Base { editor.capture(&output.join("TexturePicker.png")).unwrap(); }
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        assert!(!crate::inspector_2d::sprite_browser::active(&editor.state), "{} picker still open after Enter", map.button());
        assert!(map.layer(editor.app.world.get::<MeshRenderer>(entity).unwrap()) > 0, "{} did not apply the texture", map.button());
    }
    let assigned = *editor.app.world.get::<MeshRenderer>(entity).unwrap();
    let assigned_maps = editor.app.world.get::<me_scene::MaterialMaps>(entity).unwrap().clone();
    let guid = AssetMeta::read(&source, "", ImporterKind::TextureColor).unwrap().guid;
    for map in MaterialMap::ALL {
        let texture = assigned_maps.get_map(map).unwrap();
        assert_eq!(texture.path, "assets/Stone/Surface.png");
        assert_eq!(texture.guid, Some(guid));
    }
    let scenes = ["Material.mscene.ron", "Material.mscene.bin"];
    for name in scenes { save_texture_scene(&mut editor, &project, name); }
    click(&mut editor, "SaveMatAssetBtn");
    let mat = editor.state.selected_asset.clone().unwrap();
    assert!(AssetMeta::sidecar_path(&mat).is_file());
    let cube = editor.entity("AccentCube");
    let twins = [cube, entity];
    editor.state.select_entities(crate::selection::Selection::group(twins.to_vec()), &editor.app);
    for map in MaterialMap::ALL {
        click(&mut editor, map.button());
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
    }
    let meshes = |editor: &Verification| twins.map(|e| *editor.app.world.get::<MeshRenderer>(e).unwrap());
    let maps = |editor: &Verification| twins.map(|e| editor.app.world.get::<me_scene::MaterialMaps>(e).cloned().unwrap_or_default());
    let before = meshes(&editor);
    let cleared = maps(&editor);
    assert!(cleared.iter().all(|m| *m == me_scene::MaterialMaps::default()));
    click(&mut editor, "MaterialPickBtn");
    editor.controls.handle_ime_commit("materials herosphere", &mut editor.state);
    key(&mut editor, KeyCode::Enter, ModifiersState::empty());
    // The picker and material importer can allocate different GPU layers for the same asset.
    let applied = meshes(&editor);
    let layers = |mesh: &MeshRenderer| MaterialMap::ALL.map(|map| map.layer(mesh));
    assert_eq!(layers(&applied[0]), layers(&applied[1]));
    for ((mesh, original), refs) in applied.into_iter().zip(before).zip(maps(&editor)) {
        assert_eq!(mesh.mesh_id, original.mesh_id);
        assert!(layers(&mesh).into_iter().all(|layer| layer > 0));
        assert_eq!(refs, assigned_maps);
    }
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(meshes(&editor), before);
    assert_eq!(maps(&editor), cleared);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(meshes(&editor), applied);
    assert_eq!(maps(&editor), [assigned_maps.clone(), assigned_maps]);
    let shared = ["Shared.mscene.ron", "Shared.mscene.bin"];
    for name in shared { save_texture_scene(&mut editor, &project, name); }
    let gpu = editor.gpu.clone();
    let dimensions = editor.dimensions;
    drop(editor);

    let moved = source.with_file_name("Moved.png");
    std::fs::rename(&source, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&source).unwrap();
    AssetMeta::for_path("assets/Decoy.png", ImporterKind::TextureColor).write(&source).unwrap();
    for name in scenes.into_iter().chain(shared) { reopen_texture_scene(Verification::with_gpu(&project, dimensions, gpu.clone()), &project, name, output); }
    let mut reopened = Verification::with_gpu(&project, dimensions, gpu);
    let target = reopened.entity("HeroSphere");
    reopened.state.select_entity(Some(target), &reopened.app);
    reopened.state.show_material_preview = false;
    reopened.app.world.entity_mut(target).insert(MeshRenderer::default());
    let renderer = &mut reopened.compositor.scene_renderer;
    assert_ne!(renderer.upload_albedo_rgba(1, 1, &[255; 4]), 0);
    click(&mut reopened, "MaterialPickBtn");
    reopened.controls.handle_ime_commit("materials herosphere", &mut reopened.state);
    reopened.capture(&output.join("MaterialPicker.png")).unwrap();
    key(&mut reopened, KeyCode::Enter, ModifiersState::empty());
    let loaded = *reopened.app.world.get::<MeshRenderer>(target).unwrap();
    assert_ne!(assigned.albedo_tex, loaded.albedo_tex);
    for map in MaterialMap::ALL {
        assert!(map.layer(&loaded) > 0);
        assert_eq!(reopened.app.world.get::<me_scene::MaterialMaps>(target).unwrap().get_map(map).unwrap().path, "assets/Stone/Moved.png");
    }
    assert_eq!(reopened.app.world.get::<me_scene::MaterialMaps>(target).unwrap().base.as_ref().unwrap().guid, AssetMeta::read(&moved, "", ImporterKind::TextureColor).ok().map(|meta| meta.guid));
    assert_eq!(loaded.base_color, assigned.base_color);
    reopened.state.undo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&MeshRenderer::default()));
    reopened.state.redo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&loaded));
    verify_material_drops(&mut reopened, &mat, &source, output);
    verify_material_asset(&mut reopened, &mat, &source, output);
}

fn save_texture_scene(editor: &mut Verification, project: &std::path::Path, name: &str) {
    let path = project.join("assets/scenes").join(name);
    editor.state.active_scene_name = name.into();
    editor.state.active_scene_path = Some(path.clone());
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty && path.is_file() && me_asset::AssetMeta::sidecar_path(&path).is_file());
}

fn reopen_texture_scene(mut editor: Verification, project: &std::path::Path, name: &str, output: &std::path::Path) {
    use me_scene::{MaterialMap, MaterialMaps};
    use me_render::MeshRenderer;
    let scene = project.join("assets/scenes").join(name);
    let renderer = &mut editor.compositor.scene_renderer;
    for upload in [me_render::SceneRenderer::upload_albedo_rgba, me_render::SceneRenderer::upload_normal_rgba,
        me_render::SceneRenderer::upload_orm_rgba, me_render::SceneRenderer::upload_emissive_rgba] {
        assert_eq!(upload(renderer, 1, 1, &[255; 4]), 1);
    }
    editor.state.try_load_mscene_path_into_viewport(&scene, &mut editor.app, Some(renderer)).unwrap();
    let entity = editor.entity("HeroSphere");
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.show_material_preview = false;
    let layers = |editor: &Verification, entity| {
        let mesh = editor.app.world.get::<MeshRenderer>(entity).unwrap();
        MaterialMap::ALL.map(|map| map.layer(mesh))
    };
    let maps = editor.app.world.get::<MaterialMaps>(entity).unwrap().clone();
    for map in MaterialMap::ALL {
        let authored = maps.get_map(map).unwrap();
        assert_eq!(authored.path, "assets/Stone/Surface.png");
        assert_eq!(editor.state.project_textures.resolved(authored).path, "assets/Stone/Moved.png");
    }
    assert_eq!(layers(&editor, entity), [2; 4]);
    assert!(!editor.state.scene_dirty);
    assert!(!editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
    if name.starts_with("Shared.") {
        let cube = editor.entity("AccentCube");
        assert_eq!(layers(&editor, cube), [2; 4]);
        assert_eq!(editor.app.world.get::<MaterialMaps>(cube), Some(&maps));
        editor.state.select_entities(crate::selection::Selection::group(vec![cube, entity]), &editor.app);
        let tree = reveal(&mut editor, "Scrub_UvOff_Y");
        editor.capture_tree(&tree, None, &output.join(format!("Restored-{name}.png"))).unwrap();
        println!("{name}: two meshes share all four moved texture references after reopen");
        return;
    }
    if name.ends_with(".ron") {
        let tree = reveal(&mut editor, "EmissionTexPickBtn");
        editor.capture_tree(&tree, None, &output.join("SceneRestored.png")).unwrap();
        let duplicate = project.join("assets/Stone/Duplicate.png");
        let moved = project.join("assets/Stone/Moved.png");
        std::fs::copy(&moved, &duplicate).unwrap();
        let sidecar = me_asset::AssetMeta::sidecar_path;
        std::fs::copy(sidecar(&moved), sidecar(&duplicate)).unwrap();
        editor.state.refresh_assets();
        let (changed, warnings) = editor.state.project_textures.sync(&mut editor.app.world, project, &mut editor.compositor.scene_renderer);
        assert!(changed && warnings.len() == 1, "{warnings:?}");
        for warning in warnings { editor.state.log("WARN", warning); }
        assert_eq!(layers(&editor, entity), [0; 4]);
        assert_eq!(editor.app.world.get::<MaterialMaps>(entity), Some(&maps));
        let (changed, warnings) = editor.state.project_textures.sync(&mut editor.app.world, project, &mut editor.compositor.scene_renderer);
        assert!(!changed && warnings.is_empty());
        let tree = reveal(&mut editor, "EmissionTexPickBtn");
        editor.capture_tree(&tree, None, &output.join("SceneMissing.png")).unwrap();
        std::fs::remove_file(sidecar(&duplicate)).unwrap();
        std::fs::remove_file(duplicate).unwrap();
        editor.state.refresh_assets();
        assert!(editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
        assert_eq!(layers(&editor, entity), [2; 4]);
        let renamed = moved.with_file_name("AfterReset.png");
        std::fs::rename(&moved, &renamed).unwrap();
        std::fs::rename(sidecar(&moved), sidecar(&renamed)).unwrap();
        editor.compositor.scene_renderer.clear_custom_assets();
        assert!(editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
        assert_eq!(layers(&editor, entity), [1; 4]);
        let base = maps.get_map(MaterialMap::Base).unwrap();
        assert_eq!(editor.state.project_textures.resolved(base).path, "assets/Stone/AfterReset.png");
        assert!(editor.state.project_textures.load(project, base.clone(), MaterialMap::Base, None).is_err());
        std::fs::rename(&renamed, &moved).unwrap();
        std::fs::rename(sidecar(&renamed), sidecar(&moved)).unwrap();
    } else {
        editor.state.enter_play_mode(&mut editor.app);
        assert!(editor.state.is_playing);
        editor.state.exit_play_mode(&mut editor.app);
        let restored = editor.entity("HeroSphere");
        editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer);
        assert_eq!(editor.app.world.get::<MaterialMaps>(restored), Some(&maps));
        assert_eq!(layers(&editor, restored), [2; 4]);
    }
    println!("{name}: all four moved maps resolved in fresh renderer, no material asset opened");
}

fn project_item(editor: &mut Verification, path: &std::path::Path) -> [f32; 2] {
    editor.state.open_folder(path.parent().unwrap().into());
    let index = editor.state.project_items().iter().position(|a| a.path == path).unwrap();
    let id = format!("ProjItem_{index}");
    let tree = editor.tree();
    let [x, y] = super::auto_layout::center(node(&tree, &id).computed_rect);
    assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
    [x, y]
}

fn verify_material_drops(editor: &mut Verification, mat: &std::path::Path, source: &std::path::Path, output: &std::path::Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi};
    use me_scene::MaterialMaps;
    use me_render::MeshRenderer;
    use winit::event::ElementState::{Pressed, Released};
    use super::auto_layout::center;

    let e = editor.entity("HeroSphere");
    let original = editor.app.world.get::<MaterialMaps>(e).unwrap().clone();
    for (path, id) in MaterialMap::ALL.map(|map| (source, map.button())).into_iter().chain([(mat, "MaterialPickBtn")]) {
        let start = project_item(editor, path);
        let target = center(node(&reveal(editor, id), id).computed_rect);
        editor.pointer(start, Pressed);
        editor.move_cursor(target);
        let tree = editor.tree();
        let field = node(&tree, id);
        assert_eq!(field.style.border_width, 2.0, "{id}");
        assert_eq!(field.style.border_color, crate::theme_ext::pk::OK);
        if id == MaterialMap::Base.button() { editor.capture_tree(&tree, None, &output.join("TextureDrag.png")).unwrap(); }
        editor.pointer(target, Released);
        assert!(editor.state.material_drag.is_none());
        let maps = editor.app.world.get::<MaterialMaps>(e).unwrap();
        if let Some(map) = MaterialMap::ALL.into_iter().find(|map| map.button() == id) {
            assert_eq!(maps.get_map(map).unwrap().path, "assets/Stone/Surface.png");
            assert_ne!(maps.get_map(map).unwrap().guid, original.get_map(map).unwrap().guid);
        } else {
            assert_eq!(maps, &original);
            editor.state.undo(&mut editor.app).unwrap();
            let changed = editor.app.world.get::<MaterialMaps>(e).unwrap();
            assert!(MaterialMap::ALL.into_iter().all(|map| changed.get_map(map).unwrap().path == "assets/Stone/Surface.png"));
            editor.state.redo(&mut editor.app).unwrap();
        }
    }

    let cube = editor.entity("AccentCube");
    let before = *editor.app.world.get::<MeshRenderer>(cube).unwrap();
    let tree = editor.tree();
    let row = center(node(&tree, &format!("EntityRow_{}", cube.to_bits())).computed_rect);
    let viewport = node(&tree, "scene_view").computed_rect;
    let position = editor.app.world.get::<me_ecs::WorldTransform>(cube).unwrap().translation();
    let camera = editor.state.build_scene_camera(viewport.width / viewport.height);
    let clip = camera.proj * camera.view * position.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let projected = [viewport.x + (1.0 + ndc.x) * viewport.width * 0.5, viewport.y + (1.0 - ndc.y) * viewport.height * 0.5];
    for target in [row, projected] {
        let start = project_item(editor, mat);
        editor.pointer(start, Pressed);
        editor.pointer(target, Released);
        assert_eq!(editor.state.selected, Some(e));
        assert_eq!(editor.app.world.get::<MaterialMaps>(cube), Some(&original), "drop at {target:?}, {}", editor.state.status_message);
        assert_eq!(editor.app.world.get::<MeshRenderer>(cube).unwrap().mesh_id, before.mesh_id);
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
        assert!(editor.app.world.get::<MaterialMaps>(cube).is_none());
    }
    editor.state.locked_entities.insert(cube.to_bits());
    let start = project_item(editor, mat);
    editor.pointer(start, Pressed);
    editor.pointer(row, Released);
    editor.state.locked_entities.remove(&cube.to_bits());
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    editor.state.select_entity(Some(cube), &editor.app);
    let start = project_item(editor, mat);
    editor.click_position(start);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(mat));
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    editor.click_position(start);
    assert_eq!(editor.app.world.get::<MaterialMaps>(cube), Some(&original));
    println!("Project input: click, double-click, 4 texture fields, Element 0, Hierarchy and Scene mesh drop, undo and redo verified");
}

fn verify_material_asset(editor: &mut Verification, mat: &std::path::Path, source: &std::path::Path, output: &std::path::Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi, material_inspector as asset};
    use me_render::MeshRenderer;
    use super::auto_layout::{center, undo, redo};
    use winit::event::ElementState::{Pressed, Released};

    let cube = editor.entity("AccentCube");
    let before = *editor.app.world.get::<MeshRenderer>(cube).unwrap();
    let original = std::fs::read(mat).unwrap();
    assert_eq!(asset::path(&editor.state), Some(mat));
    let sync = |editor: &mut Verification| {
        editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer);
        asset::preview(&editor.state).unwrap()
    };
    let initial = sync(editor);
    assert_eq!(initial.albedo_tex, before.albedo_tex);
    assert_ne!(initial.albedo_tex, 0);
    click(editor, "MatDoubleSidedToggle");
    assert_ne!(sync(editor).double_sided, initial.double_sided);
    let start = project_item(editor, source);
    let id = MaterialMap::Base.button();
    let point = center(node(&reveal(editor, id), id).computed_rect);
    editor.pointer(start, Pressed);
    editor.move_cursor(point);
    editor.pointer(point, Released);
    let changed = sync(editor);
    assert_ne!(changed.albedo_tex, 0);
    assert_ne!(changed.albedo_tex, initial.albedo_tex);
    undo(editor);
    assert_eq!(sync(editor).albedo_tex, initial.albedo_tex);
    redo(editor);
    assert_eq!(sync(editor), changed);
    assert_eq!(std::fs::read(mat).unwrap(), original);
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    editor.state.show_material_preview = true;
    editor.state.preview_mode = crate::state::PreviewMode::Material;
    editor.state.insp_scroll = 0.0;
    editor.capture(&output.join("MaterialAsset.png")).unwrap();
    for width in [200.0, 320.0, 440.0] {
        inspector_width(editor, width);
        let tree = editor.tree();
        let panel = node(&tree, "InspectorOuter").computed_rect;
        let footer = node(&tree, "PreviewFooter").computed_rect;
        assert!(footer.y + footer.height <= panel.y + panel.height + 0.5, "{footer:?} in {panel:?}");
        for id in ["PreviewMode_Mesh", "PreviewMode_Mat", "PrevShade_Lit", "PrevShade_Wire", "PrevShade_Norm", "PrevResetOrbitBtn"] {
            let r = node(&tree, id).computed_rect;
            assert!(r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{id}: {r:?}");
            let [x, y] = center(r);
            assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        }
        for id in ["MaterialAssetApply", "MaterialAssetRevert", "MaterialAssetUse", "MaterialAssetSaveAs", "Slider_Metallic_Val", "AlbedoTexPickBtn"] {
            let r = node(&tree, id).computed_rect;
            assert!(r.width >= 40.0 && r.x >= panel.x && r.x + r.width <= panel.x + panel.width + 0.5, "{id}: {r:?}");
        }
        let image = editor.capture_tree(&tree, None, &output.join(format!("MaterialAsset-{width}.png"))).unwrap();
        image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
            .save(output.join(format!("MaterialAsset-{width}-panel.png"))).unwrap();
    }
    click(editor, "MaterialAssetApply");
    assert_ne!(std::fs::read(mat).unwrap(), original, "{}", editor.state.status_message);
    click(editor, "MatDoubleSidedToggle");
    click(editor, "MaterialAssetRevert");
    assert_eq!(sync(editor), changed);
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    click(editor, "MaterialAssetUse");
    let mesh = editor.app.world.get::<MeshRenderer>(cube).unwrap();
    assert_eq!((mesh.mesh_id, mesh.double_sided, mesh.albedo_tex), (before.mesh_id, changed.double_sided, changed.albedo_tex));
    undo(editor);
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    println!("Project material: isolated draft and preview, drop, undo, redo, apply, reload, copy and scene undo verified");
}

fn verify_timeline(editor: &mut Verification, mesh: me_ecs::Entity, output: &std::path::Path) {
    use crate::timeline_panel::preview;
    use me_anim::TimelinePlayer;
    use me_base::{Quat, Vec3};
    use me_ecs::LocalTransform;
    use super::auto_layout::undo;
    let previous = editor.app.world.entity_mut(mesh).take::<TimelinePlayer>();
    let before = *editor.app.world.get::<LocalTransform>(mesh).unwrap();
    let clip = TimelinePlayer {
        duration: 4.0, time: 1.0, looping: true,
        translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::new(-1.25, 0.75, 0.0)), (2.5, Vec3::new(1.5, 1.25, -0.25)), (4.0, Vec3::ZERO)],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (2.0, Quat::from_rotation_y(1.0)), (4.0, Quat::IDENTITY)],
        scale_keys: vec![(0.0, Vec3::ONE), (2.0, Vec3::splat(1.25)), (4.0, Vec3::ONE)], ..Default::default()
    };
    editor.app.world.entity_mut(mesh).insert(clip.clone());
    editor.state.select_entity(Some(mesh), &editor.app);
    click(editor, "TlOpenWindow");
    let tabs = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.78,
        first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.59, first: tabs("scene_view"), second: tabs("timeline") }),
        second: tabs("inspector") };
    editor.state.insp_scroll = 0.0;
    click(editor, "TlExpandPosBtn");
    click(editor, "TlKey_0_1");
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("Dopesheet.png")).unwrap();
    click(editor, "TlTransportPlay");
    preview::advance(&mut editor.state, &editor.app, 0.875);
    click(editor, "TlView_Curves");
    assert!(preview::current(&editor.state).unwrap().running);
    let tree = editor.tree();
    let image = editor.capture_tree(&tree, None, &output.join("TimelineCurves.png")).unwrap();
    let lane = find_named_rect(&tree, "TlLane_0").unwrap();
    let plot = image::imageops::crop_imm(&image, lane.x as u32, lane.y as u32, lane.width as u32, lane.height as u32).to_image();
    for axis in 0..3 {
        let columns = (0..plot.width()).filter(|&x| (0..plot.height()).any(|y| {
            let p = plot.get_pixel(x, y);
            p[axis] > p[(axis + 1) % 3].max(p[(axis + 2) % 3]).saturating_add(45)
        })).count();
        assert!(columns as f32 > lane.width * 0.5, "Missing curve {axis}: only {columns} visible columns");
    }
    let wide = editor.state.dock.main.clone();
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.20,
        first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.72, first: tabs("scene_view"), second: tabs("timeline") }),
        second: tabs("inspector") };
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("TimelineCompact.png")).unwrap();
    editor.state.dock.main = wide;
    click(editor, "TlTransportPlay");
    assert_eq!(preview::current(&editor.state).unwrap().time, 1.875);
    assert_eq!(editor.app.world.get::<LocalTransform>(mesh), Some(&before));
    assert_eq!(editor.app.world.get::<TimelinePlayer>(mesh), Some(&clip));
    click(editor, "TlAddKeyBtn");
    assert_eq!(editor.app.world.get::<TimelinePlayer>(mesh).unwrap().translation_keys[2].0, 1.875);
    undo(editor);
    assert_eq!(editor.app.world.get::<TimelinePlayer>(mesh), Some(&clip));
    assert_eq!(editor.app.world.get::<LocalTransform>(mesh), Some(&before));
    editor.app.world.entity_mut(mesh).remove::<TimelinePlayer>();
    if let Some(old) = previous { editor.app.world.entity_mut(mesh).insert(old); }
    inspector_width(editor, 440.0);
    println!("Timeline: isolated GPU transport, curve and dopesheet view, key at preview position and pose undo verified");
}
