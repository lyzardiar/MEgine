use crate::ScriptLogLevel;
use me_app::Time;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneActive, SceneHierarchy, World, bevy_ecs::system::SystemState};
use rquickjs::{Array, Ctx, Error, Exception, FromJs, Function, IntoJs, Object, Persistent, Value, function::Opt, object::Property};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;
pub(crate) const LOGS_PER_FRAME: usize = 64;

/// Implemented by the scene/render integration. Reads must be side-effect free.
/// Setters affect only the named property, are infallible and ignore a missing component.
/// Callers validate all operations before setters run.
pub trait ScriptHostAdapter {
    fn entity_name<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn entity_stable_id(&self, _world: &World, _entity: Entity) -> Option<u64> { None }
    fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn get_sprite_order(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn set_text(&self, _world: &mut World, _entity: Entity, _text: String) {}
    fn set_sprite_order(&self, _world: &mut World, _entity: Entity, _order: i32) {}
    fn set_sprite_color(&self, _world: &mut World, _entity: Entity, _rgba: [f32; 4]) {}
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
    entities: HashMap<Entity, EntitySnapshot>,
}

struct EntitySnapshot {
    active: bool,
    transform: Option<LocalTransform>,
    text: Option<String>,
    sprite_order: Option<i32>,
}

impl Snapshot {
    fn capture(world: &mut World, adapter: &dyn ScriptHostAdapter) -> Self {
        let mut state: SystemState<(me_ecs::Query<(Entity, Option<&HierarchyOrder>)>, SceneHierarchy)> = SystemState::new(world);
        let (query, hierarchy) = state.get(world).expect("optional scene queries are available");
        let mut snapshot = Self::default();
        let mut ordered_names = HashMap::new();
        for (entity, order) in &query {
            let key = (order.map_or(u32::MAX, |order| order.0), entity.to_bits());
            if let Some(name) = adapter.entity_name(world, entity) {
                let first = ordered_names.entry(name).or_insert((key, entity));
                if key < first.0 { *first = (key, entity); }
            }
            snapshot.entities.insert(entity, EntitySnapshot {
                active: hierarchy.is_active(entity),
                transform: world.get::<LocalTransform>(entity).copied(),
                text: adapter.get_text(world, entity).map(str::to_owned),
                sprite_order: adapter.get_sprite_order(world, entity),
            });
        }
        snapshot.names = ordered_names.into_iter().map(|(name, (_, entity))| (name.into(), entity)).collect();
        snapshot
    }
}

enum StagedOp {
    Position(Entity, [f32; 3]),
    Transform(Entity, LocalTransform),
    Text(Entity, String),
    SpriteOrder(Entity, i32),
    SpriteColor(Entity, [f32; 4]),
    Active(Entity, bool),
}

impl StagedOp {
    fn target(&self) -> Entity {
        match self {
            Self::Position(entity, _) | Self::Transform(entity, _) | Self::Text(entity, _)
            | Self::SpriteOrder(entity, _) | Self::SpriteColor(entity, _) | Self::Active(entity, _) => *entity,
        }
    }

    fn commit(self, world: &mut World, adapter: &dyn ScriptHostAdapter, snapshot: Option<&mut EntitySnapshot>) -> bool {
        match self {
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
    snapshot: Option<Rc<Snapshot>>,
    next_token: u32,
}

impl HostBridge {
    pub fn install<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Persistent<Object<'static>>> {
        let current = self.current.clone();
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>| {
            dispatch(&ctx, &current, token, &op, a.0, b.0)
        })?;
        let factory: Function = ctx.eval(include_str!("host_api.js"))?;
        let bridge: Object = factory.call((call,))?;
        ctx.globals().prop("ME", Property::from(bridge.get::<_, Object>("global")?))?;
        Ok(Persistent::save(ctx, bridge))
    }

    pub fn invalidate_snapshot(&mut self) { self.snapshot = None; }

