use crate::lighting_panel::find_sun_entity;
use crate::state::{ColorTarget, EditorState, euler_deg_to_quat, quat_to_euler_deg};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{DirectionalLight, PointLight, SpotLight};
use me_scene::{SceneOp, TransactionBatch, transaction::{DirectionalShadowField, Light3DEdit}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind { Directional, Point }

pub(crate) struct ShadowControl {
    pub field: DirectionalShadowField,
    pub label: &'static str,
    pub number: &'static str,
    pub clear: &'static str,
}

pub(crate) const SHADOW_CONTROLS: [ShadowControl; 4] = [
    ShadowControl { field: DirectionalShadowField::Strength, label: "Shadow Strength", number: "Slider_DirShadowStrength_Val", clear: "ClearDirShadowStrength" },
    ShadowControl { field: DirectionalShadowField::Distance, label: "Shadow Distance (m)", number: "Slider_DirShadowDistance_Val", clear: "ClearDirShadowDistance" },
    ShadowControl { field: DirectionalShadowField::Bias, label: "Shadow Bias", number: "Slider_DirShadowBias_Val", clear: "ClearDirShadowBias" },
    ShadowControl { field: DirectionalShadowField::NormalBias, label: "Shadow Normal Bias (m)", number: "Slider_DirShadowNormalBias_Val", clear: "ClearDirShadowNormalBias" },
];

pub(crate) const SHADOW_DEFAULT_TEXT: &str = "Default";

#[derive(Clone, Copy, PartialEq)]
enum Value {
    Property(Light3DEdit),
    Spot(SpotLight),
    Rotation([f32; 4]),
}

impl Value {
    fn current(self, app: &App, entity: Entity) -> Option<Self> {
        Some(match self {
            Self::Property(value) => Self::Property(value.current(&app.world, entity)?),
            Self::Spot(_) => Self::Spot(*app.world.get::<SpotLight>(entity)?),
            Self::Rotation(_) => Self::Rotation(app.world.get::<LocalTransform>(entity)?.rotation),
        })
    }

    fn preview(self, app: &mut App, entity: Entity) -> bool {
        match self {
            Self::Property(value) => value.preview(&mut app.world, entity),
            Self::Spot(value) => {
                let Some(mut light) = app.world.get_mut::<SpotLight>(entity) else { return false };
                *light = value;
                true
            }
            Self::Rotation(rotation) => {
                let Some(mut local) = app.world.get_mut::<LocalTransform>(entity) else { return false };
                local.rotation = rotation;
                true
            }
        }
    }

    fn prefab_key(self) -> &'static str {
        match self {
            Self::Property(Light3DEdit::DirectionalColor(_)) => "dir_light.color",
            Self::Property(Light3DEdit::DirectionalIntensity(_)) => "dir_light.intensity",
            Self::Property(Light3DEdit::DirectionalShadows(_)) => "dir_light.cast_shadows",
            Self::Property(Light3DEdit::DirectionalShadow(field, _)) => field.prefab_key(),
            Self::Property(Light3DEdit::PointColor(_)) => "point_light.color",
            Self::Property(Light3DEdit::PointIntensity(_)) => "point_light.intensity",
            Self::Property(Light3DEdit::PointRange(_)) => "point_light.range",
            Self::Spot(_) => "spot_light",
            Self::Rotation(_) => "transform.rotation",
        }
    }

    fn commit(self, state: &mut EditorState, app: &mut App, entity: Entity) {
        let op = match self {
            Self::Property(value) => SceneOp::SetLight3D { entity_bits: entity.to_bits(), value },
            Self::Spot(light) => SceneOp::SetSpotLight { entity_bits: entity.to_bits(), light },
            Self::Rotation(rotation) => {
                let Some(local) = app.world.get::<LocalTransform>(entity) else { return };
                SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: local.translation,
                    rotation, scale: local.scale }
            }
        };
        let label = match self {
            Self::Property(Light3DEdit::DirectionalColor(_) | Light3DEdit::PointColor(_)) => "Set Light Color",
            Self::Property(Light3DEdit::DirectionalIntensity(_) | Light3DEdit::PointIntensity(_)) => "Set Light Intensity",
            Self::Property(Light3DEdit::DirectionalShadows(_)) => "Set Light Cast Shadows",
            Self::Property(Light3DEdit::DirectionalShadow(_, None)) => "Clear Directional Shadow Override",
            Self::Property(Light3DEdit::DirectionalShadow(_, Some(_))) => "Set Directional Shadow Override",
            Self::Property(Light3DEdit::PointRange(_)) => "Set Point Light Range",
            Self::Spot(_) => "Edit Spot Light",
            Self::Rotation(_) => "Rotate Directional Light",
        };
        state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] });
    }
}

