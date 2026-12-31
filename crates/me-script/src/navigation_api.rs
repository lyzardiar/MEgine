use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_nav::{
    AgentState, NavAvoidanceSettings3D, NavLinkDirection3D, NavLinkEdge3D, NavMesh3D,
    NavPathResult3D, NavPathStatus3D, NavQueryOptions3D,
};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptAgentStatus3D {
    pub enabled: bool,
    pub state: AgentState,
    pub path_status: Option<NavPathStatus3D>,
    pub has_path: bool,
    pub velocity: [f32; 3],
    pub speed: f32,
    pub remaining_distance: f32,
    pub destination: Option<[f32; 3]>,
    pub waypoint_count: u32,
    pub current_waypoint_index: u32,
    pub avoidance: NavAvoidanceSettings3D,
    pub agent_type_id: u32,
}

#[derive(Default)]
pub(crate) struct NavMeshSnapshot {
    pub meshes: BTreeMap<u32, Arc<NavMesh3D>>,
    pub links: BTreeMap<u32, Arc<[NavLinkEdge3D]>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PartialEq for NavMeshSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.meshes.len() == other.meshes.len()
            && self
                .meshes
                .iter()
                .zip(other.meshes.iter())
                .all(|((ka, ma), (kb, mb))| ka == kb && Arc::ptr_eq(ma, mb))
            && self.links.len() == other.links.len()
            && self
                .links
                .iter()
                .zip(other.links.iter())
                .all(|((ka, la), (kb, lb))| ka == kb && (Arc::ptr_eq(la, lb) || la == lb))
    }
}

impl NavMeshSnapshot {
    #[allow(dead_code)]
    pub(crate) fn from_single(mesh: Option<Arc<NavMesh3D>>, links: Arc<[NavLinkEdge3D]>) -> Self {
        let mut snapshot = Self::default();
        if let Some(mesh) = mesh {
            snapshot.meshes.insert(DEFAULT_NAV_AGENT_TYPE_ID, mesh);
        }
        if !links.is_empty() {
            snapshot.links.insert(DEFAULT_NAV_AGENT_TYPE_ID, links);
        }
        snapshot
    }

    pub(crate) fn find(
        &self,
        agent_type_id: u32,
        start: [f32; 3],
        goal: [f32; 3],
        options: NavQueryOptions3D,
    ) -> NavPathResult3D {
        let links = self.links.get(&agent_type_id).map_or(&[][..], Arc::as_ref);
        self.meshes.get(&agent_type_id).map_or_else(
            || NavPathResult3D {
                status: NavPathStatus3D::NavMeshUnavailable,
                waypoints: Vec::new(),
                start_poly: None,
                end_poly: None,
                link_spans: Vec::new(),
            },
            |mesh| mesh.find_path_with_links(start.into(), goal.into(), options, links),
        )
    }
}

fn parse_agent_type_id(value: Option<f64>) -> Result<u32, &'static str> {
    let Some(value) = value else {
        return Ok(DEFAULT_NAV_AGENT_TYPE_ID);
    };
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > f64::from(u32::MAX) {
        return Err("agentTypeId must be a non-negative 32-bit integer");
    }
    Ok(value as u32)
}

fn direction_name(direction: NavLinkDirection3D) -> &'static str {
    match direction {
        NavLinkDirection3D::StartToEnd => "StartToEnd",
        NavLinkDirection3D::EndToStart => "EndToStart",
    }
}

fn status_name(status: NavPathStatus3D) -> &'static str {
    match status {
        NavPathStatus3D::Complete => "Complete",
        NavPathStatus3D::Partial => "Partial",
        NavPathStatus3D::Unreachable => "Unreachable",
        NavPathStatus3D::InvalidStart => "InvalidStart",
        NavPathStatus3D::InvalidTarget => "InvalidTarget",
        NavPathStatus3D::NavMeshUnavailable => "NavMeshUnavailable",
    }
}

fn state_name(state: AgentState) -> &'static str {
    match state {
        AgentState::Stopped => "Stopped",
        AgentState::Moving => "Moving",
        AgentState::Arrived => "Arrived",
    }
}

