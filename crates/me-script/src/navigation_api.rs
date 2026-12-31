use me_nav::{AgentState, NavLinkDirection3D, NavLinkEdge3D, NavMesh3D, NavPathResult3D, NavPathStatus3D, NavQueryOptions3D};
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
}

#[derive(Default)]
pub(crate) struct NavMeshSnapshot(pub Option<Arc<NavMesh3D>>, pub Arc<[NavLinkEdge3D]>);

#[cfg(not(target_arch = "wasm32"))]
impl PartialEq for NavMeshSnapshot {
    fn eq(&self, other: &Self) -> bool {
        let same_mesh = match (self.0.as_ref(), other.0.as_ref()) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        same_mesh && (Arc::ptr_eq(&self.1, &other.1) || self.1 == other.1)
    }
}

impl NavMeshSnapshot {
    fn find(&self, start: [f32; 3], goal: [f32; 3], options: NavQueryOptions3D) -> NavPathResult3D {
        self.0.as_ref().map_or_else(|| NavPathResult3D { status: NavPathStatus3D::NavMeshUnavailable, waypoints: Vec::new(),
            start_poly: None, end_poly: None, link_spans: Vec::new() }, |mesh| mesh.find_path_with_links(start.into(), goal.into(), options, &self.1))
    }
}

fn direction_name(direction: NavLinkDirection3D) -> &'static str {
    match direction { NavLinkDirection3D::StartToEnd => "StartToEnd", NavLinkDirection3D::EndToStart => "EndToStart" }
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

pub(crate) fn handles(op: &str) -> bool { matches!(op, "findPath3D" | "getAgentStatus" | "setDestination" | "stopAgent" | "setNavObstacleCarving") }
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write(op: &str) -> bool { matches!(op, "setDestination" | "stopAgent" | "setNavObstacleCarving") }

#[cfg(not(target_arch = "wasm32"))]
pub(super) mod native {
    use super::*;
    use crate::{ScriptRuntimeCommand, host_api::{Invocation, StagedOp, array, finite_vector, parse_target}};
    use rquickjs::{Array, Ctx, Exception, Object, Value};

    fn options<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<NavQueryOptions3D> {
        let mut options = NavQueryOptions3D::default();
        if value.is_undefined() { return Ok(options); }
        let object = value.into_object().filter(|obj| !obj.as_value().is_array()).ok_or_else(|| Exception::throw_type(ctx, "expected navigation query options"))?;
        let extents: Value = object.get("queryExtents")?;
        if !extents.is_undefined() {
            options.query_extents = finite_vector(ctx, extents, "expected three finite query extents")?;
            if options.query_extents.iter().any(|value| *value < 0.0) { return Err(Exception::throw_range(ctx, "query extents must be nonnegative")); }
        }
        let partial: Value = object.get("allowPartial")?;
        if !partial.is_undefined() {
            options.allow_partial = partial.as_bool().ok_or_else(|| Exception::throw_type(ctx, "allowPartial must be boolean"))?;
        }
        Ok(options)
    }

