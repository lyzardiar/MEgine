//! Editor authoring and presentation of scene-owned 2D physics.

mod one_way;
mod one_way_form;
mod one_way_gizmo;
#[cfg(test)]
mod one_way_tests;
#[cfg(test)]
#[path = "physics_2d/command_menu_tests.rs"]
mod command_menu_tests;
pub(crate) use one_way::{adjust_slider as adjust_one_way_slider, sync_after_edit as sync_one_way_after_edit};
pub(crate) use one_way::{begin_drag as begin_one_way_drag, finish_drag as finish_one_way_drag, cancel_for_play as cancel_one_way_for_play, OneWayDrag};
pub(crate) use one_way_gizmo::one_way_segments;
pub(crate) mod area_force;
pub(crate) mod composite;
pub(crate) mod component_picker;
#[cfg(test)]
use component_picker::picker_entries;
#[cfg(test)]
#[path = "physics_2d/component_picker_tests.rs"]
mod component_picker_tests;
mod composite_form;
pub(crate) mod composite_picker;
pub(crate) mod constant_force;
mod focus;
mod form;
pub(crate) mod material;
pub(crate) mod tile_collider;
#[cfg(test)]
mod tile_collider_tests;
pub(crate) mod interpolation;
mod joints;
pub(crate) use joints::refresh_auto_anchors;
mod joints_form;
mod joints_picker;
#[cfg(test)]
mod joints_tests;
#[cfg(test)]
mod polygon_tests;
mod sprite_outline;
pub(crate) mod joints_gizmo;
pub(crate) mod popup;
pub(crate) mod relative;
mod relative_form;
mod wireframe;
pub(crate) mod surface_effector;
pub(crate) mod buoyancy_effector;

pub(crate) use focus::{FocusRegistration, area_focus_active, navigate as navigate_focus, register as register_focus, reveal as reveal_focus};
pub(crate) use form::{build_inspector, build_settings};
pub(crate) use joints_picker::dismiss_relative;
pub(crate) use popup::{attach_popup, popup_key, popup_press, scroll};
pub(crate) use joints_picker::{connected_search_key, connected_search_text};
pub(crate) use joints::{drop_entity as drop_joint_body, is_joint_control};
pub(crate) use wireframe::draw;
pub(crate) use wireframe::{BUOYANCY_EDGE, BUOYANCY_TICK, buoyancy_guides, draw_buoyancy};
pub(crate) use wireframe::{ONE_WAY_ARROW, SURFACE_ARROW, SURFACE_LABEL, SuppressSurfaceEffectorPreview};
pub(crate) use wireframe::{boundary as collider_boundary, clip_segment as clip_outline_segment};

