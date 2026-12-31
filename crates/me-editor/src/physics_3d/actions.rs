use crate::canvas_ops::next_sibling;
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, SettingsCategory, ViewportTab};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsSettings3D, RigidBody3D};
use me_scene::transaction::Physics3DPreset;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
pub(super) const AXES: [&str; 3] = ["X", "Y", "Z"];
pub(super) const LOCKS: [&str; 3] = ["Chk_Rb3dLockRotX", "Chk_Rb3dLockRotY", "Chk_Rb3dLockRotZ"];
pub(crate) const DIRECTIONS: [&str; 3] = ["Seg_Col3dCapsuleAxis_X", "Seg_Col3dCapsuleAxis_Y", "Seg_Col3dCapsuleAxis_Z"];
pub(super) const PRESETS: [(&str, &str, [f32; 3]); 3] = [
    ("ResetGravityBtn", "Reset Earth", [0.0, -9.81, 0.0]),
    ("MoonGravityBtn", "Moon (-1.62)", [0.0, -1.62, 0.0]),
    ("ZeroGravityBtn", "Zero-G", [0.0; 3]),
];
const CREATE: [(&str, &str, Physics3DPreset); 4] = [
    ("CreatePhys3dDynBoxBtn", "Physics Dynamic Box", Physics3DPreset::DynamicBox),
    ("CreatePhys3dStaticFloorBtn", "Physics Static Floor", Physics3DPreset::StaticFloor),
    ("CreatePhys3dTriggerZoneBtn", "Physics Trigger Zone 3D", Physics3DPreset::TriggerZone),
    ("CreatePhys3dHingePendulumBtn", "Physics Hinge Pendulum 3D", Physics3DPreset::HingePendulum),
];
const ADD: [(&str, char, &str); 4] = [
    ("AddComp_RigidBody", ic::PACKAGE, "Rigidbody 3D"),
    ("AddComp_BoxCollider3D", ic::BOX, "Box Collider 3D"),
    ("AddComp_SphereCollider3D", ic::CIRCLE, "Sphere Collider 3D"),
    ("AddComp_CapsuleCollider3D", ic::SHAPES, "Capsule Collider 3D"),
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field { Gravity, GravityScale, LinDamp, AngDamp, LinVel, AngVel, Half, Offset, Radius, HalfHeight, Friction, Bounce, Density }

impl Field {
    const ALL: [Self; 13] = [Self::Gravity, Self::GravityScale, Self::LinDamp, Self::AngDamp, Self::LinVel, Self::AngVel, Self::Half, Self::Offset, Self::Radius, Self::HalfHeight, Self::Friction, Self::Bounce, Self::Density];

    pub(crate) fn ids(self) -> &'static [&'static str] {
        match self {
            Self::Gravity => &["Input_Phys3dGravX", "Input_Phys3dGravY", "Input_Phys3dGravZ"],
            Self::GravityScale => &["Input_Rb3dGravityScale"],
            Self::LinDamp => &["Input_Rb3dLinDamp"], Self::AngDamp => &["Input_Rb3dAngDamp"],
            Self::LinVel => &["Input_Rb3dLinVelX", "Input_Rb3dLinVelY", "Input_Rb3dLinVelZ"],
            Self::AngVel => &["Input_Rb3dAngVelX", "Input_Rb3dAngVelY", "Input_Rb3dAngVelZ"],
            Self::Half => &["Input_Col3dHalfX", "Input_Col3dHalfY", "Input_Col3dHalfZ"],
            Self::Offset => &["Input_Col3dOffsetX", "Input_Col3dOffsetY", "Input_Col3dOffsetZ"],
            Self::Radius => &["Input_Col3dRadius"], Self::HalfHeight => &["Input_Col3dHalfHeight"],
            Self::Friction => &["Input_Col3dFriction"], Self::Bounce => &["Input_Col3dBounce"], Self::Density => &["Input_Col3dDensity"],
        }
    }

    pub(crate) fn parse(id: &str) -> Option<(Self, usize)> { Self::ALL.into_iter().find_map(|field| field.ids().iter().position(|&candidate| candidate == id).map(|axis| (field, axis))) }

    pub(crate) fn validate(self, value: f32) -> Result<f32, &'static str> {
        if !value.is_finite() { return Err("Enter a finite number"); }
        match self {
            Self::Half if value < 0.0001 => Err("Half extent must be >= 0.0001"),
            Self::Radius if value < 0.0001 => Err("Radius must be >= 0.0001"),
            Self::Density if value < 0.0001 => Err("Density must be >= 0.0001"),
            Self::LinDamp | Self::AngDamp if value < 0.0 => Err("Damping must be >= 0.0"),
            Self::HalfHeight | Self::Friction if value < 0.0 => Err("Value must be >= 0.0"),
            Self::Bounce if !(0.0..=1.0).contains(&value) => Err("Bounciness must be between 0 and 1"),
            _ => Ok(value),
        }
    }

    pub(super) fn fallback(self, axis: usize, value: f32) -> Option<f32> {
        if self.validate(value).is_ok() { return None; }
        Some(match self {
            Self::Half | Self::Radius | Self::HalfHeight => return None,
            Self::Gravity => PhysicsSettings3D::default().gravity[axis],
            Self::GravityScale | Self::Density => 1.0,
            Self::AngDamp if !value.is_finite() => 0.05,
            Self::Friction if !value.is_finite() => 0.6,
            Self::Bounce if !value.is_finite() => 0.1,
            Self::Bounce => value.clamp(0.0, 1.0),
            _ => 0.0,
        })
    }

    pub(crate) fn read(self, world: &World, entity: Option<Entity>) -> Option<([f32; 3], [bool; 3])> {
        let scalar = |value, enabled| Some(([value, 0.0, 0.0], [enabled; 3]));
        if self == Self::Gravity { return Some((settings(world).gravity, [true; 3])); }
        let entity = entity?;
        let body = world.get::<RigidBody3D>(entity);
        if let Some(rb) = body {
            let dynamic = rb.enabled && rb.kind == BodyKind::Dynamic;
            let motion = rb.enabled && rb.kind != BodyKind::Fixed;
            match self {
                Self::GravityScale => return scalar(rb.gravity_scale, dynamic),
                Self::LinDamp => return scalar(rb.linear_damping, dynamic),
                Self::AngDamp => return scalar(rb.angular_damping, dynamic),
                Self::LinVel => return Some((rb.linear_velocity, [motion; 3])),
                Self::AngVel => return Some((rb.angular_velocity, rb.lock_rotation.map(|locked| motion && (dynamic || !locked)))),
                _ => {}
            }
        }
        let col = world.get::<Collider3D>(entity)?;
        let surface = world.get::<me_physics::ColliderMaterial3D>(entity).and_then(|binding| binding.effective());
        let contact = col.enabled && !col.is_sensor && surface.is_none();
        match (self, col.shape) {
            (Self::Half, ColliderShape3D::Cuboid { half_extents }) => Some((half_extents.to_array(), [col.enabled; 3])),
            (Self::Radius, ColliderShape3D::Ball { radius }) => scalar(radius, col.enabled),
            (Self::Radius, shape) => scalar(capsule(shape)?.2, col.enabled),
            (Self::HalfHeight, shape) => scalar(capsule(shape)?.1, col.enabled),
            (Self::Offset, _) => Some((col.offset, [col.enabled; 3])),
            (Self::Friction, _) => scalar(surface.map_or(col.friction, |v| v.dynamic_friction), contact),
            (Self::Bounce, _) => scalar(surface.map_or(col.restitution, |v| v.bounciness), contact),
            (Self::Density, _) => scalar(col.density, col.enabled && body.is_some_and(|rb| rb.enabled && rb.kind == BodyKind::Dynamic)),
            _ => None,
        }
    }

    pub(crate) fn write(self, world: &World, entity: Option<Entity>, values: [f32; 3]) -> Option<SceneOp> {
        if self == Self::Gravity { return Some(SceneOp::SetPhysicsSettings3D(PhysicsSettings3D { gravity: values })); }
        let entity = entity?;
        if matches!(self, Self::GravityScale | Self::LinDamp | Self::AngDamp | Self::LinVel | Self::AngVel) {
            let mut body = *world.get::<RigidBody3D>(entity)?;
            match self {
                Self::GravityScale => body.gravity_scale = values[0], Self::LinDamp => body.linear_damping = values[0],
                Self::AngDamp => body.angular_damping = values[0], Self::LinVel => body.linear_velocity = values, Self::AngVel => body.angular_velocity = values,
                _ => unreachable!(),
            }
            return Some(body_op(entity, Some(body)));
        }
        let mut collider = *world.get::<Collider3D>(entity)?;
        match self {
            Self::Half => collider.shape = ColliderShape3D::Cuboid { half_extents: Vec3::from_array(values) },
            Self::Offset => collider.offset = values,
            Self::Friction => collider.friction = values[0], Self::Bounce => collider.restitution = values[0], Self::Density => collider.density = values[0],
            Self::Radius => collider.shape = if let Some((axis, half, _)) = capsule(collider.shape) { capsule_shape(axis, half, values[0]) } else { ColliderShape3D::Ball { radius: values[0] } },
            Self::HalfHeight => { let (axis, _, radius) = capsule(collider.shape)?; collider.shape = capsule_shape(axis, values[0], radius); }
            _ => return None,
        }
        Some(collider_op(entity, Some(collider)))
    }
}
pub(super) struct Draft {
    pub(super) entity: Option<Entity>,
    pub(super) field: Field,
    pub(super) text: [String; 3],
    pub(super) error: Option<(usize, &'static str)>,
    changed: [bool; 3],
}
pub(super) fn settings(world: &World) -> PhysicsSettings3D { world.get_resource::<PhysicsSettings3D>().copied().unwrap_or_default() }
fn body_op(entity: Entity, body: Option<RigidBody3D>) -> SceneOp { SceneOp::SetRigidBody3D { entity_bits: entity.to_bits(), body } }
fn collider_op(entity: Entity, collider: Option<Collider3D>) -> SceneOp { SceneOp::SetCollider3D { entity_bits: entity.to_bits(), collider } }

pub(super) fn commit(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) -> Option<Vec<Entity>> {
    if state.is_playing { return None; }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] })
}
pub(crate) fn same_group(state: &EditorState, name: &str) -> bool {
    state.physics_3d_ui.draft.as_ref().zip(Field::parse(name)).is_some_and(|(draft, (field, _))| draft.field == field)
}