    fn status_value<'js>(ctx: &Ctx<'js>, status: ScriptAgentStatus3D) -> rquickjs::Result<Value<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("enabled", status.enabled)?;
        object.set("state", state_name(status.state))?;
        object.set("pathStatus", status.path_status.map(status_name).map_or_else(|| Ok(Value::new_null(ctx.clone())), |name| rquickjs::IntoJs::into_js(name, ctx))?)?;
        object.set("hasPath", status.has_path)?;
        object.set("velocity", array(ctx, status.velocity)?)?;
        object.set("speed", status.speed)?;
        object.set("remainingDistance", status.remaining_distance)?;
        object.set("destination", status.destination.map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| array(ctx, value).map(Array::into_value))?)?;
        object.set("waypointCount", status.waypoint_count)?;
        object.set("currentWaypointIndex", status.current_waypoint_index)?;
        Ok(object.into_value())
    }

    pub(crate) fn dispatch<'js>(ctx: &Ctx<'js>, current: &std::cell::RefCell<Option<Invocation>>, token: u32, op: &str,
        [a, b, extra]: [Value<'js>; 3]) -> rquickjs::Result<Value<'js>> {
        let (default, snapshot) = {
            let invocation = current.borrow();
            let invocation = invocation.as_ref().filter(|invocation| token == 0 || token == invocation.token)
                .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?;
            (invocation.entity, invocation.snapshot.clone())
        };
        if op == "findPath3D" {
            let start = finite_vector(ctx, a, "expected a finite start vector")?;
            let goal = finite_vector(ctx, b, "expected a finite goal vector")?;
            let result = snapshot.nav_mesh.find(start, goal, options(ctx, extra)?);
            let points = Array::new(ctx.clone())?;
            for (index, point) in result.waypoints.into_iter().enumerate() { points.set(index, array(ctx, point.to_array())?)?; }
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
            return target?.and_then(|target| snapshot.entities.get(&target)?.nav_agent).map_or_else(|| Ok(Value::new_null(ctx.clone())), |status| status_value(ctx, status));
        }
        // Decode JS values before borrowing the invocation. Accessors may call the host again.
        let parsed = (|| {
            let target = target?;
            let command = if op == "setDestination" {
                ScriptRuntimeCommand::SetAgentDestination3D { goal: finite_vector(ctx, b, "expected a finite goal vector")?, options: options(ctx, extra)? }
            } else if op == "setNavObstacleCarving" {
                ScriptRuntimeCommand::SetNavObstacleCarving(b.as_bool().ok_or_else(|| Exception::throw_type(ctx, "carving must be boolean"))?)
            } else { ScriptRuntimeCommand::StopAgent3D };
            Ok::<_, rquickjs::Error>(target.map(|entity| StagedOp::Runtime(entity, command)))
        })();
        let mut invocation = current.borrow_mut();
        let invocation = invocation.as_mut().expect("active navigation callback");
        let staged = parsed.inspect_err(|_| { invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}")); })?;
        if let Some(staged) = staged { invocation.ops.push(staged); }
        Ok(Value::new_undefined(ctx.clone()))
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web {
    use super::*;
    use crate::{ScriptRuntimeCommand, host_api::{Invocation, NavigationSnapshot, StagedOp}, web_value::*};
    use js_sys::Array;
    use me_ecs::Entity;
    use wasm_bindgen::JsValue;

    fn options(value: &JsValue) -> JsResult<NavQueryOptions3D> {
        let mut options = NavQueryOptions3D::default();
        if value.is_undefined() { return Ok(options); }
        if value.is_null() || !value.is_object() || Array::is_array(value) { return Err(type_error("expected navigation query options")); }
        let extents = get(value, "queryExtents")?;
        if !extents.is_undefined() {
            options.query_extents = vector(&extents)?;
            if options.query_extents.iter().any(|value| *value < 0.0) { return Err(range_error("query extents must be nonnegative")); }
        }
        let partial = get(value, "allowPartial")?;
        if !partial.is_undefined() { options.allow_partial = boolean(&partial)?; }
        Ok(options)
    }

    pub(crate) fn dispatch(current: &std::cell::RefCell<Option<Invocation>>, snapshot: &NavigationSnapshot, default: Option<Entity>,
        op: &str, [a, b, extra]: [&JsValue; 3]) -> JsResult<JsValue> {
        if op == "findPath3D" {
            let result = snapshot.nav_mesh.find(vector(a)?, vector(b)?, options(extra)?);
            let points = result.waypoints.into_iter().map(|point| array(point.to_array())).collect::<Array>();
            let path = object([("status", status_name(result.status).into()), ("waypoints", points.into())])?;
            if !result.link_spans.is_empty() {
                let spans = Array::new();
                for span in result.link_spans {
                    spans.push(&object([("linkId", span.link_id.to_string().into()), ("direction", direction_name(span.direction).into()),
                        ("entryIndex", (span.entry_index as u32).into()), ("exitIndex", (span.exit_index as u32).into())])?);
                }
                set(&path, "linkSpans", spans)?;
            }
            return Ok(path);
        }
        let target = parse_entity(a, default);
        if op == "getAgentStatus" {
            let Some(agent) = target?.and_then(|entity| snapshot.entities.get(&entity)?.nav_agent) else { return Ok(JsValue::NULL); };
            return object([
                ("enabled", agent.enabled.into()), ("state", state_name(agent.state).into()),
                ("pathStatus", agent.path_status.map_or(JsValue::NULL, |status| status_name(status).into())), ("hasPath", agent.has_path.into()),
                ("velocity", array(agent.velocity)), ("speed", agent.speed.into()), ("remainingDistance", agent.remaining_distance.into()),
                ("destination", agent.destination.map_or(JsValue::NULL, array)), ("waypointCount", agent.waypoint_count.into()),
                ("currentWaypointIndex", agent.current_waypoint_index.into()),
            ]);
        }
        let parsed = (|| {
            let target = target?;
            let command = if op == "setDestination" {
                ScriptRuntimeCommand::SetAgentDestination3D { goal: vector(b)?, options: options(extra)? }
            } else if op == "setNavObstacleCarving" {
                ScriptRuntimeCommand::SetNavObstacleCarving(boolean(b)?)
            } else { ScriptRuntimeCommand::StopAgent3D };
            Ok::<_, JsValue>(target.map(|entity| StagedOp::Runtime(entity, command)))
        })();
        let mut invocation = current.borrow_mut();
        let invocation = invocation.as_mut().expect("active navigation callback");
        let staged = parsed.inspect_err(|_| { invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}")); })?;
        if let Some(staged) = staged { invocation.ops.push(staged); }
        Ok(JsValue::UNDEFINED)
    }
}