    pub fn begin(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, entity: Option<Entity>) -> u32 {
        let token = self.next_token.checked_add(1).expect("script bridge token exhausted");
        self.next_token = token;
        let snapshot = self.snapshot.get_or_insert_with(|| Rc::new(Snapshot::capture(world, adapter))).clone();
        let invocation = Invocation { token, entity, snapshot, ops: Vec::new(), invalid: None, logs: Vec::new() };
        debug_assert!(self.current.borrow().is_none());
        *self.current.borrow_mut() = Some(invocation);
        token
    }

    pub fn commit(&mut self, invocation: Invocation, world: &mut World, adapter: &dyn ScriptHostAdapter) -> bool {
        let Invocation { snapshot, ops, .. } = invocation;
        drop(snapshot);
        if ops.is_empty() { return false; }
        let cached = self.snapshot.as_mut().and_then(Rc::get_mut);
        let preserve_snapshot = cached.is_some();
        let mut cached = cached;
        let mut active_changed = false;
        for op in ops {
            let entity = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&op.target()));
            active_changed |= op.commit(world, adapter, entity);
        }
        if active_changed || !preserve_snapshot { self.invalidate_snapshot(); }
        active_changed
    }

    pub fn finish(&self) -> Invocation {
        self.current.borrow_mut().take().expect("script invocation was started")
    }
}

pub(crate) fn context_object<'js>(ctx: &Ctx<'js>, bridge: Object<'js>, token: u32, entity: Entity, slot_id: u32, time: ScriptTime) -> rquickjs::Result<Object<'js>> {
    let script_time = Object::new(ctx.clone())?;
    script_time.set("dt", time.dt)?;
    script_time.set("fixedDt", time.fixed_dt)?;
    script_time.set("elapsed", time.elapsed)?;
    script_time.set("frame", time.frame as f64)?;
    let make: Function = bridge.get("context")?;
    make.call((token, entity_object(ctx, entity)?, slot_id, script_time))
}

pub(crate) fn entity_object<'js>(ctx: &Ctx<'js>, entity: Entity) -> rquickjs::Result<Object<'js>> {
    let bits = entity.to_bits();
    let object = Object::new(ctx.clone())?;
    object.prop("lo", Property::from(f64::from(bits as u32)).enumerable())?;
    object.prop("hi", Property::from(f64::from((bits >> 32) as u32)).enumerable())?;
    Ok(object)
}

fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, token: u32, op: &str, a: Option<Value<'js>>, b: Option<Value<'js>>) -> rquickjs::Result<Value<'js>> {
    let (entity, snapshot) = {
        let active = current.borrow();
        let invocation = valid_invocation(active.as_ref(), token)
            .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?;
        (invocation.entity, invocation.snapshot.clone())
    };
    let a = a.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
    if op == "findEntityByName" {
        let name = String::from_js(ctx, a)?;
        return match snapshot.names.get(&name) {
            Some(entity) => entity_object(ctx, *entity).map(Object::into_value),
            None => Ok(Value::new_null(ctx.clone())),
        };
    }
    let level = match op {
        "info" => Some(ScriptLogLevel::Info),
        "warn" => Some(ScriptLogLevel::Warn),
        "error" => Some(ScriptLogLevel::Error),
        _ => None,
    };
    if let Some(level) = level {
        let message = truncate_utf8(String::from_js(ctx, a)?, MAX_TEXT_BYTES);
        let mut active = current.borrow_mut();
        let logs = &mut active.as_mut().unwrap().logs;
        if logs.len() <= LOGS_PER_FRAME { logs.push((level, message)); }
        return Ok(Value::new_undefined(ctx.clone()));
    }
    if let Some(value) = b {
        let parsed = parse_target(ctx, a, entity).and_then(|target| {
            parse_write(ctx, op, target.filter(|entity| snapshot.entities.contains_key(entity)), value)
        });
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().unwrap();
        match parsed {
            Ok(Some(op)) => invocation.ops.push(op),
            Ok(None) => {}
            Err(error) => {
                invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}"));
                return Err(error);
            }
        }
        return Ok(Value::new_undefined(ctx.clone()));
    }
    let target = parse_target(ctx, a, entity)?;
    let state = target.and_then(|entity| snapshot.entities.get(&entity));
    match op {
        "isActive" => state.is_some_and(|entry| entry.active).into_js(ctx),
        "getTransform" => match state.and_then(|entry| entry.transform) {
            Some(transform) => transform_object(ctx, transform).map(Object::into_value),
            None => Ok(Value::new_null(ctx.clone())),
        },
        "getText" => state.and_then(|entry| entry.text.as_deref()).map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| value.into_js(ctx)),
        "getSpriteOrder" => state.and_then(|entry| entry.sprite_order).map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| value.into_js(ctx)),
        _ => Err(Exception::throw_type(ctx, "unknown script host operation")),
    }
}

