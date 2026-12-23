//! Common transaction boundary for Inspector edits, pointer previews and numeric entry.
use super::components::Value;
use crate::asset_db::material_inspector;
use crate::state::{CompKind as Kind, EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::MeshRenderer;
use me_scene::{MaterialMaps, TransactionBatch};

pub(crate) struct Preview {
    entity: Entity,
    inspected: Option<Entity>,
    kind: Kind,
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
        Value::Directional(v) => set!(me_render::DirectionalLight, v),
        Value::Point(v) => set!(me_render::PointLight, v),
        Value::Spot(v) => set!(me_render::SpotLight, v),
        Value::Camera(v) => set!(me_render::Camera3D, v),
        Value::Body3D(v) => set!(me_physics::RigidBody3D, v),
        Value::Collider3D(v) => set!(me_physics::Collider3D, v),
        Value::Body2D(v) => set!(me_physics::RigidBody2D, v),
        Value::Collider2D(v) => set!(me_physics::Collider2D, v),
        Value::AudioSource(v) => set!(me_audio::AudioSource, v.as_ref().into()),
        Value::AudioListener(v) => set!(me_audio::AudioListener, v.into()),
        Value::Timeline(v) => set!(me_anim::TimelinePlayer, *v),
        Value::Transform(v) => set!(LocalTransform, v),
        Value::Animator(v) => set!(me_anim::AnimatorController, *v),
    }
}

impl Preview {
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
        app.tick_edit_only();
    }

    fn commit(self, state: &mut EditorState, app: &mut App, value: Value) {
        if value == self.before { return; }
        let transform = self.sample(&value).filter(|tr| self.transform != Some(*tr));
        let mut ops = vec![value.op(self.entity)];
        if let Some(tr) = transform { ops.push(Value::Transform(tr).op(self.entity)); }
        state.commit_tx(app, TransactionBatch { label: format!("Edit {}", self.kind.label()), ops });
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, commit: bool) {
        let next = Value::read(app, self.entity, self.kind);
        if let Some(tr) = self.transform { set_live(app, self.entity, Value::Transform(tr)); }
        set_live(app, self.entity, self.before.clone());
        if commit && self.inspected == state.inspected_entity() && !state.locked_entities.contains(&self.entity.to_bits())
            && let Some(value) = next && value != self.before
        {
            self.commit(state, app, value);
        } else {
            if self.kind == Kind::Timeline { crate::tool_state::SelectedKeyframe::sync(state, app); }
            app.tick_edit_only();
        }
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
    if state.locked_entities.contains(&e.to_bits()) { return None; }
    let inspected = state.inspected_entity();
    if let Some(preview) = state.prefab_drag.as_ref().and_then(|drag| drag.component.as_ref()) {
        if preview.entity != e || preview.kind != kind || preview.inspected != inspected { return None; }
        let mut value = preview.before.clone();
        let result = change(state, &mut value);
        state.prefab_drag.as_ref()?.component.as_ref()?.apply(app, value);
        return Some(result);
    }
    let before = Value::read(app, e, kind)?;
    let transform = if kind == Kind::Timeline { app.world.get::<LocalTransform>(e).copied() } else { None };
    let mut value = before.clone();
    let result = change(state, &mut value);
    let preview = Preview { entity: e, inspected, kind, before, transform };
    if let Some(drag) = state.prefab_drag.as_mut() {
        preview.apply(app, value);
        drag.component = Some(Box::new(preview));
    } else if state.is_playing {
        preview.apply(app, value);
    } else { preview.commit(state, app, value); }
    Some(result)
}

pub(crate) fn mesh(state: &mut EditorState, app: &mut App, e: Entity, change: impl FnOnce(&mut MeshRenderer)) {
    material(state, app, e, |m, _| change(m));
}

pub(crate) fn material(state: &mut EditorState, app: &mut App, e: Entity, change: impl FnOnce(&mut MeshRenderer, &mut MaterialMaps)) {
    edit(state, app, e, Kind::Material, |v| if let Value::Mesh(m, maps) = v { change(m, maps); });
}

