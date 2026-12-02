use crate::{CanvasControlCommand, CanvasValueChange, CanvasValueEvent, MAX_UI_CALLBACK_DEPTH, ScriptLogLevel, canvas_controls::CanvasDispatch};
use crate::runtime_api::{ScriptBodyMotion2D, ScriptCanvasInputClaim, ScriptFixedJoint2D, ScriptGameInput, ScriptHingeJoint2D, ScriptInputSample, ScriptRuntimeCommand};
use crate::{ScriptPhysicsEvent3D, ScriptPhysicsEventCursor3D, ScriptRayHit3D, ScriptRayQuery3D, physics_3d::RaycastScope};
use me_app::Time;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneActive, SceneHierarchy, World, bevy_ecs::system::SystemState};
use rquickjs::{Array, Ctx, Error, Exception, Object, object::Property};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, rc::Rc};
use crate::{CanvasGroupState, CanvasGroupWrite, canvas_group::CanvasGroupLayoutChanged};

use crate::image_fill::{ScriptImageFillPatch, ScriptImageFillState};
use crate::{ScriptFixedJoint3D, ScriptHingeJoint3D};

mod dispatch;
pub(crate) use dispatch::{canvas_target, finite_vector, parse_target};

pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;
pub(crate) const LOGS_PER_FRAME: usize = 64;

mod bridge;
pub(crate) use bridge::context_object;