fn valid_invocation(invocation: Option<&Invocation>, token: u32) -> Option<&Invocation> {
    invocation.filter(|invocation| token == 0 || invocation.token == token)
}

fn parse_target<'js>(ctx: &Ctx<'js>, target: Value<'js>, default: Option<Entity>) -> rquickjs::Result<Option<Entity>> {
    if target.is_undefined() { return Ok(default); }
    if target.is_null() { return Ok(None); }
    let target = target.as_object().ok_or_else(|| Exception::throw_type(ctx, "expected an entity reference"))?;
    let half = |key| -> rquickjs::Result<u32> {
        let number: f64 = target.get(key)?;
        if !(0.0..=f64::from(u32::MAX)).contains(&number) || number.fract() != 0.0 {
            return Err(Exception::throw_range(ctx, "invalid entity reference"));
        }
        Ok(number as u32)
    };
    Ok(Entity::try_from_bits(u64::from(half("lo")?) | (u64::from(half("hi")?) << 32)))
}

fn parse_write<'js>(ctx: &Ctx<'js>, op: &str, target: Option<Entity>, value: Value<'js>) -> rquickjs::Result<Option<StagedOp>> {
    let Some(target) = target else { return Ok(None); };
    let operation = match op {
        "setPosition" => StagedOp::Position(target, finite_vector(ctx, value, "non-finite transform")?),
        "setTransform" => {
            let trs = Object::from_js(ctx, value)?;
            let position: Value = trs.get("position")?;
            let position = if position.is_undefined() { trs.get("translation")? } else { position };
            StagedOp::Transform(target, LocalTransform {
                translation: finite_vector(ctx, position, "non-finite transform")?,
                rotation: finite_vector(ctx, trs.get("rotation")?, "non-finite transform")?,
                scale: finite_vector(ctx, trs.get("scale")?, "non-finite transform")?,
                ..LocalTransform::IDENTITY
            })
        }
        "setText" => {
            let text = String::from_js(ctx, value)?;
            if text.len() > MAX_TEXT_BYTES { return Err(Exception::throw_range(ctx, "text exceeds 16 KiB")); }
            StagedOp::Text(target, text)
        }
        "setSpriteOrder" => {
            let order = f64::from_js(ctx, value)?;
            if !order.is_finite() { return Err(Exception::throw_range(ctx, "non-finite sprite order")); }
            StagedOp::SpriteOrder(target, order as i32)
        }
        "setSpriteColor" => StagedOp::SpriteColor(target, finite_vector::<4>(ctx, value, "non-finite sprite color")?.map(|value| value.clamp(0.0, 1.0))),
        "setActive" => StagedOp::Active(target, bool::from_js(ctx, value)?),
        _ => return Err(Exception::throw_type(ctx, "unknown script host operation")),
    };
    Ok(Some(operation))
}

fn finite_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, message: &str) -> rquickjs::Result<[f32; N]> {
    let array = Array::from_js(ctx, value)?;
    if array.len() != N { return Err(Exception::throw_range(ctx, "incorrect vector length")); }
    let mut values = [0.0; N];
    for (index, slot) in values.iter_mut().enumerate() {
        *slot = array.get::<f64>(index)? as f32;
        if !slot.is_finite() { return Err(Exception::throw_range(ctx, message)); }
    }
    Ok(values)
}

fn transform_object<'js>(ctx: &Ctx<'js>, transform: LocalTransform) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    let position = array(ctx, transform.translation)?;
    object.set("position", position.clone())?;
    object.set("translation", position)?;
    object.set("rotation", array(ctx, transform.rotation)?)?;
    object.set("scale", array(ctx, transform.scale)?)?;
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