pub(crate) struct Drag { entity: Entity, before: Value, last: Value }

impl Drag {
    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, commit: bool) {
        if self.last.current(app, self.entity) != Some(self.last) { return; }
        if self.before.preview(app, self.entity) {
            if commit && self.before != self.last && editable(state, self.entity) {
                self.last.commit(state, app, self.entity);
            } else {
                app.tick_edit_only();
            }
        }
    }
}

pub(super) fn spot_slider_origin(state: &EditorState, app: &App, entity: Entity) -> Option<SpotLight> {
    // Normalizing either cone angle can change the other. Recompute both from the press.
    if let Some(Drag { entity: owner, before: Value::Spot(light), .. }) = state.prefab_drag.as_ref().and_then(|session| session.light.as_ref())
        && *owner == entity { return Some(*light); }
    app.world.get::<SpotLight>(entity).copied()
}

pub(super) fn set_spot(state: &mut EditorState, app: &mut App, entity: Entity, light: SpotLight) {
    edit(state, app, entity, Value::Spot(light.normalized()));
}

fn editable(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !state.locked_entities.contains(&entity.to_bits())
}

fn edit(state: &mut EditorState, app: &mut App, entity: Entity, value: Value) {
    if !editable(state, entity) { return; }
    if crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, value.prefab_key()) {
        state.status_message = "Nested placement is locked in the scene".into();
        return;
    }
    let Some(before) = value.current(app, entity) else { return };
    if value == before { return; }
    if let Some(session) = &mut state.prefab_drag {
        if !session.can_stage_light() { return; }
        if let Some(drag) = &mut session.light {
            if drag.entity != entity || drag.last.prefab_key() != value.prefab_key() || before != drag.last { return; }
            if value.preview(app, entity) { drag.last = value; }
        } else if value.preview(app, entity) {
            session.light = Some(Drag { entity, before, last: value });
        }
        app.tick_edit_only();
    } else {
        value.commit(state, app, entity);
    }
}

pub(crate) fn shadow_number(id: &str) -> Option<DirectionalShadowField> {
    SHADOW_CONTROLS.iter().find(|control| control.number == id).map(|control| control.field)
}

pub(crate) fn shadow_editable(state: &EditorState, app: &App, entity: Entity, field: DirectionalShadowField) -> bool {
    editable(state, entity) && !crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, field.prefab_key())
}

pub(super) fn shadow_draft(state: &EditorState, app: &App, field: DirectionalShadowField) -> Option<String> {
    let entity = state.inspected_entity()?;
    if !shadow_editable(state, app, entity, field) { return None; }
    let light = app.world.get::<DirectionalLight>(entity)?;
    Some(field.get(light).map_or_else(|| SHADOW_DEFAULT_TEXT.into(), |value| value.to_string()))
}

pub(super) fn set_shadow_number(state: &mut EditorState, app: &mut App, field: DirectionalShadowField, input: f32) {
    if let (Some(entity), Some(value)) = (state.inspected_entity(), field.normalize(input)) {
        edit(state, app, entity, Value::Property(Light3DEdit::DirectionalShadow(field, Some(value))));
    }
}

pub(super) fn clear_shadow(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(control) = SHADOW_CONTROLS.iter().find(|control| control.clear == name) else { return false; };
    if let Some(entity) = state.inspected_entity() {
        edit(state, app, entity, Value::Property(Light3DEdit::DirectionalShadow(control.field, None)));
    }
    true
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(id, "Slider_DirLightIntensity" | "Slider_PointLightIntensity" | "Slider_LightRange"
        | "Slider_LightIntensity" | "Slider_SunIntensity" | "Slider_SunPitch" | "Slider_SunYaw") { return false; }
    if !t.is_finite() { return true; }
    let t = t.clamp(0.0, 1.0);
    let entity = if id.starts_with("Slider_Sun") { find_sun_entity(app) } else { state.inspected_entity() };
    let Some(entity) = entity else { return true };
    use Light3DEdit as Field;
    let value = match id {
        "Slider_DirLightIntensity" | "Slider_SunIntensity" => Value::Property(Field::DirectionalIntensity(t * 10.0)),
        "Slider_LightIntensity" if app.world.get::<DirectionalLight>(entity).is_some() => Value::Property(Field::DirectionalIntensity(t * 10.0)),
        "Slider_LightIntensity" | "Slider_PointLightIntensity" => Value::Property(Field::PointIntensity(t * 40.0)),
        "Slider_LightRange" => Value::Property(Field::PointRange(0.5 + t * 59.5)),
        "Slider_SunPitch" | "Slider_SunYaw" => {
            let Some(local) = app.world.get::<LocalTransform>(entity) else { return true };
            let mut degrees = quat_to_euler_deg(local.rotation);
            if id == "Slider_SunPitch" { degrees[0] = -85.0 + t * 170.0; }
            else { degrees[1] = -180.0 + t * 360.0; }
            Value::Rotation(euler_deg_to_quat(degrees))
        }
        _ => unreachable!("light slider matched above"),
    };
    edit(state, app, entity, value);
    true
}