/// Implemented by the scene/render integration. Reads must be side-effect free.
/// Setters are infallible and ignore a missing component.
/// Callers validate all operations before setters run.
pub trait ScriptHostAdapter {
    fn entity_name<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn entity_stable_id(&self, _world: &World, _entity: Entity) -> Option<u64> { None }
    fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn get_sprite_order(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_slider_value(&self, _world: &World, _entity: Entity) -> Option<f32> { None }
    fn get_toggle_on(&self, _world: &World, _entity: Entity) -> Option<bool> { None }
    fn get_dropdown_value(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_canvas_group(&self, _world: &World, _entity: Entity) -> Option<CanvasGroupState> { None }
    fn get_image_fill(&self, _world: &World, _entity: Entity) -> Option<ScriptImageFillState> { None }

    /// Edit attached Image fill state, returning whether it changed. None means no Image exists.
    fn apply_image_fill(&self, _world: &mut World, _entity: Entity, _patch: ScriptImageFillPatch) -> Option<bool> { None }

    /// Edit an attached group, returning whether it changed. None means no group exists.
    fn apply_canvas_group(&self, _world: &mut World, _entity: Entity, _write: CanvasGroupWrite) -> Option<bool> { None }

    fn set_text(&self, _world: &mut World, _entity: Entity, _text: String) {}
    fn set_sprite_order(&self, _world: &mut World, _entity: Entity, _order: i32) {}
    fn set_sprite_color(&self, _world: &mut World, _entity: Entity, _rgba: [f32; 4]) {}

    fn get_body_motion_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMotion2D> { None }
    fn get_fixed_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedJoint2D> { None }
    fn get_hinge_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptHingeJoint2D> { None }
    fn get_fixed_joint_3d(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedJoint3D> { None }
    fn get_hinge_joint_3d(&self, _world: &World, _entity: Entity) -> Option<ScriptHingeJoint3D> { None }
    fn apply_runtime_command(&self, _world: &mut World, _entity: Entity, _command: ScriptRuntimeCommand) {}
    /// Refresh registrations for F0 queries before initial script callbacks.
    fn prepare_physics_3d(&self, _world: &mut World) {}
    fn raycast_3d(&self, _world: &World, _query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> { None }
    fn get_collision_mask_3d(&self, _world: &World, _entity: Entity) -> Option<u32> { None }
    /// Advance the frame-local cursor and return newly appended events in dispatch order.
    fn physics_events_3d(&self, _world: &World, _cursor: &mut ScriptPhysicsEventCursor3D) -> Vec<ScriptPhysicsEvent3D> { Vec::new() }
    fn trigger_enters_2d(&self, _world: &World, _cursor: &mut usize) -> Vec<(Entity, Entity)> { Vec::new() }

    /// Normalize and commit the control value and any group peers atomically. Return only
    /// effective value changes (old toggle members first), with their committed payloads.
    /// Replacing options also refreshes the selection and caption silently and returns no changes.
    /// The script host queues notifications after commit; this method must never dispatch callbacks.
    fn apply_canvas_control(&self, _world: &mut World, _entity: Entity, _command: CanvasControlCommand) -> Vec<CanvasValueChange> { Vec::new() }
}

#[derive(Default)]
pub struct NoScriptHostAdapter;
impl ScriptHostAdapter for NoScriptHostAdapter {}

#[derive(Clone, Copy, Default)]
pub(crate) struct ScriptTime {
    pub dt: f32,
    pub fixed_dt: f32,
    pub elapsed: f64,
    pub frame: u64,
}

impl ScriptTime {
    pub fn read(world: &World) -> Self {
        world.get_resource::<Time>().map_or_else(Self::default, |time| Self {
            dt: time.delta_seconds, fixed_dt: time.fixed_dt, elapsed: time.elapsed_seconds, frame: time.frame_count,
        })
    }
}

#[derive(Default)]
struct Snapshot {
    names: HashMap<String, Entity>,
    input: ScriptInputSample,
    entities: HashMap<Entity, EntitySnapshot>,
}

struct EntitySnapshot {
    stable_id: Option<u64>,
    canvas_group: Option<CanvasGroupState>,
    image_fill: Option<ScriptImageFillState>,
    active: bool,
    transform: Option<LocalTransform>,
    text: Option<String>,
    sprite_order: Option<i32>,
    slider_value: Option<f32>,
    toggle_on: Option<bool>,
    dropdown_value: Option<i32>,
    body_motion: Option<ScriptBodyMotion2D>,
    collision_mask_3d: Option<u32>,
    fixed_joint: Option<Box<ScriptFixedJoint2D>>,
    hinge_joint: Option<Box<ScriptHingeJoint2D>>,
    fixed_joint_3d: Option<Box<ScriptFixedJoint3D>>,
    hinge_joint_3d: Option<Box<ScriptHingeJoint3D>>,
    canvas_size: Option<[f32; 2]>,
}

impl Snapshot {
    fn capture(world: &mut World, adapter: &dyn ScriptHostAdapter) -> Self {
        let mut state: SystemState<(me_ecs::Query<(Entity, Option<&HierarchyOrder>)>, SceneHierarchy)> = SystemState::new(world);
        let (query, hierarchy) = state.get(world).expect("optional scene queries are available");
        let mut snapshot = Self { input: world.get_resource::<ScriptGameInput>().map_or_else(ScriptInputSample::default, |input| input.sample().clone()), ..Self::default() };
        let mut ordered_names = HashMap::new();
        for (entity, order) in &query {
            let key = (order.map_or(u32::MAX, |order| order.0), entity.to_bits());
            if let Some(name) = adapter.entity_name(world, entity) {
                let first = ordered_names.entry(name).or_insert((key, entity));
                if key < first.0 { *first = (key, entity); }
            }
            snapshot.entities.insert(entity, EntitySnapshot {
                stable_id: adapter.entity_stable_id(world, entity),
                canvas_group: adapter.get_canvas_group(world, entity),
                image_fill: adapter.get_image_fill(world, entity),
                active: hierarchy.is_active(entity),
                transform: world.get::<LocalTransform>(entity).copied(),
                text: adapter.get_text(world, entity).map(str::to_owned),
                sprite_order: adapter.get_sprite_order(world, entity),
                slider_value: adapter.get_slider_value(world, entity),
                toggle_on: adapter.get_toggle_on(world, entity),
                dropdown_value: adapter.get_dropdown_value(world, entity),
                body_motion: adapter.get_body_motion_2d(world, entity),
                collision_mask_3d: adapter.get_collision_mask_3d(world, entity),
                fixed_joint: adapter.get_fixed_joint_2d(world, entity).map(Box::new),
                hinge_joint: adapter.get_hinge_joint_2d(world, entity).map(Box::new),
                fixed_joint_3d: adapter.get_fixed_joint_3d(world, entity).map(Box::new),
                hinge_joint_3d: adapter.get_hinge_joint_3d(world, entity).map(Box::new),
                canvas_size: world.get::<crate::ScriptCanvasState>(entity).and_then(|canvas| canvas.logical_size),
            });
        }
        snapshot.names = ordered_names.into_iter().map(|(name, (_, entity))| (name.into(), entity)).collect();
        snapshot
    }
}

enum StagedOp {
    CanvasGroup(Entity, CanvasGroupWrite),
    ImageFill(Entity, ScriptImageFillPatch),
    Position(Entity, [f32; 3]),
    Transform(Entity, LocalTransform),
    Text(Entity, String),
    SpriteOrder(Entity, i32),
    SpriteColor(Entity, [f32; 4]),
    Active(Entity, bool),
    Canvas(Entity, CanvasControlCommand, bool),
    Runtime(Entity, ScriptRuntimeCommand),
}

impl StagedOp {
    fn target(&self) -> Entity {
        match self {
            Self::CanvasGroup(entity, _) | Self::ImageFill(entity, _) => *entity,
            Self::Position(entity, _) | Self::Transform(entity, _) | Self::Text(entity, _)
            | Self::SpriteOrder(entity, _) | Self::SpriteColor(entity, _) | Self::Active(entity, _) | Self::Canvas(entity, _, _) | Self::Runtime(entity, _) => *entity,
        }
    }

    fn commit(self, world: &mut World, adapter: &dyn ScriptHostAdapter, snapshot: Option<&mut EntitySnapshot>) -> bool {
        match self {
            Self::CanvasGroup(..) => unreachable!("CanvasGroup writes need the full commit outcome"),
            Self::ImageFill(entity, patch) => {
                if adapter.apply_image_fill(world, entity, patch) == Some(true) && let Some(snapshot) = snapshot {
                    snapshot.image_fill = adapter.get_image_fill(world, entity);
                }
            }
            Self::Position(entity, position) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    transform.translation = position;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(*transform); }
                }
            }
            Self::Transform(entity, value) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    *transform = value;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(value); }
                }
            }
            Self::Text(entity, value) => {
                adapter.set_text(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.text = adapter.get_text(world, entity).map(str::to_owned); }
            }
            Self::SpriteOrder(entity, value) => {
                adapter.set_sprite_order(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.sprite_order = adapter.get_sprite_order(world, entity); }
            }
            Self::SpriteColor(entity, value) => adapter.set_sprite_color(world, entity, value),
            Self::Runtime(entity, command) => match command {
                ScriptRuntimeCommand::ConsumeCanvasInput => {
                    if let Some(mut claim) = world.get_resource_mut::<ScriptCanvasInputClaim>() { claim.0 = true; }
                }
                command @ ScriptRuntimeCommand::Joint3D(joint) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if joint.is_fixed() { snapshot.fixed_joint_3d = adapter.get_fixed_joint_3d(world, entity).map(Box::new); }
                        else { snapshot.hinge_joint_3d = adapter.get_hinge_joint_3d(world, entity).map(Box::new); }
                    }
                }
                command => {
                    use ScriptRuntimeCommand::*;
                    let refresh_motion = matches!(command, BodyVelocity2D(_) | BodyFrozen2D(_));
                    let refresh_fixed = matches!(command, FixedJointEnabled(_) | FixedJointConnectedBody(_));
                    let refresh_mask = matches!(command, CollisionMask3D(_));
                    let refresh_hinge = matches!(command, HingeJointEnabled(_) | HingeJointLimits { .. } | HingeJointMotor { .. });
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if refresh_mask { snapshot.collision_mask_3d = adapter.get_collision_mask_3d(world, entity); }
                        if refresh_motion { snapshot.body_motion = adapter.get_body_motion_2d(world, entity); }
                        if refresh_fixed { snapshot.fixed_joint = adapter.get_fixed_joint_2d(world, entity).map(Box::new); }
                        if refresh_hinge { snapshot.hinge_joint = adapter.get_hinge_joint_2d(world, entity).map(Box::new); }
                    }
                }
            },
            Self::Canvas(..) => unreachable!("canvas writes need the full snapshot and event queue"),
            Self::Active(entity, value) => {
                if let Ok(mut entity) = world.get_entity_mut(entity) {
                    if let Some(mut active) = entity.get_mut::<SceneActive>() {
                        if active.0 == value { return false; }
                        active.0 = value;
                    } else if value {
                        return false;
                    } else {
                        entity.insert(SceneActive(value));
                    }
                    return true;
                }
            }
        }
        false
    }
}

