use me_ecs::Entity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptNavPathQuery2D {
    pub tilemap: Entity,
    pub start: [f32; 2],
    pub goal: [f32; 2],
    pub min_cell: [i32; 2],
    pub max_cell: [i32; 2],
    pub radius: f32,
    pub obstacle_layer_mask: u32,
    pub max_expansions: u32,
    pub exclude_entity: Option<Entity>,
}

impl ScriptNavPathQuery2D {
    pub const DEFAULT_MAX_EXPANSIONS: u32 = 1_024;
    pub const MAX_EXPANSIONS: u32 = 4_096;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScriptNavPathStatus2D {
    Found,
    Unreachable,
    InvalidTilemap,
    InvalidStart,
    InvalidGoal,
    InvalidOptions,
    BudgetExceeded,
    #[default]
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptNavPathResult2D {
    pub status: ScriptNavPathStatus2D,
    pub cells: Vec<[i32; 2]>,
    pub waypoints: Vec<[f32; 2]>,
}

impl From<ScriptNavPathStatus2D> for ScriptNavPathResult2D {
    fn from(status: ScriptNavPathStatus2D) -> Self { Self { status, ..Self::default() } }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod quickjs {
    use super::*;
    use crate::physics_3d::{RaycastScope, entity_world_matches};
    use rquickjs::{Ctx, Object, Value};

    pub(crate) fn dispatch<'js>(scope: &RaycastScope, ctx: &Ctx<'js>, request: Value<'js>, owner: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        let result = match decode(request, owner)? {
            Ok(query) => scope.read(|world, adapter| adapter.find_path_2d(world, query)).unwrap_or_default(),
            Err(status) => status.into(),
        };
        let obj = Object::new(ctx.clone())?;
        let status = match result.status {
            ScriptNavPathStatus2D::Found => "found",
            ScriptNavPathStatus2D::Unreachable => "unreachable",
            ScriptNavPathStatus2D::InvalidTilemap => "invalidTilemap",
            ScriptNavPathStatus2D::InvalidStart => "invalidStart",
            ScriptNavPathStatus2D::InvalidGoal => "invalidGoal",
            ScriptNavPathStatus2D::InvalidOptions => "invalidOptions",
            ScriptNavPathStatus2D::BudgetExceeded => "budgetExceeded",
            ScriptNavPathStatus2D::Unavailable => "unavailable",
        };
        obj.set("status", status)?;
        obj.set("cells", result.cells.into_iter().map(Vec::from).collect::<Vec<_>>())?;
        obj.set("waypoints", result.waypoints.into_iter().map(Vec::from).collect::<Vec<_>>())?;
        Ok(obj.into_value())
    }

    fn decode(request: Value<'_>, owner: Option<Entity>) -> rquickjs::Result<Result<ScriptNavPathQuery2D, ScriptNavPathStatus2D>> {
        use ScriptNavPathStatus2D::*;
        let Some(request) = request.into_object() else { return Ok(Err(InvalidOptions)); };
        let target: Value = request.get("tilemap")?;
        if !entity_world_matches(&target)? { return Ok(Err(InvalidTilemap)); }
        let Some(target) = target.as_object() else { return Ok(Err(InvalidTilemap)); };
        let (lo, hi) = (uint(&target.get("lo")?), uint(&target.get("hi")?));
        let Some(tilemap) = lo.zip(hi).and_then(|(lo, hi)| Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32))) else { return Ok(Err(InvalidTilemap)); };
        let Some(start) = pair(request.get("start")?, float)? else { return Ok(Err(InvalidStart)); };
        let Some(goal) = pair(request.get("goal")?, float)? else { return Ok(Err(InvalidGoal)); };
        let Some(options) = request.get::<_, Value>("options")?.into_object() else { return Ok(Err(InvalidOptions)); };
        let Some(min_cell) = pair(options.get("minCell")?, integer)? else { return Ok(Err(InvalidOptions)); };
        let Some(max_cell) = pair(options.get("maxCell")?, integer)? else { return Ok(Err(InvalidOptions)); };
        let radius: Value = options.get("radius")?;
        let Some(radius) = (if radius.is_undefined() { Some(0.0) } else { float(&radius) }) else { return Ok(Err(InvalidOptions)); };
        let mask: Value = options.get("obstacleLayerMask")?;
        let Some(obstacle_layer_mask) = (if mask.is_undefined() { Some(u32::MAX) } else { uint(&mask) }) else { return Ok(Err(InvalidOptions)); };
        let expansions: Value = options.get("maxExpansions")?;
        let Some(max_expansions) = (if expansions.is_undefined() { Some(ScriptNavPathQuery2D::DEFAULT_MAX_EXPANSIONS) } else { uint(&expansions) }) else { return Ok(Err(InvalidOptions)); };
        let exclude_entity = owner.filter(|&entity| entity != tilemap);
        Ok(Ok(ScriptNavPathQuery2D { tilemap, start, goal, min_cell, max_cell, radius, obstacle_layer_mask, max_expansions, exclude_entity }))
    }

    fn pair<T>(value: Value<'_>, read: impl Fn(&Value<'_>) -> Option<T>) -> rquickjs::Result<Option<[T; 2]>> {
        let Some(pair) = value.into_array().filter(|pair| pair.len() == 2) else { return Ok(None); };
        Ok(read(&pair.get(0)?).zip(read(&pair.get(1)?)).map(|(x, y)| [x, y]))
    }

    fn float(value: &Value<'_>) -> Option<f32> {
        let value = value.as_number()? as f32;
        value.is_finite().then_some(value)
    }

    fn integer(value: &Value<'_>) -> Option<i32> {
        let value = value.as_number()?;
        (value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value)).then_some(value as i32)
    }

    fn uint(value: &Value<'_>) -> Option<u32> {
        let value = value.as_number()?;
        (value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value)).then_some(value as u32)
    }
}