use crate::canvas_ops::{edit_components, next_sibling};
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{AreaDirectionalForce2D, BodyKind, Collider2D, ColliderShape2D, MIN_COLLIDER_SIZE_2D, PhysicsSettings2D, RigidBody2D, effective_collider_2d};
use me_physics::polygon2d::DEFAULT_POLYGON_VERTICES;
use me_physics::edge2d::default_edge_vertices;
use me_render::SpriteRenderer;
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn};
use me_scene::{SceneName, SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use std::cell::RefCell;
use std::collections::HashSet;

pub(crate) const SAMPLE: &str = "assets/physics-2d-mvp/scenes/Main.mscene.ron";
pub(crate) fn open_sample(state: &mut EditorState, app: &mut App) {
    let path = state.project_root.join(SAMPLE);
    if let Err(error) = state.try_load_mscene_path_into_viewport(&path, app, None) {
        state.log("ERR", error);
        return;
    }
    if state.active_scene_path.as_deref() == Some(path.as_path()) {
        state.rect_tool = false;
        state.focus_panel = FocusPanel::Scene;
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    }
}

pub(crate) const SOLID: [f32; 4] = [87.0 / 255.0, 227.0 / 255.0, 137.0 / 255.0, 1.0];
pub(crate) const SENSOR: [f32; 4] = [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 1.0];

#[derive(Default)]
pub(crate) struct PhysicsUi {
    draft: Option<Draft>,
    one_way_drag: Option<one_way::SliderBefore>,
    one_way_synced: bool,
    area_number_drag: Option<area_force::NumberDrag>,
    pub(crate) settings_scroll: f32,
    pub(crate) keyboard_target: Option<String>,
    keyboard_order: RefCell<focus::TabOrder>,
    popup: Option<popup::LayerPopup>,
    material_picker: Option<material::picker::Picker>,
    pub(crate) material_hover: Option<(Entity, bool, bool)>,
    pub(crate) material_drag_owner: Option<Entity>,
    area_menu: Option<(Entity, &'static str, bool)>,
    reveal: RefCell<Option<String>>,
    interpolation_owner: Option<Entity>,
    connected_popup: Option<joints_picker::ConnectedBodyPopup>,
    composite_picker: Option<composite_picker::Picker>,
    composite_error: Option<(Entity, String)>,
    sprite_outline_error: Option<(Entity, String)>,
    relative_binding_error: Option<(Entity, &'static str)>,
    relative_number_feedback: Option<(Entity, relative_form::Number, String, bool)>,
    buoyancy_number_feedback: Option<(Entity, buoyancy_effector::Number, &'static str, bool)>,
    pub(crate) archive_diagnostics: me_scene::format::SceneLoadDiagnostics,
    pub(crate) joint_drag: Option<joints_gizmo::Drag>,
    diagnosed: HashSet<(Entity, &'static str)>,
}

impl PhysicsUi {
    pub(crate) fn dismiss_composite_picker(&mut self) { self.composite_picker = None; }
    pub(crate) fn clear_composite_error(&mut self) { self.composite_error = None; }
    pub(crate) fn dismiss_popups(&mut self) { self.popup = None; self.area_menu = None; self.material_picker = None; }
}

pub(crate) fn pointer_focus(name: &str, state: &mut EditorState) {
    if state.open_menu != OpenMenu::Composite2DPicker && !popup::area_popup_open(state) { state.physics_ui.keyboard_target = None; }
    if material::is_control(name) || tile_collider::is_control(name) || composite::is_control(name) || name == interpolation::PICK || name == sprite_outline::COMMAND || area_force::is_control(name) || surface_effector::is_control(name) || constant_force::is_control(name) || buoyancy_effector::is_control(name) || relative::is_control(name) {
        state.focus_panel = FocusPanel::Inspector;
        state.physics_ui.keyboard_target = Some(name.into());
    }
}

struct Draft {
    entity: Option<Entity>,
    field: Field,
    text: [String; 2],
    changed: [bool; 2],
    error: Option<(usize, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    OneWayUp, OneWayArc, OneWayPenetration,
    TileOffset, TileFriction, TileRestitution,
    Gravity, GravityScale, LinearDamping, AngularDamping, Velocity, AngularVelocity,
    Extents, Offset, Radius, HalfLength, Friction, Restitution, Density,
    CompositeFriction, CompositeRestitution,
    AreaDirection, AreaForce, SurfaceSpeed, ConstantWorld, ConstantLocal, ConstantTorque,
    Buoyancy(buoyancy_effector::Number),
    Joint(me_physics::JointKind2D, joints::Number),
    Relative(relative_form::Number),
}

#[derive(Clone, Copy)]
pub(crate) struct SharedNumber(Field, usize);

impl SharedNumber {
    pub(crate) fn parse(id: &str) -> Option<Self> {
        let (field, axis) = Field::parse_key(id)?;
        matches!(field, Field::GravityScale | Field::LinearDamping | Field::AngularDamping | Field::Velocity | Field::AngularVelocity
            | Field::Extents | Field::Offset | Field::Radius | Field::HalfLength | Field::Friction | Field::Restitution | Field::Density).then_some(Self(field, axis))
    }

    pub(crate) fn read(self, world: &World, e: Entity) -> Option<(f32, bool)> {
        let (values, enabled) = self.0.read(world, Some(e))?;
        Some((values[self.1], enabled))
    }

    pub(crate) fn validate(self, value: f32) -> Result<f32, &'static str> { self.0.validate_value(value) }

    pub(crate) fn write(self, world: &World, e: Entity, value: f32) -> Option<Edit> {
        let (mut values, _) = self.0.read(world, Some(e))?;
        values[self.1] = value;
        self.0.edit(world, e, values)
    }
}

impl Field {
    const ALL: [Self; 27] = [
        Self::OneWayUp, Self::OneWayArc, Self::OneWayPenetration,
        Self::TileOffset, Self::TileFriction, Self::TileRestitution,
        Self::Gravity, Self::GravityScale, Self::LinearDamping, Self::AngularDamping, Self::Velocity, Self::AngularVelocity,
        Self::Extents, Self::Offset, Self::Radius, Self::HalfLength, Self::Friction, Self::Restitution, Self::Density,
        Self::CompositeFriction, Self::CompositeRestitution,
        Self::AreaDirection, Self::AreaForce, Self::SurfaceSpeed, Self::ConstantWorld, Self::ConstantLocal, Self::ConstantTorque,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::TileOffset => "TileOffset", Self::TileFriction => "TileFriction", Self::TileRestitution => "TileRestitution",
            Self::Gravity => "Gravity", Self::GravityScale => "GravityScale", Self::LinearDamping => "LinearDamping",
            Self::OneWayUp => "OneWayUp", Self::OneWayArc => "OneWayArc", Self::OneWayPenetration => "OneWayPenetration",
            Self::AngularDamping => "AngularDamping", Self::Velocity => "Velocity", Self::AngularVelocity => "AngularVelocity",
            Self::Extents => "Extents", Self::Offset => "Offset", Self::Radius => "Radius", Self::HalfLength => "HalfLength",
            Self::Friction => "Friction", Self::Restitution => "Restitution", Self::Density => "Density",
            Self::CompositeFriction => "CompositeFriction", Self::CompositeRestitution => "CompositeRestitution",
            Self::AreaDirection => "AreaDirection", Self::AreaForce => "AreaForce", Self::SurfaceSpeed => "SurfaceSpeed",
            Self::ConstantWorld => "ConstantWorld", Self::ConstantLocal => "ConstantLocal", Self::ConstantTorque => "ConstantTorque",
            Self::Buoyancy(number) => number.name(),
            Self::Joint(_, number) => number.name(),
            Self::Relative(number) => number.name(),
        }
    }

    fn count(self) -> usize {
        if matches!(self, Self::TileOffset | Self::OneWayUp | Self::Gravity | Self::Velocity | Self::Extents | Self::Offset | Self::ConstantWorld | Self::ConstantLocal | Self::Joint(_, joints::Number::AnchorA | joints::Number::AnchorB | joints::Number::Axis) | Self::Relative(relative_form::Number::Linear)) { 2 } else { 1 }
    }

    fn is_tile_collider(self) -> bool { matches!(self, Self::TileOffset | Self::TileFriction | Self::TileRestitution) }

    fn material_surface_field(self) -> bool { matches!(self, Self::Friction | Self::Restitution | Self::Density | Self::TileFriction | Self::TileRestitution) }

    fn is_constant_force(self) -> bool { matches!(self, Self::ConstantWorld | Self::ConstantLocal | Self::ConstantTorque) }

    fn key(self, axis: usize) -> String {
        let prefix = if let Self::Joint(kind, _) = self { joints::prefix(kind) } else { "" };
        format!("P2_{prefix}{}_{axis}", self.name())
    }

    fn parse_key(key: &str) -> Option<(Self, usize)> {
        let (name, axis) = key.strip_prefix("P2_")?.rsplit_once('_')?;
        let field = Self::ALL.into_iter().find(|f| f.name() == name).or_else(|| joints::Number::parse(name)).or_else(|| relative_form::Number::parse(name).map(Self::Relative))
            .or_else(|| buoyancy_effector::Number::ALL.into_iter().find(|number| number.name() == name).map(Self::Buoyancy))?;
        let axis = axis.parse::<usize>().ok().filter(|&i| i < field.count())?;
        Some((field, axis))
    }

    fn validate(self, text: &str) -> Result<f32, &'static str> {
        if self == Self::SurfaceSpeed { return text.trim().parse::<f32>().map(surface_effector::speed).map_err(|_| "Enter a signed number"); }
        if self.is_constant_force() {
            return text.trim().parse::<f32>().ok().filter(|value| value.is_finite()).map(|value| if value == 0.0 { 0.0 } else { value }).ok_or("Enter a finite number.");
        }
        let value = text.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(if matches!(self, Self::Relative(_)) { "Enter a finite number." } else { "Enter a finite number" })?;
        if matches!(self, Self::Buoyancy(_)) && value == 0.0 && text.split(['e', 'E']).next().is_some_and(|mantissa| mantissa.bytes().any(|digit| (b'1'..=b'9').contains(&digit))) { return Err("Enter a finite number"); }
        self.validate_value(value)
    }

    fn validate_value(self, value: f32) -> Result<f32, &'static str> {
        match self {
            Self::SurfaceSpeed => Ok(surface_effector::speed(value)),
            _ if self.is_constant_force() && value == 0.0 => Ok(0.0),
            Self::Radius | Self::Extents | Self::Density if value < MIN_COLLIDER_SIZE_2D => Err("Must be at least 0.0001"),
            Self::LinearDamping | Self::AngularDamping | Self::HalfLength | Self::TileFriction | Self::Friction | Self::CompositeFriction | Self::Joint(_, joints::Number::MotorTorque | joints::Number::Dist | joints::Number::RestLen | joints::Number::Stiffness | joints::Number::Damping | joints::Number::MotorForce) if value < 0.0 => Err("Must be at least 0"),
            Self::Friction | Self::TileFriction if value > 100.0 => Err("Friction must be between 0 and 100"),
            Self::TileRestitution | Self::Restitution | Self::CompositeRestitution if !(0.0..=1.0).contains(&value) => Err("Bounciness must be between 0 and 1"),
            _ => one_way::validate(self, value),
        }
    }

    fn read(self, world: &World, entity: Option<Entity>) -> Option<([f32; 2], bool)> {
        let scalar = |v: f32, enabled| Some(([v, 0.0], enabled));
        if self == Self::Gravity { return Some((settings(world).gravity, true)); }
        let entity = entity?;
        if matches!(self, Self::Friction | Self::Restitution | Self::TileFriction | Self::TileRestitution)
            && let Some(effective) = material::bound_surface(world, entity, self.is_tile_collider()) {
            let friction = matches!(self, Self::Friction | Self::TileFriction);
            return scalar(if friction { effective.friction } else { effective.restitution }, false);
        }
        if self.is_tile_collider() {
            let collider = world.get::<me_physics::TilemapCollider2D>(entity)?;
            let surface = collider.enabled && !collider.is_sensor;
            return match self {
                Self::TileOffset => Some((collider.offset, collider.enabled)),
                Self::TileFriction => scalar(collider.friction, surface),
                Self::TileRestitution => scalar(collider.restitution, surface),
                _ => None,
            };
        }
        if one_way::is_field(self) { return one_way::read(self, world, entity); }
        if matches!(self, Self::AreaDirection | Self::AreaForce) {
            let value = world.get::<AreaDirectionalForce2D>(entity)?.normalized();
            return scalar(if self == Self::AreaDirection { value.direction_degrees } else { value.force_newtons }, true);
        }
        if self == Self::SurfaceSpeed { return scalar(surface_effector::speed(surface_effector::get(world, entity)?.speed), true); }
        if let Self::Buoyancy(number) = self { return scalar(number.read(buoyancy_effector::get(world, entity)?), true); }
        if self.is_constant_force() {
            let value = constant_force::get(world, entity)?.normalized();
            return Some((match self {
                Self::ConstantWorld => value.world_force,
                Self::ConstantLocal => value.local_force,
                _ => [value.torque, 0.0],
            }, true));
        }
        if let Self::Joint(kind, number) = self { return number.read(world, entity, kind, false); }
        if let Self::Relative(number) = self { return number.read(world, entity); }
        if matches!(self, Self::CompositeFriction | Self::CompositeRestitution) {
            let group = world.get::<me_physics::CompositeCollider2D>(entity)?;
            return scalar(if self == Self::CompositeFriction { group.friction } else { group.restitution }, true);
        }
        let body = world.get::<RigidBody2D>(entity);
        if matches!(self, Self::GravityScale | Self::LinearDamping | Self::AngularDamping | Self::Velocity | Self::AngularVelocity) {
            let rb = body?;
            let dynamic = rb.enabled && rb.kind == BodyKind::Dynamic;
            let motion = rb.enabled && rb.kind != BodyKind::Fixed;
            return match self {
                Self::GravityScale => scalar(rb.gravity_scale, dynamic),
                Self::LinearDamping => scalar(rb.linear_damping, dynamic),
                Self::AngularDamping => scalar(rb.angular_damping, dynamic),
                Self::Velocity => Some((rb.linear_velocity, motion)),
                Self::AngularVelocity => scalar(rb.angular_velocity, motion && (dynamic || !rb.lock_rotation)),
                _ => None,
            };
        }
        let co = world.get::<Collider2D>(entity)?;
        let surface = co.enabled && !co.is_sensor;
        match self {
            Self::Offset => Some((co.offset, co.enabled)),
            Self::Extents => if let ColliderShape2D::Cuboid { half_extents } = co.shape { Some((half_extents, co.enabled)) } else { None },
            Self::Radius => match co.shape {
                ColliderShape2D::Ball { radius } | ColliderShape2D::CapsuleX { radius, .. } | ColliderShape2D::CapsuleY { radius, .. } => scalar(radius, co.enabled),
                _ => None,
            },
            Self::HalfLength => match co.shape {
                ColliderShape2D::CapsuleX { half_height, .. } | ColliderShape2D::CapsuleY { half_height, .. } => scalar(half_height, co.enabled),
                _ => None,
            },
            Self::Friction => scalar(co.friction, surface),
            Self::Restitution => scalar(co.restitution, surface),
            Self::Density => scalar(co.density, co.enabled && body.is_some_and(|rb| rb.enabled && rb.kind == BodyKind::Dynamic)),
            _ => None,
        }
    }

    fn edit(self, world: &World, entity: Entity, v: [f32; 2]) -> Option<Edit> {
        if self.is_tile_collider() {
            let mut collider = *world.get::<me_physics::TilemapCollider2D>(entity)?;
            match self {
                Self::TileOffset => collider.offset = v,
                Self::TileFriction => collider.friction = v[0],
                Self::TileRestitution => collider.restitution = v[0],
                _ => return None,
            }
            return Some(Edit::TilemapCollider2D(Some(collider)));
        }
        if one_way::is_field(self) { return one_way::field_edit(self, world, entity, v); }
        if let Self::Relative(number) = self { return Some(Edit::RelativeJoint2D(Some(number.write(*world.get::<me_physics::RelativeJoint2D>(entity)?, v)))); }
        if matches!(self, Self::AreaDirection | Self::AreaForce) {
            let original = world.get::<AreaDirectionalForce2D>(entity)?.normalized();
            let mut value = original;
            if self == Self::AreaDirection { value.direction_degrees = v[0]; } else { value.force_newtons = v[0]; }
            let next = value.normalized();
            return (next != original).then_some(Edit::AreaDirectionalForce2D(Some(next)));
        }
        if self == Self::SurfaceSpeed {
            let mut value = surface_effector::get(world, entity)?;
            value.speed = v[0];
            return Some(Edit::SurfaceEffector2D(Some(value)));
        }
        if let Self::Buoyancy(number) = self {
            let mut value = buoyancy_effector::get(world, entity)?;
            number.write(&mut value, v[0]);
            return Some(Edit::BuoyancyEffector2D(Some(value)));
        }
        if self.is_constant_force() {
            let mut value = constant_force::get(world, entity)?;
            match self {
                Self::ConstantWorld => value.world_force = v,
                Self::ConstantLocal => value.local_force = v,
                _ => value.torque = v[0],
            }
            return Some(Edit::ConstantForce2D(Some(value)));
        }
        if let Self::Joint(kind, number) = self { return number.edit(world, entity, kind, v); }
        if matches!(self, Self::GravityScale | Self::LinearDamping | Self::AngularDamping | Self::Velocity | Self::AngularVelocity) {
            let mut rb = *world.get::<RigidBody2D>(entity)?;
            match self {
                Self::GravityScale => rb.gravity_scale = v[0],
                Self::LinearDamping => rb.linear_damping = v[0],
                Self::AngularDamping => rb.angular_damping = v[0],
                Self::Velocity => rb.linear_velocity = v,
                Self::AngularVelocity => rb.angular_velocity = v[0],
                _ => return None,
            }
            return Some(Edit::RigidBody2D(Some(rb)));
        }
        let mut co = world.get::<Collider2D>(entity)?.clone();
        match self {
            Self::Offset => co.offset = v,
            Self::Extents => co.shape = ColliderShape2D::Cuboid { half_extents: v },
            Self::Radius => match &mut co.shape {
                ColliderShape2D::Ball { radius } | ColliderShape2D::CapsuleX { radius, .. } | ColliderShape2D::CapsuleY { radius, .. } => *radius = v[0],
                _ => return None,
            },
            Self::HalfLength => match &mut co.shape {
                ColliderShape2D::CapsuleX { half_height, .. } | ColliderShape2D::CapsuleY { half_height, .. } => *half_height = v[0],
                _ => return None,
            },
            Self::Friction => co.friction = v[0],
            Self::Restitution => co.restitution = v[0],
            Self::Density => co.density = v[0],
            _ => return None,
        }
        Some(Edit::Collider2D(Some(co)))
    }
}

pub(crate) fn settings(world: &World) -> PhysicsSettings2D {
    world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default()
}

pub(crate) fn has_joint(world: &World, entity: Entity) -> bool {
    joints::has_any(world, entity) || world.get::<me_physics::RelativeJoint2D>(entity).is_some()
}

pub(crate) fn has_physics(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody2D>(entity).is_some() || world.get::<Collider2D>(entity).is_some()
        || one_way::present(world, entity) || has_joint(world, entity) || world.get::<me_physics::TilemapCollider2D>(entity).is_some()
        || world.get::<AreaDirectionalForce2D>(entity).is_some() || surface_effector::get(world, entity).is_some() || constant_force::get(world, entity).is_some() || buoyancy_effector::get(world, entity).is_some()
        || world.get::<me_physics::CompositeCollider2D>(entity).is_some() || world.get::<me_physics::CompositeMember2D>(entity).is_some()
}

pub(crate) fn layer_label(layer: u8) -> String {
    crate::state::UNITY_LAYERS.iter().find(|&&(id, _)| id == layer).map_or_else(|| format!("Layer {layer}"), |(_, name)| format!("{name} ({layer})"))
}

pub(crate) fn same_draft_group(state: &EditorState, button: &str) -> bool {
    let key = button.strip_prefix("CanvasEdit_");
    key.and_then(Field::parse_key).zip(state.physics_ui.draft.as_ref()).is_some_and(|((field, _), draft)| {
        draft.field == field && (!field.is_constant_force() || state.numeric_field.as_deref() == key)
    })
}

pub(crate) fn area_draft_active(state: &EditorState) -> bool {
    state.physics_ui.draft.as_ref().is_some_and(|draft| matches!(draft.field, Field::AreaDirection | Field::AreaForce | Field::SurfaceSpeed | Field::Relative(_) | Field::Buoyancy(_)) || draft.field.is_constant_force())
}

pub(crate) fn buoyancy_draft_active(state: &EditorState) -> bool {
    state.physics_ui.draft.as_ref().is_some_and(|draft| matches!(draft.field, Field::Buoyancy(_)))
}

pub(crate) fn cancel_buoyancy_draft(state: &mut EditorState) {
    if buoyancy_draft_active(state) { cancel_draft(state); }
    state.physics_ui.buoyancy_number_feedback = None;
}

pub(crate) fn buoyancy_mask_open(state: &EditorState) -> bool { popup::layer_popup_anchored(state, buoyancy_effector::MASK) }

pub(crate) fn relative_draft_active(state: &EditorState) -> bool {
    state.physics_ui.draft.as_ref().is_some_and(|draft| matches!(draft.field, Field::Relative(_)))
}

pub(crate) fn cancel_joint_and_buoyancy_drafts(state: &mut EditorState) {
    if relative_draft_active(state) { cancel_draft(state); }
    cancel_buoyancy_draft(state);
}

pub(crate) struct EffectorPresence {
    constant_force: bool,
    buoyancy: bool,
}

impl EffectorPresence {
    pub(crate) fn capture(state: &EditorState, app: &App) -> Self {
        let entity = state.inspected_entity();
        Self {
            constant_force: entity.is_some_and(|entity| constant_force::get(&app.world, entity).is_some()),
            buoyancy: entity.is_some_and(|entity| buoyancy_effector::get(&app.world, entity).is_some()),
        }
    }

    pub(crate) fn update_focus(self, state: &mut EditorState, app: &App, label: &str, redo: bool) {
        constant_force::on_add_history(state, app, self.constant_force, label, redo);
        cancel_buoyancy_draft(state);
        buoyancy_effector::on_history(state, app, self.buoyancy, label);
    }
}

fn remember_axis(state: &mut EditorState) {
    if let Some((_, axis)) = state.numeric_field.as_deref().and_then(Field::parse_key)
        && let Some(draft) = state.physics_ui.draft.as_mut()
        && draft.text[axis] != state.numeric_draft {
        draft.text[axis].clone_from(&state.numeric_draft);
        draft.changed[axis] = true;
        draft.error = None;
    }
}

pub(crate) fn begin_field(name: &str, state: &mut EditorState, app: &App) -> bool {
    let Some((field, axis)) = name.strip_prefix("CanvasEdit_").and_then(Field::parse_key) else { return false };
    if field == Field::Gravity && !focus::settings_focus(state) { return true; }
    let entity = if field == Field::Gravity { None } else { state.inspected_entity() };
    if state.is_playing && field != Field::SurfaceSpeed { return true; }
    if (field.is_tile_collider() || field.material_surface_field()) && !entity.is_some_and(|e| tile_collider::editable(state, e)) { return true; }
    let buoyancy = matches!(field, Field::Buoyancy(_));
    if buoyancy && !entity.is_some_and(|entity| buoyancy_effector::editable(state, entity)) { return true; }
    let Some((values, true)) = field.read(&app.world, entity) else { return true };
    if matches!(field, Field::Relative(_)) { state.physics_ui.relative_number_feedback = None; }
    if buoyancy { state.physics_ui.buoyancy_number_feedback = None; }
    remember_axis(state);
    let new_draft = || Draft {
        entity, field, text: values.map(|v| if buoyancy { buoyancy_effector::number_text(v) } else { v.to_string() }), changed: [false; 2], error: None,
    };
    let draft = state.physics_ui.draft.get_or_insert_with(new_draft);
    if draft.entity != entity || draft.field != field {
        *draft = new_draft();
    }
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    if field.is_constant_force() || buoyancy { state.physics_ui.keyboard_target = Some(name.into()); }
    state.numeric_field = Some(field.key(axis));
    state.numeric_draft.clone_from(&draft.text[axis]);
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn cancel_draft(state: &mut EditorState) {
    state.physics_ui.area_number_drag = None;
    if state.physics_ui.draft.take().is_some() && state.numeric_field.as_deref().and_then(Field::parse_key).is_some() {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.physics_ui.draft.is_none() { return false; }
    state.physics_ui.area_number_drag = None;
    remember_axis(state);
    let mut draft = state.physics_ui.draft.take().unwrap();
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    if draft.field == Field::Gravity && !focus::settings_focus(state) { return true; }
    let buoyancy = matches!(draft.field, Field::Buoyancy(_));
    if draft.field.is_constant_force() || buoyancy { state.ime_preedit.clear(); }
    if (draft.field.is_tile_collider() || draft.field.material_surface_field()) && !draft.entity.is_some_and(|e| state.inspected_entity() == Some(e) && tile_collider::editable(state, e)) { return true; }
    if buoyancy && !draft.entity.is_some_and(|entity| state.inspected_entity() == Some(entity) && buoyancy_effector::editable(state, entity)) { return true; }
    if (state.is_playing && draft.field != Field::SurfaceSpeed) || !draft.changed.contains(&true) { return true; }
    let Some((old, true)) = draft.field.read(&app.world, draft.entity) else { return true };
    let mut next = old;
    for (axis, value) in next.iter_mut().enumerate().take(draft.field.count()) {
        if (matches!(draft.field, Field::Joint(..)) || draft.field.is_tile_collider() || draft.field.is_constant_force()) && !draft.changed[axis] { continue; }
        let text = &draft.text[axis];
        let parsed = if text.contains('=') {
            crate::inspector_actions::resolve_number(text, old[axis]).ok_or("Enter a finite number").and_then(|v| draft.field.validate_value(v))
        } else { draft.field.validate(text) };
        match parsed {
            Ok(parsed) => *value = parsed,
            Err(error) => {
                if keep_invalid {
                    draft.error = Some((axis, error));
                    state.numeric_field = Some(draft.field.key(axis));
                    state.numeric_draft.clone_from(&draft.text[axis]);
                    state.focused_input = FocusedInput::InspectorCanvas;
                    state.physics_ui.draft = Some(draft);
                } else if let (Field::Relative(number), Some(entity)) = (draft.field, draft.entity) {
                    state.physics_ui.relative_number_feedback = Some((entity, number, "Invalid number. Previous value restored.".into(), true));
                } else if let (Field::Buoyancy(number), Some(entity)) = (draft.field, draft.entity) {
                    state.physics_ui.buoyancy_number_feedback = Some((entity, number, error, true));
                } else {
                    state.status_message = if draft.field.is_constant_force() { "Invalid number. Reverted to the last valid value.".into() }
                        else { format!("{error} · Reverted to the last valid value") };
                }
                return true;
            }
        }
    }
    if draft.field == Field::OneWayUp && !one_way::valid_up(next) {
        let axis = usize::from(draft.changed[1]);
        reject_draft(state, draft, axis, "Local Up cannot be zero", keep_invalid);
        return true;
    }
    if let (Field::Buoyancy(number), Some(entity)) = (draft.field, draft.entity) {
        if next[0] < 0.0 && number != buoyancy_effector::Number::Offset {
            state.physics_ui.buoyancy_number_feedback = Some((entity, number, "Value set to 0", false));
            next[0] = 0.0;
        } else if next[0] == 0.0 { next[0] = 0.0; }
    }
    if let (Field::Relative(number), Some(entity)) = (draft.field, draft.entity)
        && let Some(joint) = app.world.get::<me_physics::RelativeJoint2D>(entity) {
        let normalized = number.values(number.write(*joint, next));
        if normalized.map(f32::to_bits) != next.map(f32::to_bits) && normalized != next {
            state.physics_ui.relative_number_feedback = Some((entity, number, format!("Using {}", normalized[0]), false));
        }
        next = normalized;
    }
    if next.map(f32::to_bits) != old.map(f32::to_bits) {
        if draft.field == Field::Gravity { set_gravity(state, app, next); }
        else if let Some(entity) = draft.entity {
            if matches!(draft.field, Field::CompositeFriction | Field::CompositeRestitution) {
                if let Some(mut group) = app.world.get::<me_physics::CompositeCollider2D>(entity).copied() {
                    if draft.field == Field::CompositeFriction { group.friction = next[0]; } else { group.restitution = next[0]; }
                    composite::set_group(state, app, entity, Some(group), "Edit Composite Surface");
                }
            } else if let Some(edit) = draft.field.edit(&app.world, entity, next) {
                let label = if draft.field.is_constant_force() { "Edit Constant Force 2D" }
                    else if draft.field == Field::SurfaceSpeed { "Edit Surface Effector Speed" }
                    else if buoyancy { "Edit Buoyancy Effector 2D" } else { "Edit Physics 2D" };
                edit_components(state, app, entity, label, [edit]);
            }
        }
    }
    true
}

pub(crate) fn has_one_way_draft(state: &EditorState) -> bool { state.physics_ui.draft.as_ref().is_some_and(|d| one_way::is_field(d.field)) }

fn reject_draft(state: &mut EditorState, mut draft: Draft, axis: usize, error: &'static str, keep_invalid: bool) {
    if keep_invalid {
        draft.error = Some((axis, error));
        state.numeric_field = Some(draft.field.key(axis));
        state.numeric_draft.clone_from(&draft.text[axis]);
        state.focused_input = FocusedInput::InspectorCanvas;
        state.physics_ui.draft = Some(draft);
    } else {
        state.status_message = format!("{error} · Reverted to the last valid value");
    }
}

fn set_gravity(state: &mut EditorState, app: &mut App, gravity: [f32; 2]) {
    if state.is_playing || !focus::settings_focus(state) || settings(&app.world).gravity == gravity { return; }
    state.commit_tx(app, TransactionBatch { label: "Edit 2D Gravity".into(), ops: vec![SceneOp::SetPhysicsSettings2D(PhysicsSettings2D { gravity })] });
}

const PRESETS: [(&str, &str, Option<BodyKind>, [f32; 4]); 3] = [
    ("P2SpawnDynamic", "Physics Dynamic Sprite", Some(BodyKind::Dynamic), [1.0, 0.65, 0.0, 1.0]),
    ("P2SpawnPlatform", "Physics Static Platform", Some(BodyKind::Fixed), [0.28, 0.32, 0.40, 1.0]),
    ("P2SpawnTrigger", "Physics Trigger Zone", None, [0.0, 0.75, 1.0, 0.30]),
];

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    PRESETS.iter().map(|(id, title, _, _)| item_ex(*id, Some(ic::PACKAGE), *title, if playing { "Read-only while playing" } else { "" }, !playing, false)).chain([one_way::creation_entry(playing)]).collect()
}

fn basic_attachment(id: &str) -> bool {
    matches!(id, "P2AddBody" | "P2AddBox" | "P2AddCircle" | "P2AddCapsule" | "P2AddPolygon" | "P2AddEdge")
}

pub(crate) fn is_attachment(id: &str) -> bool {
    basic_attachment(id) || matches!(id, "P2Add_FixedJoint2D" | "P2Add_HingeJoint2D" | "P2Add_DistanceJoint2D" | "P2Add_SpringJoint2D" | "P2Add_PrismaticJoint2D" | one_way::ADD
        | composite::ADD | area_force::ADD | surface_effector::ADD | constant_force::ADD | buoyancy_effector::ADD | relative::ADD)
}

pub(crate) fn component_menu(state: &EditorState, app: &App) -> MenuEntry {
    let entity = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    let entries = [
        ("P2AddBody", "Rigidbody 2D"), ("P2AddBox", "Box Collider 2D"),
        ("P2AddCircle", "Circle Collider 2D"), ("P2AddCapsule", "Capsule Collider 2D"),
        ("P2AddPolygon", "Polygon Collider 2D"), ("P2AddEdge", "Edge Collider 2D"),
    ].into_iter().map(|(id, name)| {
        let body = id == "P2AddBody";
        let present = entity.is_some_and(|e| if body { app.world.get::<RigidBody2D>(e).is_some() } else { app.world.get::<Collider2D>(e).is_some() });
        let hint = if state.is_playing || state.is_paused { "Read-only while playing" } else if entity.is_none() { "Select an object" }
            else if entity.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) { "Object is locked" }
            else if entity.is_some_and(|e| app.world.get::<me_physics::CompositeCollider2D>(e).is_some()) { composite::GROUP_CONFLICT }
            else if present { if body { "Already added" } else { "Already added · use Shape to change" } } else { "" };
        item_ex(id, Some(ic::PACKAGE), name, hint, hint.is_empty(), false)
    }).chain([tile_collider::menu_entry(state, app, entity), one_way::component_entry(state, app), constant_force::menu_entry(state, app, entity), area_force::menu_entry(state, app, entity), surface_effector::menu_entry(state, app, entity), buoyancy_effector::menu_entry(state, app, entity), composite::menu_entry(state, app, entity)]).chain(joints::menu_entries(state, app, entity)).chain([relative::menu_entry(state, app, entity)]).collect();
    let mut entries: Vec<MenuEntry> = entries;
    if entity.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) {
        for entry in &mut entries {
            if let MenuEntry::Item { enabled, shortcut, .. } = entry {
                *enabled = false;
                *shortcut = "GameObject is locked".into();
            }
        }
    }
    submenu("comp-physics-2d", Some(ic::PACKAGE), "Physics 2D", entries)
}

fn spawn_preset(state: &mut EditorState, app: &mut App, title: &str, kind: Option<BodyKind>, color: [f32; 4]) {
    let point = state.scene_ctx_point_2d.take().unwrap_or(state.cam_target);
    let local = LocalTransform {
        translation: [state.snap_val(point.x, false), state.snap_val(point.y, false), 0.0],
        scale: if kind == Some(BodyKind::Fixed) { [4.0, 1.0, 1.0] } else { [1.0; 3] },
        ..Default::default()
    };
    let components = vec![
        Edit::Sprite(Some(SpriteRenderer { color, ..Default::default() })),
        Edit::RigidBody2D(kind.map(|kind| RigidBody2D { kind, ..Default::default() })),
        Edit::Collider2D(Some(Collider2D { is_sensor: kind.is_none(), ..Default::default() })),
    ];
    let record = CanvasSpawn { name: title.into(), local, sibling_index: next_sibling(&app.world, None), components, ..Default::default() };
    if let Some(spawned) = state.commit_tx(app, TransactionBatch { label: format!("Create {title}"), ops: vec![SceneOp::SpawnCanvas(vec![record])] })
        && let Some(&e) = spawned.first() {
        state.scene_is_iso = false;
        state.scene_is_2d = true;
        state.rect_tool = false;
        state.canvas_fields_folded.remove("P2FoldBody");
        state.canvas_fields_folded.remove("P2FoldCollider");
        state.focus_panel = FocusPanel::Scene;
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        state.select_entity(Some(e), app);
    }
}

pub(crate) fn body_edit(name: &str, mut rb: Option<RigidBody2D>) -> Option<Edit> {
    let edit = match name {
        "P2AddBody" if rb.is_none() => Some(RigidBody2D::default()),
        "P2RemoveBody" if rb.is_some() => None,
        "P2BodyEnabled" => { rb.as_mut()?.enabled ^= true; rb }
        _ => {
            let body = rb.as_mut().filter(|body| body.enabled)?;
            match name {
                "P2KindFixed" => body.kind = BodyKind::Fixed,
                "P2KindDynamic" => body.kind = BodyKind::Dynamic,
                "P2KindKinematic" => body.kind = BodyKind::KinematicPosition,
                "P2Lock" if body.kind != BodyKind::Fixed => body.lock_rotation ^= true,
                "P2Ccd" if body.kind == BodyKind::Dynamic => body.ccd_enabled ^= true,
                "P2Sleep" => body.can_sleep ^= true,
                _ => return None,
            }
            rb
        }
    };
    Some(Edit::RigidBody2D(edit))
}

pub(crate) fn shape_for(name: &str) -> Option<ColliderShape2D> {
    Some(match name {
        "P2AddBox" | "P2ShapeBox" => ColliderShape2D::default(),
        "P2AddCircle" | "P2ShapeCircle" => ColliderShape2D::Ball { radius: 0.5 },
        "P2AddCapsule" | "P2ShapeCapsule" => ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 },
        "P2AddPolygon" | "P2ShapePolygon" => ColliderShape2D::Polygon { vertices: DEFAULT_POLYGON_VERTICES.to_vec() },
        "P2AddEdge" | "P2ShapeEdge" => ColliderShape2D::Edge { vertices: default_edge_vertices() },
        _ => return None,
    })
}

pub(crate) fn collider_edit(name: &str, current: Option<&Collider2D>) -> Option<Edit> {
    if name == "P2RemoveCollider" { return current.map(|_| Edit::Collider2D(None)); }
    let mut co = if name.starts_with("P2Add") { if current.is_some() { return None; } Collider2D::default() } else { current?.clone() };
    if name == "P2ColliderEnabled" { co.enabled ^= true; }
    else if co.enabled {
        if let Some(shape) = shape_for(name) {
            let same = matches!((&co.shape, &shape),
                (ColliderShape2D::Cuboid { .. }, ColliderShape2D::Cuboid { .. }) | (ColliderShape2D::Ball { .. }, ColliderShape2D::Ball { .. })
                    | (ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. }, ColliderShape2D::CapsuleY { .. })
                    | (ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. }, ColliderShape2D::Polygon { .. })
                    | (ColliderShape2D::Edge { .. }, ColliderShape2D::Edge { .. }));
            if same && current.is_some() { return None; }
            co.shape = shape;
        } else {
            match (name, &co.shape) {
                ("P2Trigger", _) => co.is_sensor ^= true,
                ("P2DirectionX", ColliderShape2D::CapsuleY { half_height, radius }) => co.shape = ColliderShape2D::CapsuleX { half_height: *half_height, radius: *radius },
                ("P2DirectionY", ColliderShape2D::CapsuleX { half_height, radius }) => co.shape = ColliderShape2D::CapsuleY { half_height: *half_height, radius: *radius },
                _ => return None,
            }
        }
    } else { return None; }
    Some(Edit::Collider2D(Some(co)))
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if begin_field(name, state, app) { return true; }
    if material::command(name, state, app) { return true; }
    if tile_collider::command(name, state, app) { return true; }
    if is_attachment(name) {
        let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        if owner.is_some_and(|e| state.locked_entities.contains(&e.to_bits())) {
            state.close_menus();
            state.status_message = "GameObject is locked".into();
            return true;
        }
    }
    if one_way::command(name, state, app) { return true; }
    if !name.starts_with("P2") { return false; }
    if constant_force::command(name, state, app) || area_force::command(name, state, app) || surface_effector::command(name, state, app) || buoyancy_effector::command(name, state, app) { return true; }
    if interpolation::press(name, state, app) { return true; }
    if composite::command(name, state, app) || relative::handle(name, state, app) || joints::repair(name, state, app) || joints::handle(name, state, app) { return true; }
    if let Some(fold) = ["P2FoldBody", "P2FoldCollider", "P2FoldSurface", "P2FoldTilemapSurface"].into_iter().find(|&fold| fold == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if state.is_playing { return true; }
    if name == "P2ResetEarth" { set_gravity(state, app, PhysicsSettings2D::default().gravity); return true; }
    if name == "P2ZeroGravity" { set_gravity(state, app, [0.0; 2]); return true; }
    if let Some(&(_, title, kind, color)) = PRESETS.iter().find(|(id, ..)| *id == name) {
        spawn_preset(state, app, title, kind, color);
        return true;
    }
    let target = if basic_attachment(name) && state.open_menu == OpenMenu::Component {
        let selected = state.selected;
        state.close_menus();
        selected
    } else { state.inspected_entity() };
    let Some(e) = target else { return true; };
    if name.starts_with("P2Add") && app.world.get::<me_physics::CompositeCollider2D>(e).is_some() {
        state.status_message = composite::GROUP_CONFLICT.into();
        return true;
    }
    if name == "P2EditVertices" {
        crate::polygon_vertices::toggle(state, app, e);
        return true;
    }
    if name == "P2PrevPath" { crate::polygon_vertices::select_path(state, app, e, -1); return true; }
    if name == "P2NextPath" { crate::polygon_vertices::select_path(state, app, e, 1); return true; }
    if name == "P2AddPath" { crate::polygon_vertices::add_path(state, app, e); return true; }
    if name == "P2RemovePath" { crate::polygon_vertices::remove_path(state, app, e); return true; }
    if name == "P2DeleteVertex" { crate::polygon_vertices::delete_selected_vertex(state, app, e); return true; }
    if name == sprite_outline::COMMAND {
        sprite_outline::generate(state, app, e);
        return true;
    }
    let body = app.world.get::<RigidBody2D>(e).copied();
    let collider = app.world.get::<Collider2D>(e);
    let pickable = match name {
        "P2BodyMenu" => body.is_some(),
        "P2ColliderMenu" => collider.is_some(),
        "P2BodyKind" => body.is_some_and(|r| r.enabled),
        "P2Shape" | "P2Direction" => collider.is_some_and(|c| c.enabled),
        _ => false,
    };
    if pickable {
        if let Some(kind) = crate::inspector_actions::comp_from_trigger(name) {
            crate::inspector_actions::components::set_context(state, kind);
            state.context_anchor_id = name.into();
            state.open_menu = OpenMenu::CompContext;
        } else { component_picker::open(state, name); }
        return true;
    }
    if state.is_paused || state.locked_entities.contains(&e.to_bits()) { return true; }
    if let Some(edit) = body_edit(name, body).or_else(|| collider_edit(name, collider)) {
        let label = if name.starts_with("P2Add") { "Add Physics 2D Component" }
            else if name.starts_with("P2Remove") { "Remove Physics 2D Component" } else { "Edit Physics 2D" };
        edit_components(state, app, e, label, [edit]);
        if name == "P2RemoveBody" && constant_force::get(&app.world, e).is_some() { constant_force::reveal(state); }
        if name.starts_with("P2Add") { state.scene_is_2d = true; }
    }
    true
}

