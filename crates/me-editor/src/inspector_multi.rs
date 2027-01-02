//! Components common to all inspected GameObjects. Each field has a selection-aware action.
use super::*;
use crate::inspector_2d::inspector_ui_mask_actions as mask;
use crate::{insp_widgets::property_rows, inspector_actions::{fields, multi_components as components}, state::{ColorTarget, CompKind as Kind}};

#[path = "inspector_multi_physics.rs"]
mod physics_form;
#[path = "inspector_multi_canvas.rs"]
mod canvas_form;
#[path = "inspector_multi_standard.rs"]
mod standard_form;
#[path = "inspector_multi_controls.rs"]
mod control_form;

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, width: f32) {
    crate::inspector_2d::selection::build_rect(tree, app, state, content);
    crate::canvas_binding_ui::selection::build(tree, app, state, content);
    crate::canvas_layout_ui::build_shared(tree, app, state, content, state.inspected_entities());
    crate::inspector_graphic_effects::build_shared(tree, app, state, content, state.inspected_entities());
    let folded = |id| state.canvas_fields_folded.contains(id);
    let targets = state.inspected_entities();
    let decal_fold = crate::inspector_decal::FOLD;
    for (kind, fold, menu, closed, icon, tint) in [
        (Kind::Sprite, "Fold_Sprite", "CompMenu_Sprite", folded("Fold_Sprite"), ic::IMAGE, pk::IC_IMAGE),
        (Kind::UiImage, "Fold_UiImage", "CompMenu_UiImage", folded("Fold_UiImage"), ic::IMAGE, pk::IC_UI_WIDGET),
        (Kind::UiRawImage, "Fold_UiRawImage", "CompMenu_UiRawImage", folded("Fold_UiRawImage"), ic::IMAGE, pk::IC_UI_WIDGET),
        (Kind::UiText, "Fold_UiText", "CompMenu_UiText", folded("Fold_UiText"), ic::FILE_TEXT, pk::IC_UI_WIDGET),
        (Kind::UiButton, "Fold_UiButton", "CompMenu_UiButton", folded("Fold_UiButton"), ic::MOUSE_POINTER_2, pk::PINK),
        (Kind::CanvasGroup, "Fold_CanvasGroup", "CompMenu_CanvasGroup", folded("Fold_CanvasGroup"), ic::LAYERS, pk::IC_UI_WIDGET),
        (Kind::UiMask, mask::FOLD, mask::MENU, folded(mask::FOLD), mask::SCAN, pk::INFO),
        (Kind::MeshFilter, "Fold_MeshFilter", "CompMenu_MeshFilter", state.fold_mesh_filter, ic::HEXAGON, pk::IC_MESH),
        (Kind::MeshRenderer, "Fold_Mesh", "CompMenu_MeshRenderer", state.fold_mesh, ic::LAYERS, pk::IC_MODEL),
        (Kind::Decal, decal_fold, "", folded(decal_fold), ic::LAYERS, pk::IC_IMAGE),
        (Kind::Material, "Fold_Material", "CompMenu_Material", state.fold_material, ic::CIRCLE, pk::PINK),
        (Kind::DirectionalLight, "Fold_DirLight", "CompMenu_DirLight", state.fold_directional_light, ic::SUN, pk::IC_LIGHT),
        (Kind::PointLight, "Fold_PointLight", "CompMenu_PointLight", state.fold_point_light, ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::SpotLight, "Fold_SpotLight", "CompMenu_SpotLight", state.fold_light, ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::Light2D, "Fold_Light2D", "", folded("Fold_Light2D"), ic::SUN, pk::IC_LIGHT),
        (Kind::Camera, "Fold_Camera", "CompMenu_Camera", state.fold_camera, ic::VIDEO, pk::IC_CAMERA),
        (Kind::RigidBody, "Fold_RigidBody", "CompMenu_RigidBody", state.fold_rigidbody, ic::BOX, pk::IC_PHYSICS),
        (Kind::Collider, "Fold_Collider", "CompMenu_Collider", state.fold_collider, ic::HEXAGON, pk::IC_PHYSICS),
        (Kind::RigidBody2D, "P2FoldBody", "P2BodyMenu", folded("P2FoldBody"), ic::SQUARE, pk::IC_PHYSICS),
        (Kind::Collider2D, "P2FoldCollider", "P2ColliderMenu", folded("P2FoldCollider"), ic::CIRCLE, pk::IC_PHYSICS),
        (Kind::Timeline, "Fold_Timeline", "CompMenu_Timeline", state.fold_timeline, ic::ACTIVITY, pk::IC_ANIM),
        (Kind::Animator, "Fold_Animator", "CompMenu_Animator", state.fold_animator, ic::GIT_BRANCH, pk::IC_ANIM),
        (Kind::AudioSource, "Fold_Audio", "CompMenu_AudioSrc", state.fold_audio, ic::MUSIC, pk::IC_AUDIO),
        (Kind::AudioListener, "Fold_AudioLst", "CompMenu_AudioLst", state.audio.fold_listener, ic::BELL, pk::IC_AUDIO),
    ].into_iter().chain(crate::inspector_standard_control_actions::Kind::ALL.map(|control| {
        let (fold, _, _, menu) = control.header();
        (Kind::Standard(control), fold, menu, folded(fold), control.icon(), pk::IC_CANVAS)
    })).chain(crate::inspector_canvas_control_actions::Control::ALL.map(|control| {
        let fold = control.fold_id();
        (Kind::CanvasControl(control), fold, control.menu_id(), folded(fold), control.icon(), pk::IC_CANVAS)
    })) {
        if !targets.iter().all(|&e| components::exists(app, e, kind)) { continue; }
        if matches!(kind, Kind::Standard(_) | Kind::CanvasControl(_)) {
            crate::inspector_actions::components::mark_header(tree, content, kind, targets);
        }
        let label = if width < 240.0 && kind == Kind::Animator { "Animator" } else { kind.label() };
        let enabled = targets.iter().all(|&e| components::editable(state, e, kind));
        let mut flags = components::FLAGS.iter().filter(|flag| flag.kind == kind).peekable();
        if let Some(flag) = flags.next_if(|flag| flag.id.ends_with("Enabled") || matches!(flag.id, "MrEnabledToggle" | "SpriteEnableToggle" | "SpotEnabledToggle")) {
            let value = header::common(state, app, flag.read).flatten();
            let cb = crate::insp_widgets::component_header_checkable(tree, state, content, fold, flag.id, value, Some((icon, tint)), label, !closed, menu);
            if !enabled { crate::insp_widgets::disable_checkbox(tree, cb); }
        } else if kind == Kind::Light2D {
            let value = header::common(state, app, |a, e| a.world.get::<me_render::Light2D>(e).map(|l| l.enabled)).flatten();
            let cb = crate::insp_widgets::component_header_checkable(tree, state, content, fold, "MultiLight2DEnabled", value, Some((icon, tint)), label, !closed, menu);
            if !enabled { crate::insp_widgets::disable_checkbox(tree, cb); }
        } else {
            component_header(tree, state, content, fold, Some((icon, tint)), label, !closed, Some((menu, ic::MORE_VERTICAL)));
        }
        if closed { continue; }
        let sec = section_body(tree, &format!("{fold}Body"));
        tree.add_child(content, sec);
        let form = Form { app, state, sec, enabled };
        if let Kind::Standard(control) = kind { form.standard(tree, control); continue; }
        if let Kind::CanvasControl(control) = kind { form.control(tree, control); continue; }
        if kind == Kind::CanvasGroup { form.slider(tree, "Slider_MultiGroupAlpha", "Alpha"); }
        let mut rotation = None;
        let column = flags.clone().filter(|f| !f.id.starts_with("MultiBodyLock")).map(|f| kit::measure(f.label, 12.0, FontKind::Sans).ceil() + 2.0).fold(0.0, f32::max);
        for flag in flags {
            let row = if flag.id.starts_with("MultiBodyLock") {
                let axes = *rotation.get_or_insert_with(|| property_rows(tree, sec, "MultiFreezeRotation", "Freeze Rotation", 116.0, 3.0).1);
                let axis = kit::text(tree, format!("{}::axis", flag.id), flag.label, 12.0, pk::TEXT, FontKind::Sans, Some(10.0));
                tree.add_child(axes, axis);
                axes
            } else { crate::insp_widgets::checkbox_property(tree, sec, &format!("{}Row", flag.id), flag.label, column) };
            let value = header::common(state, app, flag.read).flatten();
            let available = enabled && targets.iter().all(|&e| crate::inspector_actions::physics::enabled(app, e, kind, flag.id));
            let control = checkbox_value(tree, flag.id, value, available);
            tree.add_child(row, control);
        }
        if kind == Kind::UiMask { form.slider(tree, "Slider_MultiMaskCutoff", "Alpha Cutoff"); }
        form.properties(tree, kind);
    }
    crate::inspector_render_layers_3d::build_selection(tree, app, state, content);
    crate::inspector_components::physics_3d::advanced::build_controller(tree, app, state, content, width);
    crate::inspector_particle_3d::build_shared(tree, app, state, content, width);
    crate::inspector_lod_group::build_shared(tree, app, state, content, width);
    crate::inspector_tilemap::build_shared(tree, app, state, content, width);
    build_sorting_group_shared(tree, app, state, content);
    build_unsupported_shared(tree, app, state, content);
    super::script::build_shared(tree, app, state, content, width);
}