fn remember(state: &mut EditorState) {
    if let Some((field, axis)) = state.numeric_field.as_deref().and_then(Field::parse)
        && let Some(draft) = state.physics_3d_ui.draft.as_mut().filter(|draft| draft.field == field)
        && draft.text[axis] != state.numeric_draft {
        draft.text[axis].clone_from(&state.numeric_draft);
        draft.changed[axis] = true;
        draft.error = None;
    }
}

pub(super) fn begin_field(name: &str, state: &mut EditorState, app: &App) -> bool {
    if super::advanced::begin(name, state, app) || super::joints::begin(name, state, app) { return true; }
    let Some((field, axis)) = Field::parse(name) else { return false; };
    let entity = if field == Field::Gravity { None } else { state.inspected_entity() };
    if state.is_playing || field == Field::Gravity && (state.active_modal != ActiveModal::ProjectSettings || state.settings_category != SettingsCategory::Physics) { return true; }
    let Some((values, enabled)) = field.read(&app.world, entity) else { return true; };
    if !enabled[axis] { return true; }
    if state.numeric_field.as_deref() == Some(name) && state.physics_3d_ui.draft.is_some() { return true; }
    remember(state);
    if !state.physics_3d_ui.draft.as_ref().is_some_and(|draft| draft.field == field && draft.entity == entity) {
        state.physics_3d_ui.draft = Some(Draft { entity, field, text: values.map(|value| value.to_string()), error: None, changed: [false; 3] });
    }
    let draft = state.physics_3d_ui.draft.as_ref().unwrap();
    state.numeric_draft.clone_from(&draft.text[axis]);
    state.numeric_field = Some(name.into());
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_replace_draft = true;
    true
}

