use super::*;
use me_render::{DirectionalLight, PointLight};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectionalShadowField { Strength, Distance, Bias, NormalBias }

impl DirectionalShadowField {
    pub fn get(self, light: &DirectionalLight) -> Option<f32> {
        match self {
            Self::Strength => light.shadow_strength,
            Self::Distance => light.shadow_distance,
            Self::Bias => light.shadow_bias,
            Self::NormalBias => light.shadow_normal_bias,
        }
    }

    fn set(self, light: &mut DirectionalLight, value: Option<f32>) {
        match self {
            Self::Strength => light.shadow_strength = value,
            Self::Distance => light.shadow_distance = value,
            Self::Bias => light.shadow_bias = value,
            Self::NormalBias => light.shadow_normal_bias = value,
        }
    }

    pub fn normalize(self, value: f32) -> Option<f32> {
        let mut light = DirectionalLight::default();
        self.set(&mut light, Some(value));
        self.get(&light.normalized_shadows())
    }

    pub fn prefab_key(self) -> &'static str {
        match self {
            Self::Strength => "dir_light.shadow_strength",
            Self::Distance => "dir_light.shadow_distance",
            Self::Bias => "dir_light.shadow_bias",
            Self::NormalBias => "dir_light.shadow_normal_bias",
        }
    }
}

/// One authored directional or point light property.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Light3DEdit {
    DirectionalColor([f32; 3]),
    DirectionalIntensity(f32),
    DirectionalShadows(bool),
    PointColor([f32; 3]),
    PointIntensity(f32),
    PointRange(f32),
    DirectionalShadow(DirectionalShadowField, Option<f32>),
}

impl Light3DEdit {
    pub fn current(self, world: &World, entity: Entity) -> Option<Self> {
        Some(match self {
            Self::DirectionalColor(_) => Self::DirectionalColor(world.get::<DirectionalLight>(entity)?.color),
            Self::DirectionalIntensity(_) => Self::DirectionalIntensity(world.get::<DirectionalLight>(entity)?.intensity),
            Self::DirectionalShadows(_) => Self::DirectionalShadows(world.get::<DirectionalLight>(entity)?.cast_shadows),
            Self::DirectionalShadow(field, _) => Self::DirectionalShadow(field, field.get(world.get::<DirectionalLight>(entity)?)),
            Self::PointColor(_) => Self::PointColor(world.get::<PointLight>(entity)?.color),
            Self::PointIntensity(_) => Self::PointIntensity(world.get::<PointLight>(entity)?.intensity),
            Self::PointRange(_) => Self::PointRange(world.get::<PointLight>(entity)?.range),
        })
    }

    /// Update one field for a temporary editor preview, preserving the other light fields.
    pub fn preview(self, world: &mut World, entity: Entity) -> bool {
        macro_rules! set {
            ($component:ty, $field:ident, $value:expr) => {
                if let Some(mut light) = world.get_mut::<$component>(entity) {
                    light.$field = $value;
                    true
                } else { false }
            };
        }
        match self {
            Self::DirectionalColor(value) => set!(DirectionalLight, color, value),
            Self::DirectionalIntensity(value) => set!(DirectionalLight, intensity, value),
            Self::DirectionalShadows(value) => set!(DirectionalLight, cast_shadows, value),
            Self::DirectionalShadow(field, value) => {
                let Some(mut light) = world.get_mut::<DirectionalLight>(entity) else { return false; };
                field.set(&mut light, value);
                true
            }
            Self::PointColor(value) => set!(PointLight, color, value),
            Self::PointIntensity(value) => set!(PointLight, intensity, value),
            Self::PointRange(value) => set!(PointLight, range, value),
        }
    }

    pub(super) fn validate(self, world: &World, entity: Entity) -> Result<Self, TxError> {
        let valid = match self {
            Self::DirectionalColor(rgb) | Self::PointColor(rgb) => rgb.into_iter().all(|channel| (0.0..=256.0).contains(&channel)),
            Self::DirectionalIntensity(intensity) | Self::PointIntensity(intensity) | Self::PointRange(intensity) => {
                intensity.is_finite() && intensity >= 0.0
            }
            Self::DirectionalShadows(_) => true,
            Self::DirectionalShadow(field, value) => value.is_none_or(|v| field.normalize(v) == Some(v)),
        };
        if !valid { return Err(TxError::InvalidLight3DEdit); }
        let component = match self {
            Self::DirectionalColor(_) | Self::DirectionalIntensity(_) | Self::DirectionalShadows(_) | Self::DirectionalShadow(..) => "DirectionalLight",
            _ => "PointLight",
        };
        self.current(world, entity).ok_or(TxError::MissingLightingComponent { entity_bits: entity.to_bits(), component })
    }
}

pub(super) fn set(world: &mut World, bits: u64, value: Light3DEdit) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let before = value.validate(world, entity)?;
    if before == value { return Ok(InverseOp::Noop); }
    value.preview(world, entity);
    Ok(InverseOp::RestoreLight3D(entity, before))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directional_shadow_transactions_preserve_zero_and_other_fields() {
        use DirectionalShadowField::*;
        let mut world = World::new();
        let original = DirectionalLight { cast_shadows: false, shadow_bias: Some(0.002), ..Default::default() };
        let sun = world.spawn(original).id();
        let mut log = TransactionLog::default();
        let batch = |value| TransactionBatch { label: "Set shadow distance".into(), ops: vec![
            SceneOp::SetLight3D { entity_bits: sun.to_bits(), value: Light3DEdit::DirectionalShadow(Distance, value) },
        ] };

        assert!(matches!(log.apply(&mut world, batch(Some(f32::NAN))), Err(TxError::InvalidLight3DEdit)));
        assert!(matches!(log.apply(&mut world, batch(Some(161.0))), Err(TxError::InvalidLight3DEdit)));
        assert_eq!(log.undo_len(), 0);
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), original);

        log.apply(&mut world, batch(Some(0.0))).unwrap();
        let authored = DirectionalLight { shadow_distance: Some(0.0), ..original };
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), authored);
        log.apply(&mut world, batch(None)).unwrap();
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), original);
        log.undo(&mut world).unwrap();
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), authored);
        log.undo(&mut world).unwrap();
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), original);
        log.redo(&mut world).unwrap();
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), authored);
        log.redo(&mut world).unwrap();
        assert_eq!(*world.get::<DirectionalLight>(sun).unwrap(), original);
    }
}
