//! Editor authoring and presentation of scene-owned 2D physics.

mod focus;
mod form;
mod joints;
pub(crate) use joints::refresh_auto_anchors;
mod joints_form;
mod joints_picker;
#[cfg(test)]
mod joints_tests;
pub(crate) mod joints_gizmo;
pub(crate) mod popup;
mod wireframe;

pub(crate) use focus::{navigate as navigate_focus, register as register_focus};
pub(crate) use form::{build_inspector, build_settings};
pub(crate) use popup::{attach_popup, popup_key, popup_press, scroll};
pub(crate) use joints_picker::{connected_search_key, connected_search_text};
pub(crate) use joints::{drop_entity as drop_joint_body, is_joint_control};
pub(crate) use wireframe::draw;

use crate::canvas_ops::{edit_components, next_sibling};
use crate::menu_engine::{MenuEntry, item, item_ex, submenu};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, MIN_COLLIDER_SIZE_2D, PhysicsSettings2D, RigidBody2D, effective_collider_2d};
use me_physics::polygon2d::DEFAULT_POLYGON_VERTICES;
use me_render::SpriteRenderer;
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn};
use me_scene::{SceneName, SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use std::cell::RefCell;
use std::collections::HashSet;

pub(crate) const SAMPLE: &str = "assets/physics-2d-mvp/scenes/Main.mscene.ron";
pub(crate) fn open_sample(state: &mut EditorState, app: &mut App) {
    state.load_sample_preset(SAMPLE, app, None);
    if state.active_scene_path.as_deref() == Some(state.project_root.join(SAMPLE).as_path()) {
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
    pub(crate) settings_scroll: f32,
    pub(crate) keyboard_target: Option<String>,
    keyboard_order: RefCell<focus::TabOrder>,
    popup: Option<popup::LayerPopup>,
    connected_popup: Option<joints_picker::ConnectedBodyPopup>,
    pub(crate) joint_drag: Option<joints_gizmo::Drag>,
    diagnosed: HashSet<(Entity, &'static str)>,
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
    Gravity, GravityScale, LinearDamping, AngularDamping, Velocity, AngularVelocity,
    Extents, Offset, Radius, HalfLength, Friction, Restitution, Density,
    Joint(me_physics::JointKind2D, joints::Number),
}

impl Field {
    const ALL: [Self; 13] = [
        Self::Gravity, Self::GravityScale, Self::LinearDamping, Self::AngularDamping, Self::Velocity, Self::AngularVelocity,
        Self::Extents, Self::Offset, Self::Radius, Self::HalfLength, Self::Friction, Self::Restitution, Self::Density,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Gravity => "Gravity", Self::GravityScale => "GravityScale", Self::LinearDamping => "LinearDamping",
            Self::AngularDamping => "AngularDamping", Self::Velocity => "Velocity", Self::AngularVelocity => "AngularVelocity",
            Self::Extents => "Extents", Self::Offset => "Offset", Self::Radius => "Radius", Self::HalfLength => "HalfLength",
            Self::Friction => "Friction", Self::Restitution => "Restitution", Self::Density => "Density",
            Self::Joint(_, number) => number.name(),
        }
    }

    fn count(self) -> usize {
        if matches!(self, Self::Gravity | Self::Velocity | Self::Extents | Self::Offset | Self::Joint(_, joints::Number::AnchorA | joints::Number::AnchorB)) { 2 } else { 1 }
    }

    fn key(self, axis: usize) -> String {
        let prefix = if let Self::Joint(kind, _) = self { joints::prefix(kind) } else { "" };
        format!("P2_{prefix}{}_{axis}", self.name())
    }

    fn parse_key(key: &str) -> Option<(Self, usize)> {
        let (name, axis) = key.strip_prefix("P2_")?.rsplit_once('_')?;
        let field = Self::ALL.into_iter().find(|f| f.name() == name).or_else(|| joints::Number::parse(name))?;
        let axis = axis.parse::<usize>().ok().filter(|&i| i < field.count())?;
        Some((field, axis))
    }

    fn validate(self, text: &str) -> Result<f32, &'static str> {
        let value = text.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or("Enter a finite number")?;
        match self {
            Self::Radius | Self::Extents | Self::Density if value < MIN_COLLIDER_SIZE_2D => Err("Must be at least 0.0001"),
            Self::LinearDamping | Self::AngularDamping | Self::HalfLength | Self::Friction | Self::Joint(_, joints::Number::MotorTorque) if value < 0.0 => Err("Must be at least 0"),
            Self::Restitution if !(0.0..=1.0).contains(&value) => Err("Bounciness must be between 0 and 1"),
            _ => Ok(value),
        }
    }

    fn read(self, world: &World, entity: Option<Entity>) -> Option<([f32; 2], bool)> {
        let scalar = |v: f32, enabled| Some(([v, 0.0], enabled));
        if self == Self::Gravity { return Some((settings(world).gravity, true)); }
        let entity = entity?;
        if let Self::Joint(kind, number) = self { return number.read(world, entity, kind, false); }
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
    world.get::<me_physics::FixedJoint2D>(entity).is_some() || world.get::<me_physics::HingeJoint2D>(entity).is_some()
}

pub(crate) fn has_physics(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody2D>(entity).is_some() || world.get::<Collider2D>(entity).is_some()
        || has_joint(world, entity) || world.get::<me_physics::TilemapCollider2D>(entity).is_some()
}

pub(crate) fn layer_label(layer: u8) -> String {
    crate::state::UNITY_LAYERS.iter().find(|&&(id, _)| id == layer).map_or_else(|| format!("Layer {layer}"), |(_, name)| format!("{name} ({layer})"))
}

pub(crate) fn same_draft_group(state: &EditorState, button: &str) -> bool {
    button.strip_prefix("CanvasEdit_").and_then(Field::parse_key).zip(state.physics_ui.draft.as_ref()).is_some_and(|((field, _), draft)| draft.field == field)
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
    let entity = if field == Field::Gravity { None } else { state.inspected_entity() };
    if state.is_playing { return true; }
    let Some((values, true)) = field.read(&app.world, entity) else { return true };
    remember_axis(state);
    let draft = state.physics_ui.draft.get_or_insert_with(|| Draft {
        entity, field, text: values.map(|v| v.to_string()), changed: [false; 2], error: None,
    });
    if draft.entity != entity || draft.field != field {
        *draft = Draft { entity, field, text: values.map(|v| v.to_string()), changed: [false; 2], error: None };
    }
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.numeric_field = Some(field.key(axis));
    state.numeric_draft.clone_from(&draft.text[axis]);
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn cancel_draft(state: &mut EditorState) {
    if state.physics_ui.draft.take().is_some() && state.numeric_field.as_deref().and_then(Field::parse_key).is_some() {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.physics_ui.draft.is_none() { return false; }
    remember_axis(state);
    let mut draft = state.physics_ui.draft.take().unwrap();
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    if state.is_playing || !draft.changed.contains(&true) { return true; }
    let Some((old, true)) = draft.field.read(&app.world, draft.entity) else { return true };
    let mut next = old;
    for (axis, value) in next.iter_mut().enumerate().take(draft.field.count()) {
        if matches!(draft.field, Field::Joint(..)) && !draft.changed[axis] { continue; }
        match draft.field.validate(&draft.text[axis]) {
            Ok(parsed) => *value = parsed,
            Err(error) => {
                if keep_invalid {
                    draft.error = Some((axis, error));
                    state.numeric_field = Some(draft.field.key(axis));
                    state.numeric_draft.clone_from(&draft.text[axis]);
                    state.focused_input = FocusedInput::InspectorCanvas;
                    state.physics_ui.draft = Some(draft);
                } else {
                    state.status_message = format!("{error} · Reverted to the last valid value");
                }
                return true;
            }
        }
    }
    if next.map(f32::to_bits) != old.map(f32::to_bits) {
        if draft.field == Field::Gravity { set_gravity(state, app, next); }
        else if let Some(entity) = draft.entity && let Some(edit) = draft.field.edit(&app.world, entity, next) {
            edit_components(state, app, entity, "Edit Physics 2D", [edit]);
        }
    }
    true
}

fn set_gravity(state: &mut EditorState, app: &mut App, gravity: [f32; 2]) {
    if state.is_playing || settings(&app.world).gravity == gravity { return; }
    state.commit_tx(app, TransactionBatch { label: "Edit 2D Gravity".into(), ops: vec![SceneOp::SetPhysicsSettings2D(PhysicsSettings2D { gravity })] });
}

const PRESETS: [(&str, &str, Option<BodyKind>, [f32; 4]); 3] = [
    ("P2SpawnDynamic", "Physics Dynamic Sprite", Some(BodyKind::Dynamic), [1.0, 0.65, 0.0, 1.0]),
    ("P2SpawnPlatform", "Physics Static Platform", Some(BodyKind::Fixed), [0.28, 0.32, 0.40, 1.0]),
    ("P2SpawnTrigger", "Physics Trigger Zone", None, [0.0, 0.75, 1.0, 0.30]),
];

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    PRESETS.iter().map(|(id, title, _, _)| item_ex(*id, Some(ic::PACKAGE), *title, if playing { "Read-only while playing" } else { "" }, !playing, false)).collect()
}

pub(crate) fn component_menu(state: &EditorState, app: &App) -> MenuEntry {
    let entity = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    let entries = [
        ("P2AddBody", "Rigidbody 2D"), ("P2AddBox", "Box Collider 2D"),
        ("P2AddCircle", "Circle Collider 2D"), ("P2AddCapsule", "Capsule Collider 2D"),
        ("P2AddPolygon", "Polygon Collider 2D"),
    ].into_iter().map(|(id, name)| {
        let entity = if id == "P2AddPolygon" { entity } else { state.inspected_entity() };
        let body = id == "P2AddBody";
        let present = entity.is_some_and(|e| if body { app.world.get::<RigidBody2D>(e).is_some() } else { app.world.get::<Collider2D>(e).is_some() });
        let hint = if state.is_playing { "Read-only while playing" } else if entity.is_none() { "Select an object" }
            else if present { if body { "Already added" } else { "Already added · use Shape to change" } } else { "" };
        item_ex(id, Some(ic::PACKAGE), name, hint, hint.is_empty(), false)
    }).chain(joints::menu_entries(state, app, entity)).collect();
    submenu("comp-physics-2d", Some(ic::PACKAGE), "Physics 2D", entries)
}

pub(crate) fn picker_entries(picker: &str) -> Option<Vec<MenuEntry>> {
    if let Some(entries) = joints::picker_entries(picker) { return Some(entries); }
    let options: &[(&str, &str)] = match picker {
        "P2BodyKind" => &[("P2KindFixed", "Fixed"), ("P2KindDynamic", "Dynamic"), ("P2KindKinematic", "Kinematic")],
        "P2Shape" => &[("P2ShapeBox", "Box"), ("P2ShapeCircle", "Circle"), ("P2ShapeCapsule", "Capsule"), ("P2ShapePolygon", "Polygon")],
        "P2Direction" => &[("P2DirectionX", "X"), ("P2DirectionY", "Y")],
        "P2BodyMenu" => &[("P2RemoveBody", "Remove Component")],
        "P2ColliderMenu" => &[("P2RemoveCollider", "Remove Component")],
        _ => return None,
    };
    Some(options.iter().map(|(id, label)| {
        let hint = match *id {
            "P2KindFixed" => "Static geometry", "P2KindDynamic" => "Responds to forces", "P2KindKinematic" => "Follows target pose", _ => "",
        };
        item(*id, None, *label, hint)
    }).collect())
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

fn body_edit(name: &str, mut rb: Option<RigidBody2D>) -> Option<Edit> {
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

fn shape_for(name: &str) -> Option<ColliderShape2D> {
    Some(match name {
        "P2AddBox" | "P2ShapeBox" => ColliderShape2D::default(),
        "P2AddCircle" | "P2ShapeCircle" => ColliderShape2D::Ball { radius: 0.5 },
        "P2AddCapsule" | "P2ShapeCapsule" => ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 },
        "P2AddPolygon" | "P2ShapePolygon" => ColliderShape2D::Polygon { vertices: DEFAULT_POLYGON_VERTICES.to_vec() },
        _ => return None,
    })
}

fn collider_edit(name: &str, current: Option<&Collider2D>) -> Option<Edit> {
    if name == "P2RemoveCollider" { return current.map(|_| Edit::Collider2D(None)); }
    let mut co = if name.starts_with("P2Add") { if current.is_some() { return None; } Collider2D::default() } else { current?.clone() };
    if name == "P2ColliderEnabled" { co.enabled ^= true; }
    else if co.enabled {
        if let Some(shape) = shape_for(name) {
            let same = matches!((&co.shape, &shape),
                (ColliderShape2D::Cuboid { .. }, ColliderShape2D::Cuboid { .. }) | (ColliderShape2D::Ball { .. }, ColliderShape2D::Ball { .. })
                    | (ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. }, ColliderShape2D::CapsuleY { .. })
                    | (ColliderShape2D::Polygon { .. }, ColliderShape2D::Polygon { .. }));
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
    if !name.starts_with("P2") { return false; }
    if joints::repair(name, state, app) || joints::handle(name, state, app) { return true; }
    if let Some(fold) = ["P2FoldBody", "P2FoldCollider", "P2FoldSurface"].into_iter().find(|&fold| fold == name) {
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
    let target = if name == "P2AddPolygon" && state.open_menu == OpenMenu::Component {
        state.close_menus();
        state.selected
    } else { state.inspected_entity() };
    let Some(e) = target else { return true; };
    if name == "P2EditVertices" {
        crate::polygon_vertices::toggle(state, app, e);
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
        state.open_menu = OpenMenu::CanvasPicker;
        state.canvas_picker = Some(name.into());
        return true;
    }
    if let Some(edit) = body_edit(name, body).or_else(|| collider_edit(name, collider)) {
        let label = if name.starts_with("P2Add") { "Add Physics 2D Component" }
            else if name.starts_with("P2Remove") { "Remove Physics 2D Component" } else { "Edit Physics 2D" };
        edit_components(state, app, e, label, [edit]);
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
    fn field_values_enforce_finite_and_shape_limits() {
        assert_eq!(Field::GravityScale.validate("-2"), Ok(-2.0));
        assert_eq!(Field::Radius.validate("0.0001"), Ok(0.0001));
        assert_eq!(Field::HalfLength.validate("0"), Ok(0.0));
        for invalid in ["0", "-1", "Inf", "NaN", ""] { assert!(Field::Radius.validate(invalid).is_err()); }
        assert!(Field::Restitution.validate("1.1").is_err());
        assert_eq!(layer_label(31), "Layer 31");
    }

    #[test]
    fn polygon_collider_menu_switches_and_undoes_the_full_component() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let selected = app.world.spawn(LocalTransform::default()).id();
        let inspected = app.world.spawn(LocalTransform::default()).id();
        state.select_entity(Some(selected), &app);
        state.inspector_locked = true;
        state.locked_entity = Some(inspected);
        let add_enabled = |state: &EditorState, app: &App| {
            let MenuEntry::Submenu { children, .. } = component_menu(state, app) else { unreachable!() };
            children.iter().any(|item| matches!(item, MenuEntry::Item { id, enabled: true, .. } if id == "P2AddPolygon"))
        };
        let polygon = ColliderShape2D::Polygon { vertices: DEFAULT_POLYGON_VERTICES.to_vec() };
        state.open_menu = OpenMenu::AddComponent;
        assert!(add_enabled(&state, &app));
        assert!(handle_command("P2AddPolygon", &mut state, &mut app));
        assert_eq!(app.world.get::<Collider2D>(inspected).unwrap().shape, polygon);
        assert!(!add_enabled(&state, &app));

        state.open_menu = OpenMenu::Component;
        assert!(add_enabled(&state, &app));
        assert!(handle_command("P2AddPolygon", &mut state, &mut app));
        assert_eq!(app.world.get::<Collider2D>(selected).unwrap().shape, polygon);
        assert!(state.undo(&mut app).is_some());
        assert!(app.world.get::<Collider2D>(selected).is_none());

        let original = Collider2D { shape: ColliderShape2D::CapsuleX { half_height: 1.3, radius: 0.7 }, offset: [0.25, -0.4],
            is_sensor: true, density: 2.25, friction: 0.6, restitution: 0.3, collision_mask: 0x8000_0001, ..Default::default() };
        app.world.entity_mut(inspected).insert(original.clone());
        let MenuEntry::Item { id, .. } = &picker_entries("P2Shape").unwrap()[3] else { unreachable!() };
        assert_eq!(id, "P2ShapePolygon");
        let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
        assert!(handle_command(id, &mut state, &mut app));
        assert_eq!(app.world.get::<Collider2D>(inspected), Some(&Collider2D { shape: polygon, ..original.clone() }));
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history + 1);
        let ColliderShape2D::Polygon { vertices } = &mut app.world.get_mut::<Collider2D>(inspected).unwrap().shape else { unreachable!() };
        vertices[0][0] = -1.0;
        assert!(handle_command(id, &mut state, &mut app));
        assert!(matches!(&app.world.get::<Collider2D>(inspected).unwrap().shape, ColliderShape2D::Polygon { vertices } if vertices[0][0] == -1.0));
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history + 1);
        assert!(state.undo(&mut app).is_some());
        assert_eq!(app.world.get::<Collider2D>(inspected), Some(&original));
    }

    #[test]
    fn polygon_collider_inspector_wraps_diagnostics_and_keeps_repair_clickable() {
        use crate::{controls::EditorInputController, controls_ctx::hover_name, workspace::find_rect};
        use me_ui::{UiStyle, UiTree, WidgetKind};
        use winit::event::{ElementState, MouseButton};

        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let vertices = vec![[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]];
        let entity = app.world.spawn(Collider2D { shape: ColliderShape2D::Polygon { vertices }, ..Default::default() }).id();
        state.scene_is_2d = true;
        state.select_entity(Some(entity), &app);
        let inspector = |app: &App, state: &EditorState, width: f32| {
            let mut tree = UiTree::new();
            let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(620.0), ..Default::default() });
            tree.set_root(root);
            let panel = crate::inspector_panel::build_inspector(&mut tree, app, state, width, 620.0);
            tree.add_child(root, panel);
            tree.compute_layout(width, 620.0);
            tree
        };
        let status_text = |tree: &UiTree| tree.iter().filter_map(|(_, node)| {
            if !node.name.starts_with("P2PolygonStatus::") { return None; }
            let WidgetKind::Label { text, .. } = &node.kind else { unreachable!() };
            Some(text.clone())
        }).collect::<Vec<_>>().join(" ");
        let tree = inspector(&app, &state, 160.0);
        assert!(status_text(&tree).contains("! Invalid polygon · collider inactive ! Edges 0 and 2 intersect"));
        let button = find_rect(&tree, "P2EditVertices").unwrap();
        assert!(find_rect(&tree, "P2PolygonCount").unwrap().y >= button.y + button.height);
        assert!(tree.iter().filter(|(_, node)| node.name.starts_with("P2PolygonStatus::")).all(|(_, node)| node.computed_rect.x + node.computed_rect.width <= 160.0));
        let wide = inspector(&app, &state, 360.0);
        assert!(find_rect(&wide, "P2PolygonCount").unwrap().y < find_rect(&wide, "P2PolygonTools").unwrap().y + button.height);

        let center = [button.x + button.width / 2.0, button.y + button.height / 2.0];
        assert_eq!(hover_name(&tree, center[0], center[1]), "P2EditVertices");
        let mut input = EditorInputController::default();
        input.handle_cursor_moved(center[0], center[1], Some(&tree), &mut state, &mut app);
        for action in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, action, &tree, &mut state, &mut app, None);
        }
        let editing = inspector(&app, &state, 160.0);
        assert!(editing.iter().any(|(_, node)| node.name == "P2EditVertices" && node.style.fill_color == crate::theme_ext::pk::PRESSED));
        assert!(editing.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Editing Vertices")));
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);

        app.world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
        assert!(status_text(&inspector(&app, &state, 160.0)).contains("Degenerate transform · vertex drag unavailable"));
        state.is_playing = true;
        for (paused, expected) in [(false, "Locked · Play"), (true, "Locked · Paused")] {
            state.is_paused = paused;
            let locked = inspector(&app, &state, 160.0);
            assert!(status_text(&locked).contains(expected));
            assert!(find_rect(&locked, "P2EditVertices").is_none());
            assert!(find_rect(&locked, "P2EditVertices::readonly").is_some());
            assert!(find_rect(&locked, "P2Shape::readonly").is_some());
        }
    }

    #[test]
    fn physics_grouped_input_commits_both_axes_as_one_transaction() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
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