pub(super) fn clear_focus(state: &mut EditorState) {
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
}

pub(crate) fn cancel_field(state: &mut EditorState) -> bool {
    if super::advanced::cancel(state) || super::joints::cancel_field(state) { return true; }
    if state.physics_3d_ui.draft.take().is_none() { return false; }
    if state.numeric_field.as_deref().and_then(Field::parse).is_some() { clear_focus(state); }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    if super::advanced::commit(state, app, keep_invalid) || super::joints::commit_field(state, app, keep_invalid) { return true; }
    if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref().and_then(Field::parse).is_none() { return false; }
    remember(state);
    let Some(mut draft) = state.physics_3d_ui.draft.take() else { return false; };
    clear_focus(state);
    if state.is_playing || !draft.changed.contains(&true) || draft.field != Field::Gravity && state.inspected_entity() != draft.entity { return true; }
    let Some((old, enabled)) = draft.field.read(&app.world, draft.entity) else { return true; };
    let mut values = old;
    for axis in 0..draft.field.ids().len() {
        if !enabled[axis] || (!draft.changed[axis] && draft.field != Field::Gravity) { continue; }
        match crate::inspector_actions::resolve_number(&draft.text[axis], old[axis]).ok_or("Enter a finite number").and_then(|value| draft.field.validate(value)) {
            Ok(value) => values[axis] = value,
            Err(error) => {
                state.status_message = error.into();
                if keep_invalid {
                    draft.error = Some((axis, error));
                    state.numeric_field = Some(draft.field.ids()[axis].into());
                    state.numeric_draft.clone_from(&draft.text[axis]);
                    state.focused_input = FocusedInput::InspectorCanvas;
                    state.physics_3d_ui.draft = Some(draft);
                }
                return true;
            }
        }
    }
    if values.map(f32::to_bits) != old.map(f32::to_bits) && let Some(op) = draft.field.write(&app.world, draft.entity, values) { commit(state, app, "Edit Physics 3D", op); }
    true
}
pub(crate) fn capsule(shape: ColliderShape3D) -> Option<(usize, f32, f32)> {
    match shape {
        ColliderShape3D::CapsuleX { half_height, radius } => Some((0, half_height, radius)),
        ColliderShape3D::CapsuleY { half_height, radius } => Some((1, half_height, radius)),
        ColliderShape3D::CapsuleZ { half_height, radius } => Some((2, half_height, radius)),
        _ => None,
    }
}

