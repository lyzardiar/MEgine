//! Components common to all inspected GameObjects. Each field has a selection-aware action.
use super::*;
use crate::{insp_widgets::property_rows, inspector_actions::{components, fields}, state::{ColorTarget, CompKind as Kind}};

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, width: f32) {
    let folded = |id| state.canvas_fields_folded.contains(id);
    let targets = state.inspected_entities();
    for (kind, fold, menu, closed, icon, tint) in [
        (Kind::MeshFilter, "Fold_MeshFilter", "CompMenu_MeshFilter", state.fold_mesh_filter, ic::HEXAGON, pk::IC_MESH),
        (Kind::MeshRenderer, "Fold_Mesh", "CompMenu_MeshRenderer", state.fold_mesh, ic::LAYERS, pk::IC_MODEL),
        (Kind::Material, "Fold_Material", "CompMenu_Material", state.fold_material, ic::CIRCLE, pk::PINK),
        (Kind::DirectionalLight, "Fold_Light", "CompMenu_DirLight", state.fold_light, ic::SUN, pk::IC_LIGHT),
        (Kind::PointLight, "Fold_PointLight", "CompMenu_PointLight", folded("Fold_PointLight"), ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::SpotLight, "Fold_SpotLight", "CompMenu_SpotLight", folded("Fold_SpotLight"), ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::Camera, "Fold_Camera", "CompMenu_Camera", state.fold_camera, ic::VIDEO, pk::IC_CAMERA),
        (Kind::RigidBody, "Fold_RigidBody", "CompMenu_RigidBody", state.fold_rigidbody, ic::BOX, pk::IC_PHYSICS),
        (Kind::Collider, "Fold_Collider", "CompMenu_Collider", state.fold_collider, ic::HEXAGON, pk::IC_PHYSICS),
        (Kind::RigidBody2D, "P2FoldBody", "P2BodyMenu", folded("P2FoldBody"), ic::SQUARE, pk::IC_PHYSICS),
        (Kind::Collider2D, "P2FoldCollider", "P2ColliderMenu", folded("P2FoldCollider"), ic::CIRCLE, pk::IC_PHYSICS),
        (Kind::Timeline, "Fold_Timeline", "CompMenu_Timeline", state.fold_timeline, ic::ACTIVITY, pk::IC_ANIM),
        (Kind::Animator, "Fold_Animator", "CompMenu_Animator", state.fold_animator, ic::GIT_BRANCH, pk::IC_ANIM),
        (Kind::AudioSource, "Fold_Audio", "CompMenu_AudioSrc", state.fold_audio, ic::MUSIC, pk::IC_AUDIO),
        (Kind::AudioListener, "Fold_AudioLst", "CompMenu_AudioLst", state.audio.fold_listener, ic::BELL, pk::IC_AUDIO),
    ] {
        if !targets.iter().all(|&e| components::exists(app, e, kind)) { continue; }
        let label = if width < 240.0 && kind == Kind::Animator { "Animator" } else { kind.label() };
        component_header(tree, state, content, fold, Some((icon, tint)), label, !closed, Some((menu, ic::MORE_VERTICAL)));
        if closed { continue; }
        let sec = section_body(tree, &format!("{fold}Body"));
        tree.add_child(content, sec);
        let enabled = targets.iter().all(|&e| components::editable(state, e, kind));
        for flag in components::FLAGS.iter().filter(|flag| flag.kind == kind) {
            let row = property_rows(tree, sec, &format!("{}Row", flag.id), flag.label, 20.0, 4.0).1;
            let value = header::common(state, app, flag.read).flatten();
            let control = checkbox_value(tree, flag.id, value, enabled);
            tree.add_child(row, control);
        }
        Form { app, state, sec, enabled }.properties(tree, kind);
    }
}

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
        let limits = fields::range(id).expect("Inspector slider binding");
        crate::insp_widgets::selection_slider(tree, self.state, self.sec, id, label, value, limits);
    }

    fn picker(&self, tree: &mut UiTree, id: &str, label: &str, value: Option<&str>, menu: OpenMenu) {
        if !self.enabled { return summary(tree, self.sec, &format!("Readonly{id}"), label, value.map(str::to_owned)); }
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, 108.0, 4.0).1;
        let open = self.state.open_menu == menu && (menu != OpenMenu::CanvasPicker || self.state.canvas_picker.as_deref() == Some(id));
        let control = picker_field(tree, self.state, id, None, value.unwrap_or("—"), open);
        tree.add_child(row, control);
    }

    fn color(&self, tree: &mut UiTree, id: &str, label: &str, target: ColorTarget) {
        let value = header::common(self.state, self.app, |app, e| crate::color_picker::component_color(app, e, &target)).flatten();
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, 68.0, 4.0).1;
        let control = if let Some(rgba) = value { color_swatch_btn(tree, self.state, id, rgba) }
            else { picker_field(tree, self.state, id, None, "—", self.state.color_target.as_ref() == Some(&target) && self.state.open_menu == OpenMenu::ColorPicker) };
        if !self.enabled { crate::inspector_components::physics_3d::make_readonly(tree, control); }
        tree.add_child(row, control);
    }

    fn properties(&self, tree: &mut UiTree, kind: Kind) {
        use me_render::{CameraClearFlags, CameraProjection};
        let Self { app, state, sec, .. } = *self;
        let slider = |tree: &mut UiTree, id, label| self.slider(tree, id, label);
        match kind {
            Kind::MeshFilter => {
                let mesh = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().mesh_id).map(|id| resolve_mesh_meta(state, id).name);
                if state.inspected_entities().iter().any(|&e| app.world.get::<me_render::SkinnedMesh3D>(e).is_some()) {
                    summary(tree, sec, "MultiMesh", "Mesh", mesh);
                } else { self.picker(tree, "InspMeshField", "Mesh", mesh.as_deref(), OpenMenu::MeshPick); }
            }
            Kind::MeshRenderer => {
                let mode = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().cast_shadows);
                self.picker(tree, "ShadowModePickBtn", "Cast Shadows", mode.map(|v| v.label()), OpenMenu::ShadowModePick);
            }
            Kind::Material => {
                let shader = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().shading_model);
                self.picker(tree, "CycleShaderBtn", "Shader", shader.map(crate::mesh_inspector::shader_name), OpenMenu::ShaderPick);
                self.color(tree, "OpenColor_Base", "Base Color", ColorTarget::BaseColor);
                self.color(tree, "OpenColor_Emissive", "Emission", ColorTarget::Emissive);
                for (id, label) in [("Slider_AlphaCutoff", "Alpha Cutoff"), ("Slider_Metallic", "Metallic"), ("Slider_Roughness", "Roughness"), ("Slider_NormalScale", "Normal Scale")] {
                    slider(tree, id, label);
                }
            }
            Kind::DirectionalLight | Kind::PointLight | Kind::SpotLight => {
                let (id, name, color, target, intensity) = match kind {
                    Kind::DirectionalLight => ("DirLightType", "Directional", "OpenColor_Directional", ColorTarget::DirectionalColor, "Slider_DirLightIntensity"),
                    Kind::PointLight => ("PointLightType", "Point", "OpenColor_Light", ColorTarget::LightColor, "Slider_LightIntensity"),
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
                self.color(tree, "OpenColor_Camera", "Background", ColorTarget::CameraClear);
                match proj {
                    Some(CameraProjection::Orthographic) => slider(tree, "Slider_CamOrtho", "Size"),
                    Some(CameraProjection::Perspective) => slider(tree, "Slider_CamFov", "Field of View"),
                    None => {}
                }
                slider(tree, "Slider_CamNear", "Near Clip");
                slider(tree, "Slider_CamFar", "Far Clip");
            }
            Kind::Animator => {
                let name = header::common(state, app, |a, e| a.world.get::<me_anim::AnimatorController>(e).unwrap().controller_name.as_str());
                summary(tree, sec, "MultiAnimator", "Controller", name.map(|s| if s.is_empty() { "None" } else { s }.into()));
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