pub(crate) struct Invocation {
    token: u32,
    entity: Option<Entity>,
    snapshot: Rc<Snapshot>,
    ops: Vec<StagedOp>,
    invalid: Option<String>,
    pub logs: Vec<(ScriptLogLevel, String)>,
}

impl Invocation {
    pub fn invalid(&self) -> Option<&str> { self.invalid.as_deref() }

    pub fn stage_pod(&mut self, bytes: &[u8]) -> Result<usize, crate::ScriptError> {
        use me_ecs::{OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM, SetPositionCommand, SetTransformCommand};
        let mut reader = me_base::PodCommandReader::new(bytes);
        let mut count = 0;
        while let Some((header, payload)) = reader.next_frame()? {
            let entity = |lo, hi| Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32));
            let (target, operation) = match header.opcode {
                OP_SET_LOCAL_POSITION => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetPositionCommand>(payload)?;
                    validate_transform(cmd.translation)?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    (target, StagedOp::Position(target, cmd.translation))
                }
                OP_SET_LOCAL_TRANSFORM => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetTransformCommand>(payload)?;
                    validate_transform(cmd.transform.translation.into_iter().chain(cmd.transform.rotation).chain(cmd.transform.scale))?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    let transform = LocalTransform { _pad0: 0.0, _pad1: 0.0, ..cmd.transform };
                    (target, StagedOp::Transform(target, transform))
                }
                _ => continue,
            };
            if self.snapshot.entities.get(&target).is_some_and(|entity| entity.transform.is_some()) {
                self.ops.push(operation);
                count += 1;
            }
        }
        Ok(count)
    }

}