pub(super) fn capsule_shape(axis: usize, half_height: f32, radius: f32) -> ColliderShape3D {
    match axis {
        0 => ColliderShape3D::CapsuleX { half_height, radius },
        1 => ColliderShape3D::CapsuleY { half_height, radius },
        _ => ColliderShape3D::CapsuleZ { half_height, radius },
    }
}

pub(crate) fn shape_kind(shape: ColliderShape3D) -> usize {
    match shape { ColliderShape3D::Cuboid { .. } => 0, ColliderShape3D::Ball { .. } => 1, _ => 2 }
}
pub(crate) fn default_shape(kind: usize) -> ColliderShape3D {
    match kind { 0 => Collider3D::default().shape, 1 => ColliderShape3D::Ball { radius: 0.5 }, _ => capsule_shape(1, 0.5, 0.35) }
}
pub(crate) fn creation_entries(playing: bool) -> impl Iterator<Item = MenuEntry> {
    CREATE.into_iter().map(move |(id, title, _)| item_ex(id, Some(ic::PACKAGE), title, if playing { "Read-only while playing" } else { "" }, !playing, false))
}

pub(crate) fn is_attachment(name: &str) -> bool { ADD.iter().any(|&(id, ..)| id == name) || super::joints::attachment(name).is_some() || crate::inspector_ragdoll_3d::is_attachment(name) }

