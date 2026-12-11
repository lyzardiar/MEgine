//! Preserve invalid archived link values while keeping all author fields editable.
use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::NavMeshLink3D;
use serde::{Serialize, de::DeserializeOwned};

type LinkBits = (bool, [u32; 3], [u32; 3], bool, u32);

pub(crate) fn bits(link: NavMeshLink3D) -> LinkBits {
    (link.enabled, link.start.map(f32::to_bits), link.end.map(f32::to_bits), link.bidirectional, link.cost_multiplier.to_bits())
}

fn from_bits((enabled, start, end, bidirectional, cost_multiplier): LinkBits) -> NavMeshLink3D {
    NavMeshLink3D { enabled, start: start.map(f32::from_bits), end: end.map(f32::from_bits), bidirectional, cost_multiplier: f32::from_bits(cost_multiplier) }
}

fn read<T: Serialize, B: Serialize>(value: &T, bits: B) -> Result<Value, Error> {
    match Value::new(value) {
        Err(Error::NonFinite) => {
            let mut field = Value::project(value, &bits)?;
            field.historical_bits = Some(ron::to_string(&bits).map_err(|error| Error::InvalidValue(error.to_string()))?);
            Ok(field)
        }
        result => result,
    }
}

fn decode<T: DeserializeOwned, B: DeserializeOwned>(value: &Value, from_bits: impl FnOnce(B) -> T) -> Result<T, Error> {
    let invalid = |error: ron::error::SpannedError| Error::InvalidValue(error.to_string());
    if let Some(bits) = &value.historical_bits { return ron::from_str(bits).map(from_bits).map_err(invalid); }
    ron::from_str(value.as_ron()).map_err(invalid)
}

macro_rules! author_field {
    ($member:ident, $bits:expr, $from_bits:expr) => {
        Field {
            key: concat!("navmesh_link_3d.", stringify!($member)),
            read: |row| row.navmesh_link_3d.map(|link| read(&link.$member, ($bits)(link.$member))).transpose(),
            write: |row, value| {
                let value = decode(required(value)?, $from_bits)?;
                row.navmesh_link_3d.as_mut().ok_or(Error::ComponentMissing)?.$member = value;
                Ok(())
            },
        }
    };
}

pub(super) const COMPONENT: Component = Component {
    whole: Field {
        key: "navmesh_link_3d",
        read: |row| row.navmesh_link_3d.map(|link| read(&link, bits(link))).transpose(),
        write: |row, value| {
            row.navmesh_link_3d = value.map(|value| decode(value, from_bits)).transpose()?;
            Ok(())
        },
    },
    fields: &[
        author_field!(enabled, std::convert::identity, std::convert::identity),
        author_field!(start, |point: [f32; 3]| point.map(f32::to_bits), |point: [u32; 3]| point.map(f32::from_bits)),
        author_field!(end, |point: [f32; 3]| point.map(f32::to_bits), |point: [u32; 3]| point.map(f32::from_bits)),
        author_field!(bidirectional, std::convert::identity, std::convert::identity),
        author_field!(cost_multiplier, f32::to_bits, f32::from_bits),
    ],
    present: |row| row.navmesh_link_3d.is_some(),
    optional: true,
};