fn validate_transform(values: impl IntoIterator<Item = f32>) -> Result<(), crate::ScriptError> {
    if values.into_iter().all(f32::is_finite) { return Ok(()); }
    Err(crate::ScriptError::Js("non-finite transform".into()))
}

#[derive(Default)]
pub(crate) struct HostBridge {
    current: Rc<RefCell<Option<Invocation>>>,
    read_only: Rc<Cell<bool>>,
    raycast_scope: Rc<RaycastScope>,
    snapshot: Option<Rc<Snapshot>>,
    next_token: u32,
    canvas_dispatch: Option<CanvasDispatch>,
    canvas_events: Vec<CanvasValueEvent>,
    warned_canvas_groups: HashSet<(Option<(u64, u32)>, u64)>,
}

#[derive(Default)]
pub(crate) struct CommitOutcome {
    pub active_changed: bool,
    pub canvas_depth_exceeded: bool,
    pub missing_canvas_groups: Vec<Entity>,
}

impl HostBridge {
    pub(crate) fn read_only_flag(&self) -> Rc<Cell<bool>> { self.read_only.clone() }

    pub fn invalidate_snapshot(&mut self) { self.snapshot = None; }

    pub fn replace_canvas_dispatch(&mut self, dispatch: Option<CanvasDispatch>) -> Option<CanvasDispatch> {
        std::mem::replace(&mut self.canvas_dispatch, dispatch)
    }

    pub fn drain_canvas_events(&mut self) -> Vec<CanvasValueEvent> { std::mem::take(&mut self.canvas_events) }