fn collider_issue(app: &App, e: Entity, collider: &Collider2D) -> Option<(&'static str, &'static str)> {
    if !collider.enabled || !EditorState::is_entity_active(app, e) { return None; }
    if !collider.shape.is_valid() { return Some(("InvalidColliderShape2D", "Invalid shape · correct the highlighted dimensions")); }
    let (local, world) = (app.world.get::<LocalTransform>(e)?, app.world.get::<WorldTransform>(e)?);
    effective_collider_2d(collider, local, world).is_none().then_some(("DegenerateColliderScale", "Collider inactive · check Transform scale"))
}

pub(crate) fn report_diagnostics(state: &mut EditorState, app: &mut App) {
    let mut query = app.world.query::<(Entity, &Collider2D)>();
    let mut active: HashSet<_> = query.iter(&app.world).filter_map(|(e, c)| collider_issue(app, e, c).map(|(code, _)| (e, code))).collect();
    joints_form::collect_diagnostics(app, &mut active);
    one_way::add_diagnostics(app, &mut active);
    let mut new: Vec<_> = active.difference(&state.physics_ui.diagnosed).copied().collect();
    new.sort_unstable_by_key(|(entity, _)| entity.to_bits());
    state.physics_ui.diagnosed = active;
    for (entity, issue) in new {
        let name = app.world.get::<SceneName>(entity).map_or("Physics 2D", |name| name.0.as_str());
        state.log("WARN", format!("{name} · {issue}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physics_attachments_respect_menu_origin_and_object_lock() {
        use crate::inspector_components::physics_3d;
        use me_physics::{FixedJoint3D, HingeJoint3D, RigidBody3D, Collider3D};
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let selected = app.world.spawn(LocalTransform::default()).id();
        let inspected = app.world.spawn(LocalTransform::default()).id();
        state.select_entity(Some(selected), &app);
        state.inspector_locked = true;
        state.locked_entity = Some(inspected);
        for id in ["P2AddBody", "P2AddEdge", "P2AddBox", "P2AddPolygon", "P2AddCapsule", "P2AddCircle",
            "AddComp_FixedJoint3D", "AddComp_HingeJoint3D", "AddComp_RigidBody", "AddComp_BoxCollider3D"] {
            let two_d = id.starts_with("P2");
            if two_d { assert!(is_attachment(id)); }
            let present = |app: &App, e| match id {
                "P2AddBody" => app.world.get::<RigidBody2D>(e).is_some(),
                "AddComp_FixedJoint3D" => app.world.get::<FixedJoint3D>(e).is_some(),
                "AddComp_HingeJoint3D" => app.world.get::<HingeJoint3D>(e).is_some(),
                "AddComp_RigidBody" => app.world.get::<RigidBody3D>(e).is_some(),
                "AddComp_BoxCollider3D" => app.world.get::<Collider3D>(e).is_some(),
                _ => app.world.get::<Collider2D>(e).is_some(),
            };
            for (menu, target, other) in [(OpenMenu::Component, selected, inspected), (OpenMenu::AddComponent, inspected, selected)] {
                for locked in [true, false] {
                    state.open_menu = menu;
                    if locked { state.locked_entities.insert(target.to_bits()); }
                    let entries = if two_d { component_menu(&state, &app) } else { physics_3d::component_menu(&state, &app, Some(target)) };
                    let MenuEntry::Submenu { children, .. } = entries else { unreachable!() };
                    assert!(children.iter().any(|item| matches!(item, MenuEntry::Item { id: key, enabled, .. } if key == id && *enabled != locked)), "{id}");
                    assert!(if two_d { handle_command(id, &mut state, &mut app) } else { physics_3d::command(id, &mut state, &mut app) });
                    assert_eq!(present(&app, target), !locked, "{id}");
                    assert!(!present(&app, other), "{id}");
                    state.locked_entities.remove(&target.to_bits());
                    if !locked { assert!(state.undo(&mut app).is_some()); }
                    assert!(!present(&app, target));
                }
            }
        }
    }

    #[test]
    fn field_values_enforce_finite_and_shape_limits() {
        assert_eq!(Field::GravityScale.validate("-2"), Ok(-2.0));
        assert_eq!(Field::Radius.validate("0.0001"), Ok(0.0001));
        assert_eq!(Field::HalfLength.validate("0"), Ok(0.0));
        for invalid in ["0", "-1", "Inf", "NaN", ""] { assert!(Field::Radius.validate(invalid).is_err()); }
        assert!(Field::Restitution.validate("1.1").is_err());
        assert_eq!(layer_label(31), "Layer 31");
    }

    #[test]
    fn physics_grouped_input_commits_both_axes_as_one_transaction() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.active_modal = crate::state::ActiveModal::ProjectSettings;
        state.settings_category = crate::state::SettingsCategory::Physics;
        assert!(begin_field("CanvasEdit_P2_Gravity_0", &mut state, &app));
        state.numeric_draft = "3".into();
        assert!(begin_field("CanvasEdit_P2_Gravity_1", &mut state, &app));
        state.numeric_draft = "-5".into();
        assert!(commit_field(&mut state, &mut app, true));
        assert_eq!(settings(&app.world).gravity, [3.0, -5.0]);
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
        assert!(state.undo(&mut app).is_some());
        assert_eq!(settings(&app.world), PhysicsSettings2D::default());
    }

    #[test]
    fn physics_controls_are_read_only_in_play_and_capsule_direction_preserves_values() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let shape = ColliderShape2D::CapsuleY { half_height: 0.3, radius: 0.8 };
        let entity = app.world.spawn(Collider2D { shape, ..Default::default() }).id();
        state.select_entity(Some(entity), &app);
        assert!(handle_command("P2DirectionX", &mut state, &mut app));
        let horizontal = ColliderShape2D::CapsuleX { half_height: 0.3, radius: 0.8 };
        assert_eq!(app.world.get::<Collider2D>(entity).unwrap().shape, horizontal);
        state.enter_play_mode(&mut app);
        assert!(handle_command("P2ShapeBox", &mut state, &mut app));
        assert!(handle_command("P2RemoveCollider", &mut state, &mut app));
        assert!(handle_command("P2ZeroGravity", &mut state, &mut app));
        assert_eq!(settings(&app.world), PhysicsSettings2D::default());
        assert_eq!(app.world.get::<Collider2D>(entity).unwrap().shape, horizontal);
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    }
}

#[cfg(test)]
mod inline_surface_tests;
#[cfg(test)]
mod joints_extended_tests;