pub(crate) fn toggle_shadows(state: &mut EditorState, app: &mut App, entity: Entity) {
    if let Some(light) = app.world.get::<DirectionalLight>(entity) {
        edit(state, app, entity, Value::Property(Light3DEdit::DirectionalShadows(!light.cast_shadows)));
    }
}

pub(crate) fn color_target(name: &str, state: &EditorState, app: &App) -> Option<ColorTarget> {
    let entity = state.inspected_entity()?;
    let kind = match name {
        "OpenColor_DirLight" => LightKind::Directional,
        "OpenColor_PointLight" => LightKind::Point,
        "OpenColor_Light" if app.world.get::<DirectionalLight>(entity).is_some() => LightKind::Directional,
        "OpenColor_Light" => LightKind::Point,
        _ => return None,
    };
    color(app, entity, kind).map(|_| ColorTarget::LightColor(entity, kind))
}

pub(crate) fn color(app: &App, entity: Entity, kind: LightKind) -> Option<[f32; 4]> {
    let [r, g, b] = match kind {
        LightKind::Directional => app.world.get::<DirectionalLight>(entity)?.color,
        LightKind::Point => app.world.get::<PointLight>(entity)?.color,
    };
    Some([r, g, b, 1.0])
}

pub(crate) fn set_color(state: &mut EditorState, app: &mut App, entity: Entity, kind: LightKind, rgba: [f32; 4]) {
    let rgb = [rgba[0], rgba[1], rgba[2]];
    if !rgb.into_iter().all(|channel| (0.0..=256.0).contains(&channel)) { return; }
    let value = match kind {
        LightKind::Directional => Light3DEdit::DirectionalColor(rgb),
        LightKind::Point => Light3DEdit::PointColor(rgb),
    };
    edit(state, app, entity, Value::Property(value));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_actions::{apply_slider_value, handle_unity_command, route_dynamic_click};
    use me_ecs::{ParentEntity, SceneActive, WorldTransform};
    use me_scene::TransactionLog;

    #[test]
    fn light3d_inspector_and_sun_share_atomic_undo_and_keep_the_displayed_target() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        let parent = app.world.spawn(SceneActive(false)).id();
        let disabled = app.world.spawn((DirectionalLight::default(), WorldTransform::IDENTITY, ParentEntity(parent))).id();
        let sun = app.world.spawn((DirectionalLight::default(), PointLight::default(),
            LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let other = app.world.spawn_empty().id();
        app.tick_edit_only();
        assert_eq!(find_sun_entity(&app), Some(sun));
        state.select_entity(Some(sun), &app);
        let undo = |app: &App| app.world.resource::<TransactionLog>().undo_len();
        let count = undo(&app);
        let directional = |app: &App| *app.world.get::<DirectionalLight>(sun).unwrap();
        let point = |app: &App| *app.world.get::<PointLight>(sun).unwrap();
        let intensity = directional(&app).intensity;

        crate::prefab_input::begin(&mut state, &mut app);
        apply_slider_value("Slider_SunIntensity", 0.4, &mut state, &mut app);
        apply_slider_value("Slider_SunIntensity", 0.6, &mut state, &mut app);
        assert_eq!(undo(&app), count);
        assert_eq!(directional(&app).intensity, 6.0);
        assert!(crate::prefab_input::finish(&mut app, &mut state, true));
        assert_eq!(undo(&app), count + 1);
        state.undo(&mut app).unwrap();
        assert_eq!(directional(&app).intensity, intensity);
        assert_eq!(app.world.get::<DirectionalLight>(disabled).unwrap().intensity, intensity);

        crate::prefab_input::begin(&mut state, &mut app);
        apply_slider_value("Slider_PointLightIntensity", 0.75, &mut state, &mut app);
        assert_eq!(point(&app).intensity, 30.0);
        assert!(crate::prefab_input::finish(&mut app, &mut state, false));
        assert_eq!(point(&app).intensity, PointLight::default().intensity);
        assert_eq!(directional(&app).intensity, intensity);

        assert!(handle_unity_command("OpenColor_PointLight", &mut state, &mut app, None));
        state.selected = Some(other);
        crate::color_picker::apply_color(&mut app, &mut state, [0.2, 0.3, 0.4, 1.0]);
        assert_eq!(point(&app).color, PointLight::default().color);
        state.selected = Some(sun);
        crate::color_picker::apply_color(&mut app, &mut state, [0.2, 0.3, 0.4, 1.0]);
        assert_eq!(point(&app).color, [0.2, 0.3, 0.4]);
        assert_eq!(directional(&app).color, DirectionalLight::default().color);
        state.undo(&mut app).unwrap();
        assert_eq!(point(&app).color, PointLight::default().color);

        assert!(handle_unity_command("DirLightShadowsToggle", &mut state, &mut app, None));
        assert!(!directional(&app).cast_shadows);
        assert!(handle_unity_command("SunShadowsToggle", &mut state, &mut app, None));
        assert!(directional(&app).cast_shadows);
        state.undo(&mut app).unwrap();
        assert!(!directional(&app).cast_shadows);
        state.undo(&mut app).unwrap();
        assert!(directional(&app).cast_shadows);

        crate::prefab_input::begin(&mut state, &mut app);
        apply_slider_value("Slider_SunYaw", 0.75, &mut state, &mut app);
        assert!(crate::prefab_input::finish(&mut app, &mut state, true));
        assert_ne!(app.world.get::<LocalTransform>(sun).unwrap().rotation, LocalTransform::IDENTITY.rotation);
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<LocalTransform>(sun).unwrap().rotation, LocalTransform::IDENTITY.rotation);

        route_dynamic_click(&format!("LightingSelect_Point_{}", other.to_bits()), false, &mut state, &mut app, None);
        assert_eq!(state.selected, Some(sun), "a stale row cannot select a non-light entity");
        route_dynamic_click(&format!("LightingSelect_Directional_{}", disabled.to_bits()), false, &mut state, &mut app, None);
        assert_eq!(state.selected, Some(disabled), "disabled authored lights remain selectable");
    }
}

