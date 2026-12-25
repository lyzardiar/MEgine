use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::{EntityRecord, format::one_way};
use me_physics::OneWayPlatform2D;
use me_render::{Light2D, Light2DKind, SortingLayerMask2D};

type PlatformBits = (bool, [u32; 2], u32, u32);

fn platform_bits(value: OneWayPlatform2D) -> PlatformBits {
    (value.enabled, value.local_up.map(f32::to_bits), value.surface_arc_deg.to_bits(), value.max_penetration.to_bits())
}

fn platform_from_bits((enabled, local_up, arc, penetration): PlatformBits) -> OneWayPlatform2D {
    OneWayPlatform2D { enabled, local_up: local_up.map(f32::from_bits), surface_arc_deg: f32::from_bits(arc), max_penetration: f32::from_bits(penetration) }
}

pub(crate) fn same_platform(a: &EntityRecord, b: &EntityRecord) -> bool {
    same_platform_value(one_way::authoring_value(a), one_way::authoring_value(b))
}

pub(crate) fn same_platform_value(a: Option<OneWayPlatform2D>, b: Option<OneWayPlatform2D>) -> bool {
    a.map(platform_bits) == b.map(platform_bits)
}

fn replace_platform(record: &mut EntityRecord, platform: Option<OneWayPlatform2D>) {
    record.one_way_platform_2d_source = None;
    record.one_way_platform_2d = platform;
    one_way::normalize_record(record);
    if platform.map(platform_bits) != record.one_way_platform_2d.map(platform_bits) { record.one_way_platform_2d_source = platform; }
}

macro_rules! platform_field {
    ($member:ident, $bits:expr, $from_bits:expr) => {
        Field {
            key: concat!("one_way_platform_2d.", stringify!($member)),
            read: |record| one_way::authoring_value(record).map(|platform| Value::archived(&platform.$member, ($bits)(platform.$member))).transpose(),
            write: |record, value| {
                let mut platform = one_way::authoring_value(record).ok_or(Error::ComponentMissing)?;
                platform.$member = required(value)?.decode_archived($from_bits)?;
                replace_platform(record, Some(platform));
                Ok(())
            },
        }
    };
}

pub(super) const ONE_WAY: Component = Component {
    whole: Field {
        key: "one_way_platform_2d",
        read: |record| one_way::authoring_value(record).map(|platform| Value::archived(&platform, platform_bits(platform))).transpose(),
        write: |record, value| {
            replace_platform(record, value.map(|value| value.decode_archived(platform_from_bits)).transpose()?);
            Ok(())
        },
    },
    fields: &[
        platform_field!(enabled, std::convert::identity, std::convert::identity),
        platform_field!(local_up, |value: [f32; 2]| value.map(f32::to_bits), |bits: [u32; 2]| bits.map(f32::from_bits)),
        platform_field!(surface_arc_deg, f32::to_bits, f32::from_bits),
        platform_field!(max_penetration, f32::to_bits, f32::from_bits),
    ],
    present: |record| record.one_way_platform_2d.is_some(),
    optional: true,
};

type LightBits = (bool, Light2DKind, [u32; 3], [u32; 6], SortingLayerMask2D, bool);

fn light_bits(light: &Light2D) -> LightBits {
    (light.enabled, light.kind, light.color.map(f32::to_bits), [light.intensity, light.inner_radius, light.outer_radius,
        light.falloff_exponent, light.shadow_strength, light.height].map(f32::to_bits), light.target_sorting_layers.clone(), light.shadows_enabled)
}

fn light_from_bits((enabled, kind, color, numbers, target_sorting_layers, shadows_enabled): LightBits) -> Light2D {
    let [intensity, inner_radius, outer_radius, falloff_exponent, shadow_strength, height] = numbers.map(f32::from_bits);
    Light2D { enabled, kind, color: color.map(f32::from_bits), intensity, target_sorting_layers, inner_radius, outer_radius,
        falloff_exponent, shadows_enabled, shadow_strength, height }
}

pub(crate) fn same_light(a: &EntityRecord, b: &EntityRecord) -> bool {
    same_light_value(a.light_2d.as_ref(), b.light_2d.as_ref())
}

pub(crate) fn same_light_value(a: Option<&Light2D>, b: Option<&Light2D>) -> bool {
    a.map(light_bits) == b.map(light_bits)
}

pub(super) const LIGHT: Field = Field {
    key: "light_2d.height",
    read: |record| record.light_2d.as_ref().map(|light| Value::archived(&light.height, light.height.to_bits())).transpose(),
    write: |record, value| {
        record.light_2d.as_mut().ok_or(Error::ComponentMissing)?.height = required(value)?.decode_archived(f32::from_bits)?;
        Ok(())
    },
};

pub(super) const LIGHT_WHOLE: Field = Field {
    key: "light_2d",
    read: |record| record.light_2d.as_ref().map(|light| Value::archived(light, light_bits(light))).transpose(),
    write: |record, value| {
        record.light_2d = value.map(|value| value.decode_archived(light_from_bits)).transpose()?;
        Ok(())
    },
};

pub(crate) fn validate(before: &EntityRecord, after: &EntityRecord) -> Result<(), Error> {
    validate_platform(one_way::authoring_value(before), one_way::authoring_value(after))?;
    validate_light(before.light_2d.as_ref(), after.light_2d.as_ref())
}

pub(crate) fn validate_platform(previous: Option<OneWayPlatform2D>, next: Option<OneWayPlatform2D>) -> Result<(), Error> {
    if let Some(platform) = next {
        let old = previous.map(platform_bits);
        let (_, up, arc, penetration) = platform_bits(platform);
        if old.is_none_or(|old| old.1 != up) && !platform.has_valid_local_up() {
            return Err(Error::InvalidValue("one_way_platform_2d.local_up".into()));
        }
        if old.is_none_or(|old| old.2 != arc) && !(1.0..=180.0).contains(&platform.surface_arc_deg) {
            return Err(Error::InvalidValue("one_way_platform_2d.surface_arc_deg".into()));
        }
        if old.is_none_or(|old| old.3 != penetration) && !(0.0..=4.0).contains(&platform.max_penetration) {
            return Err(Error::InvalidValue("one_way_platform_2d.max_penetration".into()));
        }
    }
    Ok(())
}

pub(crate) fn validate_light(previous: Option<&Light2D>, next: Option<&Light2D>) -> Result<(), Error> {
    if let Some(light) = next
        && previous.is_none_or(|old| old.height.to_bits() != light.height.to_bits())
    {
        let height_check = Light2D { kind: light.kind, height: light.height, ..Default::default() };
        if !light.height.is_finite() || height_check.validate().is_err() { return Err(Error::InvalidValue(LIGHT.key.into())); }
    }
    Ok(())
}
