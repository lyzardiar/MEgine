//! Frozen v108 component layouts embedded in legacy `rkyv` scene archives (`v64..=v108`).
//!
//! `ColliderShape2D` gained `MultiPolygon`, `ParticleSystem2D` gained `simulation_backend`,
//! and `SpriteShape2D` gained `is_closed`, `end_cap_mode`, `end_cap_length`, `collider_sync`,
//! and `collider_simplify_tolerance` in v109. All legacy binary decoders that embedded these
//! types directly must deserialize these exact layouts to preserve bit-for-bit compatibility
//! with existing archives.

use crate::format::{SerializedParticleSystem2D, SerializedSpriteShape2D};
use me_base::spline_shape_2d::{SplineControlPoint2D, SplineEndCapMode2D};
use me_base::{AssetGuid, normalize_material_guid};
use me_physics::{Collider2D, ColliderShape2D, TilemapCollider2D};
use me_render::{
    EdgeUvMode, LightMode2D, SpriteShapeColliderSync,
    sprite_shape_2d::{
        default_collider_simplify_tolerance, default_edge_width, default_miter_limit,
        default_ppu_scale, default_sorting_layer, default_spline_detail_tolerance,
        default_sprite_shape_true, default_square_control_points, default_white_rgba,
    },
};
use me_vfx::{
    ParticleBlendMode, ParticleBurst, ParticleCollision2D, ParticleColorKey, ParticleFlipbook2D,
    ParticleLightMode2D, ParticleLimitVelocity2D, ParticleNoise2D, ParticleRingBuffer2D,
    ParticleSeed, ParticleShape, ParticleSimulationBackend2D, ParticleSimulationSpace,
    ParticleSizeKey, ParticleSortMode, ParticleSubEmitters2D, ParticleSystem2D, ParticleTrails2D,
};
use rkyv::{
    Archive, Deserialize as RkyvDeserialize, Place, Serialize as RkyvSerialize, munge::munge,
    rancor::Fallible, tuple::ArchivedTuple2,
    with::{ArchiveWith, DeserializeWith, SerializeWith},
};