    pub fn begin(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, entity: Option<Entity>) -> u32 {
        let token = self.next_token.checked_add(1).expect("script bridge token exhausted");
        self.next_token = token;
        let snapshot = self.snapshot.get_or_insert_with(|| Rc::new(Snapshot::capture(world, adapter))).clone();
        let invocation = Invocation { token, entity, snapshot, ops: Vec::new(), invalid: None, logs: Vec::new() };
        debug_assert!(self.current.borrow().is_none());
        *self.current.borrow_mut() = Some(invocation);
        token
    }

    pub fn commit(&mut self, invocation: Invocation, world: &mut World, adapter: &dyn ScriptHostAdapter, slot_key: Option<(u64, u32)>) -> CommitOutcome {
        let Invocation { snapshot, ops, .. } = invocation;
        drop(snapshot);
        if ops.is_empty() { return CommitOutcome::default(); }
        let mut outcome = CommitOutcome::default();
        let mut dispatch = self.canvas_dispatch.clone();
        let mut cached = self.snapshot.as_mut().and_then(Rc::get_mut);
        let mut invalidate_snapshot = cached.is_none();
        let mut canvas_group_changed = false;
        for op in ops {
            if let StagedOp::Canvas(entity, command, notify) = op {
                let changes = adapter.apply_canvas_control(world, entity, command);
                // A group write can change controls other than the command's target.
                cached = None;
                invalidate_snapshot = true;
                if !notify || changes.is_empty() { continue; }
                let parent = dispatch.get_or_insert_with(CanvasDispatch::default);
                if parent.depth >= MAX_UI_CALLBACK_DEPTH {
                    outcome.canvas_depth_exceeded |= parent.first_overflow();
                } else {
                    let child = CanvasDispatch { depth: parent.depth + 1, warned: parent.warned.clone() };
                    self.canvas_events.extend(changes.into_iter().map(|change| CanvasValueEvent::with_dispatch(change, child.clone())));
                }
            } else if let StagedOp::CanvasGroup(entity, write) = op {
                match adapter.apply_canvas_group(world, entity, write) {
                    Some(true) => {
                        canvas_group_changed = true;
                        if let Some(state) = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&entity)) {
                            state.canvas_group = adapter.get_canvas_group(world, entity);
                        }
                    }
                    Some(false) => {}
                    None if world.get_entity(entity).is_ok() && self.warned_canvas_groups.insert((slot_key, entity.to_bits())) => outcome.missing_canvas_groups.push(entity),
                    None => {}
                }
            } else {
                let entity = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&op.target()));
                outcome.active_changed |= op.commit(world, adapter, entity);
            }
        }
        if canvas_group_changed { world.get_resource_or_init::<CanvasGroupLayoutChanged>().0 = true; }
        if outcome.active_changed || invalidate_snapshot { self.invalidate_snapshot(); }
        outcome
    }

    pub fn finish(&self) -> Invocation {
        self.current.borrow_mut().take().expect("script invocation was started")
    }
}

pub(crate) fn entity_object<'js>(ctx: &Ctx<'js>, entity: Entity) -> rquickjs::Result<Object<'js>> {
    let bits = entity.to_bits();
    let object = Object::new(ctx.clone())?;
    object.prop("lo", Property::from(f64::from(bits as u32)).enumerable())?;
    object.prop("hi", Property::from(f64::from((bits >> 32) as u32)).enumerable())?;
    Ok(object)
}

pub(crate) fn array<'js, const N: usize>(ctx: &Ctx<'js>, values: [f32; N]) -> rquickjs::Result<Array<'js>> {
    let array = Array::new(ctx.clone())?;
    for (index, value) in values.into_iter().enumerate() { array.set(index, value)?; }
    Ok(array)
}

pub(crate) fn truncate_utf8(mut text: String, limit: usize) -> String {
    if text.len() > limit { text.truncate(text.floor_char_boundary(limit)); }
    text
}

pub(crate) fn exception(ctx: &Ctx<'_>, message: &str) -> Error { Exception::throw_type(ctx, message) }