fn avoidance_settings(
    priority: Option<f64>,
    prediction_time: Option<f64>,
    neighbor_limit: Option<f64>,
) -> Result<NavAvoidanceSettings3D, &'static str> {
    let mut settings = NavAvoidanceSettings3D::default();
    if let Some(value) = priority {
        if value.fract() != 0.0 || !(0.0..=f64::from(NavAvoidanceSettings3D::MAX_PRIORITY)).contains(&value) {
            return Err("priority must be an integer from 0 to 100");
        }
        settings.priority = value as u8;
    }
    if let Some(value) = prediction_time {
        if !(0.1..=10.0).contains(&value) {
            return Err("predictionTime must be from 0.1 to 10 seconds");
        }
        settings.prediction_time = value as f32;
    }
    if let Some(value) = neighbor_limit {
        let limits = NavAvoidanceSettings3D::NEIGHBOR_LIMIT;
        if value.fract() != 0.0 || !(f64::from(*limits.start())..=f64::from(*limits.end())).contains(&value) {
            return Err("neighborLimit must be an integer from 1 to 256 or null");
        }
        settings.neighbor_limit = Some(value as u16);
    }
    Ok(settings)
}

pub(crate) fn handles(op: &str) -> bool {
    matches!(
        op,
        "findPath3D" | "getAgentStatus" | "setDestination" | "stopAgent" | "setNavObstacleCarving" | "setAgentAvoidance"
    ) || (cfg!(not(target_arch = "wasm32"))
        && matches!(op, "getAgentAreaMask" | "getAgentAreaCost" | "setAgentAreaMask" | "setAgentAreaCost"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "setDestination" | "stopAgent" | "setNavObstacleCarving" | "setAgentAvoidance" | "setAgentAreaMask" | "setAgentAreaCost"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) mod native {
    use super::*;
    use crate::{
        ScriptRuntimeCommand,
        host_api::{Invocation, StagedOp, array, finite_vector, parse_target},
    };
    use rquickjs::{Array, Ctx, Exception, IntoJs, Object, Value};

    fn area_id<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<u8> {
        let value = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a numeric navigation area ID"))?;
        if value.fract() != 0.0 || !(0.0..me_nav::NAV_AREA_COUNT_3D as f64).contains(&value) {
            return Err(Exception::throw_range(ctx, "navigation area ID must be an integer from 0 to 31"));
        }
        Ok(value as u8)
    }

    fn area_cost<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<f32> {
        let cost = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a numeric navigation area cost"))? as f32;
        if !cost.is_finite() || cost <= 0.0 {
            return Err(Exception::throw_range(ctx, "navigation area cost must be a positive finite float"));
        }
        Ok(cost)
    }

    fn options_with_agent_type<'js>(
        ctx: &Ctx<'js>,
        value: Value<'js>,
        read_agent_type: bool,
    ) -> rquickjs::Result<(NavQueryOptions3D, u32)> {
        let mut options = NavQueryOptions3D::default();
        let mut agent_type_id = DEFAULT_NAV_AGENT_TYPE_ID;
        if value.is_undefined() {
            return Ok((options, agent_type_id));
        }
        let object = value
            .into_object()
            .filter(|obj| !obj.as_value().is_array())
            .ok_or_else(|| Exception::throw_type(ctx, "expected navigation query options"))?;
        let extents: Value = object.get("queryExtents")?;
        if !extents.is_undefined() {
            options.query_extents = finite_vector(ctx, extents, "expected three finite query extents")?;
            if options.query_extents.iter().any(|value| *value < 0.0) {
                return Err(Exception::throw_range(ctx, "query extents must be nonnegative"));
            }
        }
        let partial: Value = object.get("allowPartial")?;
        if !partial.is_undefined() {
            options.allow_partial = partial.as_bool().ok_or_else(|| Exception::throw_type(ctx, "allowPartial must be boolean"))?;
        }
        if read_agent_type {
            let raw_id: Value = object.get("agentTypeId")?;
            if !raw_id.is_undefined() {
                let number = raw_id
                    .as_number()
                    .ok_or_else(|| Exception::throw_type(ctx, "agentTypeId must be a number"))?;
                agent_type_id = parse_agent_type_id(Some(number))
                    .map_err(|message| Exception::throw_range(ctx, message))?;
            }
        }
        Ok((options, agent_type_id))
    }

    fn options<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<NavQueryOptions3D> {
        options_with_agent_type(ctx, value, false).map(|(options, _)| options)
    }

    fn avoidance<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<NavAvoidanceSettings3D> {
        let object = value
            .into_object()
            .filter(|obj| !obj.as_value().is_array())
            .ok_or_else(|| Exception::throw_type(ctx, "expected agent avoidance settings"))?;
        let number = |key, nullable| {
            let value: Value = object.get(key)?;
            if value.is_undefined() || (nullable && value.is_null()) {
                return Ok(None);
            }
            value.as_number().map(Some).ok_or_else(|| Exception::throw_type(ctx, "expected a numeric avoidance setting"))
        };
        avoidance_settings(number("priority", false)?, number("predictionTime", false)?, number("neighborLimit", true)?)
            .map_err(|message| Exception::throw_range(ctx, message))
    }

    fn status_value<'js>(ctx: &Ctx<'js>, status: ScriptAgentStatus3D) -> rquickjs::Result<Value<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("enabled", status.enabled)?;
        object.set("state", state_name(status.state))?;
        object.set(
            "pathStatus",
            status
                .path_status
                .map(status_name)
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |name| rquickjs::IntoJs::into_js(name, ctx))?,
        )?;
        object.set("hasPath", status.has_path)?;
        object.set("velocity", array(ctx, status.velocity)?)?;
        object.set("speed", status.speed)?;
        object.set("remainingDistance", status.remaining_distance)?;
        object.set(
            "destination",
            status
                .destination
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| array(ctx, value).map(Array::into_value))?,
        )?;
        object.set("waypointCount", status.waypoint_count)?;
        object.set("currentWaypointIndex", status.current_waypoint_index)?;
        object.set("agentTypeId", status.agent_type_id)?;
        let avoidance = Object::new(ctx.clone())?;
        avoidance.set("priority", status.avoidance.priority)?;
        avoidance.set("predictionTime", status.avoidance.prediction_time)?;
        avoidance.set(
            "neighborLimit",
            status
                .avoidance
                .neighbor_limit
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |limit| rquickjs::IntoJs::into_js(limit, ctx))?,
        )?;
        object.set("avoidance", avoidance)?;
        Ok(object.into_value())
    }

    pub(crate) fn dispatch<'js>(
        ctx: &Ctx<'js>,
        current: &std::cell::RefCell<Option<Invocation>>,
        token: u32,
        op: &str,
        [a, b, extra]: [Value<'js>; 3],
    ) -> rquickjs::Result<Value<'js>> {
        let (default, snapshot) = {
            let invocation = current.borrow();
            let invocation = invocation
                .as_ref()
                .filter(|invocation| token == 0 || token == invocation.token)
                .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?;
            (invocation.entity, invocation.snapshot.clone())
        };
        if op == "findPath3D" {
            let start = finite_vector(ctx, a, "expected a finite start vector")?;
            let goal = finite_vector(ctx, b, "expected a finite goal vector")?;
            let (query_options, agent_type_id) = options_with_agent_type(ctx, extra, true)?;
            let result = snapshot.nav_mesh.find(agent_type_id, start, goal, query_options);
            let points = Array::new(ctx.clone())?;
            for (index, point) in result.waypoints.into_iter().enumerate() {
                points.set(index, array(ctx, point.to_array())?)?;
            }
            let object = Object::new(ctx.clone())?;
            object.set("status", status_name(result.status))?;
            object.set("waypoints", points)?;
            if !result.link_spans.is_empty() {
                let spans = Array::new(ctx.clone())?;
                for (index, span) in result.link_spans.into_iter().enumerate() {
                    let item = Object::new(ctx.clone())?;
                    item.set("linkId", span.link_id.to_string())?;
                    item.set("direction", direction_name(span.direction))?;
                    item.set("entryIndex", span.entry_index as u32)?;
                    item.set("exitIndex", span.exit_index as u32)?;
                    spans.set(index, item)?;
                }
                object.set("linkSpans", spans)?;
            }
            return Ok(object.into_value());
        }
        let target = parse_target(ctx, a, default);
        if op == "getAgentStatus" {
            return target?
                .and_then(|target| snapshot.entities.get(&target)?.nav_agent)
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |status| status_value(ctx, status));
        }
        if matches!(op, "getAgentAreaMask" | "getAgentAreaCost") {
            let filter = target?.and_then(|target| snapshot.entities.get(&target)?.nav_agent_area_filter.as_deref());
            if op == "getAgentAreaMask" {
                return filter.map_or_else(|| Ok(Value::new_null(ctx.clone())), |filter| f64::from(filter.area_mask()).into_js(ctx));
            }
            let area = area_id(ctx, b)?;
            return filter
                .and_then(|filter| filter.area_cost(area))
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |cost| cost.into_js(ctx));
        }
        // Decode JS values before borrowing the invocation. Accessors may call the host again.
        let parsed = (|| {
            let target = target?;
            let command = if op == "setDestination" {
                ScriptRuntimeCommand::SetAgentDestination3D {
                    goal: finite_vector(ctx, b, "expected a finite goal vector")?,
                    options: options(ctx, extra)?,
                }
            } else if op == "setNavObstacleCarving" {
                ScriptRuntimeCommand::SetNavObstacleCarving(b.as_bool().ok_or_else(|| Exception::throw_type(ctx, "carving must be boolean"))?)
            } else if op == "setAgentAvoidance" {
                ScriptRuntimeCommand::SetAgentAvoidance3D(avoidance(ctx, b)?)
            } else if op == "setAgentAreaMask" {
                ScriptRuntimeCommand::SetAgentAreaMask3D(crate::physics_3d::unsigned_mask(ctx, b)?)
            } else if op == "setAgentAreaCost" {
                ScriptRuntimeCommand::SetAgentAreaCost3D { area: area_id(ctx, b)?, cost: area_cost(ctx, extra)? }
            } else {
                ScriptRuntimeCommand::StopAgent3D
            };
            Ok::<_, rquickjs::Error>(target.map(|entity| StagedOp::Runtime(entity, command)))
        })();
        let mut invocation = current.borrow_mut();
        let invocation = invocation.as_mut().expect("active navigation callback");
        let staged = parsed.inspect_err(|_| {
            invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}"));
        })?;
        if let Some(staged) = staged {
            invocation.ops.push(staged);
        }
        Ok(Value::new_undefined(ctx.clone()))
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web {
    use super::*;
    use crate::{
        ScriptRuntimeCommand,
        host_api::{Invocation, NavigationSnapshot, StagedOp},
        web_value::*,
    };
    use js_sys::Array;
    use me_ecs::Entity;
    use wasm_bindgen::JsValue;

    fn options_with_agent_type(value: &JsValue, read_agent_type: bool) -> JsResult<(NavQueryOptions3D, u32)> {
        let mut options = NavQueryOptions3D::default();
        let mut agent_type_id = DEFAULT_NAV_AGENT_TYPE_ID;
        if value.is_undefined() {
            return Ok((options, agent_type_id));
        }
        if value.is_null() || !value.is_object() || Array::is_array(value) {
            return Err(type_error("expected navigation query options"));
        }
        let extents = get(value, "queryExtents")?;
        if !extents.is_undefined() {
            options.query_extents = vector(&extents)?;
            if options.query_extents.iter().any(|value| *value < 0.0) {
                return Err(range_error("query extents must be nonnegative"));
            }
        }
        let partial = get(value, "allowPartial")?;
        if !partial.is_undefined() {
            options.allow_partial = boolean(&partial)?;
        }
        if read_agent_type {
            let raw_id = get(value, "agentTypeId")?;
            if !raw_id.is_undefined() {
                let number = raw_id.as_f64().ok_or_else(|| type_error("agentTypeId must be a number"))?;
                agent_type_id = parse_agent_type_id(Some(number)).map_err(range_error)?;
            }
        }
        Ok((options, agent_type_id))
    }

    fn options(value: &JsValue) -> JsResult<NavQueryOptions3D> {
        options_with_agent_type(value, false).map(|(options, _)| options)
    }

    fn avoidance(value: &JsValue) -> JsResult<NavAvoidanceSettings3D> {
        if value.is_null() || !value.is_object() || Array::is_array(value) {
            return Err(type_error("expected agent avoidance settings"));
        }
        let field = |key, nullable| {
            let value = get(value, key)?;
            if value.is_undefined() || (nullable && value.is_null()) {
                return Ok(None);
            }
            value.as_f64().map(Some).ok_or_else(|| type_error("expected a numeric avoidance setting"))
        };
        avoidance_settings(field("priority", false)?, field("predictionTime", false)?, field("neighborLimit", true)?).map_err(range_error)
    }

    pub(crate) fn dispatch(
        current: &std::cell::RefCell<Option<Invocation>>,
        snapshot: &NavigationSnapshot,
        default: Option<Entity>,
        op: &str,
        [a, b, extra]: [&JsValue; 3],
    ) -> JsResult<JsValue> {
        if op == "findPath3D" {
            let (query_options, agent_type_id) = options_with_agent_type(extra, true)?;
            let result = snapshot.nav_mesh.find(agent_type_id, vector(a)?, vector(b)?, query_options);
            let points = result.waypoints.into_iter().map(|point| array(point.to_array())).collect::<Array>();
            let path = object([("status", status_name(result.status).into()), ("waypoints", points.into())])?;
            if !result.link_spans.is_empty() {
                let spans = Array::new();
                for span in result.link_spans {
                    spans.push(&object([
                        ("linkId", span.link_id.to_string().into()),
                        ("direction", direction_name(span.direction).into()),
                        ("entryIndex", (span.entry_index as u32).into()),
                        ("exitIndex", (span.exit_index as u32).into()),
                    ])?);
                }
                set(&path, "linkSpans", spans)?;
            }
            return Ok(path);
        }
        let target = parse_entity(a, default);
        if op == "getAgentStatus" {
            let Some(agent) = target?.and_then(|entity| snapshot.entities.get(&entity)?.nav_agent) else {
                return Ok(JsValue::NULL);
            };
            return object([
                ("enabled", agent.enabled.into()),
                ("state", state_name(agent.state).into()),
                ("pathStatus", agent.path_status.map_or(JsValue::NULL, |status| status_name(status).into())),
                ("hasPath", agent.has_path.into()),
                ("velocity", array(agent.velocity)),
                ("speed", agent.speed.into()),
                ("remainingDistance", agent.remaining_distance.into()),
                ("destination", agent.destination.map_or(JsValue::NULL, array)),
                ("waypointCount", agent.waypoint_count.into()),
                ("currentWaypointIndex", agent.current_waypoint_index.into()),
                ("agentTypeId", agent.agent_type_id.into()),
                (
                    "avoidance",
                    object([
                        ("priority", agent.avoidance.priority.into()),
                        ("predictionTime", agent.avoidance.prediction_time.into()),
                        ("neighborLimit", agent.avoidance.neighbor_limit.map_or(JsValue::NULL, JsValue::from)),
                    ])?,
                ),
            ]);
        }
        let parsed = (|| {
            let target = target?;
            let command = if op == "setDestination" {
                ScriptRuntimeCommand::SetAgentDestination3D { goal: vector(b)?, options: options(extra)? }
            } else if op == "setNavObstacleCarving" {
                ScriptRuntimeCommand::SetNavObstacleCarving(boolean(b)?)
            } else if op == "setAgentAvoidance" {
                ScriptRuntimeCommand::SetAgentAvoidance3D(avoidance(b)?)
            } else {
                ScriptRuntimeCommand::StopAgent3D
            };
            Ok::<_, JsValue>(target.map(|entity| StagedOp::Runtime(entity, command)))
        })();
        let mut invocation = current.borrow_mut();
        let invocation = invocation.as_mut().expect("active navigation callback");
        let staged = parsed.inspect_err(|_| {
            invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}"));
        })?;
        if let Some(staged) = staged {
            invocation.ops.push(staged);
        }
        Ok(JsValue::UNDEFINED)
    }
}

#[cfg(test)]
#[path = "navigation_api_tests.rs"]
mod tests;