/// Frozen v108 `ColliderShape2D` without `MultiPolygon` (preserving discriminant order `0..=5`).
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(in crate::format) enum ColliderShape2DV108 {
    Cuboid { half_extents: [f32; 2] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    Polygon { vertices: Vec<[f32; 2]> },
    Edge { vertices: Vec<[f32; 2]> },
}

impl Default for ColliderShape2DV108 {
    fn default() -> Self {
        Self::Cuboid { half_extents: [0.5; 2] }
    }
}

impl From<ColliderShape2DV108> for ColliderShape2D {
    fn from(old: ColliderShape2DV108) -> Self {
        match old {
            ColliderShape2DV108::Cuboid { half_extents } => Self::Cuboid { half_extents },
            ColliderShape2DV108::Ball { radius } => Self::Ball { radius },
            ColliderShape2DV108::CapsuleY { half_height, radius } => Self::CapsuleY { half_height, radius },
            ColliderShape2DV108::CapsuleX { half_height, radius } => Self::CapsuleX { half_height, radius },
            ColliderShape2DV108::Polygon { vertices } => Self::Polygon { vertices },
            ColliderShape2DV108::Edge { vertices } => Self::Edge { vertices },
        }
    }
}

#[cfg(test)]
impl From<ColliderShape2D> for ColliderShape2DV108 {
    fn from(shape: ColliderShape2D) -> Self {
        match shape {
            ColliderShape2D::Cuboid { half_extents } => Self::Cuboid { half_extents },
            ColliderShape2D::Ball { radius } => Self::Ball { radius },
            ColliderShape2D::CapsuleY { half_height, radius } => Self::CapsuleY { half_height, radius },
            ColliderShape2D::CapsuleX { half_height, radius } => Self::CapsuleX { half_height, radius },
            ColliderShape2D::Polygon { vertices } => Self::Polygon { vertices },
            ColliderShape2D::Edge { vertices } => Self::Edge { vertices },
            ColliderShape2D::MultiPolygon { .. } => panic!("v108 ColliderShape2D cannot represent MultiPolygon"),
        }
    }
}

/// Frozen v108 `Collider2D` matching pre-v109 `rkyv` layout (skipping `material` inline).
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct Collider2DV108 {
    pub enabled: bool,
    pub shape: ColliderShape2DV108,
    pub offset: [f32; 2],
    pub friction: f32,
    pub restitution: f32,
    pub density: f32,
    pub is_sensor: bool,
    pub collision_mask: u32,
    #[rkyv(with = rkyv::with::Skip)]
    pub material: Option<AssetGuid>,
}

impl Default for Collider2DV108 {
    fn default() -> Self {
        Self {
            enabled: true,
            shape: ColliderShape2DV108::default(),
            offset: [0.0; 2],
            friction: 0.5,
            restitution: 0.1,
            density: 1.0,
            is_sensor: false,
            collision_mask: u32::MAX,
            material: None,
        }
    }
}

impl From<Collider2DV108> for Collider2D {
    fn from(old: Collider2DV108) -> Self {
        Self {
            enabled: old.enabled,
            shape: old.shape.into(),
            offset: old.offset,
            friction: old.friction,
            restitution: old.restitution,
            density: old.density,
            is_sensor: old.is_sensor,
            collision_mask: old.collision_mask,
            material: old.material,
        }
    }
}

#[cfg(test)]
impl From<Collider2D> for Collider2DV108 {
    fn from(c: Collider2D) -> Self {
        Self {
            enabled: c.enabled,
            shape: c.shape.into(),
            offset: c.offset,
            friction: c.friction,
            restitution: c.restitution,
            density: c.density,
            is_sensor: c.is_sensor,
            collision_mask: c.collision_mask,
            material: c.material,
        }
    }
}

/// Archive adapter for `(Collider2DV108, Option<AssetGuid>)` and `(TilemapCollider2D, Option<AssetGuid>)`
/// matching `physics_material::WithMaterial` bit-for-bit in `v90..=v108`.
pub(in crate::format) struct WithMaterialV108;

macro_rules! archive_material_v108 {
    ($component:ty) => {
        impl ArchiveWith<$component> for WithMaterialV108 {
            type Archived = <($component, Option<AssetGuid>) as Archive>::Archived;
            type Resolver = <($component, Option<AssetGuid>) as Archive>::Resolver;

            fn resolve_with(field: &$component, resolver: Self::Resolver, out: Place<Self::Archived>) {
                munge!(let ArchivedTuple2(component, guid) = out);
                field.resolve(resolver.0, component);
                field.material.resolve(resolver.1, guid);
            }
        }

        impl<S: Fallible + ?Sized> SerializeWith<$component, S> for WithMaterialV108
        where
            $component: RkyvSerialize<S>,
            Option<AssetGuid>: RkyvSerialize<S>,
        {
            fn serialize_with(field: &$component, serializer: &mut S) -> Result<Self::Resolver, S::Error> {
                Ok((field.serialize(serializer)?, field.material.serialize(serializer)?))
            }
        }

        impl<D: Fallible + ?Sized>
            DeserializeWith<<Self as ArchiveWith<$component>>::Archived, $component, D>
            for WithMaterialV108
        where
            <($component, Option<AssetGuid>) as Archive>::Archived:
                RkyvDeserialize<($component, Option<AssetGuid>), D>,
        {
            fn deserialize_with(
                field: &<Self as ArchiveWith<$component>>::Archived,
                deserializer: &mut D,
            ) -> Result<$component, D::Error> {
                let (mut collider, guid): ($component, Option<AssetGuid>) =
                    field.deserialize(deserializer)?;
                collider.material = normalize_material_guid(guid);
                Ok(collider)
            }
        }
    };
}

archive_material_v108!(Collider2DV108);
archive_material_v108!(TilemapCollider2D);

/// Frozen v108 `ParticleSystem2D` without `simulation_backend`.
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct ParticleSystem2DV108 {
    pub enabled: bool,
    pub play_on_awake: bool,
    pub duration: f64,
    pub looping: bool,
    pub prewarm: bool,
    pub rate_per_second: f64,
    pub bursts: Vec<ParticleBurst>,
    pub max_particles: u32,
    pub ring_buffer: ParticleRingBuffer2D,
    pub shape: ParticleShape,
    pub direction_degrees: [f32; 2],
    pub start_speed: [f32; 2],
    pub lifetime: [f64; 2],
    pub acceleration: [f32; 2],
    pub start_size: [f32; 2],
    pub size_curve: Vec<ParticleSizeKey>,
    pub start_color: [f32; 4],
    pub color_gradient: Vec<ParticleColorKey>,
    pub seed: ParticleSeed,
    pub simulation_space: ParticleSimulationSpace,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_mode: ParticleSortMode,
    pub blend_mode: ParticleBlendMode,
    pub light_mode: ParticleLightMode2D,
    pub flipbook: ParticleFlipbook2D,
    pub collision: ParticleCollision2D,
    pub trigger_only: bool,
    pub sub_emitters: ParticleSubEmitters2D,
    pub noise: ParticleNoise2D,
    pub limit_velocity: ParticleLimitVelocity2D,
    pub trails: Option<ParticleTrails2D>,
}

impl Default for ParticleSystem2DV108 {
    fn default() -> Self {
        Self::from(ParticleSystem2D::default())
    }
}

impl From<ParticleSystem2DV108> for SerializedParticleSystem2D {
    fn from(old: ParticleSystem2DV108) -> Self {
        Self {
            enabled: old.enabled,
            play_on_awake: old.play_on_awake,
            duration: old.duration,
            looping: old.looping,
            prewarm: old.prewarm,
            rate_per_second: old.rate_per_second,
            bursts: old.bursts,
            max_particles: old.max_particles,
            ring_buffer: old.ring_buffer,
            shape: old.shape,
            direction_degrees: old.direction_degrees,
            start_speed: old.start_speed,
            lifetime: old.lifetime,
            acceleration: old.acceleration,
            start_size: old.start_size,
            size_curve: old.size_curve,
            start_color: old.start_color,
            color_gradient: old.color_gradient,
            seed: old.seed,
            simulation_space: old.simulation_space,
            sprite_guid: old.sprite_guid,
            sprite_path: old.sprite_path,
            sprite_slice_id: old.sprite_slice_id,
            sorting_layer: old.sorting_layer,
            order_in_layer: old.order_in_layer,
            sort_mode: old.sort_mode,
            blend_mode: old.blend_mode,
            light_mode: old.light_mode,
            flipbook: old.flipbook,
            collision: old.collision,
            trigger_only: old.trigger_only,
            sub_emitters: old.sub_emitters,
            noise: old.noise,
            limit_velocity: old.limit_velocity,
            trails: old.trails,
            simulation_backend: ParticleSimulationBackend2D::Cpu,
        }
    }
}

impl From<ParticleSystem2D> for ParticleSystem2DV108 {
    fn from(p: ParticleSystem2D) -> Self {
        Self {
            enabled: p.enabled,
            play_on_awake: p.play_on_awake,
            duration: p.duration,
            looping: p.looping,
            prewarm: p.prewarm,
            rate_per_second: p.rate_per_second,
            bursts: p.bursts,
            max_particles: p.max_particles,
            ring_buffer: p.ring_buffer,
            shape: p.shape,
            direction_degrees: p.direction_degrees,
            start_speed: p.start_speed,
            lifetime: p.lifetime,
            acceleration: p.acceleration,
            start_size: p.start_size,
            size_curve: p.size_curve,
            start_color: p.start_color,
            color_gradient: p.color_gradient,
            seed: p.seed,
            simulation_space: p.simulation_space,
            sprite_guid: p.sprite_guid,
            sprite_path: p.sprite_path,
            sprite_slice_id: p.sprite_slice_id,
            sorting_layer: p.sorting_layer,
            order_in_layer: p.order_in_layer,
            sort_mode: p.sort_mode,
            blend_mode: p.blend_mode,
            light_mode: p.light_mode,
            flipbook: p.flipbook,
            collision: p.collision,
            trigger_only: p.trigger_only,
            sub_emitters: p.sub_emitters,
            noise: p.noise,
            limit_velocity: p.limit_velocity,
            trails: p.trails,
        }
    }
}

/// Frozen v108 `SpriteShape2D` without `is_closed`, `end_cap_mode`, `end_cap_length`,
/// `collider_sync`, or `collider_simplify_tolerance`.
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct SpriteShape2DV108 {
    pub enabled: bool,
    pub control_points: Vec<SplineControlPoint2D>,
    pub spline_detail_tolerance: f32,
    pub fill_enabled: bool,
    pub fill_sprite_guid: Option<AssetGuid>,
    pub fill_sprite_path: String,
    pub fill_sprite_slice_id: u32,
    pub fill_color: [f32; 4],
    pub fill_pixels_per_unit_scale: f32,
    pub fill_uv_offset: [f32; 2],
    pub edge_enabled: bool,
    pub edge_sprite_guid: Option<AssetGuid>,
    pub edge_sprite_path: String,
    pub edge_sprite_slice_id: u32,
    pub edge_color: [f32; 4],
    pub edge_width: f32,
    pub edge_offset: f32,
    pub edge_uv_mode: EdgeUvMode,
    pub miter_limit: f32,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub light_mode: LightMode2D,
}

impl Default for SpriteShape2DV108 {
    fn default() -> Self {
        Self {
            enabled: default_sprite_shape_true(),
            control_points: default_square_control_points(),
            spline_detail_tolerance: default_spline_detail_tolerance(),
            fill_enabled: default_sprite_shape_true(),
            fill_sprite_guid: None,
            fill_sprite_path: String::new(),
            fill_sprite_slice_id: 0,
            fill_color: default_white_rgba(),
            fill_pixels_per_unit_scale: default_ppu_scale(),
            fill_uv_offset: [0.0, 0.0],
            edge_enabled: default_sprite_shape_true(),
            edge_sprite_guid: None,
            edge_sprite_path: String::new(),
            edge_sprite_slice_id: 0,
            edge_color: default_white_rgba(),
            edge_width: default_edge_width(),
            edge_offset: 0.0,
            edge_uv_mode: EdgeUvMode::SeamlessStretch,
            miter_limit: default_miter_limit(),
            sorting_layer: default_sorting_layer(),
            order_in_layer: 0,
            light_mode: LightMode2D::Lit,
        }
    }
}

impl From<SpriteShape2DV108> for SerializedSpriteShape2D {
    fn from(old: SpriteShape2DV108) -> Self {
        Self {
            enabled: old.enabled,
            control_points: old.control_points,
            spline_detail_tolerance: old.spline_detail_tolerance,
            is_closed: true,
            end_cap_mode: SplineEndCapMode2D::None,
            end_cap_length: 0.0,
            collider_sync: SpriteShapeColliderSync::None,
            collider_simplify_tolerance: default_collider_simplify_tolerance(),
            fill_enabled: old.fill_enabled,
            fill_sprite_guid: old.fill_sprite_guid,
            fill_sprite_path: old.fill_sprite_path,
            fill_sprite_slice_id: old.fill_sprite_slice_id,
            fill_color: old.fill_color,
            fill_pixels_per_unit_scale: old.fill_pixels_per_unit_scale,
            fill_uv_offset: old.fill_uv_offset,
            edge_enabled: old.edge_enabled,
            edge_sprite_guid: old.edge_sprite_guid,
            edge_sprite_path: old.edge_sprite_path,
            edge_sprite_slice_id: old.edge_sprite_slice_id,
            edge_color: old.edge_color,
            edge_width: old.edge_width,
            edge_offset: old.edge_offset,
            edge_uv_mode: old.edge_uv_mode,
            miter_limit: old.miter_limit,
            sorting_layer: old.sorting_layer,
            order_in_layer: old.order_in_layer,
            light_mode: old.light_mode,
        }
    }
}

#[cfg(test)]
impl From<me_render::SpriteShape2D> for SpriteShape2DV108 {
    fn from(s: me_render::SpriteShape2D) -> Self {
        Self {
            enabled: s.enabled,
            control_points: s.control_points,
            spline_detail_tolerance: s.spline_detail_tolerance,
            fill_enabled: s.fill_enabled,
            fill_sprite_guid: s.fill_sprite_guid,
            fill_sprite_path: s.fill_sprite_path,
            fill_sprite_slice_id: s.fill_sprite_slice_id,
            fill_color: s.fill_color,
            fill_pixels_per_unit_scale: s.fill_pixels_per_unit_scale,
            fill_uv_offset: s.fill_uv_offset,
            edge_enabled: s.edge_enabled,
            edge_sprite_guid: s.edge_sprite_guid,
            edge_sprite_path: s.edge_sprite_path,
            edge_sprite_slice_id: s.edge_sprite_slice_id,
            edge_color: s.edge_color,
            edge_width: s.edge_width,
            edge_offset: s.edge_offset,
            edge_uv_mode: s.edge_uv_mode,
            miter_limit: s.miter_limit,
            sorting_layer: s.sorting_layer,
            order_in_layer: s.order_in_layer,
            light_mode: s.light_mode,
        }
    }
}
