use super::*;

/// One authored directional or point light property. Scene records keep their existing representation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Light3DEdit {
    DirectionalColor([f32; 3]),
    DirectionalIntensity(f32),
    DirectionalShadows(bool),
    PointColor([f32; 3]),
    PointIntensity(f32),
    PointRange(f32),
}

impl Light3DEdit {
    pub fn current(self, world: &World, entity: Entity) -> Option<Self> {
        use me_render::{DirectionalLight, PointLight};
        Some(match self {
            Self::DirectionalColor(_) => Self::DirectionalColor(world.get::<DirectionalLight>(entity)?.color),
            Self::DirectionalIntensity(_) => Self::DirectionalIntensity(world.get::<DirectionalLight>(entity)?.intensity),
            Self::DirectionalShadows(_) => Self::DirectionalShadows(world.get::<DirectionalLight>(entity)?.cast_shadows),
            Self::PointColor(_) => Self::PointColor(world.get::<PointLight>(entity)?.color),
            Self::PointIntensity(_) => Self::PointIntensity(world.get::<PointLight>(entity)?.intensity),
            Self::PointRange(_) => Self::PointRange(world.get::<PointLight>(entity)?.range),
        })
    }

    /// Update one field for a temporary editor preview, preserving the other light fields.
    pub fn preview(self, world: &mut World, entity: Entity) -> bool {
        use me_render::{DirectionalLight, PointLight};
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
            Self::PointColor(value) => set!(PointLight, color, value),
            Self::PointIntensity(value) => set!(PointLight, intensity, value),
            Self::PointRange(value) => set!(PointLight, range, value),
        }
    }

    pub(super) fn validate(self, world: &World, entity: Entity) -> Result<Self, TxError> {
        let valid = match self {
            Self::DirectionalColor(rgb) | Self::PointColor(rgb) => rgb.into_iter().all(|channel| (0.0..=1.0).contains(&channel)),
            Self::DirectionalIntensity(intensity) | Self::PointIntensity(intensity) | Self::PointRange(intensity) => {
                intensity.is_finite() && intensity >= 0.0
            }
            Self::DirectionalShadows(_) => true,
        };
        if !valid { return Err(TxError::InvalidLight3DEdit); }
        let component = match self {
            Self::DirectionalColor(_) | Self::DirectionalIntensity(_) | Self::DirectionalShadows(_) => "DirectionalLight",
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
