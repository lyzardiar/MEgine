//! Use the same typed field edits for transaction previews and stored Prefab records.
use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::NavAgent3D;

type AgentBits = (bool, u32, [u32; 5], bool);

pub(crate) fn bits(agent: NavAgent3D) -> AgentBits {
    (agent.enabled, agent.agent_type_id, [agent.speed, agent.acceleration, agent.angular_speed_deg, agent.stopping_distance, agent.base_offset].map(f32::to_bits), agent.auto_braking)
}

fn from_bits((enabled, agent_type_id, values, auto_braking): AgentBits) -> NavAgent3D {
    let [speed, acceleration, angular_speed_deg, stopping_distance, base_offset] = values.map(f32::from_bits);
    NavAgent3D { enabled, agent_type_id, speed, acceleration, angular_speed_deg, stopping_distance, auto_braking, base_offset }
}

pub(crate) fn validate(previous: Option<NavAgent3D>, next: Option<NavAgent3D>) -> Result<(), Error> {
    if let Some(key) = next.and_then(|agent| agent.invalid_edit(previous)) { return Err(Error::InvalidValue(key.into())); }
    Ok(())
}

macro_rules! agent_fields {
    ($($member:ident => $encode:path, $decode:path);* $(;)?) => {
        pub(crate) fn edit(agent: &mut Option<NavAgent3D>, key: &str, value: Option<&Value>) -> Result<(), Error> {
            match key {
                "nav_agent_3d" => *agent = value.map(|value| value.decode_archived(from_bits)).transpose()?,
                $(concat!("nav_agent_3d.", stringify!($member)) => {
                    agent.as_mut().ok_or(Error::ComponentMissing)?.$member = required(value)?.decode_archived($decode)?;
                })*
                _ => return Err(Error::UnknownField(key.into())),
            }
            Ok(())
        }

        pub(super) const COMPONENT: Component = Component {
            whole: Field {
                key: "nav_agent_3d",
                read: |row| row.nav_agent_3d.map(|agent| Value::archived(&agent, bits(agent))).transpose(),
                write: |row, value| edit(&mut row.nav_agent_3d, "nav_agent_3d", value),
            },
            fields: &[$(Field {
                key: concat!("nav_agent_3d.", stringify!($member)),
                read: |row| row.nav_agent_3d.map(|agent| Value::archived(&agent.$member, $encode(agent.$member))).transpose(),
                write: |row, value| edit(&mut row.nav_agent_3d, concat!("nav_agent_3d.", stringify!($member)), value),
            },)*],
            present: |row| row.nav_agent_3d.is_some(),
            optional: true,
        };
    };
}

agent_fields! {
    enabled => std::convert::identity, std::convert::identity;
    agent_type_id => std::convert::identity, std::convert::identity;
    speed => f32::to_bits, f32::from_bits;
    acceleration => f32::to_bits, f32::from_bits;
    angular_speed_deg => f32::to_bits, f32::from_bits;
    stopping_distance => f32::to_bits, f32::from_bits;
    auto_braking => std::convert::identity, std::convert::identity;
    base_offset => f32::to_bits, f32::from_bits;
}