pub(crate) fn component_menu(state: &EditorState, app: &App, entity: Option<Entity>) -> MenuEntry {
    let mut entries: Vec<_> = ADD.into_iter().enumerate().map(|(i, (id, icon, title))| {
        let existing = entity.is_some_and(|entity| if i == 0 { app.world.get::<RigidBody3D>(entity).is_some() } else { app.world.get::<Collider3D>(entity).is_some() });
        let hint = if entity.is_none() { "Select an object" } else if state.is_playing || state.is_paused { "Read-only while playing" }
            else if entity.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) { "GameObject is locked" }
            else if existing && i == 0 { "Already added" } else if existing { "Already added · use Shape to change" } else { "" };
        item_ex(id, Some(icon), title, hint, hint.is_empty(), false)
    }).collect();
    entries.extend([
        ("AddComp_FixedJoint3D", "Fixed Joint 3D"),
        ("AddComp_HingeJoint3D", "Hinge Joint 3D"),
        ("AddComp_DistanceJoint3D", "Distance Joint 3D"),
        ("AddComp_SpringJoint3D", "Spring Joint 3D"),
        ("AddComp_PrismaticJoint3D", "Prismatic Joint 3D"),
        ("AddComp_ConfigurableJoint3D", "Configurable Joint 3D"),
    ].map(|(id, title)| {
        let hint = if state.is_playing { "Read-only while playing" } else if let Some(entity) = entity {
            if state.locked_entities.contains(&entity.to_bits()) { "GameObject is locked" }
            else if super::joints::Joint::read(&app.world, entity, super::joints::attachment(id).unwrap()).is_some() { "Already added" } else { "" }
        } else { "Select an object" };
        item_ex(id, Some(ic::PACKAGE), title, hint, hint.is_empty(), false)
    }));
    entries.push(crate::inspector_actions::multi_components::entry(state, app, super::advanced::ADD, ic::PACKAGE, crate::state::CompKind::CharacterController3D));
    let ragdoll_hint = if state.is_playing || state.is_paused { "Read-only while playing" }
        else if entity.is_none() { "Select an object" }
        else if entity.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) { "GameObject is locked" }
        else if entity.is_some_and(|e| app.world.get::<me_scene::Ragdoll3D>(e).is_some()) { "Already added" }
        else { "" };
    entries.push(item_ex("AddComp_Ragdoll3D", Some(ic::PACKAGE), "Ragdoll 3D", ragdoll_hint, ragdoll_hint.is_empty(), false));
    submenu("comp-physics3d", Some(ic::PACKAGE), "Physics", entries)
}
pub(super) fn focusable(name: &str, settings: bool) -> bool {
    if let Some((field, _)) = Field::parse(name) { return settings == (field == Field::Gravity); }
    if name.starts_with("Btn_Phys3dFallback_") { return settings == name.ends_with("Input_Phys3dGravX"); }
    if settings { return PRESETS.iter().any(|(id, ..)| *id == name); }
    if super::advanced::focusable(name) || super::joints::focusable(name) { return true; }
    matches!(name, "InspLayerBtn" | "Fold_RigidBody" | "Fold_Collider" | "Fold_Phys3dSurface" | "CompMenu_RigidBody" | "CompMenu_Collider"
        | "Chk_Rb3dEnabled" | "Chk_Col3dEnabled" | "RbKindPickBtn" | "ColShapePickBtn" | "Chk_Rb3dCcd" | "Chk_Rb3dAllowSleep" | "ColTriggerToggle" | "Col3dMaskBtn")
        || LOCKS.contains(&name) || DIRECTIONS.contains(&name) || name.starts_with("Btn_Col3d") || name.starts_with("Btn_Phys3d")
}
pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if is_attachment(name) {
        let target = if state.open_menu == crate::state::OpenMenu::Component { state.selected } else { state.inspected_entity() };
        if target.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) {
            state.status_message = "GameObject is locked".into();
            return true;
        }
    }
    if super::advanced::geometry::pick_shape(name, state, app) || super::advanced::command(name, state, app) || super::joints::command(name, state, app) { return true; }
    if begin_field(name, state, app) { return true; }
    if let Some((_, _, gravity)) = PRESETS.iter().find(|(id, ..)| *id == name) {
        if settings(&app.world).gravity != *gravity { commit(state, app, "Set Physics 3D Gravity", SceneOp::SetPhysicsSettings3D(PhysicsSettings3D { gravity: *gravity })); }
        return true;
    }
    let name = match name { "CreatePhysicsBoxBtn" => CREATE[0].0, "AddComp_BoxCol" => ADD[1].0, "AddComp_SphereCol" => ADD[2].0, "AddComp_CapsuleCol" => ADD[3].0, _ => name };
    if let Some(&(.., preset)) = CREATE.iter().find(|(id, ..)| *id == name) {
        if state.is_playing { return true; }
        let count = app.world.entities().len();
        let height = if matches!(preset, Physics3DPreset::DynamicBox | Physics3DPreset::HingePendulum) { 3.0 } else { 1.0 };
        let point = state.scene_ctx_hit.take().map_or(Vec3::new(((count % 5) as f32 - 2.0) * 1.1, height, 0.0), |(_, hit)| hit + Vec3::Y * 0.5);
        let local = LocalTransform { translation: point.to_array(), ..Default::default() };
        let sibling_index = next_sibling(&app.world, None);
        if let Some(entity) = commit(state, app, "Create Physics 3D Object", SceneOp::SpawnPhysics3D { preset, local, sibling_index }).and_then(|v| v.last().copied()) {
            state.scene_is_2d = false; state.scene_is_iso = false; state.rect_tool = false;
            state.fold_rigidbody = false; state.fold_collider = false; state.viewport_tab = ViewportTab::Scene;
            state.open_dock_panel("scene_view", "Scene", &["game_view"]);
            state.select_entity(Some(entity), app); state.focus_panel = FocusPanel::Scene;
        }
        return true;
    }
    match name {
        "Fold_RigidBody" => { state.fold_rigidbody ^= true; return true; }
        "Fold_Collider" => { state.fold_collider ^= true; return true; }
        "Fold_Phys3dSurface" => { if !state.canvas_fields_folded.remove("Fold_Phys3dSurface") { state.canvas_fields_folded.insert("Fold_Phys3dSurface"); } return true; }
        _ => {}
    }
    super::settings::entity_command(name, state, app)
}
pub(super) fn fallback_edit(name: &str, app: &App, entity: Option<Entity>) -> Option<SceneOp> {
    let field = Field::parse(name.strip_prefix("Btn_Phys3dFallback_")?)?.0;
    let (values, enabled) = field.read(&app.world, entity)?;
    let next = std::array::from_fn(|axis| if enabled[axis] && axis < field.ids().len() { field.fallback(axis, values[axis]).unwrap_or(values[axis]) } else { values[axis] });
    (next.map(f32::to_bits) != values.map(f32::to_bits)).then(|| field.write(&app.world, entity, next)).flatten()
}

