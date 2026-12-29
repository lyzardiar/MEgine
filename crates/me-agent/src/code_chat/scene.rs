//! Model function names are mapped to a finite subset of the local MCP tool registry.
//! The model cannot submit arbitrary transactions, select providers or supply a permission level.
use crate::PlannedToolStep;
use serde::Deserialize;
use serde_json::{Value, json};

pub struct SceneProposal(pub(crate) PlannedToolStep);

pub(super) fn tools() -> Value {
    let function = |name, description, properties: Value, required: &[&str]| json!({
        "type":"function", "function":{ "name":name, "description":description,
            "parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false} }
    });
    let name = json!({"type":"string", "maxLength":48});
    let position = json!({"type":"array","items":{"type":"number","minimum":-100000,"maximum":100000},"minItems":3,"maxItems":3});
    json!([
        function("world_query", "List scene entities, optionally filtering by a name fragment", json!({"nameContains":name}), &[]),
        function("schema_list", "List registered component types", json!({}), &[]),
        function("schema_describe", "Inspect a component by type name", json!({"name":name}), &["name"]),
        function("profile_snapshot", "Show current frame, draw count and undo depth", json!({}), &[]),
        function("spawn_primitive", "Propose an undoable primitive at world-space [x,y,z]", json!({
            "shape":{"type":"string","enum":["cube","sphere"]}, "name":name, "position":position
        }), &["shape","name","position"])
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spawn { name: String, position: [f32; 3], shape: String }

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 48 && name.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c))
}

pub(super) fn parse(calls: &Value) -> Result<SceneProposal, String> {
    const INVALID: &str = "The model returned an unsupported or invalid scene action.";
    let [call] = calls.as_array().ok_or(INVALID)?.as_slice() else { return Err("Request one scene action at a time.".into()); };
    let function = &call["function"];
    if call["type"] != "function" { return Err(INVALID.into()); }
    let text = function["arguments"].as_str().filter(|s| s.len() <= 1024).ok_or(INVALID)?;
    let args: Value = serde_json::from_str(text).map_err(|_| INVALID)?;
    let fields = args.as_object().ok_or(INVALID)?;
    let (tool, thought, arguments) = match function["name"].as_str().ok_or(INVALID)? {
        "schema_list" if fields.is_empty() => ("schema.list", "List component types".into(), args),
        "profile_snapshot" if fields.is_empty() => ("profile.snapshot", "Collect frame statistics".into(), args),
        "world_query" if fields.is_empty() || (fields.len() == 1 && args["nameContains"].as_str().is_some_and(valid_name)) =>
            ("world.query", format!("Inspect entities {args}"), args),
        "schema_describe" if fields.len() == 1 && args["name"].as_str().is_some_and(valid_name) =>
            ("schema.describe", format!("Inspect {}", args["name"]), args),
        "spawn_primitive" => {
            let Spawn { name, position, shape } = serde_json::from_str(text).map_err(|_| INVALID)?;
            let mesh = match shape.as_str() { "cube" => 0, "sphere" => 1, _ => return Err(INVALID.into()) };
            if !valid_name(&name) || !position.iter().all(|v| v.abs() <= 100_000.0) { return Err(INVALID.into()); }
            ("tx.apply", format!("Create {shape} {name} at {position:?}"), json!({
                "label":"Copilot spawn", "ops":[{"Spawn":{
                    "name":name,"tag":"AgentProp","translation":position,"rotation":[0,0,0,1],"scale":[1,1,1],
                    "mesh":[mesh,[0.88,0.68,0.28,1.0],0.25,0.35,0],"point_light":null
                }}]
            }))
        }
        _ => return Err(INVALID.into()),
    };
    Ok(SceneProposal(PlannedToolStep { thought, tool_name: tool.into(), arguments }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposals_cannot_request_other_mcp_methods_or_extra_operations() {
        for (name, arguments) in [
            ("tx.apply", json!({"ops":[]})), ("play.step", json!({})), ("world_query", json!({"path":"x"})),
            ("spawn_primitive", json!({"shape":"cube","name":"ok","position":[0,0,0],"ops":[]})),
            ("spawn_primitive", json!({"shape":"cube","name":"ok","position":[0,1e100,0]})),
            ("spawn_primitive", json!({"shape":"cube","name":"bad\nname","position":[0,0,0]})),
        ] {
            let call = json!({"type":"function","function":{"name":name,"arguments":arguments.to_string()}});
            assert!(parse(&json!([call])).is_err());
        }
        let call = json!({"type":"function","function":{"name":"world_query","arguments":"{}"}});
        assert!(parse(&json!([call,call])).is_err());
        assert_eq!(parse(&json!([call])).unwrap().0.tool_name, "world.query");
    }
}