#[derive(Clone, Copy)]
struct Form<'a> {
    app: &'a App,
    state: &'a EditorState,
    sec: UiNodeId,
    enabled: bool,
}

impl Form<'_> {
    fn slider(&self, tree: &mut UiTree, id: &str, label: &str) {
        let value = fields::read(self.state, self.app, id);
        if !self.enabled {
            return summary(tree, self.sec, &format!("Readonly{id}"), label, value.map(crate::insp_widgets::fmt_num));
        }
        let limits = if id == "Slider_TlTime" { (0.0, fields::duration(self.state, self.app)) }
            else { fields::range(id).expect("Inspector slider binding") };
        crate::insp_widgets::selection_slider(tree, self.state, self.sec, id, label, value, limits);
    }

    fn picker(&self, tree: &mut UiTree, id: &str, label: &str, value: Option<&str>, menu: OpenMenu) {
        if !self.enabled { return summary(tree, self.sec, &format!("Readonly{id}"), label, value.map(str::to_owned)); }
        let minimum = if id.starts_with("List_InputOn") { 132.0 } else { 108.0 };
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, minimum, 4.0).1;
        let open = if id == "AudioOutputGroupPickBtn" { self.state.mixer_group_picker == self.state.active_inspected_entity() }
            else { self.state.open_menu == menu && (menu != OpenMenu::CanvasPicker || self.state.canvas_picker.as_deref() == Some(id)) };
        let control = picker_field(tree, self.state, id, None, value.unwrap_or("—"), open);
        if let Some(color) = crate::state::audio::overlay::drop_color(self.state, id) {
            let style = &mut tree.get_mut(control).unwrap().style;
            style.border_color = color;
            style.border_width = 2.0;
        }
        tree.add_child(row, control);
    }

    fn animation_picker(&self, tree: &mut UiTree, kind: Kind, id: &str, label: &str, value: Option<&str>) {
        let enabled = self.enabled && !self.state.is_playing && !self.state.is_paused;
        Self { enabled, ..*self }.picker(tree, id, label, value, OpenMenu::AnimationPick(kind));
    }

    fn texture(&self, tree: &mut UiTree, map: crate::asset_db::MaterialMap, label: &str) {
        use crate::asset_db::MaterialMapUi;
        let slot = header::common(self.state, self.app, |app, e| {
            let reference = app.world.get::<me_scene::MaterialMaps>(e).and_then(|m| m.get_map(map));
            (map.layer(app.world.get::<MeshRenderer>(e).unwrap()), reference.map(|r| self.state.project_textures.resolved(r)))
        });
        let value = slot.map(|(layer, reference)| crate::mesh_inspector::texture_value(self.state, map, layer, reference));
        self.picker(tree, map.button(), label, value.as_deref(), OpenMenu::TexturePick(map));
    }

    fn color(&self, tree: &mut UiTree, id: &str, label: &str, target: ColorTarget) {
        let value = header::common(self.state, self.app, |app, e| crate::color_picker::component_color(app, e, &target)).flatten();
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, 68.0, 4.0).1;
        let control = if let Some(rgba) = value { color_swatch_btn(tree, self.state, id, rgba) }
            else { picker_field(tree, self.state, id, None, "—", self.state.color_target.as_ref() == Some(&target) && self.state.open_menu == OpenMenu::ColorPicker) };
        if !self.enabled { crate::inspector_components::physics_3d::make_readonly(tree, control); }
        tree.add_child(row, control);
    }

    fn parameters(&self, tree: &mut UiTree) {
        use crate::{insp_widgets as ui, inspector_components::animator};
        use me_anim::{AnimatorController, AnimatorParamValue as Param};
        let Self { state, app, sec, enabled } = *self;
        let Some(ctrl) = state.active_inspected_entity().and_then(|e| app.world.get::<AnimatorController>(e)) else { return; };
        for i in 0..ctrl.parameters.len() {
            let Some((param, mixed)) = animator::shared(state, app, i) else { continue; };
            let label = &param.name;
            match param.value {
                Param::Float(value) if enabled => ui::selection_slider(tree, state, sec, &format!("Slider_CtrlFloat_{i}"), label, (!mixed).then_some(value), (0.0, 2.0)),
                Param::Int(value) if enabled => {
                    let row = property_rows(tree, sec, &format!("CtrlIntRow_{i}"), label, 96.0, 4.0).1;
                    let text = if mixed { "—".into() } else { value.to_string() };
                    if ui::number_text(tree, state, row, &format!("Scrub_CtrlInt_{i}_Val"), text, false, None) {
                        ui::property_message(tree, sec, &format!("CtrlIntError_{i}"), "Enter a 32-bit integer.", pk::ERR);
                    }
                }
                Param::Float(v) => summary(tree, sec, &format!("ReadonlyCtrlFloat_{i}"), label, (!mixed).then(|| ui::fmt_num(v))),
                Param::Int(v) => summary(tree, sec, &format!("ReadonlyCtrlInt_{i}"), label, (!mixed).then(|| v.to_string())),
                Param::Bool(v) => {
                    let row = property_rows(tree, sec, &format!("CtrlBoolRow_{i}"), label, 20.0, 4.0).1;
                    let toggle = checkbox_value(tree, &format!("CtrlBool_{i}"), (!mixed).then_some(v), enabled);
                    tree.add_child(row, toggle);
                }
                Param::Trigger(v) => {
                    let row = property_rows(tree, sec, &format!("CtrlTrigRow_{i}"), label, 96.0, 4.0).1;
                    let text = if mixed { "— Trigger" } else if v { "Reset" } else { "Trigger" };
                    let button = kit::text_btn(tree, state, &format!("CtrlTrig_{i}"), Some(ic::CIRCLE), text, false, 21.0, true, !mixed && v, pk::TEXT);
                    if !enabled { crate::inspector_components::physics_3d::make_readonly(tree, button); }
                    tree.add_child(row, button);
                }
            }
        }
    }

    fn properties(&self, tree: &mut UiTree, kind: Kind) {
        use me_render::{CameraClearFlags, CameraProjection};
        let Self { app, state, sec, .. } = *self;
        let slider = |tree: &mut UiTree, id, label| self.slider(tree, id, label);
        match kind {
            Kind::UiButton | Kind::UiImage | Kind::UiText | Kind::Sprite => self.canvas(tree, kind),
            Kind::UiRawImage => crate::inspector_raw_image::properties(tree, app, state, sec, self.enabled),
            Kind::MeshFilter => {
                let mesh = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().mesh_id).and_then(|id| resolve_mesh_meta(state, id).map(|meta| meta.name));
                if state.inspected_entities().iter().any(|&e| app.world.get::<me_render::SkinnedMesh3D>(e).is_some()) {
                    summary(tree, sec, "MultiMesh", "Mesh", mesh);
                } else { self.picker(tree, "InspMeshField", "Mesh", mesh.as_deref(), OpenMenu::MeshPick); }
            }
            Kind::MeshRenderer => {
                if self.enabled {
                    let mat_label = header::common(state, app, |a, e| {
                        a.world.get::<MeshRenderer>(e).map(|mr| crate::mesh_inspector::bound_material_label(a, e, mr))
                    }).flatten();
                    self.picker(tree, "MaterialPickBtn", "Element 0", mat_label.as_deref(), OpenMenu::MaterialPick);
                }
                let mode = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().cast_shadows);
                self.picker(tree, "ShadowModePickBtn", "Cast Shadows", mode.map(|v| v.label()), OpenMenu::ShadowModePick);
            }
            Kind::Decal => {
                use crate::inspector_decal::{albedo_text, channels};
                use me_render::{DecalBlendMode, DecalProjector};
                if self.enabled {
                    let row = property_rows(tree, sec, "MultiDecalSizeRow", "Box Size", 120.0, 4.0).1;
                    for (axis_lbl, id) in [("X", "Slider_MultiDecalSizeX_Val"), ("Y", "Slider_MultiDecalSizeY_Val"), ("Z", "Slider_MultiDecalSizeZ_Val")] {
                        let lbl = kit::text(tree, format!("{id}::axis"), axis_lbl, 11.0, pk::MUTED, FontKind::SansSemibold, Some(10.0));
                        tree.add_child(row, lbl);
                        let val = fields::read(state, app, id).map_or_else(|| "—".to_owned(), crate::insp_widgets::fmt_num);
                        crate::insp_widgets::number_text(tree, state, row, &format!("Scrub_{id}"), val, false, None);
                    }
                } else {
                    let size = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().size);
                    summary(tree, sec, "MultiDecalSize", "Box Size", size.map(crate::inspector_decal::size_text));
                }
                let albedo = header::common(state, app, |app, e| {
                    let decal = app.world.get::<DecalProjector>(e).unwrap();
                    albedo_text(&decal.albedo_path, decal.albedo_tex)
                });
                summary(tree, sec, "MultiDecalAlbedo", "Albedo", albedo);
                let normal = header::common(state, app, |app, e| {
                    let decal = app.world.get::<DecalProjector>(e).unwrap();
                    channels::map_text(&decal.normal_path, decal.normal_tex)
                });
                summary(tree, sec, "MultiDecalNormal", "Normal", normal);
                let orm = header::common(state, app, |app, e| {
                    let decal = app.world.get::<DecalProjector>(e).unwrap();
                    channels::map_text(&decal.orm_path, decal.orm_tex)
                });
                summary(tree, sec, "MultiDecalOrm", "ORM", orm);
                let blend = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().blend_mode);
                if self.enabled {
                    let blend_row = property_rows(tree, sec, "MultiDecalBlendModeRow", "Blend Mode", 132.0, 3.0).1;
                    for (id, label, mode) in [
                        ("MultiDecalBlendAlpha", "Alpha", DecalBlendMode::Alpha),
                        ("MultiDecalBlendMultiply", "Multiply", DecalBlendMode::Multiply),
                        ("MultiDecalBlendAdditive", "Additive", DecalBlendMode::Additive),
                    ] {
                        let btn = kit::text_btn(tree, state, id, None, label, false, 20.0, true, blend == Some(mode), pk::TEXT);
                        tree.add_child(blend_row, btn);
                    }
                } else {
                    summary(tree, sec, "MultiDecalBlendMode", "Blend Mode", blend.map(|m| channels::blend_mode_label(m).to_owned()));
                }
                let mask = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().channel_mask);
                summary(tree, sec, "MultiDecalChannels", "Channels", mask.map(channels::channel_mask_text));
                slider(tree, "Slider_MultiDecalOpacity", "Opacity");
                slider(tree, "Slider_MultiDecalFadeAngle", "Angle Fade");
                slider(tree, "Slider_MultiDecalNormalStrength", "Normal Strength");
                slider(tree, "Slider_MultiDecalRoughness", "Roughness");
                slider(tree, "Slider_MultiDecalMetallic", "Metallic");
                let order = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().sort_order);
                if self.enabled {
                    let row = property_rows(tree, sec, "MultiDecalOrderRow", "Sort Order", 80.0, 4.0).1;
                    let text = order.map_or_else(|| "—".to_owned(), |v| v.to_string());
                    crate::insp_widgets::number_text(tree, state, row, "Scrub_Slider_MultiDecalOrder_Val", text, false, None);
                } else {
                    summary(tree, sec, "MultiDecalOrder", "Sort Order", order.map(|value| value.to_string()));
                }
            }
            Kind::Material => {
                let shader = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().shading_model);
                self.picker(tree, "CycleShaderBtn", "Shader", shader.map(crate::mesh_inspector::shader_name), OpenMenu::ShaderPick);
                use crate::asset_db::MaterialMap;
                slider(tree, "Slider_AlphaCutoff", "Alpha Cutoff");
                self.texture(tree, MaterialMap::Base, "Base Map");
                self.color(tree, "OpenColor_Base", "Base Color", ColorTarget::BaseColor);
                slider(tree, "Slider_Metallic", "Metallic");
                slider(tree, "Slider_Roughness", "Roughness");
                self.texture(tree, MaterialMap::Orm, "ORM Map");
                self.texture(tree, MaterialMap::Normal, "Normal Map");
                slider(tree, "Slider_NormalScale", "Normal Scale");
                self.texture(tree, MaterialMap::Emission, "Emission Map");
                self.color(tree, "OpenColor_Emissive", "Emission", ColorTarget::Emissive);
                for (prefix, label) in [("UvTile", "UV Tiling"), ("UvOff", "UV Offset")] {
                    let values = ["X", "Y"].map(|axis| fields::read(state, app, &format!("{prefix}_{axis}")));
                    if self.enabled { crate::mesh_inspector::uv_pair_row(tree, state, sec, prefix, label, values); }
                    else {
                        let [x, y] = values.map(|v| v.map_or_else(|| "—".to_owned(), crate::insp_widgets::fmt_num));
                        summary(tree, sec, &format!("Readonly{prefix}"), label, Some(format!("X {x}  Y {y}")));
                    }
                }
            }
            Kind::Light2D => {
                let shadows = header::common(state, app, |a, e| a.world.get::<me_render::Light2D>(e).map(|l| l.shadows_enabled)).flatten();
                let srow = crate::insp_widgets::checkbox_property(tree, sec, "MultiLight2DShadowsRow", "Cast Shadows", 88.0);
                let scb = checkbox_value(tree, "MultiLight2DShadows", shadows, self.enabled);
                tree.add_child(srow, scb);
                slider(tree, "Slider_MultiLight2DIntensity", "Intensity");
                slider(tree, "Slider_MultiLight2DOuterRadius", "Outer Radius");
                slider(tree, "Slider_MultiLight2DRed", "Color R");
                slider(tree, "Slider_MultiLight2DGreen", "Color G");
                slider(tree, "Slider_MultiLight2DBlue", "Color B");
            }
            Kind::DirectionalLight | Kind::PointLight | Kind::SpotLight => {
                let (id, name, color, target, intensity) = match kind {
                    Kind::DirectionalLight => ("DirLightType", "Directional", "OpenColor_Directional", ColorTarget::DirectionalColor, "Slider_DirLightIntensity"),
                    Kind::PointLight => ("PointLightType", "Point", "OpenColor_Light", ColorTarget::LightColor(state.active_inspected_entity().unwrap(), crate::inspector_actions::light3d::LightKind::Point), "Slider_LightIntensity"),
                    _ => ("SpotLightType", "Spot", "OpenColor_Spot", ColorTarget::SpotColor, "Slider_SpotIntensity"),
                };
                if self.enabled { light_type(tree, state, sec, id, name, kind); }
                self.color(tree, color, "Color", target);
                slider(tree, intensity, "Intensity");
                if kind == Kind::PointLight { slider(tree, "Slider_LightRange", "Range"); }
                if kind == Kind::SpotLight {
                    for (id, label) in [("Slider_SpotRange", "Range"), ("Slider_SpotInnerAngle", "Inner Angle"), ("Slider_SpotOuterAngle", "Outer Angle"),
                        ("Slider_SpotShadowBias", "Shadow Bias"), ("Slider_SpotShadowNear", "Shadow Near")] { slider(tree, id, label); }
                }
            }
            Kind::Camera => {
                let proj = header::common(state, app, |a, e| a.world.get::<Camera3D>(e).unwrap().projection);
                let clear = header::common(state, app, |a, e| a.world.get::<Camera3D>(e).unwrap().clear_flags);
                self.picker(tree, "CamProjPickBtn", "Projection", proj.map(|v| if v == CameraProjection::Perspective { "Perspective" } else { "Orthographic" }), OpenMenu::CanvasPicker);
                self.picker(tree, "CamClearFlagsPickBtn", "Clear Flags", clear.map(|v| if v == CameraClearFlags::SolidColor { "Solid Color" } else { "Skybox" }), OpenMenu::CanvasPicker);
                self.color(tree, "OpenColor_Camera", "Background", ColorTarget::CameraClear(state.active_inspected_entity().unwrap()));
                match proj {
                    Some(CameraProjection::Orthographic) => slider(tree, "Slider_CamOrtho", "Size"),
                    Some(CameraProjection::Perspective) => slider(tree, "Slider_CamFov", "Field of View"),
                    None => {}
                }
                slider(tree, "Slider_CamNear", "Near Clip");
                slider(tree, "Slider_CamFar", "Far Clip");
            }
            Kind::RigidBody | Kind::Collider | Kind::RigidBody2D | Kind::Collider2D => self.physics(tree, kind),
            Kind::Timeline => {
                let shared = header::common(state, app, |a, e| a.world.get::<me_anim::TimelinePlayer>(e).unwrap());
                let counts = shared.map(|tl| format!("{}p · {}r · {}s", tl.translation_keys.len(), tl.rotation_keys.len(), tl.scale_keys.len()));
                self.animation_picker(tree, kind, "TimelinePickBtn", "Keyframes", counts.as_deref());
                slider(tree, "Slider_TlTime", "Playhead (s)");
                slider(tree, "Slider_TlDur", "Duration (s)");
            }
            Kind::AudioSource => {
                let clip = header::common(state, app, |a, e| crate::state::audio::production::clip_ref(a.world.get::<me_audio::AudioSource>(e).unwrap()));
                let name = clip.map(|c| match c {
                    me_audio::AudioClipRef::None => "None".into(),
                    me_audio::AudioClipRef::BuiltIn(name) => name,
                    me_audio::AudioClipRef::Asset { path, .. } => std::path::Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
                });
                self.picker(tree, "AudioClipPickBtn", "Audio Clip", name.as_deref(), OpenMenu::AudioClipPick);
                let output = header::common(state, app, |a, e| {
                    let source = a.world.get::<me_audio::AudioSource>(e).unwrap();
                    source.output_group.as_ref().map_or_else(|| source.bus.into(), |group| group.id)
                });
                let group = output.map(|id| state.mixer.group(id).map_or("Missing Group", |g| g.name.as_str()));
                self.picker(tree, "AudioOutputGroupPickBtn", "Output Group", group, OpenMenu::None);
                if self.enabled && state.mixer_group_picker == state.active_inspected_entity() {
                    let [left, _, right, _] = tree.get(sec).unwrap().style.padding_sides();
                    let width = crate::insp_widgets::inspector_available_width(tree, sec) - left - right;
                    crate::inspector_audio_routing::picker(tree, app, state, sec, width);
                }
                slider(tree, "Slider_MultiPriority", "Priority");
                slider(tree, "Slider_MultiVolume", "Volume");
                slider(tree, "Slider_MultiPitch", "Pitch");
                if fields::distances_enabled(state, app) {
                    slider(tree, "Slider_MultiMinDistance", "Min Distance");
                    slider(tree, "Slider_MultiMaxDistance", "Max Distance");
                }
            }
            Kind::Animator => {
                let shared = header::common(state, app, |a, e| a.world.get::<me_anim::AnimatorController>(e).unwrap());
                self.animation_picker(tree, kind, "AnimatorPickBtn", "Controller", shared.map(|c| if c.controller_name.is_empty() { "None" } else { c.controller_name.as_str() }));
                self.parameters(tree);
            }
            _ => {}
        }
    }
}

