//! External Plugin SDK validation crate living outside `crates/me-*`.
//!
//! Proves that domain-specific extensions register custom reflected ECS components,
//! simulation systems, and custom `me-agent` MCP tools without modifying any engine core crate.

use me_agent::{AgentError, AgentHost, PermissionLevel, ToolProvider, ToolSpec};
use me_app::{App, Plugin, Stage};
use me_base::{
    FieldConstraints, FieldKind, FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid, Vec3,
};
use me_ecs::{bevy_ecs, Component, LocalTransform, Query, WorldTransform};
use serde_json::{json, Value};

#[derive(Component, Clone, Copy, Debug)]
pub struct SampleBeacon {
    pub radius: f32,
    pub pulse_hz: f32,
}

impl Default for SampleBeacon {
    fn default() -> Self {
        Self {
            radius: 10.0,
            pulse_hz: 1.5,
        }
    }
}

impl ReflectedType for SampleBeacon {
    fn type_meta() -> TypeMeta {
        static FIELDS: [FieldMeta; 2] = [
            FieldMeta {
                name: "radius",
                kind: FieldKind::F32,
                offset: 0,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((0.5, 500.0)),
                    step: Some(0.5),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "pulse_hz",
                kind: FieldKind::F32,
                offset: 4,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((0.1, 30.0)),
                    step: Some(0.1),
                    read_only: false,
                },
            },
        ];
        TypeMeta {
            uuid: TypeUuid::from_name("plugin.sample.SampleBeacon"),
            name: "plugin.sample.SampleBeacon",
            version: SchemaVersion(1),
            size: std::mem::size_of::<Self>(),
            align: std::mem::align_of::<Self>(),
            is_pod: true,
            fields: &FIELDS,
        }
    }
}

fn pulse_beacons_system(mut q: Query<(&SampleBeacon, &mut LocalTransform)>) {
    for (beacon, mut tr) in &mut q {
        tr.scale[1] = 1.0 + 0.05 * beacon.pulse_hz.min(4.0);
    }
}

/// First-class external `me_app::Plugin` living outside `crates/me-*`.
pub struct SampleDomainPlugin;

impl Plugin for SampleDomainPlugin {
    fn name(&self) -> &'static str {
        "plugin.sample"
    }

    fn build(&self, app: &mut App) {
        app.register_type::<SampleBeacon>()
            .add_systems(Stage::FixedUpdate, pulse_beacons_system);
    }
}

/// External `me_agent::ToolProvider` injecting domain-specific tools into the MCP server.
pub struct SampleBeaconToolProvider;

impl ToolProvider for SampleBeaconToolProvider {
    fn namespace(&self) -> &str {
        "sample"
    }

    fn specs(&self) -> Vec<ToolSpec> {
        vec![
            ToolSpec {
                name: "sample.beacon_count".into(),
                description: "Count active SampleBeacon entities in the World".into(),
                permission: PermissionLevel::ReadOnly,
            },
            ToolSpec {
                name: "sample.spawn_beacon".into(),
                description: "Spawn a SampleBeacon entity at [x, y, z]".into(),
                permission: PermissionLevel::SceneMutate,
            },
        ]
    }

    fn invoke(
        &self,
        tool_name: &str,
        params: Value,
        host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError> {
        match tool_name {
            "sample.beacon_count" => {
                let mut q = host.app.world.query::<&SampleBeacon>();
                let count = q.iter(&host.app.world).count();
                Ok(json!({ "beacon_count": count }))
            }
            "sample.spawn_beacon" => {
                let pos = params
                    .get("position")
                    .and_then(|v| v.as_array())
                    .filter(|a| a.len() == 3)
                    .map(|a| {
                        Vec3::new(
                            a[0].as_f64().unwrap_or(0.0) as f32,
                            a[1].as_f64().unwrap_or(0.0) as f32,
                            a[2].as_f64().unwrap_or(0.0) as f32,
                        )
                    })
                    .unwrap_or(Vec3::ZERO);
                let e = host
                    .app
                    .world
                    .spawn((
                        LocalTransform::from_translation(pos),
                        WorldTransform::IDENTITY,
                        SampleBeacon::default(),
                    ))
                    .id();
                Ok(json!({ "entity_bits": e.to_bits(), "position": [pos.x, pos.y, pos.z] }))
            }
            other => Err(AgentError::UnknownTool(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_agent::{AgentKernel, AgentSandboxConfig};
    use me_app::CorePlugin;

    #[test]
    fn external_plugin_registers_type_system_and_mcp_tools_with_zero_core_coupling() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(SampleDomainPlugin);
        assert!(app.has_plugin("plugin.sample"));

        let mut kernel = AgentKernel::new(AgentSandboxConfig::default());
        kernel.register_provider(Box::new(SampleBeaconToolProvider));

        // Verify schema.list sees the external plugin's reflected component
        let schema_resp = {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            kernel.dispatch("schema.list", json!({}), &mut host).unwrap()
        };
        let types = schema_resp["types"].as_array().unwrap();
        assert!(
            types
                .iter()
                .any(|t| t["name"].as_str() == Some("plugin.sample.SampleBeacon"))
        );

        // Spawn via external MCP tool, tick app, and query count
        {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            kernel
                .dispatch(
                    "sample.spawn_beacon",
                    json!({"position": [1.0, 2.0, 3.0]}),
                    &mut host,
                )
                .unwrap();
        }
        app.tick(1.0 / 60.0);
        let count_resp = {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            kernel
                .dispatch("sample.beacon_count", json!({}), &mut host)
                .unwrap()
        };
        assert_eq!(count_resp["beacon_count"].as_u64(), Some(1));
    }
}
