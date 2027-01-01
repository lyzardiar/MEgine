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
    number(control(id), 0.0).map(|n| (n.min, n.max))
}

fn control(field: &str) -> &str {
    match field.strip_suffix("_Val").unwrap_or(field) {
        "Slider_TlScrub" => "Slider_TlTime",
        "Slider_TlClipDur" => "Slider_TlDur",
        id => id,
    }
}

pub(crate) fn supports(field: &str) -> bool {
    field == "MultiSortingGroupOrder_Val" || super::light3d::shadow_number(field).is_some() || number(control(field), 0.0).is_some()
}

pub(crate) fn whole_number(field: &str) -> bool {
    matches!(control(field), "Slider_MultiPriority" | "Slider_MultiDecalOrder" | "MultiSortingGroupOrder")
}

pub(crate) fn read(state: &EditorState, app: &App, field: &str) -> Option<f32> {
    let n = number(control(field), 0.0)?;
    if control(field) == "Slider_MultiSliderValue" {
        return super::header::common(state, app, |a, e| a.world.get::<me_scene::UiSlider>(e).map(|v| v.effective_values().effective_value)).flatten();
    }
    if n.kind == Kind::Material && let Some(mesh) = material_inspector::preview(state) {
        return Some((n.get)(&Value::Mesh(mesh, MaterialMaps::default())));
    }
    super::header::common(state, app, n.read).flatten()
}

pub(super) fn draft(state: &EditorState, app: &App, field: &str) -> Option<String> {
    if let Some(field) = super::light3d::shadow_number(field) { return super::light3d::shadow_draft(state, app, field); }
    let n = number(control(field), 0.0)?;
    if n.kind == Kind::Decal && state.inspected_entities().len() < 2 { return None; }
    if n.kind == Kind::Standard(Control::Scrollbar) && !standard::selection::independent(state, app) { return None; }
    if distance(control(field)) && !distances_enabled(state, app) { return None; }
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
    let rate = range(bare)
        .map(|(lo, hi)| ((hi - lo).abs()).max(1.0) * 0.005)
        .unwrap_or_else(|| base_val.abs().max(1.0) * 0.01);
    let raw = base_val + delta_px * rate * mult;
    let next = if ctrl {
        let step = if whole_number(bare) { 1.0 } else { 0.1 };
        (raw / step).round() * step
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
    let Some(n) = number(id, duration) else { return false; };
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