#[cfg(test)]
#[test]
fn light3d_linked_instance_grabs_one_override_and_undo_restores_the_source() {
    use crate::control_actions::apply_slider_value;
    use me_scene::{PrefabInstanceNode, TransactionLog};
    use std::{fs, path::Path};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let ron = r#"(
        schema_version: 25, name: "Sun", entities: [(
            stable_id: 10, name: "Sun", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            dir_light: Some((color: (1.0, 1.0, 1.0), intensity: 2.0, cast_shadows: true)),
        )],
    )"#;
    let source = me_asset::create_prefab_asset(project.path(), "assets/Sun.prefab.ron", ron.as_bytes()).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.path().to_owned(), assets);
    state.new_2d_scene(&mut app);
    state.open_asset(&source.path, &mut app, None);
    let entity = state.selected.unwrap();
    let overridden = |app: &App| app.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.contains("dir_light.intensity");
    let intensity = |app: &App| app.world.get::<DirectionalLight>(entity).unwrap().intensity;
    let count = app.world.resource::<TransactionLog>().undo_len();

    crate::prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_DirLightIntensity", 0.5, &mut state, &mut app);
    apply_slider_value("Slider_DirLightIntensity", 0.6, &mut state, &mut app);
    assert_eq!(intensity(&app), 6.0);
    assert!(!overridden(&app));
    assert!(crate::prefab_input::finish(&mut app, &mut state, true));
    assert!(overridden(&app));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(intensity(&app), 2.0);
    assert!(!overridden(&app));
    state.redo(&mut app).unwrap();
    assert_eq!(intensity(&app), 6.0);
    assert!(overridden(&app));

    let distance = |app: &App| app.world.get::<DirectionalLight>(entity).unwrap().shadow_distance;
    let distance_override = |app: &App| app.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.contains("dir_light.shadow_distance");
    let control = &SHADOW_CONTROLS[1];
    crate::inspector_actions::begin_number_edit(&mut state, &app, control.number);
    assert_eq!(state.numeric_draft, SHADOW_DEFAULT_TEXT);
    state.numeric_draft = "90".into();
    crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
    assert_eq!(distance(&app), Some(90.0));
    assert!(distance_override(&app));
    assert!(overridden(&app));
    assert!(crate::control_actions::handle_unity_command(control.clear, &mut state, &mut app, None));
    assert_eq!(distance(&app), None);
    assert!(!distance_override(&app));
    state.undo(&mut app).unwrap();
    assert_eq!(distance(&app), Some(90.0));
    assert!(distance_override(&app));
    state.redo(&mut app).unwrap();
    assert_eq!(distance(&app), None);
    assert!(!distance_override(&app));
    assert!(overridden(&app));
}
