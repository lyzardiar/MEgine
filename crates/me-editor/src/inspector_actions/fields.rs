//! Common transaction boundary for Inspector edits, pointer previews and numeric entry.
use super::multi_components::Value;
use crate::asset_db::material_inspector;
use crate::inspector_standard_control_actions::{self as standard, Kind as Control};
use crate::state::{CompKind as Kind, EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::MeshRenderer;
use me_scene::{MaterialMaps, TransactionBatch};

pub(crate) struct Preview {
    inspected: Vec<Entity>,
    kind: Kind,
    targets: Vec<Baseline>,
}

struct Baseline {
    entity: Entity,
    before: Value,
    transform: Option<LocalTransform>,
}

fn set_live(app: &mut App, e: Entity, value: Value) {
    macro_rules! set {
        ($ty:ty, $value:expr) => { if let Some(mut live) = app.world.get_mut::<$ty>(e) { *live = $value; } };
    }
    match value {
        Value::Mesh(v, maps) => {
            if app.world.get::<MeshRenderer>(e).is_none() { return; }
            set!(MeshRenderer, v);
            let current = app.world.get::<MaterialMaps>(e);
            if maps.is_empty() {
                if current.is_some() { app.world.entity_mut(e).remove::<MaterialMaps>(); }
            } else if current != Some(&maps) { app.world.entity_mut(e).insert(maps); }
        }
        Value::Sprite(v) => set!(me_render::SpriteRenderer, *v),
        Value::Decal(v) => if let Some(mut live) = app.world.get_mut::<me_render::DecalProjector>(e) {
            live.size = v.size;
            live.blend_mode = v.blend_mode;
            live.sort_order = v.sort_order;
            live.opacity = v.opacity;
            live.fade_angle = v.fade_angle;
            live.normal_strength = v.normal_strength;
            live.roughness = v.roughness;
            live.metallic = v.metallic;
        },
        Value::Light2D(v) => set!(me_render::Light2D, *v),
        Value::Image(v) => set!(me_scene::UiImage, *v),
        Value::LayoutElement(v) => set!(me_scene::UiLayoutElement, v),
        Value::LayoutGroup(v) => set!(me_scene::UiLayoutGroup, v),
        Value::ContentSizeFitter(v) => set!(me_scene::ContentSizeFitter, v),
        Value::AspectRatioFitter(v) => set!(me_scene::AspectRatioFitter, v),
        Value::RawImage(v) => set!(me_scene::UiRawImage, *v),
        Value::Text(v, _) => set!(me_scene::UiText, *v),
        Value::Button(v) => set!(me_scene::UiButton, *v),
        Value::UiCanvas(v) => set!(me_scene::UiCanvas, v),
        Value::CanvasScaler(v) => set!(me_scene::CanvasScaler, v),
        Value::CanvasGroup(v) => set!(me_scene::CanvasGroup, v),
        Value::UiMask(v) => set!(me_scene::UiMask, v),
        Value::GraphicEffect(v) => v.put(&mut app.world, e),
        Value::Mask(v) => set!(me_scene::RectMask2D, v),
        Value::Scroll(v) => set!(me_scene::ScrollRect, v),
        Value::Input(v) => set!(me_scene::UiInputField, *v),
        Value::Slider(v) => set!(me_scene::UiSlider, *v),
        Value::Scrollbar(v) => set!(me_scene::UiScrollbar, v),
        Value::Toggle(v) => set!(me_scene::UiToggle, *v),
        Value::ToggleGroup(v) => set!(me_scene::UiToggleGroup, v),
        Value::Dropdown(v) => set!(me_scene::UiDropdown, *v),
        Value::Directional(v) => set!(me_render::DirectionalLight, v),
        Value::Point(v) => set!(me_render::PointLight, v),
        Value::Spot(v) => set!(me_render::SpotLight, v),
        Value::Camera(v) => set!(me_render::Camera3D, v),
        Value::Body3D(v) => set!(me_physics::RigidBody3D, v),
        Value::Collider3D(v) => set!(me_physics::Collider3D, v),
        Value::CharacterController3D(v) => set!(me_physics::CharacterController3D, v),
        Value::Body2D(v) => set!(me_physics::RigidBody2D, v),
        Value::Collider2D(v) => set!(me_physics::Collider2D, v),
        // Only numeric source fields are previewed. Keep the live clip handle and playback requests intact.
        Value::AudioSource(v) => if let Some(mut live) = app.world.get_mut::<me_audio::AudioSource>(e) {
            live.priority = v.priority;
            live.volume = v.volume;
            if live.pitch as f32 != v.pitch { live.pitch = f64::from(v.pitch); }
            live.min_distance = v.min_distance;
            live.max_distance = v.max_distance;
        },
        Value::AudioListener(v) => set!(me_audio::AudioListener, v.into()),
        Value::Timeline(v) => set!(me_anim::TimelinePlayer, *v),
        Value::Transform(v) => set!(LocalTransform, v),
        Value::Animator(v) => set!(me_anim::AnimatorController, *v),
    }
}

impl Baseline {
    fn sample(&self, value: &Value) -> Option<LocalTransform> {
        let mut tr = self.transform?;
        if let (Value::Timeline(tl), Value::Timeline(before)) = (value, &self.before)
            && (tl.time != before.time || tl.curve_mode != before.curve_mode || tl.translation_keys != before.translation_keys
                || tl.rotation_keys != before.rotation_keys || tl.scale_keys != before.scale_keys)
        {
            tl.apply_to_transform(&mut tr);
        }
        Some(tr)
    }

    fn apply(&self, app: &mut App, value: Value) {
        if let Some(tr) = self.sample(&value) { set_live(app, self.entity, Value::Transform(tr)); }
        set_live(app, self.entity, value);
    }
}

impl Preview {
    fn capture(state: &EditorState, app: &App, entities: &[Entity], kind: Kind) -> Option<Self> {
        let targets = entities.iter().map(|&entity| {
            let before = Value::read(app, entity, kind)?;
            let transform = if kind == Kind::Timeline { app.world.get::<LocalTransform>(entity).copied() } else { None };
            Some(Baseline { entity, before, transform })
        }).collect::<Option<_>>()?;
        Some(Self { inspected: state.inspected_entities().to_vec(), kind, targets })
    }

    fn valid(&self, state: &EditorState, app: &App) -> bool {
        self.inspected == state.inspected_entities() && self.targets.iter().all(|t|
            super::multi_components::editable(state, t.entity, self.kind) && super::multi_components::exists(app, t.entity, self.kind))
    }

    fn refresh(&self, state: &EditorState, app: &mut App) {
        if matches!(self.kind, Kind::CanvasGroup | Kind::UiMask | Kind::Standard(_) | Kind::CanvasControl(_)) {
            app.tick_edit_only();
            return state.refresh_canvas_reference(app);
        }
        // A PostUpdate tick would consume pending one-shot requests on every source.
        if self.kind != Kind::AudioSource { return app.tick_edit_only(); }
        if let Some(crate::state::audio::Owner::Source(e)) = state.audio.preview_owner && self.targets.iter().any(|t| t.entity == e) {
            crate::state::audio::production::sync_source_preview(app, e, state.audio.preview_spatial);
        }
    }

    fn apply(&self, state: &EditorState, app: &mut App, values: Vec<Value>) {
        for (target, value) in self.targets.iter().zip(values) { target.apply(app, value); }
        self.refresh(state, app);
    }

    fn commit(&self, state: &mut EditorState, app: &mut App, values: Vec<Value>) -> bool {
        let edits = self.targets.iter().zip(values).filter(|(t, v)| t.before != *v);
        if self.kind != Kind::Timeline {
            return super::multi_components::commit_values(state, app, self.kind, edits.map(|(t, v)| (t.entity, v)).collect(), "Edit");
        }
        let mut ops = Vec::new();
        for (target, value) in edits {
            let tr = target.sample(&value).filter(|tr| target.transform != Some(*tr));
            ops.push(value.op(target.entity));
            if let Some(tr) = tr { ops.push(Value::Transform(tr).op(target.entity)); }
        }
        !ops.is_empty() && state.commit_tx(app, TransactionBatch { label: format!("Edit {}", self.kind.label()), ops }).is_some()
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, commit: bool) {
        let valid = commit && self.valid(state, app);
        if valid && state.is_playing { return; }
        let next = if valid {
            self.targets.iter().map(|t| Value::read(app, t.entity, self.kind)).collect::<Option<Vec<_>>>()
        } else { None };
        for t in &self.targets { t.apply(app, t.before.clone()); }
        if next.is_some_and(|values| self.commit(state, app, values)) { return; }
        if self.kind == Kind::Timeline { crate::tool_state::SelectedKeyframe::sync(state, app); }
        self.refresh(state, app);
    }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, change: impl FnOnce(&mut Value)) {
    edit_with(state, app, e, kind, |_, value| change(value));
}

pub(crate) fn timeline<R>(state: &mut EditorState, app: &mut App, change: impl FnOnce(&mut me_anim::TimelinePlayer) -> R) -> Option<R> {
    edit_with(state, app, state.inspected_entity()?, Kind::Timeline, |_, value| {
        let Value::Timeline(tl) = value else { unreachable!() };
        change(tl)
    })
}

pub(crate) fn animator<R>(state: &mut EditorState, app: &mut App, change: impl FnOnce(&mut EditorState, &mut me_anim::AnimatorController) -> R) -> Option<R> {
    edit_with(state, app, state.inspected_entity()?, Kind::Animator, |state, value| {
        let Value::Animator(ctrl) = value else { unreachable!() };
        change(state, ctrl)
    })
}

fn edit_with<R>(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, change: impl FnOnce(&mut EditorState, &mut Value) -> R) -> Option<R> {
    edit_targets(state, app, &[e], kind, |state, values| Some(change(state, &mut values[0])))
}

pub(crate) fn edit_selection(state: &mut EditorState, app: &mut App, kind: Kind, change: impl Fn(&mut Value)) {
    let targets = state.inspected_entities().to_vec();
    edit_targets(state, app, &targets, kind, |_, values| {
        values.iter_mut().for_each(change);
        Some(())
    });
}

fn edit_targets<R>(state: &mut EditorState, app: &mut App, targets: &[Entity], kind: Kind, change: impl FnOnce(&mut EditorState, &mut [Value]) -> Option<R>) -> Option<R> {
    if targets.is_empty() || targets.iter().any(|&e| !super::multi_components::editable(state, e, kind)) { return None; }
    let drag = state.prefab_drag.as_ref().and_then(|drag| drag.component.as_deref());
    let initial = if drag.is_none() { Some(Preview::capture(state, app, targets, kind)?) } else { None };
    let preview = drag.or(initial.as_ref())?;
    if preview.kind != kind || !preview.targets.iter().map(|t| t.entity).eq(targets.iter().copied()) || !preview.valid(state, app) { return None; }
    let mut values: Vec<_> = preview.targets.iter().map(|t| t.before.clone()).collect();
    let result = change(state, &mut values)?;
    if let Some(initial) = initial {
        if state.prefab_drag.is_some() || state.is_playing {
            initial.apply(state, app, values);
            if let Some(drag) = state.prefab_drag.as_mut() { drag.component = Some(Box::new(initial)); }
        } else if initial.targets.iter().zip(&values).any(|(t, value)| &t.before != value) && !initial.commit(state, app, values) { return None; }
    } else { state.prefab_drag.as_ref()?.component.as_ref()?.apply(state, app, values); }
    Some(result)
}

pub(crate) fn mesh(state: &mut EditorState, app: &mut App, e: Entity, change: impl FnOnce(&mut MeshRenderer)) {
    edit(state, app, e, Kind::Material, |v| if let Value::Mesh(m, _) = v { change(m); });
}

pub(crate) fn materials(state: &mut EditorState, app: &mut App, targets: &[Entity], change: impl Fn(&mut MeshRenderer, &mut MaterialMaps)) -> Result<(), String> {
    edit_targets(state, app, targets, Kind::Material, |_, values| {
        for value in values {
            let Value::Mesh(mesh, maps) = value else { unreachable!() };
            change(mesh, maps);
        }
        Some(())
    }).ok_or_else(|| "Cannot edit all target materials".into())
}

struct Number {
    kind: Kind,
    min: f32,
    max: f32,
    read: fn(&App, Entity) -> Option<f32>,
    get: fn(&Value) -> f32,
    write: fn(&mut Value, f32),
}

// Keep pointer positions, typed values and the displayed track on the same scale.
fn number(id: &str, duration: f32) -> Option<Number> {
    macro_rules! component {
        (Mesh) => { MeshRenderer };
        (Decal) => { me_render::DecalProjector };
        (CanvasGroup) => { me_scene::CanvasGroup };
        (UiMask) => { me_scene::UiMask };
        (Slider) => { me_scene::UiSlider };
        (Scrollbar) => { me_scene::UiScrollbar };
        (Directional) => { me_render::DirectionalLight };
        (Point) => { me_render::PointLight };
        (Spot) => { me_render::SpotLight };
        (Light2D) => { me_render::Light2D };
        (Camera) => { me_render::Camera3D };
        (Timeline) => { me_anim::TimelinePlayer };
        (AudioSource) => { me_audio::AudioSource };
    }
    macro_rules! bind {
        ($kind:ident $(($control:path))?, $variant:ident.$member:ident $([$index:literal])?, $min:expr, $max:expr) => {
            Number { kind: Kind::$kind $(($control))?, min: $min, max: $max, read: |app, e| Some(app.world.get::<component!($variant)>(e)?.$member $([$index])? as f32),
                get: |v| {
                    let Value::$variant(c, ..) = v else { unreachable!("mismatched Inspector binding") };
                    c.$member $([$index])? as f32
                },
                write: |v, next| {
                    let Value::$variant(c, ..) = v else { unreachable!("mismatched Inspector binding") };
                    c.$member $([$index])? = next as _;
                },
            }
        };
    }
    Some(match id {
        "Slider_MultiDecalOpacity" => bind!(Decal, Decal.opacity, 0.0, 1.0),
        "Slider_MultiDecalFadeAngle" => bind!(Decal, Decal.fade_angle, 0.0, 1.0),
        "Slider_MultiDecalNormalStrength" => bind!(Decal, Decal.normal_strength, 0.0, 2.0),
        "Slider_MultiDecalRoughness" => bind!(Decal, Decal.roughness, 0.04, 1.0),
        "Slider_MultiDecalMetallic" => bind!(Decal, Decal.metallic, 0.0, 1.0),
        "Slider_MultiDecalSizeX" => bind!(Decal, Decal.size[0], 0.01, 1000.0),
        "Slider_MultiDecalSizeY" => bind!(Decal, Decal.size[1], 0.01, 1000.0),
        "Slider_MultiDecalSizeZ" => bind!(Decal, Decal.size[2], 0.01, 1000.0),
        "Slider_MultiDecalOrder" => bind!(Decal, Decal.sort_order, -10000.0, 10000.0),
        "Slider_MultiLight2DIntensity" => bind!(Light2D, Light2D.intensity, 0.0, 10.0),
        "Slider_MultiLight2DOuterRadius" => bind!(Light2D, Light2D.outer_radius, 0.05, 50.0),
        "Slider_MultiLight2DRed" => bind!(Light2D, Light2D.color[0], 0.0, 1.0),
        "Slider_MultiLight2DGreen" => bind!(Light2D, Light2D.color[1], 0.0, 1.0),
        "Slider_MultiLight2DBlue" => bind!(Light2D, Light2D.color[2], 0.0, 1.0),
        "Slider_MultiGroupAlpha" => bind!(CanvasGroup, CanvasGroup.alpha, 0.0, 1.0),
        "Slider_MultiMaskCutoff" => bind!(UiMask, UiMask.alpha_cutoff, 0.0, 1.0),
        "Multi_SliderMin" => bind!(Standard(Control::Slider), Slider.min_value, -f32::MAX, f32::MAX),
        "Multi_SliderMax" => bind!(Standard(Control::Slider), Slider.max_value, -f32::MAX, f32::MAX),
        "Multi_SliderStep" => bind!(Standard(Control::Slider), Slider.step_size, 0.0, f32::MAX),
        "Slider_MultiSliderValue" => bind!(Standard(Control::Slider), Slider.value, -f32::MAX, f32::MAX),
        "Slider_MultiScrollbarValue" => bind!(Standard(Control::Scrollbar), Scrollbar.value, 0.0, 1.0),
        "Slider_MultiScrollbarSize" => bind!(Standard(Control::Scrollbar), Scrollbar.size, 0.0, 1.0),
        "Slider_Metallic" => bind!(Material, Mesh.metallic, 0.0, 1.0),
        "Slider_Roughness" => bind!(Material, Mesh.roughness, 0.04, 1.0),
        "Slider_NormalScale" => bind!(Material, Mesh.normal_scale, 0.0, 2.0),
        "Slider_AlphaCutoff" => bind!(Material, Mesh.alpha_cutoff, 0.0, 1.0),
        "UvTile_X" => bind!(Material, Mesh.uv_tiling[0], -f32::MAX, f32::MAX),
        "UvTile_Y" => bind!(Material, Mesh.uv_tiling[1], -f32::MAX, f32::MAX),
        "UvOff_X" => bind!(Material, Mesh.uv_offset[0], -f32::MAX, f32::MAX),
        "UvOff_Y" => bind!(Material, Mesh.uv_offset[1], -f32::MAX, f32::MAX),
        "Slider_DirLightIntensity" => bind!(DirectionalLight, Directional.intensity, 0.0, 10.0),
        "Slider_LightIntensity" => bind!(PointLight, Point.intensity, 0.0, 40.0),
        "Slider_LightRange" => bind!(PointLight, Point.range, 0.5, 60.0),
        "Slider_SpotIntensity" => bind!(SpotLight, Spot.intensity, 0.0, 100.0),
        "Slider_SpotRange" => bind!(SpotLight, Spot.range, 0.05, 60.0),
        "Slider_SpotInnerAngle" => bind!(SpotLight, Spot.inner_angle_deg, 0.0, 179.0),
        "Slider_SpotOuterAngle" => bind!(SpotLight, Spot.outer_angle_deg, 1.0, 179.0),
        "Slider_SpotShadowBias" => bind!(SpotLight, Spot.shadow_bias, 0.0, 0.05),
        "Slider_SpotShadowNear" => bind!(SpotLight, Spot.shadow_near, 0.05, 2.0),
        "Slider_CamFov" => bind!(Camera, Camera.fov_y_degrees, 20.0, 120.0),
        "Slider_CamOrtho" => bind!(Camera, Camera.orthographic_size, 0.01, 50.0),
        "Slider_CamNear" => bind!(Camera, Camera.near, 0.02, 5.0),
        "Slider_CamFar" => bind!(Camera, Camera.far, 20.0, 2000.0),
        "Slider_MultiPriority" => bind!(AudioSource, AudioSource.priority, 0.0, 255.0),
        "Slider_MultiVolume" => bind!(AudioSource, AudioSource.volume, 0.0, 2.0),
        "Slider_MultiPitch" => bind!(AudioSource, AudioSource.pitch, 0.05, 4.0),
        "Slider_MultiMinDistance" => bind!(AudioSource, AudioSource.min_distance, 0.01, 100.0),
        "Slider_MultiMaxDistance" => bind!(AudioSource, AudioSource.max_distance, 0.02, 1000.0),
        "Slider_TlTime" => bind!(Timeline, Timeline.time, 0.0, duration.max(0.0)),
        "Slider_TlDur" => bind!(Timeline, Timeline.duration, 0.5, 30.0),
        _ => return None,
    })
}

pub(crate) fn duration(state: &EditorState, app: &App) -> f32 {
    state.inspected_entities().iter().filter_map(|&e| app.world.get::<me_anim::TimelinePlayer>(e).map(|tl| tl.duration)).reduce(f32::min).unwrap_or_default().max(0.0)
}

pub(crate) fn distances_enabled(state: &EditorState, app: &App) -> bool {
    state.inspected_entities().iter().all(|&e| app.world.get::<me_audio::AudioSource>(e).is_some_and(|s| s.spatial))
}

fn distance(id: &str) -> bool { matches!(id, "Slider_MultiMinDistance" | "Slider_MultiMaxDistance") }

pub(crate) fn range(id: &str) -> Option<(f32, f32)> {
    let id = control(id);
    number(id, 0.0).map(|n| (n.min, n.max)).or_else(|| ext_static_range(id))
}

fn control(field: &str) -> &str {
    match field.strip_suffix("_Val").unwrap_or(field) {
        "Slider_TlScrub" => "Slider_TlTime",
        "Slider_TlClipDur" => "Slider_TlDur",
        id => id,
    }
}

pub(crate) fn supports(field: &str) -> bool {
    let id = control(field);
    field == "MultiSortingGroupOrder_Val"
        || super::light3d::shadow_number(field).is_some()
        || number(id, 0.0).is_some()
        || ext_static_range(id).is_some()
        || id.starts_with("Slider_ShdProp_")
}

pub(crate) fn whole_number(field: &str) -> bool {
    matches!(
        control(field),
        "Slider_MultiPriority"
            | "Slider_MultiDecalOrder"
            | "MultiSortingGroupOrder"
            | "Slider_TerrainMaxLod"
            | "Slider_LightmapSlice"
            | "Slider_WaterSubdiv"
    )
}

fn ext_static_range(id: &str) -> Option<(f32, f32)> {
    use std::f32::consts::TAU;
    if let Some(r) = crate::inspector_wave12_actions::slider_range(id) {
        return Some(r);
    }
    if id.starts_with("Slider_DecalOpacity@") || id.starts_with("Slider_DecalFadeAngle@")
        || id.starts_with("Slider_DecalMetallic@")
    {
        return Some((0.0, 1.0));
    }
    if id.starts_with("Slider_DecalNormalStrength@") {
        return Some((0.0, 2.0));
    }
    if id.starts_with("Slider_DecalRoughness@") {
        return Some((0.04, 1.0));
    }
    Some(match id {
        // Advanced PBR component
        "Slider_AdvPbr_Clearcoat"
        | "Slider_AdvPbr_SssStrength"
        | "Slider_AdvPbr_SssWrap"
        | "Slider_AdvPbr_SssColorR"
        | "Slider_AdvPbr_SssColorG"
        | "Slider_AdvPbr_SssColorB" => (0.0, 1.0),
        "Slider_AdvPbr_ClearcoatRoughness" => (0.04, 1.0),
        "Slider_AdvPbr_Anisotropy" => (-1.0, 1.0),
        "Slider_AdvPbr_AnisotropyRotation" => (0.0, TAU),
        "Slider_AdvPbr_SssThickness" => (0.05, 10.0),

        // Material asset (.mat.ron / .mmat) Advanced PBR
        "Slider_MatAssetAdv_Clearcoat"
        | "Slider_MatAssetAdv_SssStrength"
        | "Slider_MatAssetAdv_SssWrap" => (0.0, 1.0),
        "Slider_MatAssetAdv_ClearcoatRoughness" => (0.04, 1.0),
        "Slider_MatAssetAdv_Anisotropy" => (-1.0, 1.0),
        "Slider_MatAssetAdv_AnisotropyRotation" => (0.0, TAU),
        "Slider_MatAssetAdv_SssThickness" => (0.05, 10.0),

        // Typed material (.mmat.ron)
        "Slider_TypedMat_BaseR"
        | "Slider_TypedMat_BaseG"
        | "Slider_TypedMat_BaseB"
        | "Slider_TypedMat_BaseA"
        | "Slider_TypedMat_Metallic"
        | "Slider_TypedMat_Occlusion"
        | "Slider_TypedMat_AlphaCutoff"
        | "Slider_TypedMat_EmisR"
        | "Slider_TypedMat_EmisG"
        | "Slider_TypedMat_EmisB"
        | "Slider_TypedMat_Clearcoat"
        | "Slider_TypedMat_SssStrength"
        | "Slider_TypedMat_SssWrap" => (0.0, 1.0),
        "Slider_TypedMat_Roughness" | "Slider_TypedMat_ClearcoatRough" => (0.04, 1.0),
        "Slider_TypedMat_NormalScale" => (0.0, 2.0),
        "Slider_TypedMat_EmisStrength" => (0.0, 16.0),
        "Slider_TypedMat_Aniso" => (-1.0, 1.0),
        "Slider_TypedMat_AnisoRot" => (0.0, TAU),
        "Slider_TypedMat_SssThick" => (0.05, 10.0),

        // Terrain & Lightmap
        "Slider_TerrainSizeX" | "Slider_TerrainSizeZ" => (4.0, 256.0),
        "Slider_TerrainMaxH" => (1.0, 128.0),
        "Slider_TerrainLodDist" => (0.25, 8.0),
        "Slider_TerrainSkirt" => (0.0, 8.0),
        "Slider_TerrainMaxLod" => (0.0, 5.0),
        "Slider_TerrainBrushRadius" => (0.5, 32.0),
        "Slider_TerrainBrushStrength" => (0.05, 4.0),
        "Slider_TerrainBrushFalloff" => (0.0, 1.0),
        "Slider_TerrainBrushDensity" => (0.05, 2.0),
        "Slider_LightmapSlice" => (0.0, 15.0),
        "Slider_LightmapIntensity" => (0.0, 4.0),
        "Slider_LightmapUvScaleX" | "Slider_LightmapUvScaleY" => (0.01, 8.0),
        "Slider_LightmapUvOffX" | "Slider_LightmapUvOffY" => (-4.0, 4.0),

        // Environment 3D (Water / Foliage Sway)
        "Slider_WaterShallowR"
        | "Slider_WaterShallowG"
        | "Slider_WaterShallowB"
        | "Slider_WaterDeepR"
        | "Slider_WaterDeepG"
        | "Slider_WaterDeepB"
        | "Slider_WaterFoamR"
        | "Slider_WaterFoamG"
        | "Slider_WaterFoamB" => (0.0, 1.0),
        "Slider_WaterDepthFade" => (0.05, 50.0),
        "Slider_WaterWaveSpeed" => (0.0, 10.0),
        "Slider_WaterWaveScale" => (0.05, 10.0),
        "Slider_WaterWaveAmp" => (0.0, 2.0),
        "Slider_WaterNormalStr" => (0.0, 3.0),
        "Slider_WaterRefract" => (0.0, 0.25),
        "Slider_WaterFresnel" => (0.5, 12.0),
        "Slider_WaterRoughness" => (0.02, 1.0),
        "Slider_WaterFoamDepth" => (0.0, 5.0),
        "Slider_WaterSizeX" | "Slider_WaterSizeZ" => (0.5, 200.0),
        "Slider_WaterSubdiv" => (2.0, 128.0),
        "Slider_SwayBend" => (0.0, 2.0),
        "Slider_SwayFlutter" => (0.0, 1.0),
        "Slider_SwayPivotY" | "Slider_SwayPhase" => (-10.0, 10.0),

        // Timeline Director
        "Slider_TimelineSpeed" => (0.0, crate::inspector_timeline_director::MAX_SPEED),
        "Slider_TimelineScrub" => (0.0, 10.0),

        // Wave 13 Networking
        "Slider_W13NetObjSyncInterval" => (0.01, 1.0),
        "Slider_W13NetTfInterpDelay" => (0.0, 0.5),
        "Slider_W13NetTfReconThresh" => (0.0, 1.0),
        _ => return None,
    })
}

fn shd_prop_info(state: &EditorState, app: &App, id: &str) -> Option<(f32, f32, f32, f32)> {
    use me_asset::surface_shader::GraphPropertyKind;
    let rest = id.strip_prefix("Slider_ShdProp_")?;
    let entity = state.inspected_entity()?;
    let program = crate::mesh_inspector::shader_props::resolve_program(app, state, entity)?;
    let (prop_name, channel) = match rest.rsplit_once("_C") {
        Some((p, c)) if c.len() == 1 && matches!(c, "0" | "1" | "2" | "3") => (p, c.parse::<usize>().ok()),
        _ => (rest, None),
    };
    let prop = program.properties().iter().find(|p| p.name == prop_name)?;
    let defaults = program.default_custom_params();
    let layout = program.property_layout();
    let mpb = app.world.get::<me_render::MaterialPropertyBlock>(entity);
    let packed = mpb.map_or(defaults, |b| b.pack_custom_params(defaults, layout));
    let mut val = [0.0f32; 4];
    if let Some(slot) = layout.and_then(|l| l.slot_by_id(prop.id())) {
        let row = packed[usize::from(slot.vec4_index)];
        let start = usize::from(slot.component);
        for i in 0..usize::from(slot.width).min(4) {
            val[i] = row[start + i];
        }
    } else {
        val = prop.kind.default_floats();
    }
    let ci = channel.unwrap_or(0);
    Some(match &prop.kind {
        GraphPropertyKind::Float(_) => (val[0], -10.0, 10.0, 1.0),
        GraphPropertyKind::Range { min, max, power, .. } => (val[0], *min, *max, *power),
        GraphPropertyKind::Color(_) => (val[ci.min(3)], 0.0, 1.0, 1.0),
        GraphPropertyKind::HdrColor { .. } => {
            if ci == 3 {
                let peak = val[0].max(val[1]).max(val[2]).max(0.0);
                (peak.clamp(0.0, 8.0), 0.0, 8.0, 1.0)
            } else {
                let norm = crate::color_picker::hdr::normalize_rgb([val[0], val[1], val[2]]);
                (norm[ci.min(2)], 0.0, 1.0, 1.0)
            }
        }
        GraphPropertyKind::Vec2(_) | GraphPropertyKind::Vec3(_) | GraphPropertyKind::Vec4(_) => {
            (val[ci.min(3)], -10.0, 10.0, 1.0)
        }
        GraphPropertyKind::Bool(_) => return None,
    })
}

fn ext_range_dynamic(state: &EditorState, app: &App, id: &str) -> Option<(f32, f32, f32)> {
    if id.starts_with("Slider_ShdProp_") {
        let (_, lo, hi, power) = shd_prop_info(state, app, id)?;
        return Some((lo, hi, power));
    }
    if id == "Slider_TimelineScrub" {
        let entity = state.inspected_entity()?;
        let dur = app.world.get::<me_scene::TimelineDirector>(entity)?
            .loaded_asset.as_ref().map_or(1.0, |a| a.effective_duration().max(0.5));
        return Some((0.0, dur, 1.0));
    }
    let (lo, hi) = ext_static_range(id)?;
    Some((lo, hi, 1.0))
}

fn ext_read(state: &EditorState, app: &App, id: &str) -> Option<f32> {
    if crate::inspector_wave12_actions::is_slider(id) {
        let entity = state.inspected_entity()?;
        return crate::inspector_wave12_actions::read_slider(app, entity, id);
    }
    if id.starts_with("Slider_MatAssetAdv_") {
        let p = material_inspector::advanced(state)?;
        return Some(match id {
            "Slider_MatAssetAdv_Clearcoat" => p.clearcoat,
            "Slider_MatAssetAdv_ClearcoatRoughness" => p.clearcoat_roughness,
            "Slider_MatAssetAdv_Anisotropy" => p.anisotropy,
            "Slider_MatAssetAdv_AnisotropyRotation" => p.anisotropy_rotation,
            "Slider_MatAssetAdv_SssStrength" => p.subsurface_strength,
            "Slider_MatAssetAdv_SssWrap" => p.subsurface_wrap,
            "Slider_MatAssetAdv_SssThickness" => p.subsurface_thickness,
            _ => return None,
        });
    }
    if id.starts_with("Slider_TypedMat_") {
        let path = state.selected_asset.as_ref()?;
        let asset = crate::asset_db::typed_material::editor::get_or_load(state, path)?;
        return Some(match id {
            "Slider_TypedMat_BaseR" => asset.base_color[0],
            "Slider_TypedMat_BaseG" => asset.base_color[1],
            "Slider_TypedMat_BaseB" => asset.base_color[2],
            "Slider_TypedMat_BaseA" => asset.base_color[3],
            "Slider_TypedMat_Metallic" => asset.metallic,
            "Slider_TypedMat_Roughness" => asset.roughness,
            "Slider_TypedMat_NormalScale" => asset.normal_scale,
            "Slider_TypedMat_Occlusion" => asset.occlusion_strength,
            "Slider_TypedMat_AlphaCutoff" => asset.alpha_cutoff,
            "Slider_TypedMat_EmisR" => asset.emissive[0],
            "Slider_TypedMat_EmisG" => asset.emissive[1],
            "Slider_TypedMat_EmisB" => asset.emissive[2],
            "Slider_TypedMat_EmisStrength" => asset.emissive_strength,
            "Slider_TypedMat_Clearcoat" => asset.clearcoat,
            "Slider_TypedMat_ClearcoatRough" => asset.clearcoat_roughness,
            "Slider_TypedMat_Aniso" => asset.anisotropy,
            "Slider_TypedMat_AnisoRot" => asset.anisotropy_rotation,
            "Slider_TypedMat_SssStrength" => asset.subsurface_strength,
            "Slider_TypedMat_SssWrap" => asset.subsurface_wrap,
            "Slider_TypedMat_SssThick" => asset.subsurface_thickness,
            _ => return None,
        });
    }
    if id.starts_with("Slider_ShdProp_") {
        return shd_prop_info(state, app, id).map(|(v, _, _, _)| v);
    }
    if id.starts_with("Slider_TerrainBrush") {
        let b = &state.tools.terrain_brush;
        return Some(match id {
            "Slider_TerrainBrushRadius" => b.radius,
            "Slider_TerrainBrushStrength" => b.strength,
            "Slider_TerrainBrushFalloff" => b.falloff,
            "Slider_TerrainBrushDensity" => b.foliage_density,
            _ => return None,
        });
    }
    if let Some(bits) = id.split_once('@').and_then(|(_, b)| b.parse::<u64>().ok())
        && let Some(owner) = Entity::try_from_bits(bits)
        && let Some(d) = app.world.get::<me_render::DecalProjector>(owner)
    {
        if id.starts_with("Slider_DecalOpacity@") { return Some(d.opacity); }
        if id.starts_with("Slider_DecalFadeAngle@") { return Some(d.fade_angle); }
        if id.starts_with("Slider_DecalNormalStrength@") { return Some(d.normal_strength); }
        if id.starts_with("Slider_DecalRoughness@") { return Some(d.roughness); }
        if id.starts_with("Slider_DecalMetallic@") { return Some(d.metallic); }
    }
    let entity = state.inspected_entity()?;
    if id.starts_with("Slider_AdvPbr_") {
        let p = app.world.get::<me_render::AdvancedPbr3D>(entity)?;
        return Some(match id {
            "Slider_AdvPbr_Clearcoat" => p.clearcoat,
            "Slider_AdvPbr_ClearcoatRoughness" => p.clearcoat_roughness,
            "Slider_AdvPbr_Anisotropy" => p.anisotropy,
            "Slider_AdvPbr_AnisotropyRotation" => p.anisotropy_rotation,
            "Slider_AdvPbr_SssStrength" => p.subsurface_strength,
            "Slider_AdvPbr_SssWrap" => p.subsurface_wrap,
            "Slider_AdvPbr_SssThickness" => p.subsurface_thickness,
            "Slider_AdvPbr_SssColorR" => p.subsurface_color[0],
            "Slider_AdvPbr_SssColorG" => p.subsurface_color[1],
            "Slider_AdvPbr_SssColorB" => p.subsurface_color[2],
            _ => return None,
        });
    }
    if id.starts_with("Slider_Terrain") {
        let t = app.world.get::<me_render::Terrain3D>(entity)?;
        return Some(match id {
            "Slider_TerrainSizeX" => t.size_x,
            "Slider_TerrainSizeZ" => t.size_z,
            "Slider_TerrainMaxH" => t.max_height,
            "Slider_TerrainLodDist" => t.lod_distance_scale,
            "Slider_TerrainSkirt" => t.skirt_depth,
            "Slider_TerrainMaxLod" => t.max_lod_depth as f32,
            _ => return None,
        });
    }
    if id.starts_with("Slider_Lightmap") {
        let lm = app.world.get::<me_render::BakedLightmap3D>(entity)?;
        return Some(match id {
            "Slider_LightmapSlice" => lm.slice as f32,
            "Slider_LightmapIntensity" => lm.intensity,
            "Slider_LightmapUvScaleX" => lm.uv_scale[0],
            "Slider_LightmapUvScaleY" => lm.uv_scale[1],
            "Slider_LightmapUvOffX" => lm.uv_offset[0],
            "Slider_LightmapUvOffY" => lm.uv_offset[1],
            _ => return None,
        });
    }
    if id.starts_with("Slider_Water") {
        let w = app.world.get::<me_render::WaterSurface3D>(entity)?;
        return Some(match id {
            "Slider_WaterShallowR" => w.shallow_color[0],
            "Slider_WaterShallowG" => w.shallow_color[1],
            "Slider_WaterShallowB" => w.shallow_color[2],
            "Slider_WaterDeepR" => w.deep_color[0],
            "Slider_WaterDeepG" => w.deep_color[1],
            "Slider_WaterDeepB" => w.deep_color[2],
            "Slider_WaterDepthFade" => w.depth_fade_distance,
            "Slider_WaterWaveSpeed" => w.wave_speed,
            "Slider_WaterWaveScale" => w.wave_scale,
            "Slider_WaterWaveAmp" => w.wave_amplitude,
            "Slider_WaterNormalStr" => w.normal_strength,
            "Slider_WaterRefract" => w.refraction_strength,
            "Slider_WaterFresnel" => w.fresnel_power,
            "Slider_WaterRoughness" => w.specular_roughness,
            "Slider_WaterFoamDepth" => w.foam_depth,
            "Slider_WaterFoamR" => w.foam_color[0],
            "Slider_WaterFoamG" => w.foam_color[1],
            "Slider_WaterFoamB" => w.foam_color[2],
            "Slider_WaterSizeX" => w.plane_size[0],
            "Slider_WaterSizeZ" => w.plane_size[1],
            "Slider_WaterSubdiv" => w.subdivisions as f32,
            _ => return None,
        });
    }
    if id.starts_with("Slider_Sway") {
        let s = app.world.get::<me_render::FoliageSway3D>(entity)?;
        return Some(match id {
            "Slider_SwayBend" => s.bend_amplitude,
            "Slider_SwayFlutter" => s.flutter_amplitude,
            "Slider_SwayPivotY" => s.height_pivot_y,
            "Slider_SwayPhase" => s.phase_offset,
            _ => return None,
        });
    }
    if id == "Slider_TimelineSpeed" {
        return app.world.get::<me_scene::TimelineDirector>(entity).map(|d| d.speed);
    }
    if id == "Slider_TimelineScrub" {
        return app.world.get::<me_scene::TimelineDirector>(entity).map(|d| d.time);
    }
    if id == "Slider_W13NetObjSyncInterval" {
        return app.world.get::<me_scene::NetworkObject3D>(entity).map(|v| v.sync_interval_secs);
    }
    if id == "Slider_W13NetTfInterpDelay" {
        return app.world.get::<me_scene::NetworkTransform3D>(entity).map(|v| v.interpolation_delay_secs);
    }
    if id == "Slider_W13NetTfReconThresh" {
        return app.world.get::<me_scene::NetworkTransform3D>(entity).map(|v| v.reconciliation_threshold);
    }
    None
}

fn ext_apply(state: &mut EditorState, app: &mut App, id: &str, edit: super::NumberEdit, fraction: bool) -> bool {
    if !(ext_static_range(id).is_some() || id.starts_with("Slider_ShdProp_")) {
        return false;
    }
    let Some(current) = ext_read(state, app, id) else { return false; };
    let Some((min, max, power)) = ext_range_dynamic(state, app, id) else { return false; };
    let Some(input) = edit.resolve_for(current, 0, 1, 0) else {
        state.status_message = "Number is outside the supported range".into();
        return true;
    };
    if !fraction && whole_number(id) && input.fract() != 0.0 {
        state.status_message = "Number is outside the supported range".into();
        return true;
    }
    let unit = if fraction {
        input.clamp(0.0, 1.0)
    } else {
        let clamped = if whole_number(id) { input.round().clamp(min, max) } else { input.clamp(min, max) };
        let span = (max - min).max(1e-6);
        let linear = ((clamped - min) / span).clamp(0.0, 1.0);
        if (power - 1.0).abs() < 1e-4 || power <= 0.0 { linear } else { linear.powf(1.0 / power) }
    };
    if crate::inspector_wave12_actions::is_slider(id) {
        let val = if fraction { min + unit * (max - min) } else { input.clamp(min, max) };
        return crate::inspector_wave12_actions::apply_slider_number(state, app, id, val);
    }
    if id.starts_with("Slider_MatAssetAdv_") {
        return material_inspector::slider(id, unit, state);
    }
    if id.starts_with("Slider_AdvPbr_") {
        return crate::inspector_advanced_pbr::slider(id, unit, state, app);
    }
    if id.starts_with("Slider_TypedMat_") {
        return crate::asset_db::typed_material::editor::slider(id, unit, state);
    }
    if id.starts_with("Slider_ShdProp_") {
        return crate::mesh_inspector::shader_props::slider(id, unit, state, app);
    }
    if id.starts_with("Slider_Terrain") || id.starts_with("Slider_Lightmap") {
        return crate::inspector_terrain_3d::slider(id, unit, state, app);
    }
    if id.starts_with("Slider_Water") || id.starts_with("Slider_Sway") {
        return crate::inspector_environment_3d::slider(id, unit, state, app);
    }
    if id.starts_with("Slider_Decal") {
        return crate::inspector_decal::slider(state, app, id, unit);
    }
    if matches!(id, "Slider_TimelineSpeed" | "Slider_TimelineScrub") {
        return crate::inspector_timeline_director::slider(id, unit, state, app);
    }
    if id.starts_with("Slider_W13Net") {
        return crate::inspector_wave13::slider(id, unit, state, app);
    }
    false
}

pub(crate) fn read(state: &EditorState, app: &App, field: &str) -> Option<f32> {
    let id = control(field);
    let Some(n) = number(id, 0.0) else {
        return ext_read(state, app, id);
    };
    if id == "Slider_MultiSliderValue" {
        return super::header::common(state, app, |a, e| a.world.get::<me_scene::UiSlider>(e).map(|v| v.effective_values().effective_value)).flatten();
    }
    if n.kind == Kind::Material && let Some(mesh) = material_inspector::preview(state) {
        return Some((n.get)(&Value::Mesh(mesh, MaterialMaps::default())));
    }
    super::header::common(state, app, n.read).flatten()
}

pub(super) fn draft(state: &EditorState, app: &App, field: &str) -> Option<String> {
    if let Some(field) = super::light3d::shadow_number(field) { return super::light3d::shadow_draft(state, app, field); }
    let id = control(field);
    let Some(n) = number(id, 0.0) else {
        let v = ext_read(state, app, id)?;
        return Some(if whole_number(id) { (v.round() as i64).to_string() } else { v.to_string() });
    };
    if n.kind == Kind::Decal && state.inspected_entities().len() < 2 { return None; }
    if n.kind == Kind::Standard(Control::Scrollbar) && !standard::selection::independent(state, app) { return None; }
    if distance(id) && !distances_enabled(state, app) { return None; }
    if !material_inspector::active(state) && state.inspected_entities().iter().any(|&e| !super::multi_components::editable(state, e, n.kind) || !super::multi_components::exists(app, e, n.kind)) { return None; }
    Some(read(state, app, field).map_or_else(|| super::transforms::MIXED.to_owned(), |v| v.to_string()))
}

pub(crate) fn scrub_uv_with_modifiers(state: &mut EditorState, app: &mut App, field: &str, initial: Option<f32>, delta: f32, snap: bool) {
    let snap_val = |v: f32| if snap && delta != 0.0 { (v / 0.1).round() * 0.1 } else { v };
    if let Some(initial) = initial {
        set(state, app, field, snap_val(initial + delta), false);
    } else if let Some(n) = number(field, 0.0).filter(|n| n.kind == Kind::Material) {
        // Each frame starts at the captured values, including transient edits in Play.
        state.prefab_drag.get_or_insert_default();
        edit_selection(state, app, n.kind, |value| {
            let next = snap_val((n.get)(value) + delta);
            if next.is_finite() { (n.write)(value, next); }
        });
    }
}

/// Comfortable per-pixel drag delta scaled to a field's range.
pub(crate) fn scrub_step(field: &str) -> f32 {
    let bare = field.strip_prefix("Scrub_").unwrap_or(field);
    let Some((lo, hi)) = range(bare) else { return 0.01; };
    let span = (hi - lo).abs();
    if span <= 2.0 {
        0.005
    } else if span <= 20.0 {
        0.02
    } else if span <= 200.0 {
        0.1
    } else {
        (span * 0.001).clamp(0.25, 2.0)
    }
}

/// Scrub a numeric field horizontally with `Shift` (0.1x), `Alt` (10x), and `Ctrl` (snap) modifiers.
pub(crate) fn scrub_numeric_field_delta(
    state: &mut EditorState,
    app: &mut App,
    field: &str,
    base_val: f32,
    delta_px: f32,
    shift: bool,
    alt: bool,
    ctrl: bool,
) {
    if delta_px.abs() < 3.0 || !base_val.is_finite() || !delta_px.is_finite() { return; }
    let mult = if alt { 10.0 } else if shift { 0.1 } else { 1.0 };
    let bare = field.strip_prefix("Scrub_").unwrap_or(field);
    if let Some(axis) = super::transforms::Axis::parse(bare) {
        let [row, _] = axis.indices();
        let base_rate = if row == 1 { 0.5 } else { 0.02 };
        let raw = base_val + delta_px * base_rate * mult;
        let next = if ctrl {
            let step = match row { 0 => 1.0, 1 => 15.0, _ => 0.25 };
            (raw / step).round() * step
        } else {
            raw
        };
        if next.is_finite() { axis.apply(state, app, &super::NumberEdit::Set(next)); }
        return;
    }
    let rate = if range(bare).is_some() {
        scrub_step(bare)
    } else {
        base_val.abs().max(1.0) * 0.01
    };
    let raw = base_val + delta_px * rate * mult;
    let whole = whole_number(bare);
    let next = if ctrl {
        let step = if whole { 1.0 } else { 0.1 };
        (raw / step).round() * step
    } else if whole {
        raw.round()
    } else {
        raw
    };
    if next.is_finite() {
        apply_number(state, app, bare, super::NumberEdit::Set(next), false);
    }
}

pub(crate) fn set(state: &mut EditorState, app: &mut App, field: &str, input: f32, fraction: bool) -> bool {
    apply_number(state, app, field, super::NumberEdit::Set(input), fraction)
}

pub(super) fn apply_number(state: &mut EditorState, app: &mut App, field: &str, edit: super::NumberEdit, fraction: bool) -> bool {
    let id = control(field);
    let duration = if id == "Slider_TlTime" { duration(state, app) } else { 0.0 };
    let Some(n) = number(id, duration) else {
        return ext_apply(state, app, id, edit, fraction);
    };
    if n.kind == Kind::Decal && state.inspected_entities().len() < 2 { return true; }
    if n.kind == Kind::Standard(Control::Scrollbar) && !standard::selection::independent(state, app) { return true; }
    if distance(id) && !distances_enabled(state, app) { return true; }
    let change = |value: &mut Value, index: usize, count: usize, seed: u64| {
        let current = match value {
            Value::Slider(slider) if id == "Slider_MultiSliderValue" => slider.effective_values().effective_value,
            _ => (n.get)(value),
        };
        let input = edit.resolve_for(current, index, count, seed)?;
        if !fraction && current == input { return Some(()); }
        if !fraction && (whole_number(id) && input.fract() != 0.0
            || (id == "Slider_MultiMaskCutoff" && !(0.0..=1.0).contains(&input))
            || (n.kind == Kind::Decal && id != "Slider_MultiDecalOrder" && !(n.min..=n.max).contains(&input))) { return None; }
        if id == "Slider_MultiSliderValue" && let Value::Slider(slider) = value {
            slider.value = if fraction { standard::value_at(slider, input) } else { input };
            slider.normalize_values();
            return Some(());
        }
        // A useful drag span need not cap authored values accepted by the renderer.
        let next = if fraction {
            n.min + input.clamp(0.0, 1.0) * (n.max - n.min)
        } else {
            match id {
                "Slider_CamFov" => input.clamp(15.0, 140.0),
                "Slider_CamOrtho" => input.clamp(0.01, 10000.0),
                "Slider_CamNear" | "Slider_CamFar" => input,
                "Slider_DirLightIntensity" | "Slider_LightIntensity" | "Slider_MultiLight2DIntensity" => input.max(0.0),
                "Slider_LightRange" | "Slider_MultiLight2DOuterRadius" => input.max(0.05),
                "Slider_MultiDecalOrder" => input.round().clamp(i32::MIN as f32, i32::MAX as f32),
                "Slider_TlDur" => input.max(0.5),
                "Slider_TlTime" | "Slider_MultiMinDistance" | "Slider_MultiMaxDistance" => input,
                _ if n.kind == Kind::SpotLight => input,
                _ => input.clamp(n.min, n.max),
            }
        };
        let next = if let Value::Camera(cam) = value { super::camera::clip_value(cam, id, next) } else { next };
        if !next.is_finite() { return None; }
        (n.write)(value, if whole_number(id) { next.round() } else { next });
        match value {
            Value::Spot(light) => {
                if id == "Slider_SpotInnerAngle" { light.outer_angle_deg = light.outer_angle_deg.max(light.inner_angle_deg); }
                *light = light.normalized();
            }
            Value::AudioSource(source) if distance(id) => {
                (source.min_distance, source.max_distance) = crate::state::audio::actions::normalized_distance(source.min_distance, source.max_distance);
            }
            Value::Timeline(tl) => tl.time = tl.time.clamp(0.0, tl.duration.max(0.0)),
            Value::CanvasGroup(group) => *group = group.normalized(),
            Value::Decal(decal) if !decal.is_valid() => return None,
            Value::Slider(slider) => slider.normalize_values(),
            _ => {}
        }
        Some(())
    };
    let mut invalid = false;
    if n.kind == Kind::Material && material_inspector::active(state) {
        material_inspector::edit_mesh(state, |mesh| {
            let mut value = Value::Mesh(*mesh, MaterialMaps::default());
            invalid = change(&mut value, 0, 1, 0).is_none();
            if !invalid && let Value::Mesh(next, _) = value { *mesh = next; }
        });
    } else {
        let targets = state.inspected_entities().to_vec();
        if targets.is_empty() { return false; }
        let count = targets.len();
        edit_targets(state, app, &targets, n.kind, |_, values| {
            let result = values.iter_mut().enumerate().try_for_each(|(idx, v)| {
                let seed = targets[idx].to_bits();
                change(v, idx, count, seed)
            });
            invalid = result.is_none();
            result
        });
    }
    if invalid { state.status_message = "Number is outside the supported range".into(); }
    true
}