pub(crate) fn body_edit(name: &str, entity: Entity, current: Option<RigidBody3D>) -> Option<SceneOp> {
    let body = match name {
        "AddComp_RigidBody" if current.is_none() => Some(RigidBody3D::default()),
        "CompCtx_Remove" => { current?; None }
        "CompCtx_Reset" => { current?; Some(RigidBody3D::default()) }
        _ => {
            let mut rb = current?;
            if name == "Chk_Rb3dEnabled" { rb.enabled ^= true; }
            else if rb.enabled {
                match name {
                    "RbKind_Dynamic" => rb.kind = BodyKind::Dynamic, "RbKind_Fixed" => rb.kind = BodyKind::Fixed, "RbKind_Kinematic" => rb.kind = BodyKind::KinematicPosition,
                    "Chk_Rb3dCcd" if rb.kind == BodyKind::Dynamic => rb.ccd_enabled ^= true,
                    "Chk_Rb3dAllowSleep" => rb.can_sleep ^= true,
                    _ if rb.kind != BodyKind::Fixed => rb.lock_rotation[LOCKS.iter().position(|&id| id == name)?] ^= true,
                    _ => return None,
                }
            } else { return None; }
            Some(rb)
        }
    };
    (current != body).then(|| body_op(entity, body))
}
pub(crate) fn collider_edit(name: &str, entity: Entity, current: Option<Collider3D>) -> Option<SceneOp> {
    let collider = match name {
        "AddComp_BoxCollider3D" | "AddComp_SphereCollider3D" | "AddComp_CapsuleCollider3D" if current.is_none() => {
            let kind = ADD.iter().position(|&(id, ..)| id == name)? - 1;
            Some(Collider3D { shape: default_shape(kind), ..Default::default() })
        }
        "CompCtx_Remove" => { current?; None }
        "CompCtx_Reset" => { current?; Some(Collider3D::default()) }
        _ => {
            let mut col = current?;
            if name == "Chk_Col3dEnabled" { col.enabled ^= true; }
            else if col.enabled {
                let current_kind = shape_kind(col.shape);
                match name {
                    "ColTriggerToggle" => col.is_sensor ^= true,
                    "ColShape_Box" if current_kind != 0 => col.shape = default_shape(0),
                    "ColShape_Sphere" if current_kind != 1 => col.shape = default_shape(1),
                    "ColShape_Capsule" if current_kind != 2 => col.shape = default_shape(2),
                    "Btn_Col3dResetShape" => col.shape = capsule(col.shape).map_or_else(|| default_shape(current_kind), |(axis, ..)| capsule_shape(axis, 0.5, 0.35)),
                    _ => {
                        let axis = DIRECTIONS.iter().position(|&id| id == name)?;
                        let (_, half, radius) = capsule(col.shape)?;
                        col.shape = capsule_shape(axis, half, radius);
                    }
                }
            } else { return None; }
            Some(col)
        }
    };
    (current != collider).then(|| collider_op(entity, collider))
}
