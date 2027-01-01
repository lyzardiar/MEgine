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
        crate::controls::material_drop::highlight(self.state, tree, control);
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
                if self.enabled { self.picker(tree, "MaterialPickBtn", "Element 0", Some("Copy from..."), OpenMenu::MaterialPick); }
                let mode = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().cast_shadows);
                self.picker(tree, "ShadowModePickBtn", "Cast Shadows", mode.map(|v| v.label()), OpenMenu::ShadowModePick);
            }
            Kind::Decal => {
                use crate::inspector_decal::{albedo_text, channels, size_text};
                use me_render::DecalProjector;
                let size = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().size);
                summary(tree, sec, "MultiDecalSize", "Box Size", size.map(size_text));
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
                summary(tree, sec, "MultiDecalBlendMode", "Blend Mode", blend.map(|m| channels::blend_mode_label(m).to_owned()));
                let mask = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().channel_mask);
                summary(tree, sec, "MultiDecalChannels", "Channels", mask.map(channels::channel_mask_text));
                slider(tree, "Slider_MultiDecalOpacity", "Opacity");
                slider(tree, "Slider_MultiDecalFadeAngle", "Angle Fade");
                slider(tree, "Slider_MultiDecalNormalStrength", "Normal Strength");
                slider(tree, "Slider_MultiDecalRoughness", "Roughness");
                slider(tree, "Slider_MultiDecalMetallic", "Metallic");
                let order = header::common(state, app, |app, e| app.world.get::<DecalProjector>(e).unwrap().sort_order);
                summary(tree, sec, "MultiDecalOrder", "Sort Order", order.map(|value| value.to_string()));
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