struct Number {
    kind: Kind,
    min: f32,
    max: f32,
    slot: fn(&mut Value) -> &mut f32,
}

// Keep pointer positions, typed values and the displayed track on the same scale.
fn number(id: &str, duration: f32) -> Option<Number> {
    macro_rules! bind {
        ($kind:ident, $variant:ident.$member:ident $([$index:literal])?, $min:expr, $max:expr) => {
            Number { kind: Kind::$kind, min: $min, max: $max, slot: |v| {
                let Value::$variant(c, ..) = v else { unreachable!("mismatched Inspector binding") };
                &mut c.$member $([$index])?
            } }
        };
    }
    Some(match id {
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
        "Slider_CamNear" => bind!(Camera, Camera.near, 0.02, 5.0),
        "Slider_CamFar" => bind!(Camera, Camera.far, 20.0, 2000.0),
        "Slider_TlTime" => bind!(Timeline, Timeline.time, 0.0, duration.max(0.0)),
        "Slider_TlDur" => bind!(Timeline, Timeline.duration, 0.5, 30.0),
        _ => return None,
    })
}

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

pub(crate) fn supports(field: &str) -> bool { number(control(field), 0.0).is_some() }

pub(crate) fn read(state: &EditorState, app: &App, field: &str) -> Option<f32> {
    let n = number(control(field), 0.0)?;
    let mut value = if n.kind == Kind::Material && let Some(mesh) = material_inspector::preview(state) {
        Value::Mesh(mesh, MaterialMaps::default())
    } else { Value::read(app, state.inspected_entity()?, n.kind)? };
    Some(*(n.slot)(&mut value))
}

pub(crate) fn set(state: &mut EditorState, app: &mut App, field: &str, input: f32, fraction: bool) -> bool {
    let id = control(field);
    let duration = if id == "Slider_TlTime" { state.inspected_entity().and_then(|e| app.world.get::<me_anim::TimelinePlayer>(e)).map_or(0.0, |tl| tl.duration) } else { 0.0 };
    let Some(n) = number(id, duration) else { return false; };
    if !input.is_finite() { return true; }
    let change = |value: &mut Value| {
        let slot = (n.slot)(value);
        if !fraction && *slot == input { return; }
        // A useful drag span need not cap authored values accepted by the renderer.
        *slot = if fraction {
            n.min + input.clamp(0.0, 1.0) * (n.max - n.min)
        } else {
            match id {
                "Slider_CamFov" => input.clamp(15.0, 140.0),
                "Slider_CamNear" | "Slider_CamFar" => input.max(0.01),
                "Slider_DirLightIntensity" | "Slider_LightIntensity" => input.max(0.0),
                "Slider_LightRange" => input.max(0.05),
                "Slider_TlDur" => input.max(0.5),
                _ if n.kind == Kind::SpotLight => input,
                _ => input.clamp(n.min, n.max),
            }
        };
        match value {
            Value::Spot(light) => {
                if id == "Slider_SpotInnerAngle" { light.outer_angle_deg = light.outer_angle_deg.max(light.inner_angle_deg); }
                *light = light.normalized();
            }
            Value::Camera(cam) if id == "Slider_CamNear" => cam.near = cam.near.min((cam.far - 0.01).max(0.01)),
            Value::Camera(cam) if id == "Slider_CamFar" => cam.far = cam.far.max(cam.near + 0.01),
            Value::Timeline(tl) => tl.time = tl.time.clamp(0.0, tl.duration.max(0.0)),
            _ => {}
        }
    };
    if n.kind == Kind::Material && material_inspector::active(state) {
        material_inspector::edit_mesh(state, |mesh| {
            let mut value = Value::Mesh(*mesh, MaterialMaps::default());
            change(&mut value);
            if let Value::Mesh(next, _) = value { *mesh = next; }
        });
    } else if let Some(e) = state.inspected_entity() { edit(state, app, e, n.kind, change); }
    else { return false; }
    true
}
