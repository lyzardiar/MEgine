//! Shared physics fields use the same constraints and shape conversions as individual inspectors.
use super::{multi_components, transforms::MIXED};
use crate::{canvas_ops::edit_op, inspector_components::physics_3d as p3, physics_2d as p2, state::{CompKind as Kind, EditorState}};
use me_app::App;
use me_ecs::Entity;
use me_physics::{BodyKind, Collider2D, Collider3D, RigidBody2D, RigidBody3D};
use me_scene::{SceneOp, TransactionBatch};

#[derive(Clone, Copy)]
pub(crate) enum Number { Flat(p2::SharedNumber), Spatial(p3::Field, usize) }

impl Number {
    pub(crate) fn parse(field: &str) -> Option<Self> {
        let id = field.strip_prefix("Multi_")?.strip_suffix("_Val")?;
        if let Some(field) = p2::SharedNumber::parse(id) { return Some(Self::Flat(field)); }
        let (field, axis) = p3::Field::parse(id)?;
        (field != p3::Field::Gravity).then_some(Self::Spatial(field, axis))
    }

    fn read(self, app: &App, e: Entity) -> Option<(f32, bool)> {
        match self {
            Self::Flat(field) => field.read(&app.world, e),
            Self::Spatial(field, axis) => {
                let (values, enabled) = field.read(&app.world, Some(e))?;
                Some((values[axis], enabled[axis]))
            }
        }
    }

    pub(crate) fn shared(self, state: &EditorState, app: &App) -> Option<(Option<f32>, bool)> {
        let (&first, rest) = state.inspected_entities().split_first()?;
        let (value, mut enabled) = self.read(app, first)?;
        let mut mixed = false;
        for &e in rest {
            let (other, active) = self.read(app, e)?;
            mixed |= value != other;
            enabled &= active;
        }
        enabled &= !rest.is_empty() && state.inspected_entities().iter().all(|&e| multi_components::editable(state, e, Kind::RigidBody));
        Some(((!mixed).then_some(value), enabled))
    }

    pub(super) fn draft(self, state: &EditorState, app: &App) -> Option<String> {
        let (value, enabled) = self.shared(state, app)?;
        enabled.then(|| value.map_or_else(|| MIXED.into(), |v| v.to_string()))
    }

    pub(crate) fn validate(self, text: &str) -> Result<f32, &'static str> {
        self.validate_value(super::finite_number(text).ok_or("Enter a finite number")?)
    }

    fn validate_value(self, value: f32) -> Result<f32, &'static str> {
        match self {
            Self::Flat(field) => field.validate(value),
            Self::Spatial(field, _) => field.validate(value),
        }
    }

    fn op(self, app: &App, e: Entity, input: f32) -> Option<SceneOp> {
        match self {
            Self::Flat(field) => Some(edit_op(e, field.write(&app.world, e, input)?)),
            Self::Spatial(field, axis) => {
                let (mut values, _) = field.read(&app.world, Some(e))?;
                values[axis] = input;
                field.write(&app.world, Some(e), values)
            }
        }
    }

    pub(super) fn commit(self, state: &mut EditorState, app: &mut App, edit: super::NumberEdit) {
        if !matches!(self.shared(state, app), Some((_, true))) { return; }
        let mut ops = Vec::new();
        for &e in state.inspected_entities() {
            let Some((current, true)) = self.read(app, e) else { return; };
            let input = match edit.resolve(current).ok_or("Number is outside the supported range").and_then(|v| self.validate_value(v)) {
                Ok(value) => value,
                Err(message) => { state.status_message = message.into(); return; }
            };
            if current == input { continue; }
            let Some(op) = self.op(app, e, input) else { return; };
            ops.push(op);
        }
        if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: "Edit Physics".into(), ops }); }
    }
}

pub(crate) fn enabled(app: &App, e: Entity, kind: Kind, id: &str) -> bool {
    if id.ends_with("Enabled") { return true; }
    let body = |active, mode| active && match id {
        "MultiBodyCCD" | "MultiBody2DCCD" => mode == BodyKind::Dynamic,
        "MultiBody2DLock" | "MultiBodyLockX" | "MultiBodyLockY" | "MultiBodyLockZ" => mode != BodyKind::Fixed,
        _ => true,
    };
    match kind {
        Kind::RigidBody => app.world.get::<RigidBody3D>(e).is_some_and(|v| body(v.enabled, v.kind)),
        Kind::RigidBody2D => app.world.get::<RigidBody2D>(e).is_some_and(|v| body(v.enabled, v.kind)),
        Kind::Collider => app.world.get::<Collider3D>(e).is_some_and(|v| v.enabled && (!p3::DIRECTIONS.contains(&id) || p3::capsule(v.shape).is_some())),
        Kind::Collider2D => app.world.get::<Collider2D>(e).is_some_and(|v| v.enabled && (!id.starts_with("P2Direction")
            || matches!(v.shape, me_physics::ColliderShape2D::CapsuleX { .. } | me_physics::ColliderShape2D::CapsuleY { .. }))),
        _ => true,
    }
}

pub(super) fn pick(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    let kind = match id {
        "P2KindFixed" | "P2KindDynamic" | "P2KindKinematic" => Kind::RigidBody2D,
        "P2ShapeBox" | "P2ShapeCircle" | "P2ShapeCapsule" | "P2ShapePolygon" | "P2ShapeEdge" | "P2DirectionX" | "P2DirectionY" => Kind::Collider2D,
        "RbKind_Dynamic" | "RbKind_Fixed" | "RbKind_Kinematic" => Kind::RigidBody,
        "ColShape_Box" | "ColShape_Sphere" | "ColShape_Capsule" => Kind::Collider,
        _ if p3::DIRECTIONS.contains(&id) => Kind::Collider,
        _ => return false,
    };
    state.close_menus();
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        if !multi_components::editable(state, e, kind) || !enabled(app, e, kind, id) { return true; }
        let op = match kind {
            Kind::RigidBody2D => {
                let body = app.world.get::<RigidBody2D>(e).copied();
                p2::body_edit(id, body).filter(|v| !matches!(v, me_scene::transaction::CanvasComponentEdit::RigidBody2D(next) if *next == body)).map(|v| edit_op(e, v))
            }
            Kind::Collider2D => p2::collider_edit(id, app.world.get(e)).map(|v| edit_op(e, v)),
            Kind::RigidBody => p3::body_edit(id, e, app.world.get(e).copied()),
            Kind::Collider => p3::collider_edit(id, e, app.world.get(e).copied()),
            _ => unreachable!(),
        };
        ops.extend(op);
    }
    if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: format!("Edit {}", kind.label()), ops }); }
    true
}
