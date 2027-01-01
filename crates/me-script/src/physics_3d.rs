#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, entity_object, finite_vector, parse_target};
use crate::ScriptHostAdapter;
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, FromJs, Function, Object, Value};
use std::{cell::Cell, ptr::NonNull};

#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::{character_displacement, finite_vector};

/// Distances are world units along the normalized direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptRayQuery3D {
    pub origin: [f32; 3],
    pub direction: [f32; 3],
    pub max_distance: f32,
    pub solid: bool,
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptRayHit3D {
    pub entity: Entity,
    pub toi: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptQueryShape3D {
    Box { half_extents: [f32; 3] },
    Sphere { radius: f32 },
    Capsule { half_height: f32, radius: f32, axis: ScriptCapsuleAxis3D },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptCapsuleAxis3D { X, Y, Z }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptShapeQuery3D {
    pub shape: ScriptQueryShape3D,
    pub origin: [f32; 3],
    pub rotation: [f32; 4],
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptShapeCastHit3D {
    pub entity: Entity,
    pub distance: f32,
    pub center: [f32; 3],
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptOverlapHit3D {
    pub entity: Entity,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptCharacterMovement3D {
    pub translation: [f32; 3],
    pub grounded: bool,
    pub sliding_down_slope: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptCharacterMovement3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let result = Object::new(ctx.clone())?;
        result.set("translation", array(ctx, self.translation)?)?;
        result.set("grounded", self.grounded)?;
        result.set("slidingDownSlope", self.sliding_down_slope)?;
        Ok(result.into_value())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPhysicsEventKind3D { Enter, Exit }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptPhysicsEvent3D {
    Collision { kind: ScriptPhysicsEventKind3D, entity_a: Entity, entity_b: Entity, point: [f32; 3], normal_a_to_b: [f32; 3] },
    Trigger { kind: ScriptPhysicsEventKind3D, sensor: Entity, other: Entity },
}

impl ScriptPhysicsEvent3D {
    pub(crate) fn endpoints(self) -> (Entity, Entity) {
        match self {
            Self::Collision { entity_a, entity_b, .. } => (entity_a, entity_b),
            Self::Trigger { sensor, other, .. } => (sensor, other),
        }
    }

    pub(crate) fn kind(self) -> ScriptPhysicsEventKind3D {
        match self { Self::Collision { kind, .. } | Self::Trigger { kind, .. } => kind }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>, freeze: &Function<'js>, sequence: usize) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        let (first, second) = self.endpoints();
        let first: Object = freeze.call((entity_object(ctx, first)?,))?;
        let second: Object = freeze.call((entity_object(ctx, second)?,))?;
        object.set("sequence", sequence as f64)?;
        object.set("kind", match self.kind() { ScriptPhysicsEventKind3D::Enter => "enter", ScriptPhysicsEventKind3D::Exit => "exit" })?;
        match self {
            Self::Collision { point, normal_a_to_b, .. } => {
                object.set("entityA", first)?;
                object.set("entityB", second)?;
                object.set("point", freeze.call::<_, Value>((array(ctx, point)?,))?)?;
                object.set("normalAToB", freeze.call::<_, Value>((array(ctx, normal_a_to_b)?,))?)?;
            }
            Self::Trigger { .. } => { object.set("sensor", first)?; object.set("other", second)?; }
        }
        freeze.call((object,))
    }
}

/// Position in the frame-local, ordered physics event stream.
#[derive(Default)]
pub struct ScriptPhysicsEventCursor3D {
    pub ordered: usize,
}

struct RaycastView<'a> { world: NonNull<World>, adapter: &'a dyn ScriptHostAdapter }

/// Scoped, read-only world access for synchronous script host functions.
#[derive(Default)]
pub(crate) struct RaycastScope(Cell<Option<NonNull<()>>>);

thread_local! {
    pub(crate) static SCRIPT_ENTITY_WORLD: Cell<Option<usize>> = const { Cell::new(None) };
}

pub(crate) fn valid_entity_world(stamp: Option<&str>) -> bool {
    stamp.is_none_or(|stamp| stamp.parse::<usize>().ok().is_some_and(|id| SCRIPT_ENTITY_WORLD.get() == Some(id)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn entity_world_matches(target: &Value<'_>) -> rquickjs::Result<bool> {
    let Some(target) = target.as_object() else { return Ok(true); };
    let stamp: Value = target.get("__meWorld")?;
    if stamp.is_undefined() { return Ok(valid_entity_world(None)); }
    let Some(stamp) = stamp.as_string() else { return Ok(false); };
    Ok(valid_entity_world(Some(&stamp.to_string()?)))
}

impl RaycastScope {
    pub(crate) fn run<R>(&self, world: &World, adapter: &dyn ScriptHostAdapter, run: impl FnOnce() -> R) -> R {
        use me_ecs::bevy_ecs::storage::SparseSetIndex;
        struct Restore<'a>(&'a Cell<Option<NonNull<()>>>, Option<NonNull<()>>, Option<usize>);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
                SCRIPT_ENTITY_WORLD.set(self.2);
            }
        }
        let view = RaycastView { world: NonNull::from(world), adapter };
        let previous = self.0.replace(Some(NonNull::from(&view).cast()));
        let _restore = Restore(&self.0, previous, SCRIPT_ENTITY_WORLD.replace(Some(world.id().sparse_set_index())));
        run()
    }

    pub(crate) fn read<R>(&self, read: impl FnOnce(&World, &dyn ScriptHostAdapter) -> R) -> Option<R> {
        let ptr = self.0.take()?;
        struct PutBack<'a>(&'a Cell<Option<NonNull<()>>>, NonNull<()>);
        impl Drop for PutBack<'_> { fn drop(&mut self) { self.0.set(Some(self.1)); } }
        let _put = PutBack(&self.0, ptr);
        // SAFETY: `self.0` holds a live `RaycastView` for this synchronous scope and
        // taking it prevents re-entrant mutable aliasing while `read` executes.
        let view = unsafe { ptr.cast::<RaycastView<'_>>().as_ref() };
        Some(read(unsafe { view.world.as_ref() }, view.adapter))
    }

    pub(crate) fn query<T>(&self, read: impl FnOnce(&World, &dyn ScriptHostAdapter) -> Option<(Entity, T)>) -> Option<T> {
        self.read(|world, adapter| {
            let (entity, hit) = read(world, adapter)?;
            world.get_entity(entity).ok().map(|_| hit)
        }).flatten()
    }

    fn raycast(&self, query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> {
        self.query(|world, adapter| adapter.raycast_3d(world, query).map(|hit| (hit.entity, hit)))
    }

    fn shape_cast(&self, query: ScriptShapeQuery3D, direction: [f32; 3], max_distance: f32) -> Option<ScriptShapeCastHit3D> {
        self.query(|world, adapter| adapter.shape_cast_3d(world, query, direction, max_distance).map(|hit| (hit.entity, hit)))
    }

    fn overlap_shape(&self, query: ScriptShapeQuery3D) -> Vec<ScriptOverlapHit3D> {
        self.read(|world, adapter| {
            adapter.overlap_shape_3d(world, query).into_iter().filter(|hit| world.get_entity(hit.entity).is_ok()).collect()
        }).unwrap_or_default()
    }

    pub(crate) fn has_character_controller(&self, entity: Entity) -> bool {
        self.read(|world, adapter| world.get_entity(entity).is_ok() && adapter.has_character_controller_3d(world, entity)).unwrap_or(false)
    }

    pub(crate) fn character_movement(&self, entity: Entity) -> Option<ScriptCharacterMovement3D> {
        self.query(|world, adapter| adapter.get_character_movement_3d(world, entity).map(|movement| (entity, movement)))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn dispatch<'js>(&self, ctx: &Ctx<'js>, value: Value<'js>, owner: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        let query = parse_ray(ctx, value, owner)?;
        let Some(hit) = self.raycast(query)
            else { return Ok(Value::new_null(ctx.clone())); };
        let object = Object::new(ctx.clone())?;
        object.set("entity", entity_object(ctx, hit.entity)?)?;
        object.set("toi", hit.toi)?;
        object.set("point", array(ctx, hit.point)?)?;
        object.set("normal", array(ctx, hit.normal)?)?;
        object.set("isSensor", hit.is_sensor)?;
        Ok(object.into_value())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn dispatch_shape<'js>(&self, ctx: &Ctx<'js>, value: Value<'js>, owner: Option<Entity>, cast: bool) -> rquickjs::Result<Value<'js>> {
        let request = Object::from_js(ctx, value)?;
        let query = parse_shape(ctx, &request, owner)?;
        if cast {
            let direction = normalize_ray_direction(finite_vector(ctx, request.get("direction")?, "non-finite cast direction")?)
                .ok_or_else(|| Exception::throw_range(ctx, "cast direction must be nonzero"))?;
            let max_distance = checked_dimension(request.get("maxDistance")?, true)
                .ok_or_else(|| Exception::throw_range(ctx, "cast distance must be finite and nonnegative"))?;
            let Some(hit) = self.shape_cast(query, direction, max_distance) else { return Ok(Value::new_null(ctx.clone())); };
            let object = overlap_object(ctx, ScriptOverlapHit3D { entity: hit.entity, is_sensor: hit.is_sensor })?;
            object.set("distance", hit.distance)?;
            object.set("center", array(ctx, hit.center)?)?;
            object.set("point", array(ctx, hit.point)?)?;
            object.set("normal", array(ctx, hit.normal)?)?;
            return Ok(object.into_value());
        }
        let objects = rquickjs::Array::new(ctx.clone())?;
        for (index, hit) in self.overlap_shape(query).into_iter().enumerate() { objects.set(index, overlap_object(ctx, hit)?)?; }
        Ok(objects.into_value())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn overlap_object<'js>(ctx: &Ctx<'js>, hit: ScriptOverlapHit3D) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    object.set("entity", entity_object(ctx, hit.entity)?)?;
    object.set("isSensor", hit.is_sensor)?;
    Ok(object)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_shape<'js>(ctx: &Ctx<'js>, request: &Object<'js>, owner: Option<Entity>) -> rquickjs::Result<ScriptShapeQuery3D> {
    let shape: Object = request.get("shape")?;
    let dimension = |key, allow_zero| {
        checked_dimension(shape.get(key)?, allow_zero).ok_or_else(|| Exception::throw_range(ctx, "invalid shape dimension"))
    };
    let shape = match shape.get::<_, String>("kind")?.as_str() {
        "box" => {
            let half_extents = finite_vector(ctx, shape.get("halfExtents")?, "non-finite shape half extents")?;
            box_shape(half_extents).ok_or_else(|| Exception::throw_range(ctx, "shape half extents must be positive"))?
        }
        "sphere" => ScriptQueryShape3D::Sphere { radius: dimension("radius", false)? },
        "capsule" => {
            let axis = capsule_axis(shape.get::<_, Option<String>>("axis")?.as_deref())
                .ok_or_else(|| Exception::throw_type(ctx, "invalid capsule axis"))?;
            ScriptQueryShape3D::Capsule { half_height: dimension("halfHeight", true)?, radius: dimension("radius", false)?, axis }
        }
        _ => return Err(Exception::throw_type(ctx, "invalid 3D query shape")),
    };
    let origin = finite_vector(ctx, request.get("origin")?, "non-finite shape origin")?;
    let rotation: [f32; 4] = finite_vector(ctx, request.get("rotation")?, "non-finite shape rotation")?;
    if rotation == [0.0; 4] { return Err(Exception::throw_range(ctx, "shape rotation must be nonzero")); }
    let options: Value = request.get("options")?;
    let (include_sensors, include_solids, layer_mask, exclude_entity) = if options.is_undefined() { (false, true, u32::MAX, None) } else {
        parse_query_filter(ctx, &Object::from_js(ctx, options)?, owner, true)?
    };
    Ok(ScriptShapeQuery3D { shape, origin, rotation, layer_mask, include_sensors, include_solids, exclude_entity })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unsigned_mask<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<u32> {
    let number = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected an unsigned 32-bit mask"))?;
    checked_mask(number).ok_or_else(|| Exception::throw_range(ctx, "mask must be an integer from 0 to 4294967295"))
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_ray<'js>(ctx: &Ctx<'js>, value: Value<'js>, owner: Option<Entity>) -> rquickjs::Result<ScriptRayQuery3D> {
    let request = Object::from_js(ctx, value)?;
    let origin = finite_vector(ctx, request.get("origin")?, "non-finite ray origin")?;
    let direction = normalize_ray_direction(finite_vector(ctx, request.get("direction")?, "non-finite ray direction")?)
        .ok_or_else(|| Exception::throw_range(ctx, "ray direction must be nonzero"))?;
    let max_distance = checked_dimension(request.get("maxDistance")?, true)
        .ok_or_else(|| Exception::throw_range(ctx, "ray distance must be finite and nonnegative"))?;
    let options: Value = request.get("options")?;
    let mut query = ScriptRayQuery3D { origin, direction, max_distance, solid: true, layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None };
    if options.is_undefined() { return Ok(query); }
    let options = Object::from_js(ctx, options)?;
    let get_bool = |key, default| -> rquickjs::Result<bool> {
        let value: Value = options.get(key)?;
        if value.is_undefined() { Ok(default) } else { bool::from_js(ctx, value) }
    };
    query.solid = get_bool("solid", true)?;
    (query.include_sensors, query.include_solids, query.layer_mask, query.exclude_entity) = parse_query_filter(ctx, &options, owner, false)?;
    Ok(query)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_query_filter<'js>(ctx: &Ctx<'js>, options: &Object<'js>, owner: Option<Entity>, strict_entity: bool) -> rquickjs::Result<(bool, bool, u32, Option<Entity>)> {
    let get_bool = |key, default| -> rquickjs::Result<bool> {
        let value: Value = options.get(key)?;
        if value.is_undefined() { Ok(default) } else { bool::from_js(ctx, value) }
    };
    let include_sensors = get_bool("includeSensors", false)?;
    let include_solids = get_bool("includeSolids", true)?;
    let mask: Value = options.get("layerMask")?;
    let layer_mask = if mask.is_undefined() { u32::MAX } else { unsigned_mask(ctx, mask)? };
    let exclude_entity: Value = options.get("excludeEntity")?;
    let has_entity = !exclude_entity.is_undefined() && !exclude_entity.is_null();
    if strict_entity && !entity_world_matches(&exclude_entity)? { return Err(Exception::throw_type(ctx, "entity belongs to another world")); }
    let requested = parse_target(ctx, exclude_entity, None)?;
    if strict_entity && has_entity && requested.is_none() { return Err(Exception::throw_type(ctx, "invalid entity reference")); }
    let exclude_self = if get_bool("excludeSelf", false)? { owner } else { None };
    let exclude_entity = entity_exclusion(requested, exclude_self).map_err(|message| Exception::throw_type(ctx, message))?;
    Ok((include_sensors, include_solids, layer_mask, exclude_entity))
}

fn checked_mask(value: f64) -> Option<u32> {
    ((0.0..=f64::from(u32::MAX)).contains(&value) && value.fract() == 0.0).then_some(value as u32)
}

fn checked_dimension(number: f64, allow_zero: bool) -> Option<f32> {
    let value = number as f32;
    (value.is_finite() && number >= 0.0 && (allow_zero || value > 0.0)).then_some(value)
}

fn box_shape(half_extents: [f32; 3]) -> Option<ScriptQueryShape3D> {
    half_extents.iter().all(|size| *size > 0.0).then_some(ScriptQueryShape3D::Box { half_extents })
}

fn capsule_axis(axis: Option<&str>) -> Option<ScriptCapsuleAxis3D> {
    Some(match axis {
        Some("x") => ScriptCapsuleAxis3D::X,
        None | Some("y") => ScriptCapsuleAxis3D::Y,
        Some("z") => ScriptCapsuleAxis3D::Z,
        _ => return None,
    })
}

fn normalize_ray_direction(value: [f32; 3]) -> Option<[f32; 3]> {
    let direction = value.map(f64::from);
    let length = direction.iter().map(|axis| axis * axis).sum::<f64>().sqrt();
    (length > 0.0).then(|| direction.map(|axis| (axis / length) as f32))
}

fn entity_exclusion(requested: Option<Entity>, owner: Option<Entity>) -> Result<Option<Entity>, &'static str> {
    if requested.zip(owner).is_some_and(|(a, b)| a != b) {
        return Err("excludeSelf and excludeEntity must reference the same entity");
    }
    Ok(requested.or(owner))
}
