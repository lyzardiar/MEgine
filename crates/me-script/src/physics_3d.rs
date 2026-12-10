#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, entity_object, finite_vector, parse_target};
use crate::ScriptHostAdapter;
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, FromJs, Function, Object, Value};
use std::{cell::Cell, ptr::NonNull};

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

struct RaycastView<'a> { world: &'a World, adapter: &'a dyn ScriptHostAdapter }

/// Scoped, read-only world access for synchronous script host functions.
#[derive(Default)]
pub(crate) struct RaycastScope(Cell<Option<NonNull<()>>>);

thread_local! {
    pub(crate) static SCRIPT_ENTITY_WORLD: Cell<Option<usize>> = const { Cell::new(None) };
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
        let view = RaycastView { world, adapter };
        let previous = self.0.replace(Some(NonNull::from(&view).cast()));
        let _restore = Restore(&self.0, previous, SCRIPT_ENTITY_WORLD.replace(Some(world.id().sparse_set_index())));
        run()
    }

    pub(crate) fn read<R>(&self, read: impl FnOnce(&World, &dyn ScriptHostAdapter) -> R) -> Option<R> {
        // SAFETY: run installs a pointer to its live view for one synchronous call on
        // this VM's thread. Restore clears it even during unwinding. The adapter
        // borrows the world immutably. The returned value cannot borrow the view.
        let view = unsafe { self.0.get()?.cast::<RaycastView<'_>>().as_ref() };
        Some(read(view.world, view.adapter))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn query<T>(&self, read: impl FnOnce(&World, &dyn ScriptHostAdapter) -> Option<(Entity, T)>) -> Option<T> {
        self.read(|world, adapter| {
            let (entity, hit) = read(world, adapter)?;
            world.get_entity(entity).ok().map(|_| hit)
        }).flatten()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn dispatch<'js>(&self, ctx: &Ctx<'js>, value: Value<'js>, owner: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        let query = parse_ray(ctx, value, owner)?;
        let Some(hit) = self.query(|world, adapter| adapter.raycast_3d(world, query).map(|hit| (hit.entity, hit)))
            else { return Ok(Value::new_null(ctx.clone())); };
        let object = Object::new(ctx.clone())?;
        object.set("entity", entity_object(ctx, hit.entity)?)?;
        object.set("toi", hit.toi)?;
        object.set("point", array(ctx, hit.point)?)?;
        object.set("normal", array(ctx, hit.normal)?)?;
        object.set("isSensor", hit.is_sensor)?;
        Ok(object.into_value())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unsigned_mask<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<u32> {
    let number = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected an unsigned 32-bit mask"))?;
    if !((0.0..=f64::from(u32::MAX)).contains(&number) && number.fract() == 0.0) {
        return Err(Exception::throw_range(ctx, "mask must be an integer from 0 to 4294967295"));
    }
    Ok(number as u32)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_ray<'js>(ctx: &Ctx<'js>, value: Value<'js>, owner: Option<Entity>) -> rquickjs::Result<ScriptRayQuery3D> {
    let request = Object::from_js(ctx, value)?;
    let origin = finite_vector(ctx, request.get("origin")?, "non-finite ray origin")?;
    let direction = finite_vector::<3>(ctx, request.get("direction")?, "non-finite ray direction")?.map(f64::from);
    let length = direction.iter().map(|axis| axis * axis).sum::<f64>().sqrt();
    if length == 0.0 { return Err(Exception::throw_range(ctx, "ray direction must be nonzero")); }
    let direction = direction.map(|axis| (axis / length) as f32);
    let distance = request.get::<_, f64>("maxDistance")?;
    let max_distance = distance as f32;
    if !max_distance.is_finite() || distance < 0.0 {
        return Err(Exception::throw_range(ctx, "ray distance must be finite and nonnegative"));
    }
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
    let requested = parse_target(ctx, exclude_entity, None)?;
    if strict_entity && has_entity && requested.is_none() { return Err(Exception::throw_type(ctx, "invalid entity reference")); }
    let exclude_self = if get_bool("excludeSelf", false)? { owner } else { None };
    if requested.zip(exclude_self).is_some_and(|(a, b)| a != b) {
        return Err(Exception::throw_type(ctx, "excludeSelf and excludeEntity must reference the same entity"));
    }
    Ok((include_sensors, include_solids, layer_mask, requested.or(exclude_self)))
}