fn summary(tree: &mut UiTree, sec: UiNodeId, id: &str, label: &str, value: Option<String>) {
    let row = property_rows(tree, sec, &format!("{id}Row"), label, 70.0, 4.0).1;
    let text = kit::text_grow(tree, id, value.as_deref().unwrap_or("—"), 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(row, text);
}

fn build_sorting_group_shared(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId) {
    use me_render::{SortingGroup, SORTING_LAYERS_2D};
    let targets = state.inspected_entities();
    if targets.len() < 2 || !targets.iter().all(|&e| app.world.get::<SortingGroup>(e).is_some()) { return; }
    let fold = "Fold_SortingGroup";
    let closed = state.canvas_fields_folded.contains(fold);
    let enabled = !state.is_playing && targets.iter().all(|&e| !state.locked_entities.contains(&e.to_bits()));
    let active = header::common(state, app, |a, e| a.world.get::<SortingGroup>(e).map(|g| g.enabled)).flatten();
    let cb = crate::insp_widgets::component_header_checkable(tree, state, content, fold, "MultiSortingGroupEnabled", active, Some((ic::LAYERS, pk::IC_IMAGE)), "Sorting Group", !closed, "");
    if !enabled { crate::insp_widgets::disable_checkbox(tree, cb); }
    if closed { return; }
    let sec = section_body(tree, "Fold_SortingGroupBody");
    tree.add_child(content, sec);
    let layer = header::common(state, app, |a, e| a.world.get::<SortingGroup>(e).map(|g| g.sorting_layer.as_str())).flatten();
    if enabled {
        let lrow = property_rows(tree, sec, "MultiSortingGroupLayerRow", "Sorting Layer", 140.0, 3.0).1;
        for (idx, &(name, _)) in SORTING_LAYERS_2D.iter().enumerate() {
            let btn = kit::text_btn(tree, state, &format!("MultiSortingGroupLayer_{idx}"), None, name, false, 20.0, true, layer == Some(name), pk::TEXT);
            tree.add_child(lrow, btn);
        }
    } else {
        summary(tree, sec, "MultiSortingGroupLayer", "Sorting Layer", layer.map(str::to_owned));
    }
    let order = header::common(state, app, |a, e| a.world.get::<SortingGroup>(e).map(|g| g.order_in_layer)).flatten();
    if enabled {
        let orow = property_rows(tree, sec, "MultiSortingGroupOrderRow", "Order in Layer", 116.0, 3.0).1;
        let dec = kit::text_btn(tree, state, "MultiSortingGroupOrderDecBtn", None, "−", false, 20.0, true, false, pk::TEXT);
        tree.add_child(orow, dec);
        let text = order.map_or_else(|| "—".to_owned(), |v| v.to_string());
        crate::insp_widgets::number_text(tree, state, orow, "Scrub_MultiSortingGroupOrder_Val", text, false, None);
        let inc = kit::text_btn(tree, state, "MultiSortingGroupOrderIncBtn", None, "+", false, 20.0, true, false, pk::TEXT);
        tree.add_child(orow, inc);
    } else {
        summary(tree, sec, "MultiSortingGroupOrder", "Order in Layer", order.map(|v| v.to_string()));
    }
    let root = header::common(state, app, |a, e| a.world.get::<SortingGroup>(e).map(|g| g.sort_at_root)).flatten();
    let rrow = crate::insp_widgets::checkbox_property(tree, sec, "MultiSortingGroupSortAtRootRow", "Sort at Root", 88.0);
    let rcb = checkbox_value(tree, "MultiSortingGroupSortAtRoot", root, enabled);
    tree.add_child(rrow, rcb);
}

fn build_unsupported_shared(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId) {
    let targets = state.inspected_entities();
    if targets.len() < 2 { return; }
    let world = &app.world;
    let items: &[(&str, &str, bool)] = &[
        ("SkinnedMesh3D", "Skinned Mesh 3D", targets.iter().all(|&e| world.get::<me_render::SkinnedMesh3D>(e).is_some())),
        ("Terrain3D", "Terrain 3D", targets.iter().all(|&e| world.get::<me_render::Terrain3D>(e).is_some())),
        ("Cloth3D", "Cloth 3D", targets.iter().all(|&e| world.get::<me_physics::Cloth3D>(e).is_some())),
        ("SoftBody3D", "Soft Body 3D", targets.iter().all(|&e| world.get::<me_physics::SoftBody3D>(e).is_some())),
        ("Vehicle3D", "Vehicle 3D", targets.iter().all(|&e| world.get::<me_physics::Vehicle3D>(e).is_some())),
        ("BehaviorTreeAgent3D", "Behavior Tree Agent 3D", targets.iter().all(|&e| world.get::<me_scene::ai_runtime::BehaviorTreeAgent3D>(e).is_some())),
        ("AiPerception3D", "AI Perception 3D", targets.iter().all(|&e| world.get::<me_scene::ai_runtime::AiPerception3D>(e).is_some())),
        ("NetworkObject3D", "Network Object 3D", targets.iter().all(|&e| world.get::<me_scene::net_runtime::NetworkObject3D>(e).is_some())),
        ("ParticleSystem2D", "Particle System 2D", targets.iter().all(|&e| world.get::<me_vfx::ParticleSystem2D>(e).is_some())),
        ("TrailRenderer2D", "Trail Renderer 2D", targets.iter().all(|&e| world.get::<me_render::TrailRenderer2D>(e).is_some())),
        ("LineRenderer2D", "Line Renderer 2D", targets.iter().all(|&e| world.get::<me_render::LineRenderer2D>(e).is_some())),
        ("ReflectionProbe3D", "Reflection Probe 3D", targets.iter().all(|&e| world.get::<me_render::ReflectionProbe3D>(e).is_some())),
        ("PostProcessVolume3D", "Post Process Volume 3D", targets.iter().all(|&e| world.get::<me_render::PostProcessVolume3D>(e).is_some())),
        ("AnimationPlayer2D", "Animation Player 2D", targets.iter().all(|&e| world.get::<me_scene::AnimationPlayer2D>(e).is_some())),
        ("NavMeshSurface3D", "NavMesh Surface 3D", targets.iter().all(|&e| world.get::<me_scene::NavMeshSurface3D>(e).is_some())),
        ("NavAgent3D", "NavMesh Agent 3D", targets.iter().all(|&e| world.get::<me_scene::NavAgent3D>(e).is_some())),
        ("VirtualCamera2D", "Virtual Camera 2D", targets.iter().all(|&e| world.get::<me_render::VirtualCamera2D>(e).is_some())),
        ("CameraFollow2D", "Camera Follow 2D", targets.iter().all(|&e| world.get::<me_render::CameraFollow2D>(e).is_some())),
        ("SpriteSkin2D", "Sprite Skin 2D", targets.iter().all(|&e| world.get::<me_render::SpriteSkin2D>(e).is_some())),
        ("SpriteIk2D", "Sprite IK 2D", targets.iter().all(|&e| world.get::<me_render::SpriteIk2D>(e).is_some())),
    ];
    for &(key, label, present) in items {
        if !present { continue; }
        let fold = format!("Fold_MultiUnsupported_{key}");
        component_header(tree, state, content, &fold, Some((ic::INFO, pk::MUTED)), label, true, None);
        let sec = section_body(tree, &format!("{fold}Body"));
        let msg = kit::text_grow(tree, format!("{fold}::msg"), "Multi-object editing not supported.", 11.0, pk::MUTED, FontKind::Sans);
        tree.add_child(sec, msg);
        tree.add_child(content, sec);
    }
}
